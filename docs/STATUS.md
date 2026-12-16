# Project status

*Updated 2026-12-15, at **0.44.1** (build 262, published 2026-12-15).
Releases: [GitHub](https://github.com/Psychronic-Games/Slipstream-Remote/releases);
changes: [CHANGELOG.md](../CHANGELOG.md).*

## Where things stand

Slipstream Remote is **in production use** on several Linux and Windows
systems, through the free **Slipstream Public** station and a
self-hosted one, and works well day to day. Both of the project's stations run
current releases: `public.slipstreamremote.com` (keyless, default for raw
downloads) and a private station. The main features (sessions, files,
clipboard, sound, chat, support tools, meetings, technician accounts, remote
management, Subspace Relay, the Windows and Linux services, the Android
viewer/host, signed self-updates) are implemented and covered by automated
end-to-end tests: 291 workspace tests, station PHP/Node regressions, Wine
checks for the Windows build, native UI audits and slow-link sweeps
(`scripts/test-slow-link.py`). CI builds and tests every push on Linux,
Windows and macOS, with rustfmt and strict Clippy on Linux.

Work now follows **usability and UI polish** found in daily use, and a code
audit after each few releases. As of November 8 the user has confirmed on
real machines the paths that were long listed as open: the Windows service
at UAC prompts and the login screen, privacy mode, NVENC on Windows,
Windows 8.x, copying files in Explorer/Dolphin, sound between machines,
chat-only links, meeting recording, Android phones, sharing and control from
a Mac, the X11 host, Wayland unattended access after a reboot and
remote-management restarts; Subspace Relay on several phones followed on
November 15, and the Linux service's desktop handover the same day.
Wake-on-LAN through a gateway and management controllers (BMC/vPro
consoles, Redfish) haven't been tried on real hardware yet. See
[Next steps](#next-steps).

**0.39.0** came from the third code audit
([AUDIT-2026-11-19.md](AUDIT-2026-11-19.md)), aimed at slow connections and
performance, measured with emulated links (delay, loss, bandwidth):

- **Slow, lossy links:** scrolling text at 0.6–2 Mbit/s with long round
  trips ran at 2–7 fps and the session kept dropping; it now runs at
  25–43 fps without drops. The health check is answered ahead of video,
  automatic bitrate measures the link from QUIC's own round trip (floor
  150 kbit/s, a low start, reacting to 60 ms of queueing), and encoding
  switches to OpenH264's screen-content mode while the link is slow.
- **One-time-password links reconnect** after a network cut (the old code
  works once more, for 150 s, for that viewer).
- **Sound** after unmuting, silence not sent, an adaptive jitter cushion.
- **Big copies** no longer freeze input; file summaries run in the
  background.
- **Smoother everywhere:** remote screens redraw as frames arrive (the
  console at up to 60 fps), decoded frames reuse their buffers, DXGI reads
  a picture only when it's sent, a hidden or minimized viewer pauses its
  stream.
- **X11 hosts** follow screen resizes; held keys are released after 5 s of
  silence; folders sent again skip finished files; port forwards reopen
  after a reconnect.
- **UI:** the Android password keyboard opens, device buttons wrap on
  phones, dialog chrome in one colour with a red Close, tidier Config →
  Stations and Start a meeting forms, station sign-in and download pages.
- **Stations:** atomic saves for account/device/station files, a forged
  `X-Forwarded-Proto` can't force HTTPS, the data folder is remembered,
  `base_url` for proxies, the relay restarted from heartbeats, backed-off
  self-update retries, per-account sign-in limits.

The user is testing 0.39.x on real machines; findings from that come first.
The first, on December 3: every link between two networks was relayed
(direct only on one LAN), which felt sluggish even after 0.39.1. No station
ran the address-discovery service iroh needs for hole punching. **0.40.0**
adds it to `slipstream-server` (UDP 7842) with the apps' side, checked
between two emulated routers (`scripts/test-nat-direct.py`: DIRECT with it,
RELAY without). Confirmed by the user the same day: a link to a server
deep inside a clinic's network went DIRECT at 30 ms. Motion was still
uneven; **0.40.1** adds a playout buffer on the viewer and an even frame
beat and fine timers on the host (the Windows host side is untried on real
Windows as yet).

**0.41.0** (December 4) takes the pointer out of the picture: it trailed
the hand by a round trip plus encoding however smooth the video was. X11
and Windows hosts report it separately and the viewer draws it at once
(checked between a real X11 host and the viewer window, and the Windows
pointer code under Wine; real Windows hosts and phones are next). Hosts
sharing through Wayland's portal, Macs, Android and the Linux service still
show it in the video. The same release brings station themes and a phone
zoom limit that follows the remote screen's size. **0.42.x** themes the app
too (0.42.0 froze sessions at their first picture; 0.42.1 fixed it the same
day), and the user found sessions "smoother than ever" after it.

**0.43.0** (December 9) comes from the user's daily use:

- **Copy over there, paste here, at any size (Linux viewers).** Files
  copied on the remote computer are offered on this computer's clipboard
  through a small FUSE folder (`clipfs.rs`) and fetched only as a paste
  reads them, straight to where they're pasted, with a progress bar in
  the session window. The user's report was that Ctrl+C there and Ctrl+V
  on the Linux desktop did nothing; that couldn't be reproduced (the old
  up-front fetch worked on the user's KDE Wayland session end to end), and
  this replaces it on Linux. Tested on KDE Wayland with KIO's copy (what
  Dolphin uses) and `cp`: small files, 300–400 MB and nested folders
  byte-identical, a second paste, a paste after the link ended (fails at
  once), nothing left mounted. Windows and Mac viewers still fetch up to
  64 MB up front; Windows virtual files would be the next step.
- **Windows setup at first start.** A station setting has its Windows apps
  install the service when first opened (one Windows prompt, "Setup
  finished"); the service no longer needs an unattended password, since
  the one-time code reaches it through the signed-in user's app.
- **Under the Windows service, Files opens in the signed-in user's
  folders** (it opened SYSTEM's profile in System32), and files pasted
  onto the remote screen wait in a ProgramData folder opened to that user
  alone (they went to SYSTEM's temporary folder, which Explorer couldn't
  read). Recent links shows 20.

When 0.43.0 was published none of its Windows parts had run on real
Windows (built and linted for Windows only); the user tested it with
their own station. Their first finding: files copied in Explorer on a Windows computer with
the service never reached the viewer (text did), though the same 0.43.0
host passed under Wine. Explorer renders its copied files on request and,
it seems, not for the service's SYSTEM host. **0.43.1** reads them as the
signed-in user (`desktop_shell::clipboard_files`, through PowerShell's
`Clipboard.GetFileDropList`, once per clipboard change); to confirm on that
laptop. With 0.43.1 the copy still didn't arrive: the driver had stayed on
the laptop's clipboard since the earlier attempts, so when the updated host
started it was its "starting" content, and copying the same file again
looked unchanged. But a file never copied before (an 8 GB ISO) didn't
arrive either, and the service logged no PowerShell error. **0.43.2**
counts a new Windows clipboard sequence number with files as a new copy
even when they're the same, reads the files by starting Slipstream itself
as the user (`--print-clipboard-files`, PowerShell as the fallback), and
logs each clipboard change, read and offer. Its log then showed the cause:
after a copy in Explorer, `IsClipboardFormatAvailable(CF_HDROP)` was false
for the SYSTEM host, so the reader was never asked. **0.43.3** asks the
user-side reader whenever a clipboard change isn't text the host can read
itself. **Confirmed by the user the same evening**: files copied on the
Windows laptop paste straight onto the Linux desktop. KDE places a pasted
item at the desktop's first free spot rather than at the pointer (KDE bug
470922), which Slipstream can't change.

**0.44.0** sends copied text over 1 MiB from host to viewer on a stream of
its own (`HostMsg::ClipboardTextReady`, `StreamOpen::ClipboardText`, for
viewers that set `HelloExtras::large_text`), up to 32 MiB, instead of
dropping it; covered by an end-to-end test.

## Recent releases

Each in full in the [changelog](../CHANGELOG.md).

- **0.44.1**: a chat message out of nowhere brings the chat window up in
  front (above other windows until clicked into), not just a flashing
  taskbar button; `slipstream connect --chat`.
- **0.44.0**: long copied text (over 1 MiB, up to 32 MiB) comes from the
  remote computer in the background, off the input stream.
- **0.43.3**: under the Windows service, any copy that isn't text is read
  as the signed-in user (SYSTEM doesn't see Explorer's files listed).
- **0.43.2**: under the Windows service, copied files read by Slipstream
  itself as the signed-in user; the same files copied again are sent
  again; the service logs clipboard changes, reads and offers.
- **0.43.1**: files copied in Explorer under the Windows service reach the
  viewer (read as the signed-in user).
- **0.43.0**: copy on the remote computer and paste anywhere on a Linux
  viewer at any size, fetched as pasted, with a progress bar; Windows apps
  finish setting up (the service) at first start when their station asks;
  the service without an unattended password; Files and pastes in the
  signed-in user's folders under the service; 20 recent links.
- **0.42.0**: themes in the app (Wasteland beside LCARS, chosen under
  Config → Theme or taken from the station, whose `hello` names its
  theme); station dropdown lists drawn in the page's look.
- **0.41.0**: the remote pointer drawn by the viewer, under its own mouse
  (Windows and X11 hosts send its shape and position apart from the
  picture); station themes (Wasteland beside LCARS, per station and per
  technician, `slipstream-server --theme`); phones zoom in until remote
  pixels are finger-sized.
- **0.40.1**: even frame pacing (viewer playout buffer; hosts keep an even
  beat, the frame-rate limit is exact, 1 ms timers on Windows).
- **0.40.0**: links between different networks connect directly (address
  discovery beside the relay, UDP 7842; stations and apps both need it).
- **0.39.1**: relayed links smoother (no Nagle on the relay's hops, no slow
  start after a pause).
- **0.39.0**: slow links, one-time-password reconnects, sound, smoother
  redraws, X11 resizes, station hardening, UI pass (above).
- **0.38.0**: a computer's screens each in a tab of their own (drag one
  out to put it on another monitor); a trackpad mode and typing with a key
  bar on phones; NVIDIA encoding sharper and lighter on text.
- **0.37.0**: with the Linux service installed, a signed-in desktop is
  shared through its own screen sharing (any graphics card, clipboard,
  sound) and the service takes over at the lock and login screens; clearer
  errors where the service can't read the screen (VMware needs Linux 6.11).
- **0.36.0**: the Linux service (the login screen and locked sessions,
  through the graphics card's own picture and kernel input devices;
  [issue 20](issues/20-linux-service.md)); recent links connect with a
  saved password; the station's Groups and Technicians pages as LCARS
  tables with sorting headers.
- **0.35.0**: Windows starts whatever the graphics drivers do (each tried
  in a separate process, restart on the next option), System information
  says how the window is drawn; station device filters, bulk actions, CSV
  export and a fleet summary.
- **0.34.x**: **Subspace Relay**, a computer online through an Android
  phone's mobile data ([issue 19](issues/19-subspace-relay.md)); chat-only
  links open the screen only when asked to view; the Android app installs
  its own updates; stations redirect HTTP to HTTPS once HTTPS works (HSTS
  optional).
- **0.33.x**: chat-only links and Subspace chat tabs, remote management
  (restarts, Wake-on-LAN through a gateway, BMC/vPro consoles, Redfish),
  Windows 7 SP1/8.x in the one Windows build, about 40 fixes from the
  second audit ([AUDIT-2026-11-05.md](AUDIT-2026-11-05.md)). Stations need
  0.33 to save remote management settings.
- **0.32.x**: full station System information reports, motherboard
  identification, named web administrator accounts, searchable pickers,
  multiple group memberships, readable relay activity; batched presence and
  per-device heartbeat budgets.
- **0.31**: private station enrollment, hardware/serial summaries,
  station-side name/group editing, batch technician assignment and personal
  credentials for shared devices.
- **0.30**: meeting recording (MP4/MKV), colour reactions, the macOS app
  built on GitHub's Macs, `slipstream://` links on Macs and **Link to my
  organisation** on Bridge.
- **0.29**: VA-API encoding (AMD and Intel on Linux), an opt-in Media
  Foundation encoder for Windows; meeting tabs, speaker/gallery layouts,
  chat reactions and the *Incoming transmission* call.
- **0.28**: NVIDIA hardware encoding (NVENC); Balanced and Quality run at
  the chosen maximum frame rate (up to 144 fps).
- **0.27**: scam protection (one-time-password links on Slipstream Public
  wait for **Allow**); stations update themselves from signed GitHub releases.

## What's verified

| Area | Status |
|---|---|
| Windows 11 → Linux (KDE Wayland) control, 3 monitors | ✅ tested by hand |
| Linux → Windows 11 control | ✅ tested by hand (pointer fix in 0.5.0 still to be confirmed on the laptop) |
| Station on Virtualmin: setup, checks, provisioned downloads, relay through Apache | ✅ live |
| Relay-only session through the station | ✅ |
| Wrong clock (a month behind, a year ahead) | ✅ against the live station |
| Self-update: offer, download, checksum, swap, restart; tampered file rejected | ✅ |
| Signed updates (release key, unsigned/foreign builds refused) | ✅ signature tests and deployed manifest/HTTPS download verification |
| Parallel password guessing held to the lockout | ✅ end-to-end test |
| Station on the server's PHP 8.4 with its standard extensions, including sodium: setup, sign-in, settings, download password, devices, key renewal, update offer | ✅ against a local copy; all PHP lint-clean |
| Signed update installs; tampered, unsigned and foreign manifests and a swapped binary are refused | ✅ against a local station |
| Windows build under Wine: host at 1440p/60 fps, GUI | ✅ |
| Compact window (no usable GPU, e.g. Windows Server 2016): ID/password/status, being controlled | ✅ under Wine (forced); on real Server 2016 by the user |
| Graphics drivers that crash, hang or fail (Windows): probed in a separate process, restart on the next API down to the compact window | ✅ under Wine with imitated crashes, hangs, panics and errors at every step, and Wine's real Direct3D 12 shader failure. ⚠️ To confirm on the Intel integrated-graphics machines that showed it |
| Full window through the built-in software renderer (Mesa llvmpipe) | ✅ on real Windows Server 2016 (VMware VM), through the copy of the app beside Mesa (loading Mesa in-process found no adapter there). Idle CPU use cut by slower animations on llvmpipe (0.6.0); not re-measured |
| Linux → Windows Server 2016 VM over the internet | ✅ direct path, 20–50 ms round trip. Earlier measurements: DXGI capture 1.8 ms/frame, encoding 23 ms/frame, about 34 fps. Current camera-mode encoding needs remeasurement there; Speed/Low bandwidth can reduce moving-picture resolution, while Balanced/Quality preserve resolution. |
| File manager, chat, clipboard | ✅ end-to-end tests; real KDE clipboard; Windows host under Wine |
| Copy and paste files (both ways) | ✅ end-to-end test; pasted in Explorer and Dolphin between real machines (user, 2026-11-08) |
| Remote copy, pasted here as read (0.43, Linux viewers) | ✅ end-to-end test through the FUSE folder; on the user's KDE Wayland session with KIO and `cp` against an X11 test host: files, a 300–400 MB file and nested folders byte-identical, progress bar in the app window, second paste, paste after the link ended, unmounting. From a real Windows laptop under the service onto the user's Linux desktop since 0.43.3 (user, 2026-12-09) |
| Chat comes up in front (0.44.1) | ⚠️ the chat window still opens and draws for a first and a later message (X11 under Openbox, which keeps it in front either way, so it can't show the difference). Above-other-windows on Windows to try on the user's laptop; KDE Wayland may only flash it |
| Long copied text (0.44, host → viewer) | ✅ end-to-end test (1.8 MB with non-ASCII text arrives whole; short text unchanged); extras compatibility tests with older viewers. A 1.3 MB log copied in Notepad on the Windows laptop pasted on the Linux desktop (user, 2026-12-09) |
| Windows first-start setup, service without an unattended password, user folders and pastes into Windows under the service (0.43) | ⚠️ built and linted for Windows only; station setting covered by the admin suite. To try on real Windows. (Reading files copied in Explorer under the service, also 0.43, works on the user's laptop since 0.43.3) |
| Technician accounts, saved devices, several stations | ✅ against a local PHP station: sign-in (wrong password, unknown user), sealed passwords stored unreadable, live presence, connecting through another station with the saved password, admin-only shared list, password reset signing out and clearing secrets; GUI checked by screenshots. In production use on the private station since its October 29 deploy; issue 08's two-computer and revocation checklist isn't recorded item by item |
| Subspace Relay (0.34) | ✅ loopback QUIC unit tests and the real Linux tunnel between network namespaces (`scripts/test-relay-tunnel.sh`). Used on several real phones with computers online through them (user, 2026-11-15). Which computer systems were used isn't recorded ([issue 19](issues/19-subspace-relay.md)) |
| Remote management (restarts, wake, controllers) | ✅ end-to-end tests: Redfish power state, graceful restart with authentication and refusals against a local test controller through a real gateway link and port forward; the console forward; restarts refused without Control. Station storage, validation and older-app preservation in the account suite. Restarts (normal, Safe Mode with Networking, BIOS setup) confirmed on real machines (user, 2026-11-08). ⚠️ Wake-on-LAN through a gateway and real Supermicro, iDRAC, iLO or vPro controllers not yet tried ([issue 18](issues/18-remote-management.md)) |
| Chat-only links and Subspace chat tabs | ✅ end-to-end test: chat both ways with no picture or clipboard either way, the host's viewing event only after Connect, then video. Bridge layout checked in native screenshots at 1680 and 1000 px. Used between real machines (user, 2026-11-08) |
| Private station automatic enrollment and hardware summaries | ✅ isolated PHP API/admin checks: default names/Ungrouped, preserved edits and removals, legacy shared-list migration, signed metadata, admin access and public exclusion; batch technician assignment before sign-in and while offline, partial failures and retained credentials verified. Rust registration/authentication suites pass. Native Windows/macOS hardware summaries still need verification |
| Scanner HTTP/HTTPS actions | ✅ Linux GUI to host launcher; exact URLs, failure reporting and host permission/target checks. Windows service launch needs real-VM confirmation |
| System information window (live) | ✅ end-to-end test; Linux and Windows (under Wine) collectors checked by hand; macOS type-checks only |
| Port forwarding | ✅ end-to-end test (echo through the tunnel, unreachable target, refused when not allowed) |
| Privacy mode | ✅ on a real Windows 10 2004+/11 machine (user, 2026-11-08); capture exclusion doesn't exist under Wine |
| Windows service | ✅ installs, reinstalls over an older one, starts without the administrator prompt, and hosts under the app's ID (real Server 2016 from 0.6.0). UAC prompts, the login screen and Ctrl+Alt+Del work through it on real Windows (user, 2026-11-08). Once, after *Update*, the service ended up stopped for reasons not yet known; the app now restarts it and the readable service log records why it stops |
| Windows 7 SP1 / 8.x (the one Windows build) | ✅ 0.33.1 on a real Windows 7 machine (user, 2026-11-05) and on Windows 8.x (user, 2026-11-08); imports checked at build time by `scripts/check-windows-imports.py` |
| Sound between two machines | ✅ end-to-end test with a test tone; heard on real speakers between machines (user, 2026-11-08) |
| Wayland unattended access after a reboot | ✅ portal restore token survives a reboot without a new prompt (user, 2026-11-08); other desktops' portals may differ |
| Portable Linux binary (glibc 2.31, no PipeWire link) | ⚠️ needs only libc, libm, libpthread and libdl (glibc symbols ≤ 2.30); the Debian server that failed before hasn't re-tried it |
| Host chat as its own window (KDE Wayland) | ✅ |
| Windows pointer drawing | ✅ unit tests under Wine; on the Server 2016 VM, which has no mouse, the arrow is drawn when Windows hides the pointer (0.6.0, to confirm) |
| Adaptive resolution and idle sharpening | ✅ pipeline test with a simulated slow encoder (shrinks to fit 60 fps, full-size frame once still) and a local session at 30 ms a simulated frame |
| Host pace in the viewer (stats tooltip, 30 s log line) | ✅ local sessions and the live Server 2016 VM |
| X11 host | ✅ hosting from a real X11 session (user, 2026-11-08). Following a screen resize mid-session (0.39) tested by resizing an Xvfb screen |
| macOS | ✅ universal app (Apple Silicon and Intel) built by `.github/workflows/macos.yml` and served by both stations since 0.30; sharing the screen and being controlled work on a real Mac (user, 2026-11-08) |
| Hardware encoding | ✅ NVENC on Linux (RTX 5070: 1.4 ms a 1080p frame) and VA-API on AMD (radeonsi: 4.5 ms), both decoded and checked by `slipstream encode-test`; NVENC on real Windows (user, 2026-11-08). ⚠️ Media Foundation only tested against Wine's software encoder, so it stays opt-in (`SLIPSTREAM_HWENC=mf`) |
| Meeting recording | ✅ native UI audit records MP4 and MKV, which ffprobe reads (H.264 and Opus frames); saved through the desktop's real save dialog (user, 2026-11-08) |
| Android viewer and host | ✅ Android 16 emulator: persistent ID, consent/foreground capture, PC control, rotation and revocation tested; works on a real phone (user, 2026-11-08). Software host encoding; audio/clipboard/files pending. |
| Setup codes and download-origin linking | ✅ against a local station (origin attribute on Linux, `slipstream://` handed to a running app, bad codes and rate limit) |
| Linux service (0.36) | ✅ unit tests for pixel copying, formats and bounds, ioctl numbers against the kernel's, pointer mapping; display listing on real AMD and NVIDIA cards; the virtual keyboard and pointer created and used on a real kernel. ⚠️ Works on Debian 13 VMware VMs; Debian 12's kernel (6.1) doesn't hand out VMware's framebuffer (`ENODEV`), which left one VM unreachable after installing. Since 0.37 a signed-in desktop hosts in the service's place (screen on any card, clipboard, sound): the handover, sessions through it, and lock/unlock and logout with a link open work on real machines (user, 2026-11-15) ([issue 20](issues/20-linux-service.md)) |
| Several screens at once, as tabs (0.38) | ✅ end-to-end test: two screens streaming together into separate pictures, pointer input reaching the screen it's for, typed text, a hidden screen pausing and resuming; protocol compatibility both ways with older apps (unit tests). The GUI with a two-screen test host under Xvfb: a tab per screen, the Screens tick boxes, a screen popped out into its own window while the other stays in the console, both live. Real multi-monitor computers next |
| Phone trackpad, touch and keyboard (0.38) | ✅ gesture unit tests (trackpad slide/tap/drag, two-finger tap and scroll, pinches starting on the black bars, the view following the pointer); the phone session bar, Console menu and key bar rendered at phone width; Android build and Clippy. Next on real phones |
| Slow, lossy links (0.39) | ✅ `scripts/test-slow-link.py` (netem in a private network namespace, a scrolling page of text): 25 fps at 600 kbit/s, 250 ms, 1% loss; 28 fps at 1 Mbit/s, 200 ms, 2%; 43 fps at 2 Mbit/s, 80 ms, 0.5%; no dropped sessions; LAN unchanged at 60. Software, NVENC and VA-API runs. Rate-control, frame-window and in-place bitrate unit tests |
| Relayed links (0.39.1) | ✅ `scripts/test-slow-link.py --relay --bursts` through `slipstream-server`'s relay: a 120 ms link from 22 to 57 fps (first second of a scroll 55), the relay's own added round trip (37 ms on one machine) gone; with 10 Mbit/s 52 fps, with 3 Mbit/s and 0.5% loss 51. Direct links unchanged or better (120 ms: 50 to 56 fps); slow lossy links the same over repeated runs. Not yet measured through Apache on a live station |
| One-time-password reconnect (0.39) | ✅ end-to-end test (and a check that it fails without the fix): an interrupted viewer reconnects with the old code once, within 150 s, without a second approval |
| NVIDIA encoding quality range (0.38) | ✅ measured on an RTX 5070 against a page of text at 720p60: still or typing 0.7 Mbit/s at 42 dB PSNR (was 3.6 Mbit/s at 27 dB), scrolling 3.1 Mbit/s at 39 dB (was 3.7 at 24); at a 1.2 Mbit/s budget 0.7 and 1.9 Mbit/s. VA-API on AMD measured too and left as it was (44 dB at 1.1 Mbit/s still) |

## Known gaps and limits

- **Audit open items:** the
  [2026-11-05 audit](AUDIT-2026-11-05.md#open) lists findings that need design
  work or real hardware. The largest is that saved passwords are sealed with
  a key derived from the sign-in password, which the station sees at sign-in.
  (The Windows service's unrestricted SYSTEM file access is by design.) The
  [2026-11-19 audit](AUDIT-2026-11-19.md#open) leaves two: the first
  picture on a slow link waits for a whole keyframe, and a large single file
  restarts from the beginning.
- **Slow links:** the first picture waits for a whole keyframe (about
  170 KB at 720p: 3–5 s at 600 kbit/s). Left as it is by choice; starting
  at a lower resolution showed something sooner but then stayed blurry or
  stalled again. Revisit with a codec that has intra refresh.
- **Windows 7 SP1 / 8.x:** the one Windows build links YY-Thunks, so it
  imports nothing Windows 7 lacks (checked at build time by
  `scripts/check-windows-imports.py`; see
  [BUILDING.md](BUILDING.md#older-windows-7-sp1-8x)). It works on real
  Windows 7 (0.33.1, 2026-11-05) and Windows 8.x (2026-11-08) machines.
  There it uses GDI capture and the OpenGL/software/compact window
  fallbacks, and has no privacy mode.
- **Meetings**: the organizer must stay connected; no host migration or
  adaptive meeting bitrate yet. Invitations/rooms
  last four hours. Android incoming calls require a running, reachable app.
  See [meeting scope](issues/17-group-meetings-and-show-me.md) for remaining work.
- **macOS**: the universal app is built on GitHub's Macs for each release
  (`scripts/fetch-macos.sh`); sharing and control work on a real Mac.
  Not notarised (Apple Developer Program not joined yet), so users choose
  *Open Anyway*, and permissions may need granting again after updates. Its
  capture may or may not show the pointer (`cursor_in_video` is false, so
  the viewer keeps its own pointer visible). `slipstream://` links reach the
  app on macOS through its own Apple Event handler (0.30); setup codes work
  too.
- **Windows elevation**: without the Slipstream service the app runs as
  the user, so it can't control UAC prompts, elevated windows or the login
  screen. The service does: UAC prompts, the login screen and Ctrl+Alt+Del
  work through it on real Windows.
- **Privacy mode** needs Windows 10 2004 or later on the remote side, and
  blocks the local keyboard and mouse only under the service (Windows
  allows `BlockInput` only to elevated programs).
- **Windows signing**: the release workflow includes a conditional SignPath
  step. Repository publication, application/acceptance and signing credentials
  remain pending. The published .exe is not Authenticode-signed and may
  trigger SmartScreen warnings; desktop update signatures are already active.
- **Hardware encoding** (issue 06): NVENC (Windows and Linux) and VA-API
  (AMD and Intel on Linux) are used automatically; Media Foundation (Intel
  and AMD on Windows) is opt-in until proven on real hardware, and Macs and
  Android have none yet. Other computers encode with OpenH264 on the
  processor (SIMD; builds need `nasm`), where slow processors drop
  resolution while the picture moves. Decoding is OpenH264 everywhere.
- **Windows capture** uses its own DXGI duplication since 0.7.1, released
  by each session (xcap's recorder blocked later sessions). Since 0.39 the
  picture stays on the graphics card until a frame is sent, then is read
  once, BGRA straight into the encoder's buffer. Not yet measured at 1440p
  and 4K on real hardware (issue 15).
- **Sound**: Windows and Linux hosts share it; Mac hosts can't yet
  (ScreenCaptureKit audio).
- **Desktop/station ARM builds**: Linux and Windows apps and the station relay
  are currently distributed for x86_64 only. Android releases are arm64;
  the macOS app is universal (Apple Silicon and Intel).
- **Wayland unattended access**: depends on the portal's restore token
  surviving. It survives a reboot on the user's machines; other desktops'
  portals may still ask again.
- **File transfer**: a folder sent again skips files already there at the
  same size (0.39), but an interrupted large file starts again from the
  beginning ([issue 12](issues/12-resumable-transfers.md)).
- **Copying large text**: from the remote computer, text over 1 MiB comes
  on its own stream since 0.44 (up to 32 MiB; both ends 0.44). The other
  way, text pasted onto the remote screen still goes along with input, up
  to 8 MiB; moving that to a stream needs the paste keystroke held until
  the text is there.
- **Copying files from the remote computer**: fetched as pasted, at any
  size, only on Linux viewers with FUSE; the link must stay open until the
  paste finishes. Windows and Mac viewers fetch copies of up to 64 MB or
  500 files up front (Windows could offer virtual files, as Remote Desktop
  does).
- **CI** (`.github/workflows/ci.yml`) builds and tests on Linux, Windows and
  macOS for every push; green on all three since October 23, 2026. rustfmt
  and strict Clippy run on Linux (since 0.39); Clippy on the Windows and
  macOS runners is still to add (issue 02).
- **Link approval** needs a window that can ask: headless `slipstream host`
  machines and the Windows login screen decline one-time-password links on
  Slipstream Public. Use the unattended password there. Android shows the
  prompt only while the app is open.

## Next steps

Each step has an issue with tasks and pointers into the code in
[issues/](issues/README.md).

0. **Findings from testing 0.43–0.44** on real machines (copying files
   and long text from the Windows laptop onto the Linux desktop is
   confirmed; still to try on real Windows: the first-start setup, a
   service without an unattended password, Files in the user's folders
   and Ctrl+V of files into Windows under the service), then **usability
   polish from production use** (ongoing). Then perhaps
   pasting remote copies on Windows viewers as they're read (virtual
   files), long text pasted onto the remote screen on a stream of its own
   too, and the pointer apart from the video for Wayland hosts. **Dragging
   files out of the session window** onto the local desktop (so they land
   where dropped; KDE puts a Ctrl+V paste at its first free spot) is on
   hold at the user's choice (2026-12-09). Looked feasible: on a Wayland
   viewer, start the drag on winit's own connection
   (`wayland-backend` `from_foreign_display`, sctk's data device, a
   pointer of our own for the press serial) with `clipfs` paths; on a
   Windows host, ask Explorer as the signed-in user for the selection in
   the window where the drag began, and press Escape there to cancel the
   remote drag. Every step needs a real mouse to test.
1. **Saved-password vault** (audit, high; on hold while the design is
   considered): derive separate sign-in and vault keys on the client so the
   station never sees what opens saved passwords; needs a station/app
   migration, best done before 1.0.
2. **Remote management on real hardware** (issue 18): Wake-on-LAN through a
   gateway, and Supermicro/iDRAC/iLO/vPro consoles and Redfish power.
3. **Code signing** (issue 05): apply to SignPath now that the repository is
   public; Apple notarisation once the Developer Program is joined.
4. **Hardware encoding** (issue 06): `slipstream encode-test` on AMD/Intel
   Windows machines to turn Media Foundation on by default; then VideoToolbox
   on Macs.
5. **Meetings robustness** (issue 17 and the audit's meeting items).
6. **Resumable transfers** (issue 12): large single files from an offset.
7. Android host audio/clipboard/files (issue 09), sound from Mac hosts
   (issue 07).

## Picking the work back up

- Build and test: [BUILDING.md](BUILDING.md), including the release checklist
  (build, publish to GitHub; stations then update themselves).
- How it fits together: [ARCHITECTURE.md](ARCHITECTURE.md).
- User-facing behaviour: [GETTING-STARTED.md](GETTING-STARTED.md) and
  [STATION-SETUP.md](STATION-SETUP.md).
- Audit findings and limits: [AUDIT-2026-10-18.md](AUDIT-2026-10-18.md),
  [AUDIT-2026-11-05.md](AUDIT-2026-11-05.md) and
  [AUDIT-2026-11-19.md](AUDIT-2026-11-19.md) (slow links and performance;
  with open items).
