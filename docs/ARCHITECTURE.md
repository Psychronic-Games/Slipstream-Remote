# Slipstream Remote — Architecture

Slipstream is a free, MIT-licensed remote desktop app: TeamViewer-style
"give me your ID and password" access, but fast, self-hostable, and open.

## Components

```
┌──────────────┐     directory (HTTPS/JSON)    ┌────────────────────┐
│ Host  (PC A) │ ─── signed heartbeats ──────▶ │  server            │
└──────┬───────┘                               │  • ID directory    │
       │  ▲                                    │  • relay (optional)│
       │  │ end-to-end encrypted QUIC          └─────────▲──────────┘
       │  │ (direct via hole punching,                   │ lookup ID
       │  │  relay fallback)                             │
       ▼  │                                    ┌─────────┴──────────┐
       └──┴──────────────────────────────────▶ │ Viewer (PC B)      │
                                               └────────────────────┘
```

| Crate | Purpose |
|---|---|
| `crates/slipstream-core` | Wire protocol, framing, password auth (SPAKE2), directory client, config, provisioning, clock correction, iroh endpoint setup |
| `crates/slipstream-codec` | Video encoder/decoder: NVIDIA NVENC where available (driver libraries loaded at run time), OpenH264 otherwise and for decoding |
| `crates/slipstream-audio` | Remote sound: vendored libopus (built with `cc`), capture (WASAPI loopback, PulseAudio monitor) and playback with a jitter buffer |
| `crates/slipstream-platform` | Per-OS screen capture, input injection, clipboard |
| `crates/slipstream-session` | The long-lived `Client`: directory heartbeat, accepting and opening sessions, host & viewer session logic, file transfer, self-update |
| `apps/slipstream` | The desktop app (egui, sci-fi theme) plus a headless CLI |
| `apps/slipstream-server` | ID directory + embedded iroh relay, one binary on one HTTP port |
| `server/station` | The **station**: a self-contained PHP web folder with the directory API, a download page serving preconfigured apps, an admin page, and a supervisor that runs the relay program and routes `/relay` to it via `.htaccess` |

## Networking

* **Transport:** [iroh](https://iroh.computer) — QUIC with NAT hole punching
  and relay fallback. Every device has an Ed25519 keypair; its public key is
  its *EndpointId*. All traffic is TLS 1.3 encrypted end to end; relays only
  forward ciphertext.
* **Directory:** JSON over HTTPS (`POST {server}/api/`), implemented both in
  PHP and in the server binary. Hosts send a heartbeat every 30 s, signed with
  their Ed25519 endpoint key; the server assigns each key a stable 9-digit ID
  and answers `lookup(id) → EndpointAddr` while the host is fresh (75 s).
  Clients configure only a domain, so servers can move without breaking them;
  the directory also tells clients which relays to use.
* **Relay:** iroh's relay is a WebSocket at `/relay`, so it can live behind
  Apache/Nginx on the same domain as the PHP directory, or inside the server
  binary. The PHP station starts it (`slipstream-server --relay-only`) on a
  private loopback port and forwards `/relay` with an `.htaccess`
  `RewriteRule … ws://127.0.0.1:PORT/relay [P]`. It has to be `ws://`:
  `http://` drops the `Upgrade` header. The optional backup is Slipstream's
  own public relay, allowed only when both client and station permit it.
  No n0-operated default relay map is used.
* **Address discovery:** hole punching needs each device to know the
  address and port its router gives it on the internet. iroh learns that
  only from QUIC address discovery, a small QUIC service beside the relay
  (UDP 7842) that reports where a packet came from. Until 0.40 no station
  ran one, so links were direct only on one network (local addresses), with
  public IPv6 or with a router port mapping. `slipstream-server` now runs
  it (`discovery.rs`): the relay sits behind the web server without the
  site's certificate, so the service has a self-made one, kept in the
  relay's data folder. The directory's `hello` announces its port and
  SHA-256 (`discovery`; the PHP reads the relay's `discovery.json`), the
  app records them for that directory's own host
  (`slipstream_core::discovery`), and iroh's verifier
  (`clock::relay_verifier`) accepts exactly that certificate for that
  host. The directory's own HTTPS never does. `net::add_relays` runs after
  every `hello`, which sets the relay up with the announced port and makes
  iroh probe again. `scripts/test-nat-direct.py` checks the result between
  two emulated routers (network namespaces, nftables masquerade).
* **Wrong clocks:** a computer whose clock is off by weeks would reject every
  TLS certificate as "expired" or "not yet valid". All TLS verification
  (directory and relays) goes through `clock::ClockedVerifier`. It checks
  certificates against *corrected* time: system time plus an offset learned
  from the `Date` header of every station response, and never earlier than
  the build time. On a time error the client reads the station's `Date`
  once without verifying, and retries.

## Stations and provisioning

Raw downloads use `https://public.slipstreamremote.com`. Configured private
stations remain the default, with a Public tab above the ID. Each registry
allocates its own numeric IDs. The public listener uses a domain-separated
key derived from the persistent identity; it never advertises private relay
credentials. Both listeners share the host backend, passwords, permissions,
authentication throttle and session state. Public registration has independent
status and cached ID. Test clients opt in explicitly with an isolated station,
so default fixtures never contact the production public service. Connections,
recents and reconnecting tabs retain their station choice; Windows gets the
service's public status over its authenticated local pipe.

Each organisation can run its own station. A private station requires its access key on every directory request, and its
relay admits only clients presenting the key (iroh passes it as
`?token=` on the relay URL). Apps learn the station's address, key and name
from their download (`slipstream_core::provision`):

* **Unsigned builds** carry them: the station appends a trailer to the
  executable (`[JSON][u32 length]["SLIPCFG1"]`).
* **Signed builds and the Mac app** must stay byte-for-byte as released (a
  changed file breaks the signature and is "uncommon" to every browser), so
  they get a **link** instead: the station address plus a setup code. Codes
  are an HMAC of the access key and the day, valid 30 days, so the station
  stores nothing and renewing the key cancels them. The API's `link` op
  trades a code for the config. A link arrives as the download URL
  (`download.php?…&c=CODE`), which browsers record on the file (Windows
  `Zone.Identifier`, Linux `user.xdg.origin.url`, macOS
  `kMDItemWhereFroms`); as a `slipstream://link?s=…&c=…` URL from the
  download page's button (registered per user on Windows and Linux; a
  second launch hands it to the running app); or typed in.

## Authentication

Remote-session authentication does not trust the directory server. A viewer
types an ID and remote-session password; that password is proved through
SPAKE2 without sending it to the host or directory:

1. Viewer → Host: `Hello` with protocol version and viewer name.
2. Host → Viewer: `AuthChallenge` with one SPAKE2 side-A message per accepted
   password (temporary one-time password and, optionally, the permanent
   unattended password), bound to the host and viewer EndpointIds.
3. Viewer → Host: `AuthResponse` with a SPAKE2 side-B message and a
   domain-separated key confirmation for each challenge, using the host
   EndpointId resolved by the viewer and its own EndpointId.
4. Host → Viewer: `AuthOk` + host confirmation (mutual authentication).

Registrations are signed, so nobody else can claim or move a device's ID.
A malicious directory that substitutes its own key ends up with mismatched
identities in the SPAKE2 transcript, so the keys never agree. Offline
dictionary attacks are impossible (PAKE); online guessing is rate limited by
the host. After three wrong passwords each attempt waits longer (2 s
doubling, up to 5 min). The host checks one password at a time and keeps
the throttle locked until the attempt is counted, so opening many
connections at once gains no extra guesses. A viewer that doesn't answer
the challenge within 10 s is dropped.

**Link approval** (`crates/slipstream-session/src/approval.rs`). Between
steps 3 and 4 the host knows which password matched. If it was the one-time
password and the link came through Slipstream Public's listener, or the
station's `hello` sets `approve_links`, or the user turned on **Ask before
links**, the host sends `Notice` ("waiting for … to allow") and asks a local
window. The in-process GUI, the compact Windows window and the Windows
service's user-session app (over the authenticated pipe) register as
receivers. With none, the host waits 10 s for one (the service starts its
user app), then declines. It declines after 60 s unanswered, or as soon as
the viewer disconnects. A declined link gets `AuthFailed` and the one-time
password is replaced. The unattended password never asks. Approval happens
before the screen is opened, so a declined viewer never sees a frame or a
portal prompt.

**Resuming** (`host::Resume`). The one-time password is replaced after
every session. When the network cut a one-time-password session off (the
connection timed out or was reset, or the viewer closed it with
`INTERRUPTED_CLOSE_CODE` rather than saying `Bye`), the host also accepts
that session's password from the same viewer endpoint, once, for 150 s, as
an extra SPAKE2 challenge: the viewer's automatic reconnect gets back in,
without asking for approval again. Anyone else, or after a deliberate end,
gets the new password only.

## Session protocol (ALPN `slipstream/remote/1`, `PROTOCOL_VERSION` 6)

* **Message limits:** frames are length-prefixed (`framing.rs`, 32 MiB at
  most, for keyframes). Before authentication the host accepts at most 64 KiB
  per message and the viewer 1 MiB; file request headers are limited to
  1 MiB. The password exchange must complete within 5 s, and a stalled
  answer counts as a failed attempt.
* **Control stream** (bi-directional, length-prefixed `postcard`): auth,
  session info (displays and capabilities), input events, frame acks,
  clipboard, chat, display/quality selection.
* **Video stream** (host → viewer, uni-directional): encoded H.264 frames.
* **Sound** (host → viewer, QUIC datagrams, after `SetAudio(true)`):
  `[0xA1][u16 sequence][Opus packet]`, 20 ms of 48 kHz stereo each at
  64 kbit/s. Silence isn't sent, after a short tail (200 ms) so sounds fade
  out properly. A lost datagram is concealed by Opus rather than resent;
  the datagram queue is 16 KiB, so a stall can't leave stale sound behind.
  The viewer starts with ~60 ms buffered, grows that cushion in 20 ms steps
  when the sound runs dry mid-sound (a jittery link) and gives it back
  once steady, and drops audio beyond 200 ms, so delay can't build up. A
  sequence number far behind the last one is a restart (sound unmuted,
  a meeting microphone turned back on), not late packets. Capture is
  WASAPI loopback on Windows and the PulseAudio monitor on Linux (dlopen, no link dependency); playback is WASAPI /
  CoreAudio (cpal) or PulseAudio (`crates/slipstream-audio`).
* **File streams:** every later bi-stream starts with a `StreamOpen` request
  (`List`, `Places`, `Download`, `Upload`, `MakeDir`) and gets a
  `StreamReply`. An upload names a target: the default folder, a folder
  path, `UnderCursor`, which on Windows asks Explorer which folder window
  is under the pointer (used for drag and drop), or `Clipboard { batch }`.
* **Copied text:** up to 1 MiB goes as `ClipboardData::Text` on the
  control stream. Longer text copied on a host (up to 32 MiB) would hold up
  input and frame acknowledgements there, so the host keeps it
  (`Clipboard::offer_text`) and sends `HostMsg::ClipboardTextReady
  { bytes }`, only to viewers that set `HelloExtras::large_text`; the
  viewer fetches it with `StreamOpen::ClipboardText` (`StreamReply::File`,
  then the bytes, at bulk priority) and puts it on its clipboard. Text a
  viewer pastes goes as `ClipboardData::Text`, up to 8 MiB.
* **Copied files:** the clipboard holds text or a file list. A host's
  file list goes to the viewer as a summary (`ClipboardData::Files`: names,
  total size and count) and the viewer downloads it, if small enough, into
  a temporary paste folder that it puts on its own clipboard. The other
  way, Ctrl+V in the viewer uploads the files with
  `UploadTarget::Clipboard { batch }`, then `StreamOpen::ClipboardFiles {
  batch }` puts that batch's folder contents on the host's clipboard
  before the paste keystroke is sent. Paste folders older than a day are
  removed. On Linux and macOS they live in the user's own cache folder
  (`Slipstream Remote/paste`, mode 0700, refused if it is a link or owned by
  someone else), not the shared temporary folder. Under the Windows
  service they live in its administrators-only `ProgramData` profile, each
  paste opened to the signed-in user alone (`desktop_shell`), never in a
  folder that user could redirect.
* **Copied files, fetched as pasted (Linux viewers):** instead of fetching
  a host's copy up front, the viewer lists it in a read-only FUSE folder
  of its own (`clipfs.rs`, `$XDG_RUNTIME_DIR/slipstream-clipboard/app-PID`,
  through `fusermount3`, no libfuse) and puts those paths on the
  clipboard. A paste anywhere reads them; each read becomes an ordinary
  `Download` stream, read sequentially with an 8 MiB window behind it for
  the kernel's out-of-order read-ahead (going back further starts the
  download again). Folders are listed on first use. Reads report
  `ViewerEvent::Progress`; a paste counts as done once the summary's
  bytes are in and reads stop. Ctrl+V of those files back into the same
  session only sends the keystroke. The folder is unmounted when the app
  quits; a crashed app's is swept on the next mount. Without FUSE the
  copy is fetched up front (64 MB at most) as before.
* **Copied files under the Windows service:** its host runs as SYSTEM, and
  Explorer's copied files (CF_HDROP, rendered on request) don't reach it,
  though text does. When `IsClipboardFormatAvailable(CF_HDROP)` says files
  are there (on a real laptop it never was for SYSTEM, so: whenever a
  change isn't text the host can read itself), the host reads the list as
  the signed-in user, once per `GetClipboardSequenceNumber`: it starts its
  own program under their
  token (`slipstream --print-clipboard-files`, at most 60 KB of paths
  through the pipe), then PowerShell's `Clipboard.GetFileDropList` if that
  finds nothing. A new sequence number with files counts as a new copy
  even when the files are the same.
* **Tunnels:** `StreamOpen::Tunnel { host, port }` asks the host to
  connect to `host:port` (10 s timeout); after `Ready` the stream carries
  that TCP connection's bytes both ways, half-closes included. The viewer
  listens on 127.0.0.1 and opens one stream per accepted connection
  (`crates/slipstream-session/src/tunnel.rs`). Hosts refuse unless
  *Port forwarding* is allowed.
* **Privacy mode** (`ViewerMsg::SetPrivacy`): on Windows the host shows a
  topmost, click-through black window excluded from capture
  (`WDA_EXCLUDEFROMCAPTURE`, build 19041 and later), and the input thread
  calls `BlockInput`, which still lets its own injected input through. The
  host turns it off when the session ends however it ends.
* **Capabilities** tell the viewer what the host allows (input, clipboard,
  files, chat, sound, privacy mode, tunnels) and whether its video already
  shows the mouse pointer (`cursor_in_video`). The viewer hides its own
  pointer only in that case.

* **Chat-only links** (no wire change; protocol stays 6): a viewer opened with
  `LinkMode::ChatOnly` (`Client::connect_on_with`) authenticates normally but
  doesn't send `StartStream`, `SetAudio` or clipboard data, and doesn't start
  its clipboard monitor. The host (`host::Viewing`) captures nothing and
  exchanges no clipboard in either direction until the link sends
  `StartStream`, input, `SetAudio(true)`, `SetPrivacy(true)` or any file/tool
  stream other than the `Pace` health check. It then emits
  `ClientEvent::HostSessionViewing`, so the host's banner changes from
  *Inbound chat* to *Inbound link* even for a modified viewer. Older viewers
  send `StartStream` immediately, so they always count as viewing. Ending a
  link that never viewed leaves the shared input backend alone (no
  `ReleaseAll`). `ViewerCmd::StartViewing` (or choosing a display) turns the
  chat into a full session on the same connection: it sends `StartStream`
  and starts the clipboard and sound as the viewer's settings ask; repeats
  are ignored. The Windows service bridge carries the state as
  `Session.viewing: Option<bool>`; services before 0.33 omit it, which the
  GUI reads as viewing.

  The screen opens late (still protocol 6): the viewer writes
  `HelloExtras { chat_only: true }` after `ViewerMsg::Hello` in the same
  message. Older hosts stop reading after the `Hello` (postcard ignores
  trailing bytes) and open their screen at sign-in as before. A current
  host (`framing::expect_msg_with_extras`) then answers `AuthOk` with no
  displays and input as the permission says, without opening the screen
  backend, so there's no Wayland prompt and a phone that isn't sharing can
  chat. Remote-management gateway links benefit too. The first `StartStream`
  opens it (`host::ScreenState::ensure_open`, with the usual *Preparing
  screen sharing* notice) and sends `HostMsg::Capabilities` (input, privacy,
  pointer) then `HostMsg::Displays`, and streams the main display if the
  one asked for is unknown. Only viewers that sent the extras receive
  `HostMsg::Capabilities`, a variant older viewers can't decode. Input
  before that is dropped. If the screen can't open, the viewer gets a
  notice, the chat carries on, and the next `StartStream` tries again.

* **Host extras** (still protocol 6): the host writes `HostExtras` after
  `HostMsg::AuthOk` in the same message, the way viewers write
  `HelloExtras` after `Hello`. Older viewers stop reading after the
  `AuthOk`; an older host's `AuthOk` reads as no extras. Viewers send the
  messages below only to hosts that announce them.
  * `text_input`: `InputEvent::Text` types characters whatever the host's
    keyboard layout (enigo's Unicode input on Windows, macOS and X11,
    keysyms through the Wayland portal; the Linux service's kernel
    keyboard and Android hosts press the keys of a US keyboard). Phones
    send their soft keyboard's text this way; older hosts get
    `proto::us_keys_for_text` key presses.
  * `multi_display` (every host but Android): `ViewerMsg::ShowDisplays`
    streams exactly the listed displays at once, each with its own capture,
    encoder, frame-ack flow (`FrameAckOn`, `RequestKeyframeOn`) and
    uni-stream, which starts with the display's index (a `u32` message)
    before its frames. Displays left out stop and their streams finish.
    `InputOn` carries pointer input for a given display. The viewer
    (`viewer::receive_screens`) decodes each stream on its own thread into
    that display's `FrameShared` (`ViewerSession::frames_for`). The GUI
    gives each of a computer's screens a tab (`gui::remote::RemoteTab`)
    sharing one link (`gui::remote::Link`: control, chat, files, tools);
    it asks for the screens drawn in the last two seconds, so hidden tabs
    pause. With a host that streams one display at a time, the screen on
    view is switched to with `StartStream`.
  Windows lock-screen notices wait until the link views.
* **Restarts** (`StreamOpen::Power { action }`, appended; older hosts refuse
  the stream): the host checks Control permission, answers `Done`, then
  restarts after five seconds (`power.rs`). Windows uses `shutdown /r` (`/fw`
  for the firmware setup). Safe Mode with Networking needs the service: it
  registers the service under `SafeBoot\Network`, sets `bcdedit safeboot
  network`, and the service clears that flag when it starts in Safe Mode, so
  it applies once. Linux uses `systemctl reboot [--firmware-setup]`. The
  viewer marks the tab and reconnects for up to ten minutes.
* **Remote management** (`account::Management`, kept on the technician's
  own entry for a device, also for shared devices; the station validates it
  in `slip_clean_management` and keeps it when an older app saves without
  it, while `null` clears it): a gateway device ID, a Wake-on-LAN MAC and a
  management controller (Redfish, Intel AMT or other web page; address as
  seen from the gateway; username; password sealed like device passwords).
  `management.rs` reaches the gateway with a chat-only link and its saved
  password (`Client::tool_link`). It sends wake packets from each of the
  gateway's LAN adapters, forwards a loopback port to the controller for
  the console, and drives Redfish (`/redfish/v1/Systems` → first member →
  `ComputerSystem.Reset`, preferring graceful reset types the controller
  lists) with basic authentication. Controller certificates are self-signed,
  so `clock::unverified_tls` accepts any certificate; the controller is only
  reached through the authenticated, encrypted gateway link.
* **Technician accounts** (station API, not the session protocol):
  `login` returns a token, the station's config (access key included) and
  the account's vault salt; `account`/`device_*`/`shared_*` take the token.
  These run before the access-key check, so an app can sign in to a
  station it didn't come from. Saved passwords are sealed client-side
  (`crates/slipstream-core/src/vault.rs`). The app looks a device up on
  the station it's saved on and connects as usual
  (`crates/slipstream-session/src/accounts.rs`). Each saved device carries
  a group string (empty means Ungrouped), defaulting to empty when reading
  older JSON/TOML. PHP preserves the existing group when an older client
  omits it and accepts an explicit empty string to clear it. Group names
  are trimmed and limited to 64 characters. The editor offers existing
  groups and new names, with separate collapsible private/shared lists.
  Add this device uses this station's host ID and computer name (the service
  ID on Windows); it preserves an existing entry's details. Multiline notes
  grow inside a bounded scrolling form with the Save controls outside it.
  A technician's password for a shared device is a personal entry with the
  same ID (`saved.rs::password_entry`), the same one **Remember** in the
  password prompt creates. The editor shows it as *Your password* for shared
  devices; for non-admins only that field is editable (the station rejects
  `shared_save` from them anyway). A connection or chat refused with *wrong
  password* through an account reopens the prompt with a note, with
  Remember ticked when a saved password exists.
* **Desktop file drops:** Linux windows use X11/Xwayland where available,
  because winit 0.30 emits no native Wayland drop events. During a drag the
  viewer samples the X11 pointer and translates it into its viewport; normal
  mouse motion is grabbed by the source. A point on the fitted/zoomed remote
  picture becomes a physical coordinate on the selected host display.
  Appended `DropTarget` stream/reply variants resolve the destination once
  before upload planning, independent of the input stream. Windows queries
  the Explorer window at that point or the user's known Desktop folder;
  service hosts query the user in their own session, never SYSTEM's Desktop.
  Explorer lookup runs with the user's token, bounded time/output and limited
  handle inheritance. Failures are reported rather than silently writing into
  another folder. Upload plans retain empty directories and stop symlink loops.
  Native Wayland without Xwayland cannot receive desktop drops with this
  window library; remote capture/input still uses the Wayland portal.
* **Network web actions:** `StreamOpen::OpenNetworkWeb { address, port }`
  is appended to protocol 6 and answers `Done` or `Error`. The host requires
  network scanning and remote input, constructs only `http://IPv4/` (80) or
  `https://IPv4/` (443), and rejects unspecified/multicast/broadcast addresses.
  Scan names and arbitrary URLs/commands never enter the launcher. The GUI
  uses buttons rather than local hyperlinks and reports the launch request
  outcome; it does not claim the page loaded or passed TLS validation.
  The shared desktop shell module selects the signed-in user's token in the
  Windows service's controlled session. A bounded user PowerShell process
  uses that user's URL association; normal Windows hosts use ShellExecute.
  Linux/macOS hosts use their desktop URL opener. Older hosts fail just this
  optional stream and show an update hint; other scan functions still work.
* **System information:** `StreamOpen::SystemInfo` → `StreamReply::SystemInfo`,
  titled sections of (label, value) rows already worded on the host
  (`crates/slipstream-platform/src/machine.rs`), so new facts need no
  protocol change. The Computer section includes the manufacturer's system
  serial via Windows `GetSystemFirmwareTable` with bounded SMBIOS Type 1
  parsing (`machine_serial.rs`), or `sysinfo::Product::serial_number()` on
  macOS (IOKit) and Linux (DMI/device tree), cached once per host process.
  Blank, placeholder or inaccessible serials produce an explicit unavailable
  row; no board/disk ID
  is substituted. Existing viewers display and copy the row automatically;
  hosts must be updated to collect it. Public IP uses a separate optional `PublicIp { refresh }`
  stream/reply so internet lookup cannot hold up inventory. The host's HTTPS
  request goes to [ipify](https://www.ipify.org/), preferring its IPv4 endpoint
  with dual-stack fallback; no station keys, device IDs or account data are
  included. Replies are limited to 64 bytes and validated as public numeric
  addresses. Each provider has a four-second timeout. A per-process cache
  serializes concurrent lookups: success lasts 60 seconds, failure 15 seconds,
  and manual Refresh has a five-second minimum interval. The viewer requests
  while System Information is open, shows status/Copy IP above the inventory,
  and includes the value in Copy all. VPN/proxy/NAT egress may be what is seen.

Private PHP stations enroll successfully signed directory registrations into
the shared technician list once per endpoint/ID, using the reported device
name and an empty group. `shared.json` accepts the legacy device array and
migrates to `{devices, enrolled, groups}` under the existing shared-list lock. The
enrollment ledger commits with the list, preserves administrator edits, and
prevents heartbeats from resurrecting removed shared entries. Account API
replies remain arrays compatible with older apps. Enrollment carries no
password; remembering a shared device's password creates or updates only the
technician's personal encrypted vault entry.
The admin Devices page can also assign a registered (including offline)
device to selected technicians' personal lists under each account's lock.
Assignment copies the station's name/group/notes with no secret and leaves an
existing personal entry intact; it requires the admin session and CSRF token.
Batch assignment reports additions, existing entries and any per-account
failures separately so a full list cannot hide successful assignments.
Station group creation, rename, empty-only removal and batch workstation moves
use that shared-state lock. `shared_groups` is an optional account JSON field
cached in `StationAccount` and rendered in both Saved devices and the New link
picker, so empty shared folders survive. `shared.json.group_assignments` stores
explicit recipient lists keyed by source owner (empty means station) and group
name. Source identity distinguishes matching names in different accounts. The
admin catalog includes declared personal folders and groups inferred from each
account's devices, but never renders vault secrets. Account API responses build
`shared` and `shared_groups` from only the authenticated technician's grants,
including for older clients and admin accounts. Missing grants share nothing;
Ungrouped is also explicit. Membership is resolved from the current source on
each refresh, and `slip_clean_device(..., false)` strips all sealed passwords.
Sharing an inferred personal folder keeps it visible as an empty folder to its
owner and recipients after its last member moves out. Station renames retain
grants. Group/account deletion clears matching grants,
so recreating a name does not resurrect access. Changing recipients uses the
shared-state lock and does not mutate personal device lists or vault data.
The old per-device copy action remains available separately.

`lib/groups.php` manages optional canonical `groups` arrays beside the legacy
primary `group` field, with at most 32 memberships per device and 100 declared
station groups. Historical single-group entries are read without a bulk rewrite.
Station and personal membership edits preserve other memberships and sealed
passwords. Personal additions from the station begin without credentials.
Account responses project one legacy-compatible row per personal/authorized
shared folder and remove the canonical array, preventing disclosure of other
memberships. A legacy edit from any current folder preserves the other folders;
an explicit move to a different legacy group retains single-folder semantics.

The admin page renders reusable checkbox pickers from `admin/components.php`;
`assets/admin.js` adds search, bounded floating menus, inline group creation,
keyboard/dismiss handling, device dialogs, and accessible themed notes grips.
Selections remain real form controls, including when filtered out; mutations
still use authenticated, CSRF-checked POSTs. `group_members` changes one source
group under the shared-state lock and account lock where needed. Relay activity
parses the existing bounded plain log tail into escaped event rows, retaining
raw technical details with wrapping. Filters run locally on those rows.

`hello.inventory` advertises signed inventory support only on private stations;
`hello.inventory_report` additionally accepts a full System information snapshot.
Hosts require a private key and a non-public station URL. A separate bounded
publication task collects off async threads and sends at startup and every
15 minutes, retrying failures after a minute without blocking registration
heartbeats. Older stations receive only summary fields. The full report uses
the same `machine::collect` sections as a support session, including user,
network, peripheral, printer and share information; no settings or credential
objects are serialized. Motherboard model and serial are separate from system
serial, and a missing OEM model falls back to a labeled motherboard model.

The station validates report shape, section/row/string counts and a 1 MiB report
size, retains only known fields and adds its own timestamps. A legacy summary
refresh preserves any previous full report and its original timestamp.
Snapshots in `inventory/` are keyed by the signing endpoint and work with file
or PDO registries. Only the authenticated admin Devices page reads them; lookup
and public pages do not expose them, and public stations reject submissions.
Directory JSON additions are optional; session protocol 6 is unchanged.

The web console uses technician accounts with the admin role. Initial setup
creates `admin`; existing stations migrate their shared password hash under an
exclusive admin lock, choosing a different username if necessary and clearing
the legacy shared hash after the account is saved. PHP sessions retain an opaque
account token, revalidated with its current role before every request. Password
resets and sign-out revoke these tokens as well as app sessions. Admin removal
and demotion share a lock and retain at least one admin. Mutations require CSRF
validation. Password-only browser sessions no longer authorize access.

`postcard` has no optional fields, so any change to a message bumps
`PROTOCOL_VERSION`. The exception is a new variant appended to
`StreamOpen`/`StreamReply`: older peers fail only that one stream. Mismatched peers refuse each other with a "please
update" message.

### Network discovery

`StreamOpen::NetworkInterfaces` returns structured IPv4 adapter addresses,
prefixes, MACs and default gateways, collected with the same platform code
as System information. `StreamOpen::NetworkScan` opens a streamed survey
(`Started`, `Device`, `Progress`, `Finished`). The host validates the range
using its current connected source adapter; manually entered routed subnets
and VLANs are allowed. Scanning has its own host permission
and requires session authentication. A scan accepts up to 4096 addresses,
1024 TCP ports, and 262144 total probes, with one scan per session and 96
TCP/ICMP probes in flight across viewers. TCP sockets bind to the selected
adapter address. Probe timeout is 400 ms; native Windows ICMP waits 500 ms.
Linux/macOS optionally invoke system ping. Neighbor entries supplement
positive TCP/ICMP responses, explicitly marked unconfirmed when cached only.

The viewer dropping the scan stops its response stream; the host cancels
its async jobs and subprocesses. Native Windows ICMP calls already running
finish within their 500 ms timeout. Session disconnection also cancels the
request. The graph represents the reported gateway and subnet membership,
not detected physical links. UI: `gui/network.rs`; host and viewer transport:
`slipstream-session/src/network.rs`; data and validation: `slipstream-core/src/network.rs`.

`StreamOpen::NetworkNames` / `StreamReply::NetworkNames` are appended optional
variants (protocol 6 remains unchanged), with batches of at most 16 discovered
addresses. Older hosts reject only this auxiliary stream. Lookups race the
remote system's configured DNS resolvers against unicast mDNS and NetBIOS
node status, with 850 ms UDP timeouts and at most 16 device lookups globally.
No public fallback DNS or broadcast sweep is used. DNS compression is parsed
by `simple-dns`; NetBIOS node-status parsing bounds each record and ignores
group names. References: [DNS](https://www.rfc-editor.org/rfc/rfc1035.html),
[NetBIOS](https://www.rfc-editor.org/rfc/rfc1002.html).
The scanner owns a deferred native viewport and releases remote keyboard
capture whenever its input receives focus. Its state belongs to the session;
closing the tool or session cancels its tasks.

### Link recovery and detached tools

`viewer.rs` distinguishes interrupted connections from deliberate host/viewer
session ends. Existing optional `StreamOpen::Pace` requests double as bounded
health checks: a six-second deadline and three-second interval detect silent
host death without treating a low frame rate or static desktop as a lost link.
Hosts declining the optional probe retain normal transport-close detection.
Before installing an update, a hosting client sends the existing Bye message
with the reserved restart reason and closes with restart code 1. Either
signal requests recovery; deliberate endings still use code 0. No wire
variants change; protocol remains 6.

`Client::reconnect` in `reconnect.rs` performs fresh station/account lookups
for the same device, retrying for at most two minutes with 1/2/4/8-second gaps
and a twenty-second bound around each complete lookup/connect/auth attempt.
Authentication refusals are typed terminal errors. Dropping the future stops
retries. Each GUI tab owns its recovery task, so End Link or closing the tab
aborts it; Cancel reconnect leaves the manual reconnect action available.
Recovery runs during the app logic tick, including while minimized.

The tab keeps its last picture under an inactive reconnecting overlay, and
preserves chat, display, quality and window identities. On success it replaces
transport, frame and event handles, clears cached video textures, reloads
system details, and rebinds file/scanner state. Held input is released and
never replayed; taking control requires another click. Transfers are marked
interrupted and port forwards close. Privacy mode resets with the new session.

File Transfer, like Network Scan, owns a deferred native viewport per tab;
Android uses egui's embedded fallback. `FileManager` is shared behind a mutex
and retains job history when rebinding. Tools read live transport status
inside their own viewport callbacks, including across minimized-parent
recovery. Closing the tool only hides it; tab
cleanup cancels active jobs. Async work repaints its captured viewport and
the root toolbar, so progress/listings do not depend on root-window rendering.
Drop hit testing includes the viewport ID as well as the pane rect/layer;
Linux's grabbed-pointer sampling also uses the event's own viewport and scale.

Listings run on bounded blocking workers with generation-tagged replies;
cancelled or stale navigation cannot replace a newer folder. Incoming files
use unique private staging, require the advertised bytes and clean stream end,
and publish without replacing existing files. Publication retries name races.
Request task sets belong to their session, and active tunnel connections belong
to their listener. Closing either owner cancels its children.

### File preview and sort state

Each file pane owns its sort choice, cached display-index order and preview
cache. Sorting never mutates a listing: selected rows and shift anchors keep
original entry indices so upload/download actions cannot change targets.
Folders sort before files, unknown timestamps follow known ones, and names
break equal-date ties. New Modified sorting defaults to newest first.

Optional appended `StreamOpen::FilePreview` / `StreamReply::FilePreview`
variants preserve protocol-6 interoperability. Hosts require `FilePolicy.browse`;
unsupported/unreadable items return no preview. Older-host RPC failures disable
further preview attempts until reconnect, without affecting file browsing.
A preview is either at most 128 × 128 RGBA pixels or 8192 UTF-8 bytes, validated
before texture allocation. Raster files are limited to 32 MiB, 8192 pixels
per dimension, 16 million pixels total and a 96 MiB decoder allocation limit.
EXIF orientation is applied after resizing. Text is truncated safely at UTF-8
boundaries, rejects binary control characters, and is never interpreted as HTML,
SVG or executable code. PDFs, office documents and videos use generic icons.

Only visible rows request previews: at most two tasks per pane, low-priority
QUIC streams, a twelve-second remote request deadline and a 128-entry LRU
texture/text cache per pane. All local/host decoders share a two-worker process
semaphore; its permit stays with a blocking job after cancellation. Refresh
and navigation advance a generation, abort old requests and drop textures;
late results cannot populate another folder's cache. Reconnect replaces the
remote cache/transport while preserving its sort choice.

### Windows service chat and device inventory

The SYSTEM helper owns incoming sessions; the user GUI has an ephemeral
viewer endpoint. `service_chat.rs` bridges their chat over a local-only named
pipe per console session. SYSTEM/admins own pipe instances; interactive users
receive data rights, excluding create-instance. The server checks the client's
session ID. Before commands, the GUI verifies a fresh nonce signature against
the service's public identity in the protected ProgramData public directory.
Length-framed JSON is bounded; epoch-stamped commands prevent replies to
sessions from a prior helper lifetime. Snapshot history is bounded to 128
messages and never persisted. On incoming chat without a GUI connection,
WTSQueryUserToken/CreateProcessAsUser launch the GUI using the signed-in
user's environment, never the helper's SYSTEM identity/profile.

`machine_inventory.rs` adds 30-second cached inventory to System Information's
existing rows, requiring no protocol change. Windows uses SetupAPI for present
peripherals, installed printer registry data, loaded users' drive/printer
mappings (including from the SYSTEM host) and LanmanServer shares. Saved
mappings and installed queues do not imply current reachability. Linux uses
USB sysfs, readable CUPS configuration and network mountinfo; macOS collects
system_profiler and mount output. Device-URI credentials are omitted.

### The pointer, apart from the picture

A pointer drawn into the video reaches the viewer a round trip late, plus
encoding, the playout buffer and decoding. So a viewer says in its `Hello`
extras that it draws the pointer itself (`HelloExtras::local_pointer`), and
a host whose backend can (`Backend::separate_pointer`: X11, Windows and the
test pattern) captures with `capture_pointer`: the frames carry no pointer,
and the capture thread reports its place and shape to the session's
`PointerFeed` (`slipstream-platform/src/pointer.rs`), a `watch` channel
shared by all of the session's displays. `session_loop` forwards changes on
the control stream, at most every 12 ms: `HostMsg::PointerShape` once per
shape (straight-alpha RGBA, at most 256 px a side, keyed by the system's
cursor handle or serial so the arrow and the text beam are each read and
sent once), then `HostMsg::Pointer { shape, at }` with the display and
pixel position. A pointer move over a still screen then costs no frame.

The viewer (`gui/pointer.rs`) hides its own pointer over the picture while
in control and draws the host's shape under it, scaled with the picture
(never below 40% of its real size). The host's reported position is drawn
as well when it isn't where this side last put it and has had time to get
there (350 ms plus two round trips after the last move): someone at the
host moved the mouse. A viewer that isn't in control sees only that one.
Pointer messages wake the window (`FrameShared::wake`), since no frame
arrives with them. Hosts that don't send their pointer (Wayland's portal
embeds it, macOS, Android, the Linux service) and viewers that don't ask
keep `Capabilities::cursor_in_video` as before. Extras that end early (an
older peer) read their missing fields as defaults (`decode_with_extras`).

### Latency control

The viewer acks every decoded frame. The host only encodes a new frame when
fewer than *N* (default 2) frames are unacknowledged, or, beyond those,
while the frames in flight are under about a round trip of throughput
(`may_send` in `video.rs`): what the viewer acknowledged over the last 2 s,
or the automatic bitrate once rate control has finished probing, whichever
is higher. Acknowledgements alone measure only what was sent, so after a
still moment they held the next burst of motion to *N* frames a round trip. *N* grows with the link's base
round-trip time, up to 16. The base is the connection's own (QUIC) round
trip, its lowest of the last 30 s; frame acks include the time to send a
frame, which a keyframe on a slow link stretches to seconds, and keyframes
aren't round-trip samples. Frames are skipped *before* encoding, never
after, so the H.264 reference chain is never broken and stale frames never
pile up in buffers — the picture is always as fresh as the network allows.
The decode queue also holds at most two pending frames. Encoder sends observe
shutdown while backpressured, and the session observes video-writer failures.
Frame acknowledgements cannot advance past the last issued sequence.

* **Bitrate** adapts AIMD-style when frame round trips stretch past the
  base by 60 ms (or a quarter of it): down by a quarter, and at least to 85%
  of what got through over the last 2 s, to 150 kbit/s at the lowest; up a
  quarter a second while clear. It starts at the full target on a local
  network (base under 20 ms) and at 1.5 Mbit/s otherwise, doubling every
  second until the first back-off; a new pipeline on the link starts where
  the last one ended. OpenH264's ceiling (`ENCODER_OPTION_MAX_BITRATE`) is
  raised with it, so a climb never rebuilds the encoder. Changes are applied to the
  running encoder, without a keyframe.
* **Screen-content mode:** once automatic bitrate stays under 40% of its
  target, OpenH264 switches to its screen-content mode, whose scroll
  detection keeps scrolled text cheap when frames are far apart (camera
  mode coded them almost from scratch: 4 fps on a 2 Mbit/s link, 43 in
  screen-content mode). Hardware encoders have no such mode, so the
  processor takes over meanwhile. Back to camera mode (5x faster, sharper
  still text) after 5 s at 90% of the target.
* **Frame skipping** by the encoder's rate control is only for a fixed
  bitrate the viewer chose. With automatic bitrate the frame window holds
  frames back instead: the encoder's own skipping paid a big keyframe back
  with seconds of frozen picture. A frame it skips is re-sent when the
  screen goes still.
* **Health check:** the viewer asks for the host's pace figures every 3 s;
  the host answers at control priority, and an unanswered request means
  "stopped responding" only if nothing arrived from the host meanwhile.
* **Redrawing:** a remote screen redraws as its frames arrive (and on
  input); the console animates at up to 60 fps (30 unfocused). A screen
  counts as on view only while its window can be seen, so a minimized or
  covered viewer pauses it (hosts from 0.38). Decoded frames reuse the
  buffers of one the renderer has let go of.
* **Hardware encoders:** one that fails mid-stream is retried after 30 s
  (doubling); three keyframe requests within 10 s (the viewer can't decode
  its pictures) move encoding to the processor for a while.
* **Slow-link test:** `scripts/test-slow-link.py` measures sessions over
  emulated links (netem in a private network namespace); `--relay` sends
  them through the server's relay, delaying only the legs that would cross
  the internet, and `--bursts` scrolls in bursts with pauses between.
* **Relay sockets:** `slipstream-server` sets `TCP_NODELAY` on the
  connections it accepts and on its own hop to the embedded iroh relay
  (iroh does on its side). With Nagle's algorithm and delayed
  acknowledgements, relayed QUIC packets waited up to 40 ms a hop.
* **Priorities:** control messages (input, acks) go before video, and video
  before file transfers, so a big copy can't freeze the picture.
* **Big screens:** OpenH264 takes at most 4K by area, so larger screens
  (5120×1440, 5K) are scaled down to fit before encoding.
* **Encoder mode:** OpenH264 normally runs in its camera mode, on up to 8
  threads. Its screen-content mode was about 3× slower on desktop content,
  ignored extra threads, and was no sharper once the picture settles, so it
  is used only on slow links (see *Screen-content mode* above).
  `crates/slipstream-codec/examples/encode_bench.rs` measures modes for
  speed and PSNR.
* **Adaptive resolution** (Speed and Low bandwidth presets only; Balanced
  and Quality keep full resolution): (`Speed` in `video.rs`): when encoding takes more
  than about 90% of the frame budget (1/max fps), moving pictures are
  encoded smaller (down to half size, from the square root of the
  overshoot), and the size climbs back after 3 s with room to spare. About
  0.3 s after the picture stops changing, the last frame goes out again at
  full size, so text at rest is sharp. Every size change starts with a
  keyframe; the viewer scales whatever size arrives.
* **Pace reporting** (`slipstream_platform::pace`): each stage (capture
  and its method, encoding, waiting for a new screen frame, waiting for
  the viewer) logs its frames a second and ms a frame every 30 s, and
  keeps a live 2-second figure. The viewer fetches those with
  `StreamOpen::Pace` every 3 s, shows them in the stats tooltip, and logs
  one line with the link's figures plus the host's every 30 s.
* **Buffers:** captured frames are copied into recycled buffers (the frame
  slot keeps a small pool), so 4K capture doesn't allocate 33 MB a frame.
* **Even pacing, host:** frames are taken on an even beat
  (`slipstream_platform::pace::Cadence`), in the DXGI and recorder capture
  loops and in the encode loop: each is due one interval after the last
  was due, and after a pause the beat starts from the first frame. The
  gates before 0.40.1 passed a frame once 80% (capture) or 90% (encoding) of
  the interval had gone by, so the wake-up source set the pace (13–21 ms
  gaps, over 60 fps at "60"). `FineTimers` holds Windows' timer resolution
  at 1 ms while encoding: by default short waits round up to 15.6 ms,
  which is how often the pointer was read.
* **Even pacing, viewer** (`playout.rs`): a decoded frame is shown at its
  capture time (`VideoFrame::timestamp_us`, stamped when the frame was
  taken, before encoding) plus the shortest trip seen in the last 10 s
  plus a margin: the 95th percentile of the last 120 frames' lateness,
  reached quickly, given up slowly, 50 ms at most. A later frame is shown
  at once; a jump of over a second in the trip is a new stream. A thread
  of its own does the waiting, so decoding and acknowledgements (which
  rate control times) are never delayed. `ViewerStats` carries the spread
  of the gaps between frames as they arrived and as shown, and the margin;
  `slipstream connect` prints them (`pacing A>B ms +M`) and
  `scripts/test-slow-link.py` has jittery links to measure with.
  `SLIPSTREAM_NO_SMOOTHING=1` turns it off.
* **Display:** the viewer presents with a one-frame swap chain queue.

## Platform backends

The Wayland GUI and headless host prepare the cached backend at startup,
before an incoming viewer needs it. Config can prepare or reset/reapprove
it locally. Preparation and authenticated sessions share the backend mutex,
so they reuse one portal grant. Reset drops the cached portal and stored
restore token only when no incoming session is active. Tokens returned by
the desktop persist to settings; a desktop that supplies none only grants
access for the current running process. Windows service hosts use their
existing active-console-session backend and require no portal approval.

| | Capture | Input |
|---|---|---|
| Linux (Wayland) | xdg-desktop-portal ScreenCast + PipeWire, pointer embedded by the compositor | RemoteDesktop portal |
| Linux (service) | The graphics card's framebuffers through KMS ioctls (`kms.rs`), linear layouts only; pointer not included | Kernel input devices (`uinput.rs`) |
| Linux (X11) | MIT-SHM (GetImage fallback) via pure-Rust `x11rb`, RandR monitors, pointer composited from XFixes | XTest via `enigo` |
| Windows | DXGI Desktop Duplication of our own (`win_dxgi.rs`, created per session; the picture stays on the graphics card until a frame is sent, then is read once, straight into the encoder's buffer); under the service, DXGI on the normal desktop and a reusable GDI capturer (`win_gdi.rs`) on the login screen and UAC's secure desktop. Pointer composited by us (`win_cursor.rs`) | `SendInput` via `enigo` |
| macOS | ScreenCaptureKit via `xcap` | CGEvent via `enigo` |
| Android (issue 09) | MediaProjection + bounded ImageReader frames, software H.264 | AccessibilityService with active full-display sharing and explicit enablement |

Keyboard events travel as physical key codes (W3C `code` names) and are
mapped to evdev / Windows scancodes / macOS keycodes on the host.

**Portable Linux binary.** The app links no optional system libraries.
PipeWire is `dlopen`ed only when a Wayland session shares its screen
(`pw.rs`), and X11 needs no Xlib. Release builds target glibc 2.31 with
cargo-zigbuild, so one binary runs on distributions from 2020 on.

**Windows pointer.** DXGI frames contain no pointer, and the recorder only
delivers frames when the picture changes. The capture loop therefore keeps
the last clean frame. It draws the current pointer into a copy (colour,
alpha and monochrome cursors, in physical pixels), and sends it again when
only the pointer moved.

**Windows pointer when Windows hides it.** On a computer with no mouse
plugged in (a server or VM reached only remotely), Windows reports no
visible pointer unless some program provides a mouse (another remote
tool's virtual one, say). The host then draws the standard arrow, so the
person controlling it still sees where they are.

## The Android app

The desktop app's GUI runs unchanged on Android: `apps/slipstream` is a
library as well as the desktop program, and `apps/slipstream-android` is
the shared library (`libslipstream_android.so`) a GameActivity loads. Its
`android_main` points `SLIPSTREAM_HOME` at the app's private storage and
starts `gui::run`. The Java side (`MainActivity.java`) is kept small and
calls into Rust over JNI:

* **Insets.** Android 15 and later draw every app edge to edge, and winit
  doesn't report what covers the screen. The activity reports the status
  and navigation bars, the camera cutout and the soft keyboard
  (`onInsets`). The GUI hands them to egui as its safe area and lays out
  in `Context::content_rect`. The surface stays full screen: resizing it
  instead made winit scale the old frame, since its window size on Android
  is the display's.
* **Typing.** With GameActivity the keyboard edits a copy of the text and
  hands over the whole state, which winit drops. `gui/android.rs` compares
  it with what it passed on and sends egui the difference as text and
  backspaces (suggestions rewrite the end, so it erases back to where the
  two still agree). Enter or Done arrives through `onEditorAction`. The app
  asks for the keyboard outright when a text field takes focus (winit's
  implicit request can be ignored), and scrolls the field into view above
  it.
* **Links.** `slipstream://link` opens the app (an intent filter;
  `singleTask` hands it to the running app). Links reach the GUI through
  an in-process inbox (`single::inbox`), not the desktop's loopback port,
  which any other app on the device could connect to.
* **Logging** goes to logcat (tag `Slipstream`) as well as the log file.
* **Sound** plays through cpal's AAudio backend.

The Android build needs `libc++_shared.so` beside the app's library, since
OpenH264 is C++. Backups are off: restoring the device identity onto
another phone would put two devices on the station with one key.

### Android hosting

Android starts `Client` with incoming sessions enabled and its stored identity,
so directory registration produces a stable ID. `android_main` initializes the
JNI bridge from the actual activity class/VM, names default identities from
`Build.MANUFACTURER`/`MODEL`, and keeps identity/settings in private storage.
The home console shows ID/password before the setup controls, and Config
exposes incoming-access/control/password preferences.

`MainActivity` launches the capture consent prompt from a visible user action.
Only its successful result starts the non-exported `ScreenShareService`:
foreground notification first, then `getMediaProjection`, registered callbacks
and one virtual display. Only after the foreground service/display are ready
does the activity move its task to the background, revealing the shared phone
and avoiding an initially stalled/self-referential app view. Its ImageReader emits RGBA planes through a bounded
JNI handoff into `CaptureHub`; row/pixel strides are checked and copied while
the Java image remains open. A process-wide latest image seeds new viewers;
up to four weak frame slots receive fresh frames with recycled buffers.
The existing software H.264 pipeline consumes these slots. Capture is limited
to an even-sized 1280-pixel long edge and at most 30 fps. Hardware MediaCodec
encoding remains a later optimization.

Android 14+ requests the default full display. Resize callbacks replace the
ImageReader surface and resize the existing virtual display rather than
reusing a consent token. Older Android uses display-change notifications.
When the system captures a partial app instead of the physical display, input
is disabled to avoid applying cropped coordinates to the whole device.
Stop/revocation clears the latest image, fails all slots, releases held input
and shuts down the foreground service. Capture failure follows the normal
host Bye path, so deliberate revocation does not auto-reconnect. Tokens are
never persisted; app/phone restarts require fresh approval.

`RemoteInputService` is exported only under Android's
`BIND_ACCESSIBILITY_SERVICE` permission and requires explicit user enablement.
The Rust backend forwards authenticated input only with an active full-screen
capture, a live viewer and the accessibility service connected. The Java main
handler rechecks these conditions before applying queued events. Continued
strokes keep a touch down for drags/long presses, but stationary continuations
are skipped: they generate no events and Android cancels them. Release emits
a final up stroke. Pointer coordinates use the current physical display size;
wheel events create short swipes. Keys use accessibility input connections on
API 33+ and editable-node actions on older versions. Desktop Keys menus expose
Android navigation without changing protocol 6. Android host file/clipboard
and network-scan capabilities are withheld until those backends are ready.

### Transfer receipts

Each `FileManager` owns a separate progress viewport per remote tab, shared by
its job list and native file browser. New work opens this compact LCARS panel;
dismissal hides it without cancelling, while later work opens it again.
The callback reads live atomic byte counts/job state independently of the
parent's rendering and repaints itself during transfer. Desktop root logic
registers it even when a folder-pane drop occurs with the parent minimized.
Destinations are
recorded once remote drop resolution completes. Sending all bytes remains
Running/Confirming until each remote Saved reply arrives; terminal results
are retained until cleared. Begin/finish transitions cannot overwrite a
cancelled or disconnected state. Ending the tab closes both file viewports.

## Subspace Relay (`crates/slipstream-relay`)

A computer's traffic through an Android phone's mobile data, as the phone's
own data (design and open work: [issue 19](issues/19-subspace-relay.md)).

- **Phone:** `SubspaceRelayService` (Java, Android 10+) runs in its own
  process (`:relay`), so the relay outlives the app's window. It starts a
  Wi-Fi Direct group `DIRECT-ss-<name>` with the user's password (band
  automatic unless the user picks 2.4 or 5 GHz; automatic shares the
  phone's own Wi-Fi channel), and holds a partial wake lock and a low-latency Wi-Fi lock. It then
  starts `slipstream_relay::Server` through `RelayNative`
  (`apps/slipstream-android/src/relay.rs`, which sets up ndk-context in that
  process for iroh) on the group's address (normally `192.168.49.1`), with
  a key kept in `relay.key` so computers recognise the phone. A TCP hello on
  port 47100 answers with its endpoint ID and QUIC port, and an iroh
  endpoint with relays and discovery off accepts ALPN `slipstream/relay/1`
  on UDP 47100. UDP flows to port 53 end 10 s after opening (one lookup
  each) rather than at the usual idle time. The service broadcasts its
  state, counters and whether the phone is on another Wi-Fi network every
  second;
  `MainActivity` forwards them through `RelayBridge` to
  `slipstream_platform::android::relay_group` for the Relay page. The app's
  own process now exits when its window closes, and relaunches itself if
  Android reuses a process whose window already ran (winit can't start
  twice in one process). Each
  bi-stream opens one TCP connection or UDP flow (`proto::Open`) with the
  phone's own sockets; loopback, link-local and multicast targets are
  refused.
- **Computer:** `tunnel::run` creates a TUN device (`tun`: Linux
  `slipstream0`, macOS `utun`, Windows Wintun with the DLL embedded and
  written to `%SystemRoot%\Temp` under an unguessable name), routes IPv4
  into it and sets DNS (`tproxy-config`, restored on stop; systemd-resolved
  gets `~.` on the tunnel), and turns its packets back into connections with
  `ipstack` (vendored without its Windows build script). Each becomes a QUIC
  stream to the phone; UDP datagrams are length-prefixed on their stream.
- **Connecting by itself:** every 3 s while idle, the computer's Relay
  page checks whether its route to the phone's address leaves from the same
  /24 (no packet sent) and, if so, asks the hello for the endpoint ID. A
  phone it has connected through before (`relay_trusted`) is connected to
  by itself unless the user chose Connect only by hand; a Disconnect holds
  it off until that phone has gone away.
- **Privileges:** the GUI starts `slipstream relay connect --control ADDR
  --token T` through pkexec, UAC (`service::run_elevated`) or the macOS
  administrator prompt. The helper connects back to the app's loopback
  listener, sends the token, then `HelperStatus` JSON lines; the app closing
  its side stops the tunnel.
- **Tests:** unit tests run the relay over loopback QUIC; 
  `scripts/test-relay-tunnel.sh` runs the real tunnel between two private
  network namespaces without root.

## The Windows service

The service (`apps/slipstream/src/service.rs`) runs as LocalSystem in
session 0. It starts a helper, `slipstream service host`, in the active
console session as SYSTEM, and that helper captures, injects input and
follows the input desktop (`windesk.rs`), which is what reaches UAC
prompts and the login screen. Task Manager therefore shows two processes,
plus the tray app if it's on.

* **One host per computer.** Once the service is installed it is the
  host, running or not. The app never hosts beside it: two endpoints with
  one key push each other off the relay. Clients that don't host (the app
  in service mode, `slipstream connect` and the other command-line tools)
  bind a throwaway key, so the computer's identity is only ever used by
  its one host.
* **Identity handover.** Install copies the app's `identity.key` into the
  machine profile (`%ProgramData%\Slipstream Remote`, SYSTEM and
  administrators only). It writes a fresh file and renames it in, and
  checks the copy matches. The ID therefore stays the app's.
  `Store::identity` creates a key when none exists, or when recorded hardware
  evidence proves a clone/change as described below. An unreadable key is
  retried and then an error, never replaced just because reading failed.
* **Permissions.** The profile's ACL is set on the folder alone, and
  everything inside is reset to inherit it (`icacls … /reset`); the service
  repeats that repair at every start. An `icacls /T` grant used to leave
  files from an earlier install with no usable permissions.
* **Public folder** (`…\public`, readable by all users): the service
  writes `device-id.txt` (the ID it registered as, which the app's Bridge
  shows in service mode) and its log, `slipstream.log`.
* **Starting.** The service's DACL lets interactive users start it (not
  stop or change it), so the app keeps an installed service running
  (`keep_running`, paused while the app installs, starts or removes it)
  and *Start* needs no administrator prompt.
* **Diagnostics.** Install and start failures carry Windows' own account
  (`diagnose`: `sc queryex`/`qc` and the Service Control Manager's System
  log messages), written by the elevated process to a `--report` file and
  shown, copyable, in Config.
* **Install over a running copy.** The installed `.exe` is usually still
  running (the tray app at sign-in), so it's renamed aside and replaced,
  and the leftover is removed at the next install.
* **App and service updates.** Full/compact GUI and CLI updates replace the
  app and an existing service together. A new app also checks for an older
  service on startup, covering the first upgrade from an older updater. That
  catch-up fetches only signed metadata matching the installed app, reuses the
  app's local bytes and updates only the service, leaving the app open. A newer
  station release remains a normal user-triggered update of both programs.
  Downloading happens without elevation. A UAC helper copies the candidate
  into the protected Program Files directory and verifies its release
  signature, bounded size and checksum again before changing either program.
  It reads the service executable from SCM, refuses downgrades, stages copies
  beside each target, stops a running service, replaces both programs and
  verifies the restarted service stays running. Failed replacement/restart
  restores the previous executables; failed recovery preserves their backups.
  A stopped service stays stopped during replacement, and no service is
  installed implicitly. The machine profile is never imported from the GUI
  during a program update. Service run/host and the update helper ignore
  unsigned station provisioning trailers. **Apply settings** remains the
  explicit operation for station/unattended-settings changes.
* **Update coordination.** A protected exclusive marker coordinates app,
  service and watchdog updates. Elevated update errors use a random nonce
  under a fixed protected report directory, never a caller-selected output
  path. Successful `.old` leftovers can be cleaned on startup; failed-recovery
  backups are retained.

## The Linux service

`slipstream service run` (`apps/slipstream/src/service_linux.rs`) is one
root process started by a systemd unit
(`/etc/systemd/system/slipstream-remote.service`). Unlike Windows there is
no session to follow into: the login screen is another user's graphical
session, and Wayland keeps lock and login screens out of the portal. So the
service works below the desktop, through `OpenOptions::system`
(`ClientOptions::system_screen`) and `slipstream_platform::system`:

* **Capture** (`kms.rs`): plain ioctls on `/dev/dri/card*`, no libdrm. Each
  CRTC with a mode and a framebuffer is a display. Per frame it asks the
  CRTC for its framebuffer, maps new ones (`MODE_GETFB2`, falling back to
  `GETFB`; `MODE_MAP_DUMB`, falling back to a PRIME descriptor), copies the
  CRTC's part and compares it with the last frame sent. Mappings are
  dropped every two seconds, since framebuffer numbers are reused. Root is
  needed for the handles (`CAP_SYS_ADMIN`). The card is opened with
  `DROP_MASTER` straight away: the first opener of a card becomes its
  master, which would keep a display manager from starting. Only linear
  layouts are read (XRGB/XBGR 8888, 2-10-10-10 and RGB565); a tiling
  modifier, or none stated on i915/xe/amdgpu/radeon/nouveau/nvidia, is
  refused with a message. The pointer is on its own plane and isn't in the
  picture (`cursor_in_video` is false; the viewer draws its own).
* **Input** (`uinput.rs`): two kernel devices, a keyboard (evdev codes from
  the same key table) and an absolute pointer with buttons and a
  high-resolution wheel, as virtual machines' mice are. Positions are
  scaled over the bounding box of all displays (`system::on_desktop`).
  Real positions are known when CRTCs share a framebuffer (X11); otherwise
  displays are taken to sit left to right.
* **Blanked screens:** opening the backend with no lit display taps Shift
  on the keyboard and waits up to four seconds.
* **Profile:** `/var/lib/slipstream-remote` (0700), with the identity and
  settings `install` copies from the user's profile; the program is root's
  own copy in `/opt/slipstream-remote`, so the service never runs a file a
  user can replace. The log is in `/var/log/slipstream-remote` and the IDs
  it registered as in `/run/slipstream-remote` (`device-id.txt`,
  `public-id.txt`), both world-readable.
* **The signed-in desktop hosts in the service's place**
  (`apps/slipstream/src/service_desktop.rs`). Below the desktop there is no
  clipboard or sound, and tiled framebuffers can't be read, so while a
  graphical session is in front and unlocked the service lends its place
  to a *desktop host*: `slipstream service desktop`, a helper the app
  starts in that session with a profile of its own
  (`<profile>/desktop-host`: the app's identity, station, password and
  permissions, copied at each start; its own portal token and IDs). It is
  an ordinary headless host, so capture, clipboard, sound and files are
  the session's. The two talk in lines over
  `/run/slipstream-remote/desktop.sock` (`hello`, `prove`/`proof`, `host`,
  `wait`, `released`). The helper proves it holds the service's identity
  key by signing a nonce, so nobody else can make the service step aside;
  a helper with another identity is refused and the service keeps hosting.
  The service decides once a second from logind (`loginctl show-session`:
  the peer's own graphical session, `Active`, `LockedHint`): the desktop
  hosts while active and unlocked, or active and locked if the service
  can't read the screen itself. A choice must hold two seconds. Whoever
  stops first tells its links the host is restarting (the existing Bye
  reason), so viewers reconnect to the other; the two never host
  together. A helper that disconnects gives the place back at once.
  `host.txt` beside the IDs says which is hosting, for the Bridge. The
  service's own host (and so its update check) doesn't run while a
  desktop has the place.
* **One host per computer**, as on Windows: with the unit installed the app
  starts with `accept_sessions` off (a throwaway key) and shows the
  service's state (`systemctl is-active`) and IDs. There is no bridge to
  the user's session yet, so one-time codes, link approval, host chat,
  clipboard, sound and meeting calls are unavailable while the service
  hosts ([issue 20](issues/20-linux-service.md)).
* **Updates:** the generic headless path (`Client::install_update`
  replaces the running program, the host exits, systemd restarts it).

`slipstream service check [--picture FILE]` prints each card's driver and
framebuffers and whether they can be read.

## Stations, updates and the app

* **Versions:** semantic versioning (pre-1.0 minor = features, patch =
  fixes). Every station build is a release: `scripts/release-version.sh`
  raises the workspace version and files the changelog's "Unreleased"
  entries under it, and `scripts/build-station.sh` refuses unreleased
  changes. The Windows `.exe`'s version info comes from the same version
  plus the build number.

* **Self-update:** the station's `clients/manifest.json` lists version, build
  number (git commit count) and, per platform, size, SHA-256 and an Ed25519
  release signature over platform, version, build, size and hash
  (`slipstream_core::release`). The signing key stays on the build machine;
  its public key is compiled into the apps (`SLIPSTREAM_UPDATE_KEYS`), so a
  compromised station can't push its own build. Apps ask with
  `update_check` 20 s after start and every 6 h, and only offer a newer
  build whose signature checks out. They download through `download.php`
  (which appends a station trailer to unsigned desktop executables and
  preserves code-signed files and Mac bundles unchanged), hash the signed app
  prefix incrementally, validate the
  bounded trailer and clean stream end with response/idle deadlines, and
  swap themselves in: rename over on Unix,
  move the running `.exe` aside on Windows. Then they restart with
  `SLIPSTREAM_RESTARTED=1`, so the single-instance guard waits for the old
  copy to exit.
  Before downloading, the updater refreshes the signed offer and adds its
  hash to the download URL to distinguish cached releases. If publication
  races a download, it retries once only when a separately verified newer
  signed offer exists. Unchanged damaged files still fail verification.
  Android (`android-aarch64`, 0.34.2+) downloads and verifies the same way
  into the app's settings folder (`updates/slipstream.apk`), then
  `UpdateInstaller` writes it into a `PackageInstaller` session (after
  *Install unknown apps* is allowed for the app) and commits it; Android
  checks the APK's signing certificate matches, asks the person to confirm,
  and replaces the app.
* **Single instance:** a loopback TCP port derived from the settings folder.
  A second launch asks the first to show its window. `SLIPSTREAM_HOME` gives
  an independent instance.
* **Desktop integration:** on Linux the app installs its own `.desktop` entry
  and icons (app id `slipstream-remote`, which Wayland needs to match the
  window to its icon). Autostart uses XDG autostart, the Windows `Run` key,
  or a macOS LaunchAgent.

## Meetings and calls

Meetings use separate version-1 ALPNs and endpoint-bound membership; remote
support stays on protocol 6. The organizer admits guests and forwards selected
encoded H.264/Opus sources with bounded queues. Pending guests receive no room
content. Private stations issue scoped, expiring relay-only guest leases through
`meeting_relay`; invitations never contain station access keys. Call offers
prove station access and bind both endpoints to a one-use invitation. Windows
service signaling crosses the authenticated local bridge while the interactive
app owns microphone, camera and speaker output.

`crates/slipstream-session/src/meetings/` owns room/call/media lifecycles;
`crates/slipstream-core/src/meeting.rs` defines shared types. Device selection
is remembered. Screen thumbnails use a bounded local worker, one capture at a
time; closing the chooser cancels it. Only explicit screen confirmation starts
a meeting publisher. Android Show me uses Camera2 independently of remote-screen
capture and accessibility. See [usage and limits](MEETINGS.md).

## UI

The [desktop session preview](screenshots/session-0.19.0.png) shows the
workstation in the title bar and the performance/quality controls together.

Outgoing sessions are shared `Arc<Mutex<RemoteTab>>` objects owned by the
console. A session belongs to the root tab group or a floating group rendered
in a deferred native viewport. Moving a tab between groups changes the
presentation, not the connection or GPU stream ID. Deferred callbacks send
lifecycle actions back to the root; the root polls sessions/reconnects and registers session,
Files and Network Scan windows even while hidden. Each session queues its
own captured keys; only the selected tab in a group consumes remote input,
so full-screen commands and shortcuts target the right session. Focus changes
release other sessions; unfocused tool repaints do not. Ending a link explicitly disconnects
it before dropping shared callbacks, and texture retention includes detached
sessions. Manual reconnect now uses the same retained-session recovery path.

On the Bridge, `home::devices_and_chats` shows the Subspace chat panel
(`gui/chats.rs`) only while a chat is open. It puts Saved devices and the
panel side by side from 980 points wide (narrower windows put chats first), with the chat
column at 40% (380–620 points). Beside the list the panel is as tall as
what's visible from its top down (380–760 points), at most the list's height
(from the previous frame), and offset by the scroll position within the
list, so its message box stays on screen. Device rows are at most 760
points wide, so their actions stay beside the names. Each `ChatLink` owns its
connecting task or live `ViewerSession`; a forwarding task wakes the UI for
chat, notices and disconnects, but not once-a-second stats. **Connect** moves
the session and its messages into a `RemoteTab` through `App::open_link_tab`,
the same path as an ordinary link. Chat messages are labelled with Slipstream
device names (`home::ChatNames`): the session's `host_name` or the host's
`peer`, and this device's name.

`gui/session_tabs.rs` adds a shared tab strip and drag coordinator. Root tabs
snapshot attached sessions; each floating group has its own selectable strip.
Drops queue placement actions so session locks are released before reordering,
merging groups or creating a viewport. Closing the last member or moving it
away releases an empty floating window. New-link actions and password prompts
carry their source viewport into the connection attempt; + adds to that group
regardless of the global separate-windows preference. Targets and pointer
positions use physical screen pixels across viewport scale factors. During a tab drag only, Windows
and X11 sample the native pointer and synthesize missing pointer-up events:
winit can drop them after CursorLeft. The destination may also accept release
locally when a compositor withholds global positions. Hidden/minimized root
windows are not drop targets. Drag cancellation/close clears pending ownership.
`viewer.separate_windows` persists the new-link default; its absent-field
value is false for existing profiles. Android embeds tabs and ignores the
native-window preference. No session protocol changes are involved.


The Windows local service pipe additionally publishes the host's current
one-time code in its authenticated snapshots and accepts regeneration requests
bound to the current host epoch. Missing optional fields preserve older local
service compatibility. The code is never written to public files or service
stdout, and the GUI clears it when the pipe disconnects. The compact GUI
refreshes the authoritative service ID instead of pairing a service code with
the viewer process's ID. Network authentication still accepts the temporary
and permanent password alternatives; session protocol remains version 6.

egui on wgpu, styled with a custom sci-fi theme: a starship-console layout
with a neon-on-dark palette, glow strokes and HUD corner brackets. Video
frames are converted from YUV to RGB on the GPU (a WGSL shader in an
egui_wgpu paint callback).

Forms use `theme::text_input` and `theme::text_area`, applying compact chrome
directly to the text editor so padding and width are counted once. Single-line
text is vertically centered; multiline text remains top-aligned. Partner ID and
Password share the same font for hints and values. Single-line mobile fields/actions retain
at least 40-point touch targets. Ordinary text actions use 6-point corners and
compact label padding; icon navigation/transfer caps and console framing keep
their larger curves. The compact Windows action renderer follows the same split.

The UI redraws at the display's refresh rate while visible (60 fps when
unfocused) and slows to one tick a second when hidden or minimized. On a
CPU renderer (Mesa llvmpipe, detected from the adapter) animations run at 8
frames a second, 2 when unfocused; input and new video still redraw at
once.

**Graphics that don't work** (`gui/graphics.rs`, Windows): the full window
is drawn with the first of Vulkan, Direct3D 12, the system's OpenGL, Mesa's
llvmpipe (embedded in release builds, `gui/softgl.rs`: unpacked per user
and loaded in-process, or, where that fails, from a copy of the app beside
Mesa's DLLs) that works; if none does, the native compact window
(`gui/lite.rs`) comes up instead. "Works" is established without trusting
the drivers, because a broken one crashes or hangs whoever loads it (old
Intel Vulkan drivers) instead of reporting an error:

- Each of Vulkan, Direct3D 12 and OpenGL is first tried in a throwaway
  copy of the app (`SLIPSTREAM_PROBE_GRAPHICS`), which makes a device as
  the window would and has 10 s. A crash, hang or error there passes that
  API over; a graphics card on any API is preferred to a processor
  renderer (WARP).
- The app then creates its wgpu instance for that one API only, so the
  other drivers are never loaded into it.
- Until the first frame has been shown, `%LOCALAPPDATA%\Slipstream\…\graphics\starting`
  names the API in use. A crash in that time (an unhandled-exception
  filter, which also notes the faulting module for the log), a main-thread
  panic (wgpu's fatal errors) or an error from eframe starts the app again
  with that API added to `graphics\failed`, and so on down to the compact
  window. A marker merely left behind (a hang, power loss) counts the
  second time in a row.
- `failed` belongs to one build: an update tries everything again, as does
  the compact window's **Full window** button.

`slipstream.log` says which API was tried, why one was passed over and
which one draws. The same summary is the **Slipstream window** row of the
system report's Graphics section (`machine::set_app_graphics`, all
platforms); the Windows service's host gets it from the user's app in the
local pipe's hello. The
host-side chat is a separate native window (an egui *deferred* viewport;
immediate viewports don't map on KDE Wayland).

Android already uses the shared egui interface, with phone layouts, touch
controls and a Java activity for keyboard/insets and sharing consent. Desktop
tool layouts and viewer keyboard behavior still need phone-specific work.

### Themes

`gui/theme.rs` holds the app's look. `Theme` (LCARS, Wasteland) is one
global; `pal::ORANGE()` and the rest return the colour that plays that part
in the theme in use (the names are LCARS's), and `pal::shade(r, g, b)`
gives a fixed LCARS dark or grey the theme's hue at the same lightness.
`install` sets fonts and styles for the theme: the font families keep
their names and a theme chooses the faces (Wasteland: VT323 for the
display families, Share Tech Mono for text). What LCARS draws round,
Wasteland squares after the fact: an end-of-pass callback
(`finish_frame`, every window) clamps the corner radius of every rectangle
painted that frame, so no drawing code needs to know, and lays the glass
(scanlines: one mesh, a repeating three-pixel texture) over the window,
unless a remote screen was drawn in it (`clear_glass`). The theme is
`AppSettings::theme`, or when that's empty the station's, which its
`hello` carries (`theme`, kept in `ServerSettings::station_theme`); `App`
re-resolves it whenever the settings revision changes. Stations name
their themes in `SLIP_THEMES`; an unknown name is LCARS.

### Desktop session frame

The title strip and remote controls use connected LCARS color segments.
`theme::session_body` reserves 80 points on the left, 16 on the right and
16 below the content in windowed desktop sessions. The video fits inside
this body (with room for chat); input normalization uses its actual fitted
or zoomed video rectangle and interaction is clipped to the video area.
`theme::session_rails` paints a 44-point left rail and curved elbows outside
that body, with a full-width blue footer below the remote taskbar and a
12-point break below End Link on the right. Rails no longer depend on
letterboxing, picture arrival, zoom or platform display scaling. The
36-point toolbar uses vector symbols with rounded rectangular controls,
a bordered dark stats panel, and Console when space is tight. Full screen
and Android omit the reserved frame; full-screen controls still auto-hide.

`gui/window_shape.rs` gives borderless windows actual rounded bounds rather
than painting rounded panels on rectangular black surfaces. Windows uses
cached, DPI-scaled native regions compatible with the VM software renderer.
X11 uses SHAPE rectangles (the Vulkan surface may only support opaque alpha);
Wayland uses an alpha surface with a rounded opaque background. Native
masks are cleared to rectangular bounds while maximized/full screen. Native
window state/size changes invalidate the mask cache. On Windows, a subclass
of the app's caption-styled native windows gives non-maximized client areas
the whole window rectangle. This bypasses egui-winit's one-pixel shadow
strip; maximized bounds and other messages still go through winit. Native
compact popup windows do not need this subclass.

`theme::console_menu` anchors dropdown outer frames to the toolbar segments
with a four-point seam and six-point corners. Menu rows share padding and
blue selection colors, including inherited submenus. Blank remote screen
uses a selected button, so its text aligns with the other Tools actions.

Incoming chat uses a separate native viewport with `theme::chat_body` rails
around its content. The shared chat UI fills a bounded scrolling log with
framed messages, leaving space for the composer at the bottom. Service-chat
messages still wait for the service echo; unsuccessful sends retain the
input. Closing that viewport only closes chat, not the host session.


### Support tools and device binding (0.21.0)

Three appended protocol-6 request variants add WakeOnLan, NetworkDiagnostics
and SupportStatus, plus an appended diagnostic reply. Host file-stream policy
enforces existing network/control permissions and a new opt-in wake setting.
Requests have deadlines; scans/diagnostics share a session semaphore, DNS UDP
replies are bounded and matched to the request, and closing a request cancels
pending async work. Wake targets are adapter-derived subnet broadcasts, with
strict unicast MAC validation and a host-wide two-second throttle. A loopback
UDP test checks all three exact packets without waking a real machine.

Scanner-created TCP tunnels preflight the target using the existing host tunnel
policy, bind locally to loopback, and live with the session's scanner state.
They survive closing the scanner UI and close with interruption/disconnection.
The UI only constructs numeric loopback HTTP/HTTPS URLs; scanned names never
become executable commands. The support report copies an allowlist of inventory,
network and viewer statistics with explicit notes. Local exports use unique
private temporary directories retained only on success, with optional PNG
conversion off the UI thread. No settings/credential object or raw log is
serialized into a report.

Host status emits an in-memory session event, bridged to full/compact Windows
apps through an optional snapshot field on the authenticated local pipe. The
full app registers a deferred status viewport independently of chat, with a
local disconnect action. Client events and pipe updates request root paint even
while hidden; otherwise an occluded host can defer the notification until click.
CLI hosts record only a generic status event, not the potentially sensitive text.

Store::identity reads firmware evidence once per process. Windows uses the
bounded RawSMBIOSData API ([Microsoft documentation](https://learn.microsoft.com/en-us/windows/win32/api/sysinfoapi/nf-sysinfoapi-getsystemfirmwaretable));
SMBIOS 2.6+ UUID bytes are normalized to canonical order. Linux/macOS use their
firmware UUID and serial sources. Linux also records permanent built-in PCI
network-adapter evidence for a fallback when firmware is unreadable; virtual,
randomized, user-assigned and removable USB addresses are excluded. Learning
the fallback preserves an existing identity. Firmware comparisons take priority;
adapter additions/removals preserve identity while a known adapter remains.
Only context-separated hashes are persisted
in device-binding.json. An exclusive OS file lock serializes binding/identity
updates across processes. UUID comparison takes priority; serial and then
Linux adapter evidence provide fallbacks.
A proven change creates a fresh random key, clears cached/public IDs and saves
the new binding after configuration cleanup. Missing evidence and damaged or
unknown binding metadata never silently replace the key. Client startup binds
before loading settings so stale cached IDs cannot be republished. Viewer
network endpoints remain ephemeral even though their persistent profiles are
checked. Windows installation retains an existing machine key instead of
copying an independently rekeyed user profile over it. First installation still
adopts the user's key and establishes a machine binding. Service registration
and unattended settings are preserved; actual cloned Windows hardware remains
a runtime confirmation task.
