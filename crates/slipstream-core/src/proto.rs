//! Wire protocol for viewer ⇄ host sessions.
//!
//! Every message is `postcard`-encoded and length-prefixed (see [`crate::framing`]).

use serde::{Deserialize, Serialize};

/// Bumped whenever the session protocol changes incompatibly.
pub const PROTOCOL_VERSION: u32 = 6;

/// An update can announce restart using the existing Bye message and QUIC
/// close code, without adding a control-stream variant older viewers reject.
pub const HOST_RESTARTING: &str = "The remote host is restarting after an update";
pub const RESTART_CLOSE_CODE: u32 = 1;
/// A viewer closing a link the network interrupted, to reconnect: the host
/// keeps its one-time password for that viewer a little while (hosts from
/// before 0.39 treat it like any close).
pub const INTERRUPTED_CLOSE_CODE: u32 = 2;

/// Audio travels as QUIC datagrams (a lost one is concealed, never waited
/// for): `[AUDIO_DATAGRAM][u16 LE sequence][Opus packet]`, 20 ms each.
pub const AUDIO_DATAGRAM: u8 = 0xA1;

/// QUIC send priorities (higher goes first). Input, acks and control beat
/// video, and video beats file transfers, so a big copy can't freeze the
/// picture or the mouse. File streams keep the default, 0.
pub const PRIORITY_CONTROL: i32 = 20;
pub const PRIORITY_VIDEO: i32 = 10;

/// ALPN for remote-control sessions (viewer → host).
pub const ALPN_REMOTE: &[u8] = b"slipstream/remote/1";

// Stream layout: the viewer's first bi-stream is the control stream. The
// host's first uni-stream carries video. Every later bi-stream starts with a
// [`StreamOpen`] request (file browsing and transfer).

/// Messages sent by the viewer on the control stream.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ViewerMsg {
    /// First message on a new session.
    Hello {
        version: u32,
        viewer_name: String,
    },
    /// Answer to [`HostMsg::AuthChallenge`]: one SPAKE2 message and one key
    /// confirmation per challenge, in the same order.
    AuthResponse {
        pakes: Vec<Vec<u8>>,
        confirms: Vec<[u8; 32]>,
    },
    /// Start (or switch) streaming the given display.
    StartStream {
        display: u32,
        settings: StreamSettings,
    },
    /// Change quality settings mid-stream.
    SetSettings(StreamSettings),
    /// The viewer finished decoding frame `seq`.
    FrameAck {
        seq: u64,
    },
    /// The decoder lost sync; send an IDR frame.
    RequestKeyframe,
    Input(InputEvent),
    Clipboard(ClipboardData),
    Chat(String),
    Bye,
    /// Start or stop sending the host's sound.
    SetAudio(bool),
    /// Black out the host's own screen (privacy mode), or stop.
    SetPrivacy(bool),
    // The rest only go to hosts whose `HostExtras::multi_display` is set
    // (older hosts can't decode them).
    /// Stream exactly these displays at once, each on its own uni-stream
    /// that starts with the display's index (a `u32` message) before its
    /// frames; the host finishes the streams of displays left out. Replaces
    /// [`ViewerMsg::StartStream`] for such hosts.
    ShowDisplays {
        displays: Vec<u32>,
        settings: StreamSettings,
    },
    /// [`ViewerMsg::FrameAck`] for one display's stream.
    FrameAckOn {
        display: u32,
        seq: u64,
    },
    /// [`ViewerMsg::RequestKeyframe`] for one display's stream.
    RequestKeyframeOn {
        display: u32,
    },
    /// [`ViewerMsg::Input`] with pointer positions on `display`.
    InputOn {
        display: u32,
        event: InputEvent,
    },
}

/// Messages sent by the host on the control stream.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum HostMsg {
    /// One SPAKE2 message per password the host accepts.
    AuthChallenge {
        pakes: Vec<Vec<u8>>,
    },
    /// Mutual-authentication confirmation from the host.
    AuthOk {
        confirm: [u8; 32],
        session: SessionInfo,
    },
    AuthFailed {
        reason: String,
        retry_after_secs: u32,
    },
    /// Displays changed (monitor plugged in, resolution change, …).
    Displays(Vec<DisplayInfo>),
    StreamStarted {
        display: u32,
        width: u32,
        height: u32,
    },
    Clipboard(ClipboardData),
    Chat(String),
    /// A non-fatal problem the viewer should show to the user.
    Notice(String),
    Bye {
        reason: String,
    },
    /// The session's capabilities changed: a chat-only link's screen opened
    /// on its first request to view, so input, privacy and pointer support
    /// are now known. Sent only to viewers that sent [`HelloExtras`] (older
    /// viewers can't decode it).
    Capabilities(Capabilities),
    // The next two go only to viewers whose `HelloExtras::local_pointer` is
    // set, from hosts that can leave the pointer out of the picture. Such a
    // viewer draws the pointer itself, under its own mouse, instead of
    // seeing it a round trip late in the video.
    /// A pointer picture, sent once before the first [`HostMsg::Pointer`]
    /// that uses it: straight-alpha RGBA, `width * height * 4` bytes, at
    /// most [`POINTER_MAX_EDGE`] a side.
    PointerShape {
        id: u32,
        width: u16,
        height: u16,
        /// The pixel that points.
        hot_x: u16,
        hot_y: u16,
        #[serde(with = "serde_bytes")]
        rgba: Vec<u8>,
    },
    /// Where the host's pointer is: the display and its place there in that
    /// display's pixels (`None`: on no display being streamed), and the
    /// shape it has (0: none yet).
    Pointer {
        shape: u32,
        at: Option<(u32, i32, i32)>,
    },
    /// Text copied on the host too long for [`HostMsg::Clipboard`]: the
    /// viewer fetches it with [`StreamOpen::ClipboardText`], off the
    /// control stream. Only to viewers whose `HelloExtras::large_text` is set.
    ClipboardTextReady {
        bytes: u64,
    },
}

/// Copied text longer than this goes over its own stream
/// ([`HostMsg::ClipboardTextReady`]), not the control stream.
pub const INLINE_CLIP_TEXT: usize = 1 << 20;
/// The longest copied text sent at all, whichever way.
pub const MAX_LARGE_CLIP_TEXT: usize = 32 << 20;

/// The largest side of a [`HostMsg::PointerShape`].
pub const POINTER_MAX_EDGE: u16 = 256;

/// Optional additions to [`HostMsg::AuthOk`], written after it in the same
/// message, the same way as [`HelloExtras`]: older viewers ignore them, and
/// an `AuthOk` from an older host reads as the default (none of these).
/// Only ever append fields.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct HostExtras {
    /// The host takes [`InputEvent::Text`].
    pub text_input: bool,
    /// The host takes [`ViewerMsg::ShowDisplays`] and the other per-display
    /// messages, streaming several displays at once.
    pub multi_display: bool,
}

/// Optional additions to [`ViewerMsg::Hello`], written after it in the same
/// message. Hosts that predate them stop reading after the `Hello` (postcard
/// ignores trailing bytes), and a `Hello` without them reads as the
/// default, so this needs no protocol version change. Only ever append
/// fields: a host reads a newer, longer value and ignores what it doesn't
/// know.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct HelloExtras {
    /// The viewer wants chat only for now: the host doesn't open its screen
    /// until the viewer asks to see or control it, so no screen-sharing
    /// prompt appears (and a phone that isn't sharing can still chat).
    pub chat_only: bool,
    /// The viewer draws the host's pointer itself: send it
    /// [`HostMsg::PointerShape`] and [`HostMsg::Pointer`] and leave the
    /// pointer out of the video, where the host can.
    pub local_pointer: bool,
    /// The viewer fetches long copied text itself: send it
    /// [`HostMsg::ClipboardTextReady`] instead of dropping the text.
    pub large_text: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionInfo {
    pub host_name: String,
    pub os: String,
    pub displays: Vec<DisplayInfo>,
    pub capabilities: Capabilities,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Capabilities {
    pub input: bool,
    pub clipboard: bool,
    pub file_transfer: bool,
    pub chat: bool,
    /// The video shows the host's mouse pointer, so the viewer can hide its own.
    pub cursor_in_video: bool,
    /// The host can share its sound (and allows it).
    pub audio: bool,
    /// The host can black out its own screen during the session.
    pub privacy: bool,
    /// The host allows port forwarding (`StreamOpen::Tunnel`).
    pub tunnels: bool,
    /// The host allows discovery of devices on its connected IPv4 networks.
    pub network_scan: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DisplayInfo {
    pub index: u32,
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub x: i32,
    pub y: i32,
    pub primary: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct StreamSettings {
    /// Target bitrate in kilobits per second; 0 = automatic.
    pub bitrate_kbps: u32,
    pub max_fps: u32,
    /// Maximum frames in flight (sent but not yet acked).
    pub max_in_flight: u32,
    /// Trade resolution for frame rate on a slow encoder. Off for text work.
    pub adaptive_resolution: bool,
}

impl Default for StreamSettings {
    fn default() -> Self {
        Self { bitrate_kbps: 0, max_fps: 60, max_in_flight: 2, adaptive_resolution: false }
    }
}

/// Header + payload of one encoded video frame on the video stream.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VideoFrame {
    pub seq: u64,
    pub keyframe: bool,
    pub width: u32,
    pub height: u32,
    /// Host capture time, microseconds since stream start.
    pub timestamp_us: u64,
    #[serde(with = "serde_bytes")]
    pub data: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
    Back,
    Forward,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum InputEvent {
    /// Absolute pointer position, normalized to the streamed display (0..1).
    MouseMove {
        x: f32,
        y: f32,
    },
    MouseButton {
        button: MouseButton,
        down: bool,
    },
    /// Scroll, in "lines" (one notch of a classic mouse wheel = 1.0).
    Wheel {
        dx: f32,
        dy: f32,
    },
    /// Physical key by W3C `KeyboardEvent.code` name ("KeyA", "ShiftLeft", …).
    Key {
        code: String,
        down: bool,
    },
    /// Release every key and button the viewer may have held (focus lost).
    ReleaseAll,
    /// Typed characters, whatever keys make them on the host's keyboard
    /// layout (a phone's soft keyboard). Only sent to hosts whose
    /// `HostExtras::text_input` is set; others get [`us_key_for_char`] keys.
    Text(String),
}

/// The physical key (W3C code) that types `c` on a US keyboard, and whether
/// Shift is needed: text for hosts that can't take [`InputEvent::Text`].
pub fn us_key_for_char(c: char) -> Option<(&'static str, bool)> {
    const LETTERS: [&str; 26] = [
        "KeyA", "KeyB", "KeyC", "KeyD", "KeyE", "KeyF", "KeyG", "KeyH", "KeyI", "KeyJ", "KeyK", "KeyL", "KeyM", "KeyN",
        "KeyO", "KeyP", "KeyQ", "KeyR", "KeyS", "KeyT", "KeyU", "KeyV", "KeyW", "KeyX", "KeyY", "KeyZ",
    ];
    const DIGITS: [&str; 10] =
        ["Digit0", "Digit1", "Digit2", "Digit3", "Digit4", "Digit5", "Digit6", "Digit7", "Digit8", "Digit9"];
    Some(match c {
        'a'..='z' => (LETTERS[(c as u8 - b'a') as usize], false),
        'A'..='Z' => (LETTERS[(c as u8 - b'A') as usize], true),
        '0'..='9' => (DIGITS[(c as u8 - b'0') as usize], false),
        ' ' => ("Space", false),
        '\n' => ("Enter", false),
        '\t' => ("Tab", false),
        '!' => ("Digit1", true),
        '@' => ("Digit2", true),
        '#' => ("Digit3", true),
        '$' => ("Digit4", true),
        '%' => ("Digit5", true),
        '^' => ("Digit6", true),
        '&' => ("Digit7", true),
        '*' => ("Digit8", true),
        '(' => ("Digit9", true),
        ')' => ("Digit0", true),
        '-' => ("Minus", false),
        '_' => ("Minus", true),
        '=' => ("Equal", false),
        '+' => ("Equal", true),
        '[' => ("BracketLeft", false),
        '{' => ("BracketLeft", true),
        ']' => ("BracketRight", false),
        '}' => ("BracketRight", true),
        '\\' => ("Backslash", false),
        '|' => ("Backslash", true),
        ';' => ("Semicolon", false),
        ':' => ("Semicolon", true),
        '\'' => ("Quote", false),
        '"' => ("Quote", true),
        ',' => ("Comma", false),
        '<' => ("Comma", true),
        '.' => ("Period", false),
        '>' => ("Period", true),
        '/' => ("Slash", false),
        '?' => ("Slash", true),
        '`' => ("Backquote", false),
        '~' => ("Backquote", true),
        _ => return None,
    })
}

/// Key presses that type `text` on a US keyboard (characters it can't type
/// are skipped).
pub fn us_keys_for_text(text: &str) -> Vec<InputEvent> {
    let mut out = Vec::new();
    for c in text.chars() {
        let Some((code, shift)) = us_key_for_char(c) else { continue };
        if shift {
            out.push(InputEvent::Key { code: "ShiftLeft".into(), down: true });
        }
        out.push(InputEvent::Key { code: code.into(), down: true });
        out.push(InputEvent::Key { code: code.into(), down: false });
        if shift {
            out.push(InputEvent::Key { code: "ShiftLeft".into(), down: false });
        }
    }
    out
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ClipboardData {
    Text(String),
    /// Files copied on the host: what they are, so the viewer can decide
    /// whether to fetch them for pasting.
    Files {
        items: Vec<ClipFile>,
        total_bytes: u64,
        file_count: u64,
    },
}

/// One top-level item of a copied file list.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClipFile {
    pub path: String,
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
}

/// Where an uploaded file should go on the receiving side.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum UploadTarget {
    /// The receiver's default folder (its Desktop).
    Default,
    /// A specific folder (absolute path on the receiver).
    Folder(String),
    /// Whatever folder is under the receiver's mouse pointer (e.g. an
    /// Explorer window), falling back to the Desktop.
    UnderCursor,
    /// A temporary folder for files being pasted (see
    /// [`StreamOpen::ClipboardFiles`]); one per paste.
    Clipboard { batch: u64 },
}

/// First message on every bi-stream after the control stream.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum StreamOpen {
    /// Send a file. `rel_path` may contain `/`-separated subfolders, which
    /// are created inside the target. After [`StreamReply::Ready`], `size`
    /// raw bytes follow; the receiver answers [`StreamReply::Saved`].
    Upload {
        target: UploadTarget,
        rel_path: String,
        size: u64,
    },
    /// Read a file: [`StreamReply::File`] then its bytes.
    Download {
        path: String,
    },
    /// List a folder (`None` = home): [`StreamReply::Listing`].
    List {
        path: Option<String>,
    },
    /// Shortcut folders and drives: [`StreamReply::Places`].
    Places,
    /// Create a folder: [`StreamReply::Done`].
    MakeDir {
        path: String,
    },
    /// Port forwarding: the host connects to `host:port` (as seen from the
    /// host) and, after [`StreamReply::Ready`], the stream carries that TCP
    /// connection's bytes both ways.
    Tunnel {
        host: String,
        port: u16,
    },
    /// Put the files uploaded to `UploadTarget::Clipboard { batch }` on the
    /// receiver's clipboard, ready to paste: [`StreamReply::Done`].
    ClipboardFiles {
        batch: u64,
    },
    /// The host's hardware and system: [`StreamReply::SystemInfo`]. (New
    /// variants go last: older hosts then just fail that one stream.)
    SystemInfo,
    /// How fast the host's video stages run: [`StreamReply::Pace`].
    Pace,
    NetworkInterfaces,
    NetworkScan(crate::network::ScanRequest),
    /// Optional name discovery for already-discovered addresses.
    NetworkNames {
        interface: std::net::Ipv4Addr,
        addresses: Vec<std::net::Ipv4Addr>,
    },
    /// Resolve the folder at a physical remote-screen point once per drop.
    /// Optional appended stream: existing protocol-6 sessions stay compatible.
    DropTarget {
        x: i32,
        y: i32,
    },
    /// Open the discovered HTTP/HTTPS service in the host user's browser.
    /// Optional stream; no arbitrary URL or command is accepted.
    OpenNetworkWeb {
        address: std::net::Ipv4Addr,
        port: u16,
    },
    /// Independently query the host's observed public internet address.
    PublicIp {
        refresh: bool,
    },
    /// Small passive preview; requires the same permission as file browsing.
    FilePreview {
        path: String,
    },
    /// Optional support tools; appended to retain protocol-6 compatibility.
    WakeOnLan {
        interface: std::net::Ipv4Addr,
        mac: String,
    },
    NetworkDiagnostics {
        interface: std::net::Ipv4Addr,
        name: String,
        comparison_dns: Option<std::net::IpAddr>,
    },
    SupportStatus {
        text: String,
    },
    /// Restart the host's computer: [`StreamReply::Done`] just before it
    /// goes. Needs control permission. Appended: older hosts refuse the stream.
    Power {
        action: PowerAction,
    },
    /// The long copied text announced by [`HostMsg::ClipboardTextReady`]:
    /// [`StreamReply::File`] with its size, then that many bytes of UTF-8.
    /// Appended: older hosts never announce it.
    ClipboardText,
}

/// What [`StreamOpen::Power`] asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PowerAction {
    Restart,
    /// Windows, under the Slipstream service: Safe Mode with Networking,
    /// once (the next restart is normal again).
    RestartSafeMode,
    /// Straight into the UEFI firmware (BIOS) setup.
    RestartToFirmware,
}

impl PowerAction {
    pub fn label(self) -> &'static str {
        match self {
            Self::Restart => "Restart",
            Self::RestartSafeMode => "Restart in Safe Mode with Networking",
            Self::RestartToFirmware => "Restart into BIOS setup",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum StreamReply {
    Ready,
    Saved { path: String },
    Listing(DirListing),
    Places(Vec<Place>),
    File { size: u64 },
    Done,
    Error(String),
    SystemInfo(Vec<InfoSection>),
    Pace(Vec<PaceStage>),
    NetworkInterfaces(Vec<crate::network::NetworkInterface>),
    NetworkScan(crate::network::ScanEvent),
    NetworkNames(Vec<crate::network::DeviceName>),
    DropTarget { path: String },
    PublicIp(std::net::IpAddr),
    FilePreview(Option<FilePreview>),
    NetworkDiagnostics(Vec<InfoSection>),
}

/// Bounded passive data, never an executable document or an original image.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum FilePreview {
    Image { width: u32, height: u32, rgba: Vec<u8> },
    Text(String),
}

impl FilePreview {
    pub const EDGE: u32 = 128;
    pub const TEXT_BYTES: usize = 8192;

    pub fn valid(&self) -> bool {
        match self {
            Self::Image { width, height, rgba } => {
                *width > 0
                    && *height > 0
                    && *width <= Self::EDGE
                    && *height <= Self::EDGE
                    && rgba.len() == *width as usize * *height as usize * 4
            }
            Self::Text(text) => {
                text.len() <= Self::TEXT_BYTES
                    && !text.chars().any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
            }
        }
    }
}

/// One stage of the host's video pipeline ("screen capture (GDI)", "video
/// encoding", "waiting for the viewer"…) over the last couple of seconds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PaceStage {
    pub name: String,
    pub fps: f32,
    /// Milliseconds per frame spent in this stage.
    pub ms: f32,
}

/// One group of facts about a computer ("Processor", "Storage"…), already
/// worded for display, so new facts need no protocol change.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct InfoSection {
    pub title: String,
    /// (label, value) rows.
    pub rows: Vec<(String, String)>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DirListing {
    /// Absolute, canonical path of the folder.
    pub path: String,
    pub parent: Option<String>,
    /// Path separator on that machine ("/" or "\\").
    pub sep: String,
    pub entries: Vec<DirEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DirEntry {
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    /// Unix seconds, 0 if unknown.
    pub modified: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Place {
    pub label: String,
    pub path: String,
}
