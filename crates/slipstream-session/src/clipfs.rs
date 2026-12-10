//! Files copied on the remote computer, on this computer's clipboard before
//! they have come over (Linux). A small read-only FUSE folder, private to
//! this user, holds each copy; pasting on the desktop or in a file manager
//! reads the files from there, and every read is fetched from the remote
//! computer as it is asked for, straight into wherever they were pasted, at
//! any size. Nothing moves on a copy alone: copying a big folder from one
//! place to another over there costs nothing here. The session window shows
//! how the paste is going.
//!
//! Reads come through the session's ordinary download requests, so any
//! host that offers files works. The session has to stay connected until
//! the paste finishes; after it ends, reads fail like an unplugged drive.
//! Without FUSE (no `fusermount3`, a sandbox), the viewer fetches small
//! copies up front instead (`viewer::fetch_clipboard_files`).

use std::{
    collections::{HashMap, VecDeque},
    ffi::{OsStr, OsString},
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, OnceLock},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result, bail};
use fuser::{
    Config, Errno, FileAttr, FileHandle, FileType, FopenFlags, Generation, INodeNo, LockOwner, MountOption,
    OpenAccMode, OpenFlags, ReplyAttr, ReplyData, ReplyDirectory, ReplyEmpty, ReplyEntry, ReplyOpen, Request,
};
use iroh::endpoint::{RecvStream, SendStream};
use slipstream_core::proto::{ClipFile, StreamOpen, StreamReply};
use tokio::sync::mpsc::UnboundedSender;

use crate::{files::RemoteFs, viewer::ViewerEvent};

/// How long the kernel may trust what it was told: the tree never changes
/// under a copy, it only grows as folders are opened.
const TTL: Duration = Duration::from_secs(60);
/// Data kept behind the furthest read, for reads that arrive out of order
/// (the kernel reads ahead several requests at once).
const WINDOW: usize = 8 << 20;
/// Copies kept; older ones go (each is a few nodes until its folders are
/// opened).
const KEPT: usize = 16;
/// A remote folder listing may take this long.
const LIST_TIMEOUT: Duration = Duration::from_secs(20);

/// The mounted folder, once per process (`None` when FUSE isn't there).
static MOUNTED: OnceLock<Option<Mounted>> = OnceLock::new();

struct Mounted {
    root: PathBuf,
    state: Arc<State>,
    session: Mutex<Option<fuser::BackgroundSession>>,
}

struct State {
    inner: Mutex<Inner>,
    rt: tokio::runtime::Handle,
    uid: u32,
    gid: u32,
}

#[derive(Default)]
struct Inner {
    nodes: HashMap<u64, Node>,
    next_ino: u64,
    /// Oldest first.
    batches: VecDeque<Batch>,
    readers: HashMap<u64, Arc<tokio::sync::Mutex<Reader>>>,
    next_fh: u64,
}

struct Node {
    parent: u64,
    name: OsString,
    /// Its path on the remote computer (`None`: the root, and each copy's
    /// own folder).
    remote: Option<String>,
    dir: bool,
    size: u64,
    modified: SystemTime,
    batch: u64,
    /// A folder's contents, once listed.
    children: Option<Vec<u64>>,
}

struct Batch {
    id: u64,
    /// This folder's inode.
    ino: u64,
    fs: RemoteFs,
    events: UnboundedSender<ViewerEvent>,
    /// What the copy amounts to, from the host's summary.
    total: u64,
    /// The furthest point read in each file, and their sum.
    read: HashMap<u64, u64>,
    done: u64,
    reported: Option<Instant>,
    finished: bool,
    /// Counts reads once all the summary's bytes are in, so the paste is
    /// called done only after reads stop (the summary can come up short).
    settling: u64,
}

impl Inner {
    fn add(&mut self, node: Node) -> u64 {
        self.next_ino += 1;
        let ino = self.next_ino;
        if let Some(children) = self.nodes.get_mut(&node.parent).and_then(|p| p.children.as_mut()) {
            children.push(ino);
        }
        self.nodes.insert(ino, node);
        ino
    }

    fn child(&self, parent: u64, name: &OsStr) -> Option<u64> {
        let children = self.nodes.get(&parent)?.children.as_ref()?;
        children.iter().copied().find(|c| self.nodes.get(c).is_some_and(|n| n.name == name))
    }

    fn remove(&mut self, ino: u64) {
        if let Some(node) = self.nodes.remove(&ino) {
            for child in node.children.unwrap_or_default() {
                self.remove(child);
            }
        }
    }

    fn batch(&mut self, id: u64) -> Option<&mut Batch> {
        self.batches.iter_mut().find(|b| b.id == id)
    }
}

impl State {
    fn attr(&self, ino: u64, node: &Node) -> FileAttr {
        FileAttr {
            ino: INodeNo(ino),
            size: node.size,
            blocks: node.size.div_ceil(512),
            atime: node.modified,
            mtime: node.modified,
            ctime: node.modified,
            crtime: node.modified,
            kind: if node.dir { FileType::Directory } else { FileType::RegularFile },
            // Ordinary permissions, not read-only ones: file managers and
            // `cp` keep them on what they paste, and a pasted folder must
            // take new files. The mount itself refuses every write.
            perm: if node.dir { 0o755 } else { 0o644 },
            nlink: if node.dir { 2 } else { 1 },
            uid: self.uid,
            gid: self.gid,
            rdev: 0,
            blksize: 128 * 1024,
            flags: 0,
        }
    }

    /// A remote folder's contents, listed on first use.
    async fn listed(&self, ino: u64) -> Result<()> {
        let (fs, remote, batch) = {
            let inner = self.inner.lock().unwrap();
            let node = inner.nodes.get(&ino).context("gone")?;
            if node.children.is_some() {
                return Ok(());
            }
            if !node.dir {
                bail!("not a folder");
            }
            let Some(remote) = node.remote.clone() else { bail!("not a remote folder") };
            let fs = inner.batches.iter().find(|b| b.id == node.batch).context("copy gone")?.fs.clone();
            (fs, remote, node.batch)
        };
        let listing =
            tokio::time::timeout(LIST_TIMEOUT, fs.list(Some(remote))).await.context("listing timed out")??;
        let mut inner = self.inner.lock().unwrap();
        // Listed meanwhile by another request.
        match inner.nodes.get_mut(&ino) {
            Some(node) if node.children.is_none() => node.children = Some(Vec::new()),
            _ => return Ok(()),
        }
        let base = listing.path.trim_end_matches(['/', '\\']);
        for e in listing.entries {
            if e.name.is_empty() || e.name.contains('/') || e.name == "." || e.name == ".." {
                continue;
            }
            let remote = format!("{base}{}{}", listing.sep, e.name);
            let modified = u64::try_from(e.modified)
                .ok()
                .filter(|&s| s > 0)
                .map_or_else(SystemTime::now, |s| UNIX_EPOCH + Duration::from_secs(s));
            inner.add(Node {
                parent: ino,
                name: e.name.into(),
                remote: Some(remote),
                dir: e.is_dir,
                size: if e.is_dir { 0 } else { e.size },
                modified,
                batch,
                children: None,
            });
        }
        Ok(())
    }

    /// Counts what a paste has read, and tells the session window.
    fn note_read(self: &Arc<Self>, batch: u64, ino: u64, offset: u64, end: u64) {
        let mut inner = self.inner.lock().unwrap();
        let (name, size) =
            inner.nodes.get(&ino).map(|n| (n.name.to_string_lossy().into_owned(), n.size)).unwrap_or_default();
        let Some(b) = inner.batch(batch) else { return };
        // A file read from the start again after it was read through: the
        // same copy pasted a second time, counted afresh.
        if offset == 0 && b.read.get(&ino).is_some_and(|&r| r >= size) {
            b.read.clear();
            b.done = 0;
            b.finished = false;
            b.reported = None;
        }
        let before = b.read.entry(ino).or_default();
        if end <= *before {
            return;
        }
        b.done += end - *before;
        *before = end;
        if b.finished {
            return;
        }
        if b.done >= b.total {
            // Done once reads stop for a moment.
            b.settling += 1;
            let (state, settling) = (self.clone(), b.settling);
            self.rt.spawn(async move {
                tokio::time::sleep(Duration::from_millis(1500)).await;
                let mut inner = state.inner.lock().unwrap();
                let Some(b) = inner.batch(batch) else { return };
                if b.settling != settling || b.finished {
                    return;
                }
                b.finished = true;
                let _ = b.events.send(ViewerEvent::Progress {
                    text: format!("Pasted here: {}", size_text(b.done)),
                    done: b.done,
                    total: b.done,
                });
                let _ = b
                    .events
                    .send(ViewerEvent::Notice(format!("Pasted here: {} from the remote computer", size_text(b.done))));
            });
        }
        if b.reported.is_some_and(|t| t.elapsed() < Duration::from_millis(200)) {
            return;
        }
        b.reported = Some(Instant::now());
        // Just short of full until the paste is done: the host's summary can
        // stop counting early (a huge folder).
        let total = b.total.max(b.done).max(1);
        let _ = b.events.send(ViewerEvent::Progress {
            text: format!("Pasting here: {name} · {} of {}", size_text(b.done), size_text(total)),
            done: b.done.min(total - 1),
            total,
        });
    }
}

/// One open file: a download from its start, and the latest stretch of it.
struct Reader {
    fs: RemoteFs,
    remote: String,
    size: u64,
    stream: Option<(SendStream, RecvStream)>,
    /// Bytes from `start` on, as received.
    data: VecDeque<u8>,
    start: u64,
}

impl Reader {
    async fn read(&mut self, offset: u64, len: u64) -> Result<Vec<u8>> {
        let end = offset.saturating_add(len).min(self.size);
        if offset >= end {
            return Ok(Vec::new());
        }
        // Behind what's kept (a reader that went back): from the start again.
        if self.stream.is_none() || offset < self.start {
            let (send, recv, reply) = self.fs.ask(StreamOpen::Download { path: self.remote.clone() }).await?;
            let StreamReply::File { .. } = reply else { bail!("unexpected reply {reply:?}") };
            self.stream = Some((send, recv));
            self.data.clear();
            self.start = 0;
        }
        let mut chunk = vec![0u8; 256 * 1024];
        while self.start + (self.data.len() as u64) < end {
            let (_, recv) = self.stream.as_mut().expect("opened above");
            let Some(n) = recv.read(&mut chunk).await? else { break };
            self.data.extend(&chunk[..n]);
            // Forget what's well behind, never what this read wants.
            let excess = self.data.len().saturating_sub(WINDOW);
            let drop = excess.min(usize::try_from(offset - self.start).unwrap_or(usize::MAX));
            self.data.drain(..drop);
            self.start += drop as u64;
        }
        // The file was shorter than the listing said: the reader sees its end.
        let have = (self.start + self.data.len() as u64).min(end);
        if have <= offset {
            return Ok(Vec::new());
        }
        let from = usize::try_from(offset - self.start)?;
        let to = usize::try_from(have - self.start)?;
        Ok(self.data.range(from..to).copied().collect())
    }
}

struct ClipFs(Arc<State>);

fn ino(i: INodeNo) -> u64 {
    i.0
}

impl fuser::Filesystem for ClipFs {
    fn lookup(&self, _req: &Request, parent: INodeNo, name: &OsStr, reply: ReplyEntry) {
        let state = self.0.clone();
        let (parent, name) = (ino(parent), name.to_owned());
        self.0.rt.spawn(async move {
            if let Err(e) = state.listed(parent).await {
                tracing::debug!("clipboard folder listing: {e:#}");
            }
            let inner = state.inner.lock().unwrap();
            match inner.child(parent, &name).and_then(|c| Some((c, inner.nodes.get(&c)?))) {
                Some((c, node)) => reply.entry(&TTL, &state.attr(c, node), Generation(0)),
                None => reply.error(Errno::ENOENT),
            }
        });
    }

    fn getattr(&self, _req: &Request, i: INodeNo, _fh: Option<FileHandle>, reply: ReplyAttr) {
        let inner = self.0.inner.lock().unwrap();
        match inner.nodes.get(&ino(i)) {
            Some(node) => reply.attr(&TTL, &self.0.attr(ino(i), node)),
            None => reply.error(Errno::ENOENT),
        }
    }

    fn open(&self, _req: &Request, i: INodeNo, flags: OpenFlags, _kill_suid_gid: bool, reply: ReplyOpen) {
        if flags.acc_mode() != OpenAccMode::O_RDONLY {
            return reply.error(Errno::EROFS);
        }
        let mut inner = self.0.inner.lock().unwrap();
        let Some(node) = inner.nodes.get(&ino(i)) else { return reply.error(Errno::ENOENT) };
        if node.dir {
            return reply.error(Errno::EISDIR);
        }
        let (Some(remote), size, batch) = (node.remote.clone(), node.size, node.batch) else {
            return reply.error(Errno::EIO);
        };
        let Some(fs) = inner.batch(batch).map(|b| b.fs.clone()) else { return reply.error(Errno::EIO) };
        if !fs.is_connected() {
            return reply.error(Errno::EIO);
        }
        inner.next_fh += 1;
        let fh = inner.next_fh;
        let reader = Reader { fs, remote, size, stream: None, data: VecDeque::new(), start: 0 };
        inner.readers.insert(fh, Arc::new(tokio::sync::Mutex::new(reader)));
        reply.opened(FileHandle(fh), FopenFlags::empty());
    }

    fn read(
        &self,
        _req: &Request,
        i: INodeNo,
        fh: FileHandle,
        offset: u64,
        size: u32,
        _flags: OpenFlags,
        _lock_owner: Option<LockOwner>,
        reply: ReplyData,
    ) {
        let (reader, batch) = {
            let inner = self.0.inner.lock().unwrap();
            let reader = inner.readers.get(&fh.0).cloned();
            (reader, inner.nodes.get(&ino(i)).map(|n| n.batch))
        };
        let (Some(reader), Some(batch)) = (reader, batch) else { return reply.error(Errno::EBADF) };
        let state = self.0.clone();
        self.0.rt.spawn(async move {
            let result = reader.lock().await.read(offset, size.into()).await;
            match result {
                Ok(data) => {
                    state.note_read(batch, ino(i), offset, offset + data.len() as u64);
                    reply.data(&data);
                }
                Err(e) => {
                    tracing::warn!("pasting from the remote computer: {e:#}");
                    reply.error(Errno::EIO);
                }
            }
        });
    }

    fn release(
        &self,
        _req: &Request,
        _i: INodeNo,
        fh: FileHandle,
        _flags: OpenFlags,
        _lock_owner: Option<LockOwner>,
        _flush: bool,
        reply: ReplyEmpty,
    ) {
        self.0.inner.lock().unwrap().readers.remove(&fh.0);
        reply.ok();
    }

    fn readdir(&self, _req: &Request, i: INodeNo, _fh: FileHandle, offset: u64, mut reply: ReplyDirectory) {
        let state = self.0.clone();
        let dir = ino(i);
        self.0.rt.spawn(async move {
            if let Err(e) = state.listed(dir).await {
                tracing::debug!("clipboard folder listing: {e:#}");
            }
            let inner = state.inner.lock().unwrap();
            let Some(node) = inner.nodes.get(&dir) else { return reply.error(Errno::ENOENT) };
            let Some(children) = &node.children else { return reply.error(Errno::EIO) };
            let mut entries = vec![
                (dir, FileType::Directory, OsString::from(".")),
                (node.parent, FileType::Directory, OsString::from("..")),
            ];
            for c in children {
                if let Some(n) = inner.nodes.get(c) {
                    let kind = if n.dir { FileType::Directory } else { FileType::RegularFile };
                    entries.push((*c, kind, n.name.clone()));
                }
            }
            for (k, (c, kind, name)) in entries.into_iter().enumerate().skip(offset as usize) {
                if reply.add(INodeNo(c), (k + 1) as u64, kind, &name) {
                    break;
                }
            }
            reply.ok();
        });
    }
}

fn size_text(bytes: u64) -> String {
    match bytes {
        b if b >= 1 << 30 => format!("{:.1} GB", b as f64 / (1u64 << 30) as f64),
        b if b >= 1 << 20 => format!("{:.0} MB", b as f64 / (1u64 << 20) as f64),
        b if b >= 1 << 10 => format!("{:.0} KB", b as f64 / 1024.0),
        b => format!("{b} bytes"),
    }
}

/// Where this process's folder goes: the user's private runtime folder.
fn base() -> Option<PathBuf> {
    let runtime = PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?);
    runtime.is_dir().then(|| runtime.join("slipstream-clipboard"))
}

/// Folders left mounted by copies of the app that have since ended (a crash
/// leaves its folder "not connected"): unmounted and removed.
fn sweep(base: &Path) {
    for entry in std::fs::read_dir(base).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(pid) = name.strip_prefix("app-").and_then(|p| p.parse::<u32>().ok()) else { continue };
        if Path::new(&format!("/proc/{pid}")).exists() {
            continue;
        }
        let path = entry.path();
        let _ = std::process::Command::new("fusermount3")
            .args(["-u", "-z"])
            .arg(&path)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
        let _ = std::fs::remove_dir(&path);
    }
}

fn mount() -> Result<Mounted> {
    let rt = tokio::runtime::Handle::try_current().context("no runtime")?;
    let base = base().context("no XDG_RUNTIME_DIR")?;
    std::fs::create_dir_all(&base)?;
    sweep(&base);
    let root = base.join(format!("app-{}", std::process::id()));
    std::fs::create_dir_all(&root)?;
    let meta = std::fs::metadata(&root)?;
    let mut inner = Inner { next_ino: 1, ..Default::default() };
    let now = SystemTime::now();
    inner.nodes.insert(
        1,
        Node {
            parent: 1,
            name: OsString::new(),
            remote: None,
            dir: true,
            size: 0,
            modified: now,
            batch: 0,
            children: Some(Vec::new()),
        },
    );
    let state = Arc::new(State { inner: Mutex::new(inner), rt, uid: meta.uid(), gid: meta.gid() });
    let mut config = Config::default();
    config.mount_options = vec![
        MountOption::RO,
        MountOption::NoExec,
        MountOption::NoSuid,
        MountOption::NoDev,
        MountOption::DefaultPermissions,
        MountOption::FSName("slipstream".into()),
        MountOption::Subtype("clipboard".into()),
    ];
    let session = fuser::spawn_mount(ClipFs(state.clone()), &root, &config)
        .with_context(|| format!("mounting {}", root.display()))?;
    tracing::info!("files copied on remote computers are offered through {}", root.display());
    Ok(Mounted { root, state, session: Mutex::new(Some(session)) })
}

fn mounted() -> Option<&'static Mounted> {
    MOUNTED
        .get_or_init(|| match mount() {
            Ok(m) => Some(m),
            Err(e) => {
                tracing::info!("copied remote files will be fetched up front: {e:#}");
                None
            }
        })
        .as_ref()
        .filter(|m| m.session.lock().unwrap().is_some())
}

/// Puts a remote copy in the folder; returns the paths to put on this
/// computer's clipboard, or `None` without FUSE.
pub(crate) fn offer(
    fs: RemoteFs,
    items: &[ClipFile],
    total: u64,
    events: UnboundedSender<ViewerEvent>,
) -> Option<Vec<PathBuf>> {
    let m = mounted()?;
    let id: u64 = rand::random();
    let mut inner = m.state.inner.lock().unwrap();
    while inner.batches.len() >= KEPT {
        let old = inner.batches.pop_front().expect("not empty");
        if let Some(children) = inner.nodes.get_mut(&1).and_then(|r| r.children.as_mut()) {
            children.retain(|&c| c != old.ino);
        }
        inner.remove(old.ino);
    }
    let now = SystemTime::now();
    let folder = inner.add(Node {
        parent: 1,
        name: format!("{id:016x}").into(),
        remote: None,
        dir: true,
        size: 0,
        modified: now,
        batch: id,
        children: Some(Vec::new()),
    });
    inner.batches.push_back(Batch {
        id,
        ino: folder,
        fs,
        events,
        total,
        read: HashMap::new(),
        done: 0,
        reported: None,
        finished: false,
        settling: 0,
    });
    let mut paths = Vec::new();
    for item in items {
        if item.name.is_empty() || item.name.contains('/') || item.name == "." || item.name == ".." {
            continue;
        }
        if inner.child(folder, OsStr::new(&item.name)).is_some() {
            continue;
        }
        inner.add(Node {
            parent: folder,
            name: item.name.clone().into(),
            remote: Some(item.path.clone()),
            dir: item.is_dir,
            size: if item.is_dir { 0 } else { item.size },
            modified: now,
            batch: id,
            children: None,
        });
        paths.push(m.root.join(format!("{id:016x}")).join(&item.name));
    }
    (!paths.is_empty()).then_some(paths)
}

/// Are these copies of files from the remote computer on `fs`'s link (so a
/// paste into that same session is only a keystroke)?
pub(crate) fn from_link(paths: &[PathBuf], conn: usize) -> bool {
    let Some(m) = MOUNTED.get().and_then(Option::as_ref) else { return false };
    let inner = m.state.inner.lock().unwrap();
    !paths.is_empty()
        && paths.iter().all(|p| {
            let Ok(rest) = p.strip_prefix(&m.root) else { return false };
            let Some(batch) = rest.iter().next().and_then(|b| u64::from_str_radix(&b.to_string_lossy(), 16).ok())
            else {
                return false;
            };
            inner.batches.iter().any(|b| b.id == batch && b.fs.conn.stable_id() == conn)
        })
}

/// Unmounts the folder (the app is quitting).
pub fn unmount() {
    if let Some(m) = MOUNTED.get().and_then(Option::as_ref) {
        let session = m.session.lock().unwrap().take();
        drop(session);
        let _ = std::fs::remove_dir(&m.root);
    }
}
