//! Clipboard sync: notices local changes and applies remote ones. Text,
//! and lists of copied files (which the session turns into transfers).

use std::{
    path::PathBuf,
    sync::{Arc, Mutex, mpsc},
    thread,
    time::Duration,
};

use tokio::sync::mpsc::UnboundedSender;

/// What's on a clipboard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Clip {
    Text(String),
    /// Files or folders copied in a file manager.
    Files(Vec<PathBuf>),
}

/// Which clipboard a session syncs.
#[derive(Debug, Clone, Default)]
pub enum ClipboardSource {
    /// The real system clipboard.
    #[default]
    System,
    /// An in-memory clipboard (tests): the shared value *is* the clipboard.
    Memory(Arc<Mutex<Option<Clip>>>),
}

trait Backend {
    fn get(&mut self) -> Option<Clip>;
    fn set(&mut self, clip: Clip);
    /// A number that changes with every copy, even of the same thing
    /// again, where the system keeps one (Windows).
    fn generation(&mut self) -> Option<u32> {
        None
    }
}

struct MemoryBackend(Arc<Mutex<Option<Clip>>>);

impl Backend for MemoryBackend {
    fn get(&mut self) -> Option<Clip> {
        self.0.lock().unwrap().clone()
    }
    fn set(&mut self, clip: Clip) {
        *self.0.lock().unwrap() = Some(clip);
    }
}

#[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
struct SystemBackend(arboard::Clipboard);

#[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
impl Backend for SystemBackend {
    fn get(&mut self) -> Option<Clip> {
        read(&mut self.0)
    }
    #[cfg(target_os = "windows")]
    fn generation(&mut self) -> Option<u32> {
        // SAFETY: a plain query; 0 means no access to the clipboard.
        Some(unsafe { windows_sys::Win32::System::DataExchange::GetClipboardSequenceNumber() }).filter(|&n| n != 0)
    }
    fn set(&mut self, clip: Clip) {
        let r = match clip {
            Clip::Text(t) => self.0.set_text(t),
            Clip::Files(f) => self.0.set().file_list(&f),
        };
        if let Err(e) = r {
            tracing::debug!("clipboard set failed: {e}");
        }
    }
}

/// Under the Windows service the host runs as SYSTEM in the user's
/// session. Text copied there comes through, but files copied in Explorer
/// don't: Explorer hands its file list over only when asked, and not to
/// SYSTEM. The service registers a reader that asks as the signed-in user.
#[cfg(target_os = "windows")]
static USER_FILE_LIST: std::sync::OnceLock<fn() -> Option<Vec<PathBuf>>> = std::sync::OnceLock::new();

/// Windows service host: read copied files through `reader`, which asks as
/// the signed-in user (see [`USER_FILE_LIST`]).
#[cfg(target_os = "windows")]
pub fn read_files_as_user(reader: fn() -> Option<Vec<PathBuf>>) {
    let _ = USER_FILE_LIST.set(reader);
}

/// What's on the clipboard, for the service's SYSTEM host, once per
/// clipboard change. Text it reads itself. Files copied in Explorer it
/// doesn't even see listed (on a real laptop, `CF_HDROP` was never
/// "available" to SYSTEM), so whatever isn't text is asked of `reader`,
/// which runs as the signed-in user.
#[cfg(target_os = "windows")]
fn read_as_user(cb: &mut arboard::Clipboard, reader: fn() -> Option<Vec<PathBuf>>) -> Option<Clip> {
    use windows_sys::Win32::System::DataExchange::{GetClipboardSequenceNumber, IsClipboardFormatAvailable};
    const CF_HDROP: u32 = 15;
    static SEEN: Mutex<Option<(u32, Option<Clip>)>> = Mutex::new(None);
    // SAFETY: plain queries; neither opens the clipboard nor asks its owner.
    let (sequence, listed) = unsafe { (GetClipboardSequenceNumber(), IsClipboardFormatAvailable(CF_HDROP) != 0) };
    let mut seen = SEEN.lock().unwrap();
    if let Some((s, clip)) = &*seen
        && *s == sequence
    {
        return clip.clone();
    }
    let text = if listed { None } else { cb.get_text().ok() };
    let clip = match text {
        Some(text) => {
            tracing::info!(sequence, "the clipboard changed: text");
            Some(Clip::Text(text))
        }
        None => {
            let files = reader();
            tracing::info!(
                sequence,
                listed,
                files = files.as_ref().map(Vec::len),
                "the clipboard changed: files, read as the signed-in user"
            );
            files.filter(|f| !f.is_empty()).map(Clip::Files)
        }
    };
    *seen = Some((sequence, clip.clone()));
    clip
}

/// Files first: file managers often put the paths up as text as well.
#[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
fn read(cb: &mut arboard::Clipboard) -> Option<Clip> {
    #[cfg(target_os = "windows")]
    if let Some(reader) = USER_FILE_LIST.get() {
        return read_as_user(cb, *reader);
    }
    match cb.get().file_list() {
        Ok(files) if !files.is_empty() => Some(Clip::Files(files)),
        _ => cb.get_text().ok().map(Clip::Text),
    }
}

/// What's on this computer's clipboard right now (for pasting into a
/// remote session).
pub fn read_local() -> Option<Clip> {
    #[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
    return arboard::Clipboard::new().ok().as_mut().and_then(read);
    #[allow(unreachable_code)]
    None
}

fn open(source: &ClipboardSource) -> Option<Box<dyn Backend>> {
    match source {
        ClipboardSource::Memory(m) => Some(Box::new(MemoryBackend(m.clone()))),
        #[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
        ClipboardSource::System => match arboard::Clipboard::new() {
            Ok(c) => Some(Box::new(SystemBackend(c))),
            Err(e) => {
                tracing::warn!("clipboard unavailable: {e}");
                None
            }
        },
        #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
        ClipboardSource::System => None,
    }
}

/// Handle to a background clipboard worker.
/// What to put on the clipboard, and whom to tell once it's there.
type SetRequest = (Clip, Option<tokio::sync::oneshot::Sender<()>>);

#[derive(Clone)]
pub struct Clipboard {
    tx: mpsc::Sender<SetRequest>,
    /// Long copied text waiting for the other side to fetch it.
    offered: Arc<Mutex<Option<Arc<String>>>>,
}

impl Clipboard {
    /// Starts watching the clipboard. Local changes are sent to
    /// `on_change`. Returns `None` if there is no clipboard access.
    pub fn start(on_change: UnboundedSender<Clip>, source: &ClipboardSource) -> Option<Self> {
        let (tx, rx) = mpsc::channel::<SetRequest>();
        let (ready_tx, ready_rx) = mpsc::channel();
        let source = source.clone();
        thread::Builder::new()
            .name("clipboard".into())
            .spawn(move || match open(&source) {
                Some(backend) => {
                    let _ = ready_tx.send(true);
                    worker(backend, rx, on_change);
                }
                None => {
                    let _ = ready_tx.send(false);
                }
            })
            .ok()?;
        ready_rx.recv().ok()?.then_some(Self { tx, offered: Default::default() })
    }

    /// Keeps copied text for the other side to fetch (too long to send
    /// along with input); the newest copy replaces it.
    pub fn offer_text(&self, text: String) {
        *self.offered.lock().unwrap() = Some(Arc::new(text));
    }

    /// The text [`offer_text`](Self::offer_text) keeps.
    pub fn offered_text(&self) -> Option<Arc<String>> {
        self.offered.lock().unwrap().clone()
    }

    /// Replaces the local clipboard text (from the remote side).
    pub fn set_text(&self, text: String) {
        let _ = self.tx.send((Clip::Text(text), None));
    }

    /// [`set_text`](Self::set_text), returning once it's on the clipboard (or
    /// `wait` passed): a paste keystroke right behind it must find it there.
    pub async fn set_text_then(&self, text: String, wait: Duration) {
        let (done, set) = tokio::sync::oneshot::channel();
        if self.tx.send((Clip::Text(text), Some(done))).is_ok() {
            let _ = tokio::time::timeout(wait, set).await;
        }
    }

    /// Puts files on the local clipboard, ready to paste.
    pub fn set_files(&self, files: Vec<PathBuf>) {
        let _ = self.tx.send((Clip::Files(files), None));
    }
}

fn worker(mut cb: Box<dyn Backend>, rx: mpsc::Receiver<SetRequest>, on_change: UnboundedSender<Clip>) {
    // Whatever is on the clipboard at start is not "new", and neither is
    // what we put there ourselves (no echo back to the remote side).
    let mut last = cb.get();
    // Files copied again are new, even the same ones (they may have been
    // on the clipboard since before the link): where the system numbers
    // its copies, a new number counts.
    let mut seen = cb.generation();
    loop {
        match rx.recv_timeout(Duration::from_millis(400)) {
            Ok((clip, done)) => {
                if last.as_ref() != Some(&clip) {
                    cb.set(clip.clone());
                    last = Some(clip);
                }
                seen = cb.generation();
                if let Some(done) = done {
                    let _ = done.send(());
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                let generation = cb.generation();
                if let Some(clip) = cb.get() {
                    let copied_again = generation.is_some() && generation != seen && matches!(clip, Clip::Files(_));
                    seen = generation;
                    if last.as_ref() != Some(&clip) || copied_again {
                        last = Some(clip.clone());
                        if on_change.send(clip).is_err() {
                            return;
                        }
                    }
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
        }
        if on_change.is_closed() {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A clipboard that numbers its copies, as Windows does.
    struct Numbered(Arc<Mutex<(Option<Clip>, u32)>>);

    impl Backend for Numbered {
        fn get(&mut self) -> Option<Clip> {
            self.0.lock().unwrap().0.clone()
        }
        fn set(&mut self, clip: Clip) {
            let mut c = self.0.lock().unwrap();
            *c = (Some(clip), c.1 + 1);
        }
        fn generation(&mut self) -> Option<u32> {
            Some(self.0.lock().unwrap().1)
        }
    }

    /// Files copied again count, even the same ones already there when the
    /// link started; text copied again, our own pastes and the starting
    /// content don't.
    #[test]
    fn files_copied_again_are_news() {
        let files = Clip::Files(vec![PathBuf::from("C:\\Users\\me\\driver.exe")]);
        let state = Arc::new(Mutex::new((Some(files.clone()), 1)));
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let (set_tx, set_rx) = mpsc::channel();
        let backend = Numbered(state.clone());
        let worker = thread::spawn(move || worker(Box::new(backend), set_rx, tx));
        let copy = |clip: Clip| {
            let mut c = state.lock().unwrap();
            *c = (Some(clip), c.1 + 1);
        };
        let next = |rx: &mut tokio::sync::mpsc::UnboundedReceiver<Clip>| {
            thread::sleep(Duration::from_millis(900));
            rx.try_recv().ok()
        };
        assert_eq!(next(&mut rx), None, "what was there at the start isn't news");
        copy(files.clone());
        assert_eq!(next(&mut rx), Some(files.clone()), "the same files copied again");
        copy(Clip::Text("hello".into()));
        assert_eq!(next(&mut rx), Some(Clip::Text("hello".into())));
        copy(Clip::Text("hello".into()));
        assert_eq!(next(&mut rx), None, "the same text again isn't");
        let pasted = Clip::Files(vec![PathBuf::from("C:\\paste\\a.txt")]);
        set_tx.send((pasted, None)).unwrap();
        assert_eq!(next(&mut rx), None, "our own paste doesn't echo");
        drop(set_tx);
        drop(rx);
        worker.join().unwrap();
    }

    /// Real system clipboard round trip (touches your clipboard; restores it).
    /// `cargo test -p slipstream-platform system_clipboard -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn system_clipboard_roundtrip() {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let cb = Clipboard::start(tx, &ClipboardSource::System).expect("clipboard available");
        let mut sys = arboard::Clipboard::new().unwrap();
        let before = sys.get_text().ok();
        // Remote → local: the session writes; the OS sees it.
        cb.set_text("slipstream remote→local".into());
        thread::sleep(Duration::from_millis(600));
        let seen = sys.get_text().ok();
        println!("OS clipboard after remote set: {seen:?}");
        // Local → remote: the OS changes; the session notices.
        sys.set_text("slipstream local→remote").unwrap();
        let mut noticed = None;
        for _ in 0..20 {
            thread::sleep(Duration::from_millis(100));
            if let Ok(Clip::Text(t)) = rx.try_recv() {
                noticed = Some(t);
                break;
            }
        }
        println!("session noticed local copy: {noticed:?}");
        // Files, both ways (what a file manager would paste / has copied).
        let file = std::env::temp_dir().join("slipstream clipboard test.txt");
        std::fs::write(&file, b"x").unwrap();
        cb.set_files(vec![file.clone()]);
        thread::sleep(Duration::from_millis(600));
        let seen_files = sys.get().file_list().ok();
        println!("OS clipboard after remote file set: {seen_files:?}");
        let other = std::env::temp_dir().join("slipstream clipboard test 2.txt");
        std::fs::write(&other, b"y").unwrap();
        sys.set().file_list(std::slice::from_ref(&other)).unwrap();
        let mut noticed_files = None;
        for _ in 0..20 {
            thread::sleep(Duration::from_millis(100));
            if let Ok(Clip::Files(f)) = rx.try_recv() {
                noticed_files = Some(f);
                break;
            }
        }
        println!("session noticed local file copy: {noticed_files:?}");
        if let Some(b) = before {
            let _ = sys.set_text(b);
        }
        assert_eq!(seen.as_deref(), Some("slipstream remote→local"));
        assert_eq!(noticed.as_deref(), Some("slipstream local→remote"));
        assert_eq!(seen_files, Some(vec![file.clone()]));
        assert_eq!(noticed_files, Some(vec![other.clone()]));
        let _ = std::fs::remove_file(file);
        let _ = std::fs::remove_file(other);
    }
}
