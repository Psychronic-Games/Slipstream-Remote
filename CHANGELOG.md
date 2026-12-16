# Changelog

Versions follow [semantic versioning](https://semver.org). Until 1.0, a
minor release (0.6 → 0.7) brings new features and a patch release
(0.6.0 → 0.6.1) only fixes. 1.0.0 is the feature-complete, stable
release. After it, the major number goes up for changes that don't work
with older apps or stations. Every station build is a release.
`scripts/release-version.sh` raises the version and files the
"Unreleased" entries under it.

Build numbers are the git commit count. They order builds for updates and
show in small print: `0.6.0 (build N · commit)`.

## Unreleased

## 0.44.1 — 2026-12-15

- **A chat message comes up in front.** Written to from the other side out
  of nowhere, the person at a computer only saw Slipstream flashing in the
  taskbar: Windows doesn't let a program in the background bring its window
  forward. The chat window now comes up above their other windows (and out
  of the taskbar if it was minimized), on Windows, Linux and Macs, under
  the Windows service too, and goes back to an ordinary window once they
  click into it. KDE on Wayland may still only flash it.
- `slipstream connect <ID> --chat "…"` sends a chat message once connected.

## 0.44.0 — 2026-12-09

- **Copy long text over there, paste it here.** Text copied on the remote
  computer over 1 MB (a long log in Notepad, say) was left behind, because
  it would have held up the mouse and the picture while it came over. It
  now comes over by itself in the background, up to 32 MB, and is ready
  to paste with a note in the session window. Needs this version on both
  computers; with an older one either side, it stays as before.

## 0.43.3 — 2026-12-09

- **Files copied on a Windows computer with the service, found at last.**
  0.43.2's log showed why nothing arrived: to the service, Windows lists
  no files on the clipboard at all after a copy in Explorer, so it never
  asked for them. It now asks Slipstream running as the signed-in user
  whenever a copy isn't text. Only that computer needs this version.

## 0.43.2 — 2026-12-09

- **Copying the same files again on a Windows computer counts.** Files
  already on its clipboard when the link started (copied earlier, or before
  an update restarted Slipstream) didn't come through when copied again,
  because they looked unchanged. Every new Ctrl+C (or *Copy*) of files is
  now sent, the same ones included.
- **Files copied on a Windows computer with the service, second try.**
  0.43.1 asked PowerShell, as the signed-in user, which files were copied,
  and they still didn't come through. The service now starts Slipstream
  itself as that user to read them (the same clipboard reading as an app
  hosting without the service), with PowerShell as the fallback.
- The Windows service's log notes each clipboard change (and whether it
  holds files), each read of copied files and what it found, and each copy
  offered to the viewing computer, so a copy that doesn't arrive shows
  where it stopped.

## 0.43.1 — 2026-12-09

- **Files copied on a Windows computer with the service come through.**
  Copied in Explorer (Ctrl+C or *Copy*), they never reached your computer,
  so Ctrl+V there pasted whatever text was on your clipboard before (on a
  Linux desktop, a "Paste Clipboard Content" box). Copied text was fine.
  The service sees the screen as Windows' own system account, and Explorer
  doesn't hand its copied files to that account; the service now asks as
  the signed-in user. Only that computer needs this version.

## 0.43.0 — 2026-12-09

- **Copy files over there, paste them anywhere here, at any size (Linux).**
  Ctrl+C on the remote computer, then Ctrl+V on your desktop, in Dolphin
  or any file manager: the files come over as they're pasted, straight to
  where you pasted them. Nothing moves on the copy alone, so copying a big
  folder within the remote computer costs nothing, and the 64 MB limit on
  copying through the clipboard is gone.
  - The session window shows the paste with a progress bar and its
    percentage. Pasting your files onto the remote screen (Ctrl+V there)
    shows the same bar.
  - Pasting them back into the same remote computer is just its own paste.
  - The link has to stay open until the paste is done.
  - Needs FUSE (standard on desktop Linux). Without it, and on Windows and
    Mac viewers, small copies are fetched up front as before.
- **Windows apps can finish setting up on their own.** A new station
  setting (**Settings → Finish setting up Windows apps when they're first
  opened**) has its Windows apps install the Slipstream service the first
  time they're opened: the person answers Windows' permission prompt once,
  and the app says *Setup finished*. Technicians can then reach
  administrator prompts and the sign-in screen. Needs this version of the
  station too.
- **The Windows service no longer needs an unattended password.** While
  someone is signed in, links with the one-time code go through it. To
  reach the sign-in screen after a restart, set an unattended password
  later and press **Apply settings** (whose Windows prompt you can now
  answer yourself through the service).
- **Files opens in the user's own folders on a Windows computer with the
  service.** It opened in `C:\Windows\System32\config\systemprofile`
  (the service's own profile), and Home, Desktop, Documents, Downloads and
  Pictures in the side panel were the service's too. They're now the
  signed-in user's, OneDrive-redirected folders included; at the login
  screen, with nobody signed in, Files opens in `C:\Users`. Files sent
  without a destination land on that user's Desktop.
- **Files pasted into a Windows computer with the service can be pasted
  there.** Copied on your computer and pasted with Ctrl+V in the session,
  they went to the service's own temporary folder, which Explorer can't
  read. They now wait in the service's folder under `ProgramData`, opened
  to the signed-in user alone.
- **Recent links shows the last 20**, not 12.

## 0.42.2 — 2026-12-04

- **The frame rate shown is the one you see.** The counter gave the
  pictures received in the last second. A computer sends a picture only
  when its screen changes, and since 0.41 not for the pointer either, so
  a smooth link read "4 FPS" whenever little was happening. It now shows
  the frame rate while the picture moves (a half second of scrolling at
  60 reads 60, not 30), and **STILL** when nothing is changing. The
  tooltip gives both figures.

## 0.42.1 — 2026-12-04

- **0.42.0 froze every link at "Awaiting signal".** The moment the first
  picture of a remote screen arrived, the window locked up for good, in
  either theme: the step that keeps Wasteland's scanlines off a remote
  screen waited on a lock it was itself holding. Fixed, and checked with a
  real session in both themes. Only the viewing app needs this version;
  0.41.0 and earlier weren't affected.

## 0.42.0 — 2026-12-04

- **Themes in the app.** The app can wear the stations' **Wasteland**
  theme: green phosphor, terminal lettering (VT323 and Share Tech Mono),
  square corners, amber warnings and faint scanlines (never over a remote
  screen). LCARS stays the default.
  - **Config → Theme** chooses: *Station's*, *LCARS* or *Wasteland*. It
    takes effect at once, in every window.
  - Left on *Station's*, the app follows the theme its station's pages
    use (**Settings → Theme** in the station's admin console), so a firm's
    apps match its download page. Needs this version of the station too.
  - The compact window that old Windows graphics fall back to keeps its
    one look.
- **Station dropdowns in the console's own look.** Opened, the theme and
  other dropdowns on a station's pages showed the browser's stock list
  (white or grey, a blue highlight). The list is now drawn like the rest
  of the page in both themes, in Chrome, Edge and other Chromium browsers;
  browsers that can't yet (Firefox, Safari) show their own list, dark.

## 0.41.0 — 2026-12-04

- **The pointer moves with your hand.** The remote computer's pointer was
  part of its picture, so it reached you a round trip late, after encoding
  and decoding: on a 60 ms link it trailed your hand by a tenth of a second
  however smooth the video. Windows and Linux (X11) computers now send
  their pointer's shape and position apart from the picture, and it's drawn
  on your side, under your own mouse, the moment you move it (arrow, text
  beam, resize arrows and all, at the size they have over there).
  - If someone at the other computer moves the mouse, their pointer shows
    too, a little fainter, where they have it; while you only watch, it's
    the only one.
  - Moving the pointer over a still screen no longer sends video at all.
  - Phones: the trackpad's pointer takes the remote pointer's shape.
  - Needs this version on both computers. Computers sharing through
    Wayland's screen sharing, Macs, phones and the Linux service at the
    login screen show their pointer as before, as do older apps.
- **Themes for stations.** A station's pages (the download page and the
  admin console) can look like something other than a starship: the first
  new theme is **Wasteland**, a green phosphor terminal with scanlines,
  amber warnings and bracketed keys. LCARS stays the default.
  - **Settings → Theme** sets it for the station; **Settings → My theme**
    lets each technician pick their own for the console, whatever the
    station uses.
  - A standalone `slipstream-server` takes `--theme wasteland` (or
    `SLIPSTREAM_THEME`) for its own status page.
  - Stations only for now: the apps keep their LCARS console.
- **Phones: zoom in as far as you need.** Zoom stopped at eight times the
  fitted picture, which on an upright phone showing a wide desktop was
  barely larger than filling the screen: icons stayed too small to tap. It
  now goes on until a pixel of the remote screen is three points here (a
  small icon becomes a full fingertip), however small the desktop starts.
  In trackpad mode the view follows the pointer as you slide it, as before.
- **Chat-only links from apps a version behind** stay chat-only when a
  newer option is added to the link's greeting (a newer computer read the
  older, shorter greeting as having no options at all).

## 0.40.1 — 2026-12-03

- **Even frame pacing.** Motion could speed up and slow down many times a
  second even at a full frame rate, and the pointer moved in fits and
  starts. Three causes, all fixed:
  - **The viewer showed each frame the moment it arrived.** Uneven arrivals
    (the network, or a computer that takes longer over some frames) went
    straight to the screen. Frames are now shown at the pace they were
    captured, held back by just enough to cover the recent unevenness: next
    to nothing on a steady link, at most 50 ms. Measured on a 30 ms link
    with 6 ms of jitter: frames arrive ±5 ms apart from even and are shown
    ±0.1 ms, 12 ms later; on a local network it adds about 1 ms. The stats
    tooltip says when and how much. Needs this version on both computers
    to cover uneven encoding as well as the network.
  - **The frame-rate limit let frames go up to 20% early**, so whatever
    woke the capture set the pace: gaps of 13 to 21 ms at "60 a second",
    and more than 60 frames in a busy second. Frames now leave on an even
    beat, and the maximum frame rate is the maximum.
  - **Windows hosts read the pointer on the system's coarse timer** (every
    15.6 ms, out of step with the frames). Waits are now accurate to a
    millisecond while a screen is shared.

## 0.40.0 — 2026-12-03

- **Links between different networks connect directly.** Until now a link
  was only direct when both computers were on the same network; between two
  homes or offices everything went through the station's relay (the stats
  said RELAY), with twice the distance to travel and uneven frame pacing.
  The cause: a computer behind a router never learned the address its
  router gives it on the internet, so the two had nothing to try. Stations
  now run an **address-discovery service** beside the relay (UDP port
  **7842**), apps learn their public address from it, and a link starts on
  the relay and moves to a direct path within a few seconds, without a
  pause. Checked with two emulated home routers
  (`scripts/test-nat-direct.py`): DIRECT with the service, RELAY without.
  The relay still carries links where a router or firewall lets nothing
  direct through.
  - **Station operators: open UDP port 7842** in the server's firewall, and
    update the station (this needs its new relay) and the apps. The admin
    page's checks show the port; `discovery_port` in `config.php` changes
    it or turns it off (0). A second station on the same machine takes the
    next free port and says so.
  - The service needs no certificate set up: it uses one of its own, which
    apps accept only by the fingerprint the station's directory gives them
    over HTTPS, and only for relay connections to that station.
- **Why a link is relayed.** The stats tooltip and the log say whether this
  computer knows its public address or the direct path simply didn't open.

## 0.39.1 — 2026-11-27

- **Links through a station's relay are much smoother.** The relay held
  back each small piece of the picture until the last was acknowledged
  (Nagle's algorithm on its own connections), which added up to 40 ms at
  each of two hops and made frames arrive in clumps. Rate control read
  those stalls as a congested link and kept the bitrate at its floor.
  Measured through a relay with a 120 ms round trip, scrolling text: 22
  frames a second before, 57 now; the extra round trip of about 60 ms is
  gone (on one machine a relayed link took 37 ms instead of 1). Needs the
  station's new relay; the apps are unchanged for this.
- **No slow start after a pause.** On a link with a long round trip, the
  first second of scrolling or moving a window after a still moment ran at
  as little as half the frame rate: the host sent only as much as had
  lately got through, which is little while nothing moves. It now goes by
  the bitrate the link has shown it carries. 120 ms round trip, first
  second of a scroll: 35 frames a second before, 46 now (55 through a
  relay); slow, lossy links are unchanged.

## 0.39.0 — 2026-11-19

- **Much better on slow, lossy connections.** On links of 0.6–2 Mbit/s with
  long round trips and some packet loss, scrolling a page of text ran at
  2–7 frames a second and the session dropped and reconnected every few
  seconds ("The remote host stopped responding"). It now runs at 25–43
  frames a second there, with no drops (measured with
  `scripts/test-slow-link.py`; fast links are unchanged):
  - The health check is answered ahead of the picture, and only counts as a
    hang if nothing at all arrives from the other computer.
  - Automatic bitrate measures the link properly: it backs off to what gets
    through (down to 150 kbit/s, not 500), reacts before lag builds up on a
    long link, starts low enough for a slow link's first picture, and keeps
    no more in flight than the link carries in about a round trip.
  - On a slow link, encoding switches to a mode that recognises scrolling
    (OpenH264's screen-content mode), even where a graphics card would
    encode, and back once the link proves fast.
- **A one-time-password link the network cut off reconnects by itself.**
  The code shown at the other end changed after every session, so the
  automatic reconnect failed as a wrong password. The interrupted viewer may
  now use the old code once more, for a couple of minutes. Needs this version
  on both sides.
- **Sound after unmuting.** Unmuting a link's sound (or a meeting
  microphone) after a while gave as long again of silence.
- **Big copies no longer freeze the mouse.** Copied text over 256 KiB goes to
  the other computer when it's pasted there (once), not on every copy, and
  over 8 MiB is refused instead of ending the link. Copying files on the
  computer being helped no longer stalls the link while a slow network
  drive is read.
- **Staying online:** a single failed heartbeat to the station is retried at
  once instead of after a long backoff, so devices don't flicker offline on
  a flaky connection.
- **Fixes:**
  - A link made while the window was minimized opens (it waited for the
    window to be restored), as do updates.
  - Clicking beside the *Establishing link* dialog no longer cancels it.
  - *Remember* in the password prompt saves the password only once it
    worked.
  - The device editor keeps what was typed when the station is still busy.
  - Cancelling an upload stops sending at once.
  - Files pasted from the other computer's clipboard are cleaned up after a
    day on the viewer too.
  - A meeting organizer's empty participant list can't crash the window.
  - Linux: the window no longer waits on `systemctl`.
  - Less work every frame on the Bridge; GDI capture and the frame pool
    reuse their buffers.
- **Smoother everywhere:**
  - The window redraws a remote screen as its frames arrive, instead of at
    the display's full rate on top of them (up to 144 times a second), and
    the console's animations at up to 60 fps.
  - Decoded pictures reuse their memory; Windows reads each captured
    picture once, and only for frames that are sent.
  - Automatic bitrate no longer costs a keyframe (a stall on a slow link)
    each time it climbs back; it doubles every second until it finds the
    link's limit.
  - Pointer moves held up by a slow link go as one, so the pointer jumps
    to where it is instead of replaying its path late.
  - A minimized or hidden viewer stops the picture being sent.
  - Graphics cards: one that failed is tried again later, and one whose
    pictures can't be decoded hands over to the processor. AMD and Intel
    (VA-API) frames stay small, like NVIDIA's.
- **Sound:** nothing is sent while the computer is silent, 64 kbit/s
  otherwise; no stale sound after a stall; fewer dropouts on a jittery link.
- **More fixes:**
  - Keys and buttons held when the link goes silent are let go within
    5 seconds, not half a minute.
  - Linux (X11): a screen that changes size (a virtual machine following
    its window, xrandr) is followed instead of ending the link.
  - Sending a folder again skips files already there; port forwards come
    back after a reconnect.
  - Files named like Windows devices (`con.txt`) get an underscore instead
    of failing a whole folder.
  - With several screens on view, one whose stream failed starts again.
  - A long file paste leaves the files on the remote clipboard rather than
    pressing Ctrl+V minutes later; pasted text is always there before the
    keystroke.
- **Stations:**
  - Stations remember their data folder, and never switch to an empty one.
  - `base_url` in `config.php` for proxies that serve HTTPS without telling
    the station; apps never move a station from HTTPS to HTTP.
  - Each server's certificate is checked against its own clock.
  - The relay is identified, not just found listening, and moves port if
    another program takes it.
  - The Devices tab no longer loads every device's full report.
  - A forged `X-Forwarded-Proto` header can no longer make an HTTP-only
    station redirect everything to HTTPS.
  - Account, device and station files are never replaced by a cut-off copy
    when the disk is full.
  - A relay the hosting provider stopped is restarted within a minute.
  - A failing self-update backs off instead of downloading again every two
    minutes.
  - App sign-in is also limited per account, from any address.
  - PHP warnings can't break the API's answers.

- **Android: the keyboard opens for passwords.** Tapping the password
  field in *Connect to …* (a saved device without a saved password, or a
  recent link) didn't bring up the keyboard, so there was no way to type
  it. The prompt asked for the field's focus again on every frame, which
  closed and reopened the keyboard each time; it now asks once.
- **Phones: a saved device's buttons wrap.** Connect, Chat, Meeting,
  Manage and Edit ran off the right edge of the screen (Edit couldn't be
  reached). They now continue on a second line when they don't fit; the
  same applies to other button rows that can be greyed out.
- **Dialogs: one colour, and a red Close.** The lower-left corner of
  dialogs such as *New link* and *Connect to …* was a darker shade with a
  lighter notch in it (a see-through colour overlapping itself). The frame
  is now one solid colour, and Close is red (peach on red dialogs) so it
  stands apart from the frame.
- **Config → Stations: a tidier sign-in.** Station, username and password
  are labelled rows like the rest of Config, sized for what goes in them,
  with *Sign in* underneath instead of off at the far right.
- **Meetings: Start a meeting matches the rest of the app.** Labelled
  rows, the console's own text fields, and the microphone and camera in
  rows of their own (a long device name is shortened, in full on hover).
- **Station pages:**
  - Admin sign-in is a compact card instead of a page-wide panel, and the
    note for stations upgraded from a single password reads as one.
  - Download page: the four apps in one row on wide screens, the
    visitor's own system first and marked *For this device*, and the
    opening instructions split per system. Android is no longer described
    as a preview that only controls computers.
  - System reports: the section cards line up.
  - Technicians → Station devices: every field the same width.

## 0.38.0 — 2026-11-18

- **Several remote screens, each in a tab of its own.** A computer with two
  monitors now opens as two tabs, a small monitor with the screen's number
  beside its name. Drag a screen's tab out (or **Pop out**) to put each
  remote screen on a monitor of yours, both live. **Screens ▾** has a tick
  box per screen: untick one, or close its tab, to leave it out. Only the
  screens on view stream; a tab out of sight pauses after a couple of
  seconds and picks up again when you look at it. Needs this version on
  both sides; with an older host the tabs show one screen at a time and
  offer to switch.
- **Phones: a trackpad for controlling computers.** Slide a finger to move
  a pointer of its own, tap to click where it is, tap then slide to drag,
  tap with two fingers or hold to right-click, two fingers to scroll.
  Zoomed in, the view follows the pointer and **FIT** shows the whole
  screen again. Pinching works anywhere: before, a pinch starting on the
  black bars around the picture (most of a phone held upright) did
  nothing. A button switches to direct touch, which now also scrolls with
  two fingers and right-clicks with a two-finger tap. A ring fills up
  under a held finger before it right-clicks.
- **Phones: typing on the remote computer.** The keyboard button opens the
  phone's keyboard, typing into the remote computer whatever its keyboard
  layout, with a bar of keys phones lack: Ctrl, Alt, Shift and Win for
  shortcuts, Esc, Tab, arrows, Delete, Home/End, Page Up/Down and F1–F12.
- **NVIDIA hardware encoding: sharper and lighter on screen content.** On
  text the NVIDIA encoder blurred the picture and still used the whole
  bitrate, every frame: a page of text took 3.6 Mbit/s at 27 dB. It now
  keeps to a range of quality, taking 0.7 Mbit/s for the same page at
  42 dB, and scrolling stays sharp (39 dB, was 24). Smaller frames also
  keep the frame rate steadier over slow links. On tight bandwidth it
  still gives way, so frames shrink as before.
- **Windows: no frames for an unchanged screen with GDI capture.** Where
  Windows can't duplicate the screen (some drivers, older systems), a
  screen that hasn't changed is no longer captured and sent again and
  again.
- **The Tools menu's entries lost their "…".**

## 0.37.1 — 2026-11-15

- **System information: values sit beside their labels.** One long label
  far down the list (a network adapter's name, say) pushed every value to
  the right edge, where model names and serial numbers wrapped over
  several lines. The label column is now at most two fifths of the
  window; longer labels wrap instead.
- **Tools menu: System information is first.**

## 0.37.0 — 2026-11-15

- **Linux service: your desktop is shared while you're signed in.** With
  the service installed, copy and paste didn't work, there was no sound,
  and on Intel, AMD and NVIDIA graphics cards (and VMware virtual machines
  on kernels before 6.11, such as Debian 12) there was no picture at all:
  "screen capture stopped: … keeps the screen in a layout the Slipstream
  service can't read yet", or "No such device". The service reads the
  screen below the desktop, which is what reaches the login screen, but
  has none of the desktop's own abilities. Now, while someone is signed in
  with Slipstream running and their session is in front and unlocked,
  links go through that desktop exactly as they did before the service
  was installed: its own screen sharing, the clipboard, sound, and the
  signed-in user's folders in Files. When the session locks, is switched
  away from or ends, the service takes over within a couple of seconds,
  and back again after unlocking; an open link reconnects by itself
  across the change. Same ID and unattended password throughout. The
  Bridge says which of the two is being used. Needs this version of both
  the app and the service; each updates itself.
- **Linux service: says when it can't show the login screen.** Where the
  system won't hand out the screen's picture, the Bridge and Config pages
  on that computer now say that the login screen and locked sessions
  can't be shown and why, and the error in the viewer names the graphics
  driver and kernel instead of "No such device (os error 19)". For VMware
  it says what helps: Linux 6.11 or later (Debian 13).

## 0.36.0 — 2026-11-14

- **Linux service: the login screen and locked sessions.** A Linux
  computer whose session had locked, or where nobody was logged in, showed
  a black picture: Wayland desktops keep those screens out of screen
  sharing. **Config → Linux service → Install** (or
  `sudo slipstream service install`) now runs Slipstream as a system
  service that shows and controls whatever is on the displays, from boot,
  with no screen-sharing approval. It reads the picture the graphics card
  sends to the display and types through kernel input devices, so it
  works the same on Wayland, X11 and a text console. This first version
  reads virtual machines' and simple server graphics; Intel, AMD and
  NVIDIA cards that keep the picture in their own layout are reported, not
  shown (`sudo slipstream service check` tells you which a computer has).
  While the service hosts, connect with the unattended password; one-time
  codes, chat on the host, clipboard, sound and meeting calls aren't
  bridged to the signed-in user yet. Needs systemd.
- **Station console: Groups and Technicians match the device register.**
  Both pages now use the same LCARS tables as Devices, and their column
  headings sort the rows (press again to reverse; Workstations, Visible
  to, Groups, Devices and Signed in sort by number or time). On Groups,
  finding and creating a group share one toolbar with a count, each
  picker is named by its column, and a group's workstations now save when
  you press **Done**, as its technicians already did: the separate *Save
  workstations* buttons are gone. On Devices, the select-all box sits
  centred over the rows' boxes.
- **Recent links use a saved password.** Clicking a recent link on the
  Bridge asked for the password even when the same device was in your
  saved devices with its password remembered. It now connects straight
  away, as the saved device does (also from **+ / New link** on your
  main station, which only did so for other signed-in stations). If the
  saved password no longer works you are asked for it as before.

## 0.35.0 — 2026-11-10

- **Windows: a broken graphics driver no longer stops the app opening.**
  On some computers (seen with older Intel integrated graphics) the Vulkan
  driver crashes whatever loads it, and Slipstream closed without a word
  before it could fall back. Now each graphics API (Vulkan, Direct3D 12,
  OpenGL) is tried in a separate throwaway process first, and the app loads
  only one that works. If the window still fails while starting (a crash, a
  driver error), the app starts again by itself with the next option: the
  system's OpenGL, the built-in software renderer, and last the compact
  window. What failed is remembered until the next update, so later starts
  are direct, and `slipstream.log` names the driver that crashed.
- **System information says how Slipstream draws its window:** a
  **Slipstream window** row under Graphics, in a session's System
  information and in the station's report, e.g. "Direct3D 12 · Intel(R) HD
  Graphics 4600; passed over: Vulkan (crashed when tried, 0xC0000005)", or
  that the computer is on the software renderer or the compact window.
  With the Windows service it shows while the signed-in user's app is
  running.
- **Station: filter the device list.** Beside the search there are now
  filters for status (online, offline, not seen for 30 days), group, system
  (Windows, macOS, Linux, Android) and "needs attention": an app older than
  the station serves, a graphics fallback (software rendering, the compact
  window or a driver that was passed over), no hardware inventory yet, or
  no group. Each choice shows how many devices it has; filters combine with
  each other and the search. The view is kept in the page's address, so it
  can be bookmarked, and saving a workstation returns to it.
- **Station: act on several devices at once.** Tick devices in the list, or
  press **Select shown** to tick everything the current filters show, then
  add them to groups, take them out of groups, assign them to technicians
  or remove them together. A device hidden by a filter is never part of
  the selection. To clear out old devices, filter by "Not seen for 30
  days", select what's shown and remove; each row keeps its own Remove too.
- **Station: shorter device rows.** Assigning one workstation to
  technicians moved from every row into its **Edit workstation** dialog,
  and the hardware column is more compact (the report's date is the
  link's tooltip), so about twice as many devices fit on a screen.
- **Station: Export CSV** downloads the devices currently shown (ID, name,
  groups, status, last seen, system, app version, model, processor, memory,
  serials, graphics, notes) for a spreadsheet.
- **Station: a Fleet panel on the Status page** counts offline and
  long-unseen devices, each kind of "needs attention", systems and app
  versions; each figure opens the matching devices. Outdated apps are
  marked in the device list.
- The station's download page says Windows 7 SP1 to 11 (it said 10 and 11;
  the app has run on 7 and 8.x since 0.33).

## 0.34.3 — 2026-11-08

- **Stations require HTTPS:** once a station has been reached over HTTPS,
  plain `http://` requests to it are redirected to HTTPS (pages, downloads
  and the apps' requests alike), so the admin sign-in, the download
  password and the apps' access key no longer cross the network
  unencrypted. A station without a certificate keeps working over HTTP
  until it has one. `'hsts' => true` in `config.php` also tells browsers to
  use only HTTPS (for stations with a proper certificate);
  `'force_https' => false` turns the redirect off for unusual proxies.

## 0.34.2 — 2026-11-08

- **The Android app updates itself:** when your station has a newer
  version, **Install update** downloads it, checks it against the station's
  signed release list like the desktop apps do, and hands it to Android,
  which asks you to confirm. The first time, allow Slipstream to install
  apps when Android asks. Stations list the Android app in their update
  manifest from this release. Install 0.34.2 itself on the phone by hand
  (from the station or this release); later versions install from the app.
- The relay's Wi-Fi band is back to **Automatic** by default (Android then
  uses the phone's own Wi-Fi channel, so its radio needn't switch between
  two), with 2.4 GHz and 5 GHz under **Advanced**. 0.34.1's note that 5 GHz
  stopped Linux computers connecting was wrong: that computer's Wi-Fi card
  had hung (see the guide's troubleshooting).
- The phone's Relay page says when the phone is also on another Wi-Fi
  network, which can make computers drop.
- The connection count no longer includes finished DNS lookups, which used
  to stay counted for a minute or two each.
- **Advanced** on the phone no longer shows a missing-character box.

## 0.34.1 — 2026-11-08

- **Subspace Relay keeps running** when the app is closed or reopened on the
  phone: it now runs in a process of its own, until you stop it on the
  Relay page or from its notification. Reopening the app no longer hangs on
  its splash screen.
- The phone's relay network uses **2.4 GHz** by default. On 5 GHz, Android
  tells computers to cut their transmit power, which Linux computers obey
  and then can't stay connected (it looked like a wrong password). 5 GHz and
  automatic are under **Advanced** on the phone.
- **Computers connect by themselves:** after the first **Connect**, a
  computer that joins that phone's network links through it without
  anything to type (an administrator prompt still appears). It only does so
  for phones it has connected through before. The phone address and DNS
  moved under **Advanced**, with the choice to connect only by hand.
- The relay password field no longer fills itself with a new random
  password when you empty it.
- The phone's row of section buttons is evenly laid out: labels are
  centred and shrink to fit.

## 0.34.0 — 2026-11-08

- **Subspace Relay** (new **Relay** page): put a computer online through an
  Android phone's mobile data, as the phone's own app data rather than
  hotspot data. On the phone (Android 10 or newer), **Start relay** creates
  a Wi-Fi network `DIRECT-ss-<name>` with your password; a Windows, macOS or
  Linux computer joins it, and **Connect** on its Relay page (administrator
  rights) sends all of its traffic, DNS included, through Slipstream on the
  phone. **Disconnect** puts the computer's routes and DNS back. From a
  terminal: `slipstream relay connect`. New and still being tried on real
  devices; pings don't go through and IPv6 is off while connected.
  Carriers' terms may still count it as hotspot use.
- **Chat** no longer opens the workstation's screen: on Wayland no
  screen-sharing prompt appears just to chat, and a phone that isn't sharing
  its screen can still chat. The screen opens when you press **Connect**.
  Remote management through a gateway computer no longer opens its screen
  either. Both computers need this version; older ones work as before.

## 0.33.1 — 2026-11-05

- The Subspace chat panel fits the window and follows the scroll beside a long
  device list, so its message box stays in view; on narrow windows it sits
  above the list instead of below it.

## 0.33.0 — 2026-11-05

- **Chat** beside each saved device opens a chat-only link: the workstation
  shares no picture, sound, clipboard or control, and its banner reads
  *Inbound chat (screen not shared)*. Each chat opens as a tab in a Subspace
  chat panel that appears beside Saved devices on a wide Bridge (under them on
  narrow windows) while any chat is open,
  with status lamps, unread marks and notices for messages that arrive
  while you're elsewhere. **Connect** turns a chat into a full session on the
  same connection, keeping its messages; the workstation is told that its
  screen is now visible. Workstations need this version to show the
  chat-only banner; older ones show an ordinary inbound link.

- Device rows on the Bridge keep Connect, Chat, Meeting and Edit beside the
  device name instead of at the far edge of a wide window.

- Change a saved password from **Edit**, including your own password for a
  shared device, without removing and re-adding it. Technicians who aren't
  admins can edit their password for shared devices; the name, group and notes
  stay read-only for them. A refused saved password asks for the current one,
  ready to replace it.

- Chat messages show each side's Slipstream name instead of *You* and
  *Remote*, in sessions, Subspace chat and the workstation's chat window.

- **Manage** on saved devices covers restarts, waking and management
  controllers:
  - **Restarts:** restart a computer normally, into Safe Mode with
    Networking (Windows service; once only), or into its BIOS setup.
    Sessions offer the same under Tools and reconnect when the computer is
    back.
  - **Gateway:** under **Edit → Remote management**, choose another Slipstream
    computer on the same network to reach the device when its own system
    can't help.
  - **Waking:** send Wake-on-LAN from the gateway.
  - **Management controllers:** open the device's controller (Supermicro or
    other Redfish BMCs, iDRAC, iLO, Intel vPro) in your browser through the
    gateway, with its BIOS-level console. Redfish controllers also offer
    power on, shut down, restart, power cycle and force off. Controller
    passwords are encrypted like device passwords, and controllers are
    never exposed to the internet.
  - **Station:** stations keep these settings and need this version to save
    them.

- The Windows app no longer requires Windows 10. The same download is meant
  to start on Windows 7 SP1 and 8.x too: functions those versions lack are
  answered by YY-Thunks fallbacks, while newer Windows uses the real ones. On
  older systems the app uses its GDI capture and the OpenGL, software or
  compact window. Not yet tested on a real Windows 7 machine.

- Code audit fixes (details in `docs/AUDIT-2026-11-05.md`):
  - **Meetings:** your own voice is no longer garbled in recordings. A
    refused join attempt no longer stalls the meeting for everyone, and
    leaving while recording no longer freezes the window.
  - **Sign-in and connections:**
    - Hosts limit unauthenticated messages to 64 KiB. A stalled password
      answer now counts as a failed attempt, so it can't keep real viewers
      out.
    - Automatic reconnect keeps trying while the host is busy or has no
      screen yet.
    - Switching displays keeps the chosen quality.
  - **Chat-only links:** the workstation itself enforces them, so files,
    tools or input switch its banner to an ordinary link. Clipboards stay
    separate until viewing.
  - **Station links:** a link from a web page asks before moving a computer
    from one private station to another.
  - **Certificates:** a certificate for another name no longer triggers the
    wrong-clock fallback.
  - **Linux and macOS:** pasted files go to a private per-user folder
    instead of the shared temporary folder.
  - **Windows service:** installing takes ownership of its data folder, and
    the service's own updates no longer fail after the first one.
  - **Performance:**
    - The Bridge reads settings in place instead of copying them every frame.
    - Session and file windows stop redrawing their icon.
    - The software encoder stops allocating a picture per frame.
    - X11 compares still frames in place.
    - The meeting voice thread no longer spins after a microphone failure.
  - **Hosts:** monitor changes between sessions are picked up. Copying huge
    or link-cycling folders no longer stalls a session.
  - **Bridge:** device actions wrap under the name on phones. Chat tabs
    notice messages while minimized and respect their 12-chat limit.
  - **Stations:**
    - Inventory comes only from registered devices.
    - New devices are limited per address (`new_devices_per_minute`), and
      presence is counted per ID (`presence_ids_per_minute`).
    - Heartbeats no longer read the whole shared list.
    - `relay.log` rotates at 32 MiB.
    - Update downloads stop at their signed size.
    - Admin sign-in is limited per account.

- Browse the entire retained relay log with Oldest/Newest jumps and Older/Newer
  pages, and download the full history as plain text. Paging and streaming
  exports stay bounded in memory and require current station admin access.
  The Show filter uses a themed, keyboard-accessible menu shared with Devices.

- Split Name and Group into separate Devices table columns, with group tags
  confined to the Group column and distinct LCARS header colors. Both columns
  keep their independent sort controls and mobile labels.

- Give the Devices table LCARS color bands, alternating row panels and rounded
  side rails. The evenly spaced sort menu uses themed choices and keyboard
  navigation. Click column headings to sort or reverse their order; active
  arrows and the menu stay synchronized, including system and hardware sorting.

- Search the station Devices table by name, group, ID, operating system or
  hardware details. Sort by group, device name, ID or last seen in either
  direction, with natural numeric ordering, result counts and no-match feedback.
  Filtering and sorting run locally and preserve each row's actions and selections.

- On the station Groups page, **Done** saves the visibility picker directly,
  without a page reload or a separate Save visibility button. Saving another
  group keeps pending edits intact; inline saving/saved/error feedback and a
  retry preserve selections when a request fails.

## 0.32.1 — 2026-10-29

- Background online-status checks use independent batch requests for up to
  500 unique devices, so saved lists and repeated group memberships do not
  consume the connection-lookup budget (600/minute by default). Failed or
  throttled refreshes cannot fall back to connection lookups; older stations
  keep the compatible legacy path.
- Count signed heartbeats and inventory per verified device key, with separate
  budgets, so a fleet behind one router does not throttle its own computers.
  Invalid signatures, sign-ins and wrong-password protections remain separate;
  existing station configuration overrides are preserved.

## 0.32.0 — 2026-10-29

- Station administrators sign in to the web console with their technician
  username and password. New stations create an `admin` account; existing
  station passwords migrate to a named account without replacing technician
  credentials. Role removal, password resets and sign-out revoke browser access,
  and the last administrator cannot be removed or demoted.
- Give the station console more screen space and wrap technician actions and
  password controls on smaller screens without a horizontal table scrollbar.
  Device editing uses a roomier dialog and a themed notes resize bar. Searchable
  checkbox dropdowns keep technician assignment, group membership and visibility compact.
- Workstations can belong to several groups. Choose existing groups or create
  one in the device editor; add/remove workstations directly from each group.
  Other memberships and personal credentials are preserved, and existing apps
  receive compatible rows for only their assigned groups.
- Relay activity displays wrapped event summaries with severity, device, peer,
  duration and traffic, plus search and severity filters. Full technical details
  remain expandable without horizontal scrolling.
- Devices open their full last-reported System information, including graphics,
  storage, network and connected devices. Updated private-station hosts refresh
  reports every 15 minutes; public stations never receive them. Custom PCs fall
  back to a labeled motherboard model, with motherboard serials shown separately
  when available on Windows and Linux.

- Relay logs identify authenticated connections by connection/tunnel IDs,
  endpoint, peer IP and private-station workstation ID/name. Closing records
  include duration, transport byte counts and the observed close reason.
  Routine stream endings are INFO; transport failures and admission denials
  retain specific WARN diagnostics. Access tokens and request queries are omitted.
- Relay startup/shutdown and station supervisor events identify process IDs,
  listener settings, restart requests and concrete launch/stop failures.

- Station relay logs display complete lines without terminal color codes, read
  only a bounded tail, and explain client-stream closure messages. Newly
  started station relays disable color formatting in their log files.

- Station Groups shows personal technician groups alongside station groups,
  identifies each source and displays saved recipients. Per-group assignment
  editors replace the bulk copy form. Only assigned groups enter a technician's
  shared list; Ungrouped is explicit too. Membership follows current source
  devices, and revocation preserves separately saved personal entries and vaults.

- Linux retries executable icon registration after missing desktop helpers are
  installed, including when a system-wide launcher already exists. The Linux
  source installer also registers the executable's file icon.
- Station device IDs stay on one line in the Devices and shared-device tables.

## 0.31.0 — 2026-10-28

- System information shows the remote computer's manufacturer serial number
  when available, and includes it in Copy all.
- Private stations automatically add registered workstations to the shared
  device list using their computer name in Ungrouped. Later registrations
  preserve technician edits and do not restore removed shared entries.
- The station's Devices page shows last reported model, serial number, OS,
  processor and RAM, and lets admins edit shared names, groups and notes.
  Public stations do not automatically enroll devices or collect hardware
  summaries.
- Assign a workstation to several technicians at once from the Devices page,
  including offline devices and technicians who have not signed in yet.
  Existing personal details and encrypted passwords stay intact; connecting
  still requires the workstation's one-time or unattended password.
- A station Groups tab creates and renames shared groups, moves selected
  workstations between groups, and assigns selected groups and their current
  workstations to several technicians. Empty groups sync to the app too;
  existing personal organization and saved passwords stay intact.
- Technicians can remember a shared device's unattended password in their
  personal encrypted vault without sharing it with other technicians.
- When the viewer hangs up, the host says "they ended the session" rather
  than sometimes "Video stream stopped".
- A meeting call that arrives just after another stopped ringing rings,
  instead of being hung up.
- Releases build the macOS app on GitHub alongside the other builds
  (`scripts/fetch-macos.sh --start`), with its dependencies cached.
- Config keeps Save and Revert in view, with clearer wording for sharing a
  device with the station's technicians.

## 0.30.0 — 2026-10-23

- Record meetings to MP4 or MKV: choose the size (720p–1440p), frame rate,
  quality and file format, then where to save. Records the large picture and
  everyone's voices (H.264 and Opus); fragmented MP4 stays playable even if
  the recording is cut short.
- Colour reaction images (Fluent Emoji), with + for 34 more; the React button
  appears when hovering a message, and reaction chips only once someone
  reacted.
- Meeting controls have icons, and the Layout menu shows each arrangement
  (speaker with the others below, above, left or right; gallery).
- The macOS app is built on GitHub's Macs (`scripts/fetch-macos.sh`) and is
  offered on station download pages.
- macOS: "Connect this app" and meeting invitation links (`slipstream://`)
  now reach the app, so a Mac downloaded from a private station links to it
  with one click (Safari keeps the download's origin on the zip, not the app).
- Bridge offers **Link to my organisation** on apps that only use Slipstream
  Public: enter the station's address and the setup code from its download
  page.

## 0.29.0 — 2026-10-23

- Meetings: the room has its own tab beside the workstation tabs and fills the
  window. Choose **Speaker** (the current speaker large, the others along any
  edge) or **Gallery** layout, double-click anyone to fill the stage, and pin
  a participant. Speaking is detected and outlined, and video follows the
  speaker. Chat, People and Devices open in a column on the right.
- React to meeting chat messages (👍 ❤ 🎉 😂 😮 👏). Meeting protocol 2:
  everyone in a meeting needs this version.
- Incoming meeting calls now announce an **Incoming transmission**.
- Encode video on AMD and Intel graphics on Linux too (VA-API), after
  NVIDIA's NVENC and before the processor. A Windows Media Foundation encoder
  for Intel and AMD is included but off until proven on real hardware:
  `SLIPSTREAM_HWENC=mf` turns it on, and `slipstream encode-test` checks
  every hardware encoder on a machine (speed, decoding, keyframes).
- Clicking a recent link asks for its password in a prompt and connects.

## 0.28.0 — 2026-10-23

- Encode video on NVIDIA graphics cards (NVENC) on Windows and Linux hosts,
  falling back to the processor automatically. Encoding takes a few
  milliseconds a frame on the graphics card instead of tens on a laptop
  processor, leaving the processor free. The viewer's statistics show which
  encoder runs; `SLIPSTREAM_NO_HWENC=1` turns it off.
- Balanced and Quality now run at **Config → Max frame rate** (up to 144 fps)
  instead of falling back to 60 after choosing a preset or reconnecting.
- On Windows, retry saving settings for a moment when another program
  (antivirus, backup, indexing) briefly holds the file open.

## 0.27.0 — 2026-10-23

- Protect against phone scams: on Slipstream Public, a link made with the
  one-time password waits until the person at the computer presses **Allow**,
  beside a plain warning; it declines after a minute and replaces the code.
  Unattended passwords never ask. Station admins can require the same
  (**Settings → Ask the person at the computer**), and anyone can for their own
  computer (**Config → Ask before links**). Works in the full and compact
  windows and through the Windows service. Bridge warns against sharing the
  ID and password with unexpected callers. No protocol change: older viewers
  see the waiting message too.
- Stations update themselves from signed GitHub releases: automatically in
  the background (PHP-FPM), or with **Install update** on the admin page.
  Every file is checked against a list signed with the release key before it
  is installed; settings, data, `config.php` and `.htaccess` stay untouched.
- Publish releases on GitHub with a ready-to-upload `slipstream-station.zip`,
  the apps, the relay and the signed station update list
  (`scripts/publish-github-release.sh`), and add a step-by-step
  [station setup guide](docs/STATION-SETUP.md).

## 0.26.2 — 2026-10-22

- Match Partner ID and Password field typography, height and alignment. Use
  compact shared single-line/multiline input styles throughout forms instead
  of separately padded text boxes, retaining mobile touch target sizes.
- Use rounded rectangles and tighter horizontal padding for ordinary actions,
  including the compact Windows window, while retaining console navigation caps.

## 0.26.1 — 2026-10-22

- Reuse the already-installed signed Windows app to catch up an older service,
  without downloading or installing the same app again or restarting its window.
  Keep normal app and service updates in one download/install/restart sequence.
  Leave an already-current or newer service untouched.

## 0.26.0 — 2026-10-22

- Update an installed Windows service with the desktop app, including protected
  installations and automatic service catch-up after upgrading an older app.
  Preserve the machine profile and restore both executables if replacement or
  service restart fails. Windows requests administrator approval when required.
- Refresh the signed update offer before downloading, and retry once if a newer
  verified release appears during download, avoiding stale-offer checksum errors.
- Label the manual Windows service action Apply settings to distinguish saved
  station/password configuration from automatic program updates.

## 0.25.1 — 2026-10-22

- Use blue and violet station tabs with clear selected states instead of the
  brown/orange selection fill.

## 0.25.0 — 2026-10-22

- Use Slipstream Public (`public.slipstreamremote.com`) for unconfigured apps
  and as the optional relay backup, replacing n0's hosted relay defaults.
- Keep a stable, separate public identity beside the configured private station.
  Shared tabs above Your ID and Establish link show one ID at a time,
  defaulting to the private station; manual links, recent links, calls and
  reconnections retain their station choice. Keep separate partner drafts and
  preserve existing private configuration when installing a public download.
  Share host permissions/passwords while keeping private relay credentials out
  of public registrations. Windows displays the service's authoritative IDs.
- Add optional per-connection relay bandwidth and total connection limits to
  standalone and PHP-managed stations.
- Preserve the normal peer-disconnect reason when the video writer observes
  connection closure before the control reader.

## 0.24.0 — 2026-10-22

- Repair enabled Linux autostart entries when a moved or newly downloaded app
  starts, and refresh the executable when saving Config. Respect entries disabled
  by the desktop and leave side-profile startup integration alone.
- Add search to Bridge's Saved devices across private/shared lists and stations,
  matching name, ID, group and station. Open matching groups during search and
  share filtering with the New link picker.
- Detect a viewer stopping its video stream even when the encoder has exhausted
  frame credit, ending the session instead of leaving a frozen link. Strengthen
  the existing regression to reproduce cancellation after the last allowed frame.

## 0.23.2 — 2026-10-21

### Meeting previews and tab groups

- Show refreshed, local-only screen thumbnails in the sharing chooser and
  desktop arrangement map. Preview one screen at a time at low frame rate;
  stop preview work when the chooser closes and publish only after confirmation.
- Exclude Linux webcam metadata endpoints from camera choices and repair a saved
  invalid selection when one usable camera remains. Negotiate advertised camera
  modes instead of requiring YUYV at 640×480; try supported alternatives.
- Allow every native session window to contain a group of tabs. Drag tabs into
  another floating group or the main console, reorder them, or tear them out.
  Keep the connections alive and send remote input only to the selected tab.
- Keep new links in the window where + was clicked, including saved-password
  prompts, even when the separate-windows preference is enabled. Close an empty
  source window after moving its last tab; retain siblings when one tab closes.
- Isolate native QA clients on a private D-Bus session as well as Xvfb, preventing
  fixture icons from appearing in the user's real system tray. Explicitly shut
  down the Linux tray service when its owner is dropped.

## 0.23.1 — 2026-10-21

### Meeting usability

- Split meetings into Live meeting, Chat, Participants and Devices tabs, with
  media controls always accessible. Show unread chat and waiting participants;
  support Enter to send and Shift+Enter for a new line.
- Replace the empty microphone field and numeric camera index with named
  device pickers, the current system-default microphone and remembered choices.
  Refresh device lists without starting capture; apply device changes to active
  media. Discover Linux microphones through runtime-loaded PulseAudio, excluding
  loopback monitors, and use stable microphone identities on Windows/macOS/Android.
- Ask which screen to share before starting capture, with names, resolution,
  main-display status and a desktop arrangement map. Cancel preserves current
  sharing; Change screen uses the explicitly selected display without fallback.
- Show Cancel call only while dialing/ringing and remove the invitation status
  after Answer. Leave meeting and End meeting control the ongoing room.
  Confirm organizer end/removal actions before disconnecting participants.
- Replace Lock meeting with an explained Allow new join requests setting in
  Participants. Closing admission blocks new arrivals and keeps current members
  connected; existing waiting guests can still be admitted.

## 0.23.0 — 2026-10-21

### Group meetings and mobile Show me

- Add participant-hosted meetings with a default capacity of 20 (configurable
  to 32), organizer admission, lock/remove controls, invitations, shared
  Subspace chat and independent remote-support tabs. Forward encoded media
  through the organizer with up to four selected remote video sources.
- Add a Meeting action for saved systems, authenticated incoming calls with
  Answer/Decline, cancellation, call preferences and the Windows service bridge.
  Answer starts muted; camera and screen sharing require a separate action.
- Add microphone voice audio with echo cancellation, noise suppression,
  level control and mixed playback. Pause support loopback capture while
  meeting audio plays to avoid recapturing the conversation.
- Add desktop camera/screen sharing and Android Show me with rear/front camera,
  local preview, torch where supported, runtime permissions and a foreground
  notification that can stop camera and microphone capture.
- Give meeting endpoints expiring relay-only guest leases. Invitations never
  carry the station access key. Keep remote-control protocol 6 unchanged.
  Meetings last up to four hours and end when their organizer leaves.

## 0.22.1 — 2026-10-20

### LCARS interface polish and automatic device recognition
- Place the new-link + after the last tab, or immediately beside Bridge when
  there are no sessions. Remove the empty-strip description and keep overflow
  scrolling within the tab rail.
- Give New Link the full LCARS header, left rail and footer used by styled
  panels. Show private/shared groups and empty groups, with searchable system
  cards, saved-password indicators and an expandable manual link form.
- Integrate the device editor's group chooser into the group field; align its
  menu with the field. Use consistent frames for connection/tray dialogs,
  clip long headings and keep device actions visible beside long names.
  Keep settings fields and station sign-in controls within compact panels;
  draw file-browser refresh icons without platform-dependent glyphs.
- Rename the settings status to Unique device detection and remove imaging
  instructions from the interface. On Linux, recognize permanent built-in PCI
  network hardware when firmware files are restricted to root; preserve
  existing identities when learning this fallback or adding/removing adapters.

### Build cache housekeeping

- Run cache housekeeping before and after station/Android builds and commands
  run through `scripts/check.sh`: 12 GiB for combined development/test caches,
  32 GiB for combined release caches, and two generated APK versions per variant.
  These are cleanup thresholds; a running command may exceed them until it ends.
- Disable incremental compilation, reduce development debug information and
  run Gradle without a persistent daemon, with two workers. Preserve sources,
  signing keys, profiles, assembled station clients and deployed rollback backups.
  See [BUILDING](docs/BUILDING.md#disk-space) for inspection and cleanup commands.

## 0.22.0 — 2026-10-20

### Faster linking and compact desktop tools
- Keep the animated menu-bar pulse inside its rounded segments and gaps.
- Add + Group on each signed-in station's Saved devices panel, including
  empty groups synced to the technician account, Add device within a group,
  and removal of empty groups. Older clients retain the new group metadata.
- Add a fixed + button to console/floating tabs with a searchable picker for
  recent links, station-saved/shared devices and manual IDs. Reuse saved
  passwords and station routes; retain separate recents for the same numeric
  ID on different stations.
- Tighten desktop menus, panel gutters and dialog spacing; allow a smaller
  console and file browser with full-width path fields. Replace transfer
  arrows and recent-link favourite stars with font-independent vector art.
- Prevent Windows native captions from flashing over custom tool headers,
  register native tools once, and ignore late file/preview/progress repaints
  for closed windows. Covers the browser and transfer-progress window.

### Linux screen sharing and file icons
- Detect KDE portals still using an old Qt version after a system update
  and refresh them automatically only when the portal reports no active
  sessions or requests. Preserve saved approvals and leave other sessions
  alone; show a useful error when safe automatic recovery is unavailable.
- Bound portal startup/approval waits, close abandoned sessions, provide
  Cancel/Retry controls and invalidate cached access when the desktop revokes
  it, so future connections can prepare fresh access.
- Identify Linux executables with a stable ELF note and install their MIME
  icon on first normal launch. Renamed and station-provisioned copies retain
  the logo in supporting file managers; unrelated executables keep their icons.

## 0.21.1 — 2026-10-19

### Support tool reliability
- Repaint floating session windows only while they exist, preventing video
  updates from repeatedly creating blank native windows over the console/tools.
- Cancel pending scanner and report requests when their window closes or the
  link drops, discard late tunnel replies, and release scanner-owned tunnels
  immediately on interruption while retaining established tunnels on window close.
- Give compact Windows hosts session-specific Dismiss / Stop support controls;
  clear ended/cleared messages without hiding another technician's status.
- Keep retained Windows service command senders in step with service restarts,
  fixing compact-window code rotation and support actions created before sign-in.
- Limit DNS diagnostic results to the queried name's IPv4 answers and CNAME
  chain; reject wrong-class replies and alias loops.
- Add regressions for request cancellation, tunnel lifetime, screenshot PNGs
  and failed exports, independent wake permissions, and service command epochs.

## 0.21.0 — 2026-10-19

### Support tools
- Connect to selected discovered TCP services through the remote workstation;
  retain loopback tunnels with the session and open standard HTTP/HTTPS locally.
- Review/export a support report with inventory, public IP, connection/network
  results, technician notes and an explicitly selected remote screenshot.
- Send peer-assisted LAN wake packets with a separate opt-in host permission,
  adapter-derived broadcasts, strict MAC checks and a bounded request rate.
- Check gateway ICMP, configured/comparison DNS answers and the host's station
  API with bounded, cancellable diagnostics and copyable results.
- Show a plain-language host status with Dismiss / Stop support, including the
  Windows service bridge and compact app. Wake occluded/hidden host consoles
  for incoming events so status does not wait for a click.

### Automatic cloned-device identities
- Bind desktop profiles to locally hashed firmware UUID/serial evidence.
  An imaged profile starting on different hardware generates a fresh random
  key and station ID while retaining station/unattended/service configuration.
- Clear stale cached/public IDs, serialize concurrent starts, retain identity
  on missing evidence, and show firmware availability in Config. An updated
  master app/service must run once before capture to establish the baseline.
- Keep existing service identity during updates/reinstalls, including when a
  clone's user and machine profiles have independently rekeyed.

## 0.20.0 — 2026-10-19

### Session tabs and floating windows
- Keep desktop links in a switchable tab strip, reorder tabs by dragging, or
  drag a tab out into its own native window. Drag the floating tab back into
  the main strip to dock without reconnecting. Tabs and floating sessions can
  coexist, with Pop out / Dock and a right-click menu as alternate controls.
- Save a Tabs / Separate windows default for new connections under Config →
  Viewing. Existing profiles default to tabs and existing links keep their
  layout. Closing a tab/window ends only that link.
- Track native pointer movement/release during Windows/X11 tab drags so drops
  outside the source window work; normalize cross-window targets for display
  scale and keep drag gestures from sending remote keyboard input.

## 0.19.1 — 2026-10-19

### Session identification
- Keep the workstation label in the toolbar when Android or full screen hides
  the native title bar. Compact Console menus also show the full workstation
  name, including when the toolbar has too little room for it.

## 0.19.0 — 2026-10-19

### One-time codes, session windows and toolbar layout
- Show the Windows service's actual one-time code alongside unattended access,
  with Copy and New controls in the full and compact apps. Both passwords
  authenticate the same host ID. Codes rotate after sessions, clear when the
  local service disconnects, and travel only through its authenticated,
  session-checked local pipe; service stdout no longer prints them. Older
  services retain unattended access until updated.
- Pop a desktop session into its own native window, open/focus windows from
  Links, and dock them back without reconnecting. Several workstations can
  remain visible at once. Closing a session window ends only that link;
  Bridge opens the console while the link continues. Reconnection preserves
  the window, quality/display choices and tools.
- Route keyboard capture and pending shortcuts by viewport, release held input
  on focus loss, and keep background tool repaints from stealing control.
  Files and Network Scan can open while the console is hidden.
- Put the workstation name in the top title bar beside the app name/window
  controls. Place FPS/latency next to picture quality. Measure the remaining
  toolbar space before showing labels; retain compact buttons at medium
  widths and a Console menu in very small windows. Screen selection uses a
  menu so multiple monitors do not crowd out the other controls.

## 0.18.0 — 2026-10-19

### Screen access and tool cleanup
- Hide detached File Transfer, transfer receipts and Network Scan immediately
  when closed, and repaint an occluded parent to finish native-window cleanup.
  Redraw System Information's closing frame without the panel so it cannot
  leave a black rectangle waiting for another click.
- Prepare Wayland screen/control permission when the desktop app or headless
  host starts, keeping the approved session available while running in the tray.
  Config adds Approve now and Reset / approve again; desktop restore tokens
  are saved when supplied, and resetting refuses to interrupt incoming viewers.
- Show platform-specific screen-access guidance: Windows needs no portal
  approval and its installed service provides access in the background;
  Android retains its explicit Start sharing approval.
- Give station download buttons an explicit app filename, including the APK,
  and simplify ASCII attachment headers for older mobile downloaders. Keep
  signed APK bytes unchanged and retain UTF-8 names for non-ASCII station names.

## 0.17.1 — 2026-10-18

### Audit: transfer and session reliability
- Give each upload/download a private staging file, remove it on failure or
  cancellation, and publish without overwriting concurrent/existing files.
  Require the declared bytes and clean end of stream before reporting success.
- Reject non-regular transfer sources, bound reads to the advertised length,
  stop clipboard/remote symlink cycles, and preserve Windows UNC share paths.
- Release held input after controller disconnects, observe video-writer errors,
  interrupt full encoder queues, bound decoder buffering, and reject future
  frame acknowledgements. Support non-contiguous display IDs.
- Close active connections with their tunnel, preserve normal half-closes,
  fix active-count races and IPv6 targets, and own/bound file-request tasks.
- Publish one identity across concurrent first starts and atomically save private
  settings with unique staging names and serialized snapshots.

### Audit: responsiveness and bounds
- Move local folder listings/places off the UI thread, bound listing workers,
  ignore stale navigation replies, and register detached Files windows while
  the parent is hidden. Cache lowercase directory-sort keys.
- Stream update hashes instead of rereading the whole executable, bound
  provisioning trailers and response waits, clean failed update staging, and
  use a unique non-destructive write probe.
- Retain Android's final pending screen image at the capture interval and close
  replaced image readers on their acquisition worker. Disable Android UDP
  segmentation offload for direct-link compatibility; other platforms can
  request the same behavior with SLIPSTREAM_DISABLE_GSO=1.
- Bound audio-device startup/shutdown waits, pair frame serials with pixels,
  and invoke repaint callbacks outside their lock.
- Validate foreign PipeWire/raw-frame bounds without integer overflow. Reject
  extreme signed timestamps safely and ignore spoofed forwarding prefixes
  behind the Rust server's immediate local reverse proxy.
- Add regression coverage and document findings and remaining limits in
  docs/AUDIT-2026-10-18.md. Repair outdated Windows cursor test coverage.

## 0.17.0 — 2026-10-18

### Android hosting and device ID
- Register Android as a persistent host, show its ID and password on the home
  console, and name new phones from the manufacturer/model instead of leaving
  Android in viewer-only mode with no ID.
- Add Start sharing / Stop sharing controls, Android's screen-capture consent
  flow, and a media-projection foreground service with a visible Stop action.
  Capture survives backgrounding, handles rotation without reusing consent
  tokens, and ends connected sessions when the phone revokes sharing.
- Add an explicitly enabled AccessibilityService for remote taps, held-touch
  drags/long presses, wheel swipes, basic typing/editing and Android navigation.
  Guide sideloaded-phone users through Accessibility/App info setup, retain a
  view-only mode, and add Android Back/Home/Recents actions to the PC Keys menu.
- Bound capture to 1280 pixels on the long edge and 30 fps, copy padded RGBA
  planes into reusable latest-frame slots and use the existing H.264 encoder.
  Seed new viewers from the latest still image and reject revoked cached
  capture sessions until the phone approves sharing again.
  Hardware encoding, Android host audio/clipboard/files and unattended capture
  without on-device approval remain future work.

### Drop-transfer receipts
- Automatically open a compact, independent LCARS progress window for file
  transfers, including desktop drops onto the remote screen or a folder pane.
- Show file/batch names, resolved destinations, byte counts, progress and
  preparing/sending/confirming states. Mark Complete only after remote save
  receipts; retain completed, failed and cancelled results until dismissed.
- Let users cancel active work, clear finished history or open the full file
  browser. Dismissing the panel leaves transfers running and a new transfer
  opens it again. Preserve cancelled/interrupted outcomes against late replies.

## 0.16.0 — 2026-10-18

### File previews and sorting
- Show image thumbnails in both File Transfer panes, with a larger hover
  preview; support PNG, JPEG, GIF (first frame), WebP, BMP, ICO and TIFF.
- Preview plain-text notes, logs and source files as passive page icons and
  readable hover text. Unsupported, corrupt or oversized items keep LCARS icons.
- Load only visible-row previews in the background with bounded concurrency
  and a 128-entry cache per pane. Generate remote previews on the host, sending
  at most a 128-pixel RGBA image or 8 KB of text instead of the original file.
- Sort each pane independently by Name or Modified, click again to reverse,
  keep folders first and retain sort choices across navigation and reconnects.
  Selection and transfers continue to reference the original listing entries.
- Clear preview caches on refresh/navigation and reject stale asynchronous
  results. Older hosts keep normal browsing and generic icons; previews use
  the existing file-browsing permission over an optional protocol-6 stream.

## 0.15.0 — 2026-10-18

### Automatic link recovery
- Detect an unresponsive remote host with bounded performance-probe requests,
  independently of video frame rate, and show a reconnecting overlay over the
  last picture instead of silently waiting for a transport timeout.
- Announce host updates before replacing the program, using a compatible
  restart reason and close code so graceful service updates also recover.
- Retry interrupted desktop links for up to two minutes with fresh device
  lookups and bounded, backed-off attempts. Cancel reconnect and End Link stop
  recovery; explicit session endings and authentication rejections never loop.
- Restore the same tab, chat, display, quality and tool windows after the host
  returns. Release held input, clear old video textures and require a click to
  regain control. Interrupted transfers and port forwards are not replayed.

### Detached file transfer
- Give File Transfer its own movable, resizable LCARS desktop window, with
  the same curved rails and separated window controls as Network Scan.
- Draw LCARS folder/file symbols as vectors rather than platform emoji, with
  segmented rails and theme colors that scale cleanly with the interface.
- Keep transfers running when that window is closed. Support desktop file and
  folder drops onto its remote pane, including when the main window is hidden,
  and keep drop coordinates scoped to the correct native viewport.
- Preserve transfer history across reconnects, mark interrupted jobs failed,
  and reload remote folders through the new authenticated session. Android
  embeds the tool on backends without native secondary windows.

## 0.14.1 — 2026-10-18

### Remote control focus
- Background repaints of the detached scanner no longer release remote
  control. Taking focus in a tool still releases held remote input, and
  tool keyboard events stay local. This prevents control-prompt flicker
  around remote browser launches and scan/name updates.

### System Information
- Use a red Close button to distinguish it from the yellow header rail.

### LCARS frame corners
- Smooth the lower-left outer rail/footer joins with full-size corner curves
  in Network Scan, System Information/shared dialogs and the main session.
- Give native Minimize, Maximize/Restore and Close controls more separation
  so their surrounding outlines do not touch.

## 0.14.0 — 2026-10-18

### Seamless network scanner frame
- Replace the stacked scanner headers with one cyan title rail flowing into
  the left frame through a curved elbow. Inset symbolic window controls,
  a contrasting peach Close action and a blue footer keep the corners clear.
- Keep the frame fixed while the scanner body scrolls at compact sizes;
  preserve detached-window dragging, resizing and maximize/restore.

### Public IP in System Information
- Show the remote computer's public internet address near the top of System
  Information, with Copy IP and inclusion in Copy all. Lookup runs on the
  host over HTTPS, independently of hardware inventory and live statistics.
- Prefer IPv4 with dual-stack fallback using ipify. Share a one-minute cache
  across viewers; Refresh can recheck after five seconds. Failed lookups
  show Unavailable, back off briefly, and leave system details usable.
- Use an optional appended protocol-6 stream; existing hardware inventory
  and sessions stay compatible with older clients/hosts.

## 0.13.0 — 2026-10-18

### Remote web links from network scans
- Highlight open HTTP (80) and HTTPS (443) services in an outlined LCARS
  section, with blue HTTP and green HTTPS actions. Select a topology node
  to use the same links in its device details.
- Clicking opens that IP's HTTP/HTTPS address in the remote computer's
  default browser, including the signed-in user's browser for Windows
  service hosts. Show pending, acknowledged and failed launch requests.
- Keep browsing and scan traffic remote. The optional protocol-6 browser
  stream requires an updated host and existing network-scan/remote-control
  permission; it accepts only typed unicast IPv4 addresses and ports 80/443.

## 0.12.0 — 2026-10-18

### Desktop drag and drop
- Receive Linux desktop file/folder drops using X11/Xwayland when available,
  including the actual pointer location during a drag. The remote capture
  backend continues to use the Wayland portal when appropriate.
- Drop over a Windows Explorer window to send into its open folder, or
  elsewhere on the remote picture to send to the signed-in user's Desktop,
  including redirected Desktops and service-hosted sessions. Resolve the
  destination once per batch so later pointer movement cannot scatter files.
- Preserve empty directories and nested folder structure, avoid following
  symlink cycles, and show progress/errors in Files. Drops on local toolbar
  buttons, letterboxing and dialogs do not start an unintended transfer.
- The optional drop-folder stream requires an updated remote app. Existing
  protocol-6 sessions and file browsing/transfers remain compatible.

### Saved devices and dialog layout
- Organize private and shared saved devices into collapsible named groups.
  Type a new group or choose an existing one in Add/Edit; an empty group
  means Ungrouped. Groups sync through the station, and updates from older
  clients preserve them.
- Add this device fills in the local host ID and computer name, using the
  Windows service's host ID when applicable. Existing entries keep their details.
- Notes wrap across multiple lines and grow while typing; longer forms scroll
  while Save stays accessible. Give Group and Notes more breathing room.
- Use contrasting peach Close and green Save actions beside the violet device editor rail.
  The dialog elbow correction also keeps the bottom System Information rows,
  including DNS servers, clear of the decorative curve.

## 0.11.4 — 2026-10-18

### Modal frame correction
- Keep LCARS elbow cutouts inside their decorative rail area. The footer
  curve could paint over the lower-left corner of Save in the device
  editor, and over nearby controls in other floating dialogs.

## 0.11.3 — 2026-10-18

### Menus and communications window
- Align console dropdown frames beneath their toolbar segments, with a
  narrow gap, matching rounded corners and consistent menu-row padding.
  Selected choices use blue on a dark blue background instead of brown.
- Rename Privacy mode to Blank remote screen, align it with the other Tools
  entries, and explain its purpose and platform requirements in its tooltip.
  It remains optional and unavailable on systems without capture exclusion.
- Give incoming Subspace chat a lavender LCARS title strip, contrasting peach channel band,
  swept left rail and blue footer. Both ends use framed messages and a
  composer anchored at the bottom with a rectangular Send segment.
- Remove the one-pixel native shadow strip above borderless Windows content,
  including the separate chat window, while preserving maximized work-area
  handling and the app's own resize/title controls.

## 0.11.2 — 2026-10-18

### Remote session frame corrections
- Show the computer-name section's rounded right corners; the control-row
  clip previously cut them off on the full toolbar.
- Keep the slim left rail visible in windowed desktop sessions at every
  video aspect ratio and display scale, including while zoomed or waiting
  for a picture. Reserve frame space outside the video and its input area.
- Extend the blue footer across the window below the remote taskbar, and
  leave a black break between the right rail and End Link.
- Outline the dark FPS/latency panel in subtle blue, including the compact
  toolbar, so the connection figures have their own instrument section.

## 0.11.1 — 2026-10-18

### Remote session frame
- Join the title and session controls to an LCARS frame. A slim side rail
  (up to 44 px) occupies existing letterboxing, with a separate swept LINK
  elbow leading into the shifted toolbar. The video keeps its available
  width; the toolbar is shorter, at 36 px. Full screen keeps its auto-hide.
- Flat colored toolbar segments with rounded rectangular corners, narrow
  seams and scalable vector symbols for chat, files, keys, sound, tools,
  picture quality, full screen and disconnect. Narrow windows group actions
  in Console. Tooltips, menus and keyboard shortcuts remain available.
- Round the actual outer window corners: native window regions on Windows
  (including the compact fallback), native shapes on X11, and transparent
  corners on Wayland. Maximized/full-screen windows use square bounds.
- The demo/test pattern waits for pointer input before drawing a crosshair,
  avoiding an initial white line along the picture's top and left edges.

## 0.11.0 — 2026-10-18

### Network scan improvements
- Discover device names from the remote computer's DNS, NetBIOS node status
  and unicast mDNS, with the name and lookup source in the table and export.
  Names remain best effort; unknown names do not delay port results.
- Scan any manually entered, reachable IPv4 subnet or VLAN from the selected
  remote adapter, retaining host/probe limits. Routing/firewalls can prevent
  replies. The topology displays the gateway once, with its results on that node.
- The scanner is an independent desktop window: move, resize or maximize it
  beyond the remote desktop/main window, and keep it open on other app pages.
  Closing it stops outstanding work. Its Close segment contrasts with the rail.

### Desktop and Windows host improvements
- Rounded LCARS title strips replace OS decorations on Linux and Windows:
  drag, double-click maximize/restore, minimize, close and border resizing.
  Controls use down/up delta symbols, overlapping restore panels and a close
  cross, with descriptive tooltips. The scanner and incoming chat use the same
  controls; full screen hides the
  strip. The compact Windows fallback also has LCARS title controls.
- System Information includes present peripherals with reported model/maker,
  installed printer queues and scanners, saved network drive mappings in
  loaded Windows user profiles, and configured shared folders. The SYSTEM
  host can see signed-in users' saved mappings. Queue/mapping availability
  is labeled explicitly. Linux adds USB/CUPS inventory and network mounts;
  inventory is cached for 30 seconds, and URI credentials are omitted.
- Restore incoming Windows chat when the service hosts the session. A local,
  session-checked named pipe forwards messages and replies to the user's GUI,
  recovers bounded history on reconnect, and launches the app as the signed-in
  user when necessary. The GUI verifies the machine identity before sending
  commands; chat is not written to disk or the public service log. The compact
  fallback can display received service-chat messages.

## 0.10.0 — 2026-10-18

### Sharp video on slow hosts
- Balanced and Quality preserve full picture resolution during movement.
  Adaptive resolution had applied to every preset, shrinking the desktop
  on slow encoders (especially server VMs) and sharpening only when still.
  Speed and Low bandwidth retain adaptive sizing. Changing presets resets
  the sizing state immediately; the stats tooltip shows the encoded size.

### Remote network scan
- **Tools → Network scan…** surveys the remote computer's connected IPv4
  network, using its adapter address, subnet mask and reported gateway.
  Choose an adapter, narrow the subnet if needed, and scan common or custom
  TCP ports (comma-separated ports and ranges).
- LCARS table and logical topology views, cyan active selectors with dark
  text and lavender outlined inactive selectors, live progress, Stop, filtering,
  per-device open ports and conventional service names, MAC addresses when
  available, and copying results as text. Topology shows subnet membership
  and the reported gateway; it does not claim to discover physical links.
- TCP and ICMP answers identify devices; neighbor-cache-only entries are
  marked unconfirmed. Windows uses native ICMP; Linux/macOS use system ping
  when available. Silent devices and untested ports may not be discovered.
- Runs on the authenticated host over a separate low-priority QUIC stream.
  Host permissions include Network scan (enabled by default), with subnet,
  probe-count and concurrency limits. Closing the tool or ending the
  session cancels outstanding scanning.
- Session protocol **6**: update both host and viewer together.

## 0.9.0 — 2026-10-18

### The Android app on a phone
- A handheld console on phones held upright: the title and a sensor sweep
  at the top, the sections as a row of buttons at the bottom within reach
  of a thumb, and pages whose forms stack instead of running off the
  right edge. Short windows (a phone on its side) get slimmer elbows, so
  every section button still fits.
- Touch on the remote screen: tap to click, long-press to right-click,
  drag with one finger, pinch to zoom around your fingers and drag two
  fingers to look around the zoomed picture (or, not zoomed, to scroll).
  Before, the first finger of a pinch already clicked on the remote
  computer, and there was no zoom. Touchscreen laptops get the same.
- In a session on a phone, the bar is the back button, a **Console** menu
  (screens, fit to screen, full screen, keys, chat, files, sound, tools,
  quality), the frame rate and End. Before, most buttons were cut off,
  and the screen menu's "▾" was all that showed of it. Chat opens under
  the picture.
- The soft keyboard no longer flickers open and shut: as it slid up it
  covered the field for a moment, and the app took that as the field
  letting go of it.
- The Android app no longer offers an ID and password: it can't be
  controlled from a computer yet, so trying only failed. Its Bridge says
  so, and Config leaves out the incoming access settings.

## 0.8.0 — 2026-10-18

### Android, first steps
- The app builds for Android and runs there: the same console, through a
  small Java activity (`apps/slipstream-android`,
  `scripts/build-android.sh`). It keeps clear of the status bar, the
  camera cutout and the keyboard, types through the soft keyboard, opens
  `slipstream://` station links and plays remote sound. On the emulator
  it goes online and holds a session at 60 fps. Not for users yet: the
  layout is still the desktop's, and touch control of the remote screen
  comes next (issue 09).
- The station's download page offers the Android app (and picks it for
  phones), with how to install it: Android asks once to let the browser
  install apps. The APK is served exactly as built, so its signature holds;
  *Connect this app* on the page links it to the station. It's signed with
  a release key of its own, made on the first build (kept beside the update
  key; back it up, since Android only updates an app signed with the same
  key). The Android app isn't in the update manifest yet: it can't install
  updates itself.
- `scripts/clean.sh` also clears cross-compiled development builds
  (Windows tests, macOS checks), which it used to leave behind.

## 0.7.1 — 2026-10-17

### Windows capture stays on DXGI
- Only the first session after the host started got DXGI duplication.
  xcap's recorder kept a background thread, still holding its
  duplication, after a session ended, so later sessions couldn't
  duplicate the screen and fell back to GDI. On the Server 2016 VM that
  was 35–50 ms a frame, about 20 fps. Windows now captures with its own
  DXGI duplication (`win_dxgi.rs`), created and released by each session.
  It keeps one staging texture, copies once out of it, and hands BGRA
  straight to the encoder: xcap made about four copies plus a
  colour-swap pass per frame. That's part of issue 15.
- Without the service too: if duplication isn't available, GDI fills
  in, and duplication is tried again after 2 s (after five failures, once
  a minute).
- The host's figures in the viewer start with its version
  ("Slipstream 0.7.1 (build …)"), so the log shows which build they come
  from.

## 0.7.0 — 2026-10-17

### 60 frames a second on slow computers
- The video encoder now uses OpenH264's camera mode rather than its
  screen-content mode. Measured on 2 cores at 1280x800 with scrolling
  text, it takes 1.2 ms a frame instead of 3.2, and it uses extra cores,
  which screen mode ignored. It's a little softer while text scrolls
  (29.8 vs 32.3 dB) and much sharper once it's still (49 vs 36 dB). On
  the slow virtual machine that prompted this, encoding (23 ms a frame)
  was what held video at about 35 frames a second.
- Adaptive resolution: if encoding still can't keep up with the frame
  rate, moving pictures are encoded smaller (down to half size), and the
  size climbs back as soon as there's room. A third of a second after the
  picture stops, a full-size frame follows, so text at rest is always
  sharp. The host logs each change ("encoding moving pictures at 60%
  size").
- `crates/slipstream-codec/examples/encode_bench.rs` compares encoder
  settings for speed and quality.

## 0.6.2 — 2026-10-17

### Seeing where video time goes
- The viewer asks the host how fast its video stages run: screen
  capture (and how: DXGI or GDI), encoding, waiting for a new screen
  frame, and waiting for the viewer. The stats tooltip shows them, and
  every 30 seconds the viewer's log gets one line with the link's frame
  rate, bitrate, round trip, path and decode time plus the host's
  figures. `slipstream connect` prints them too. Older hosts just don't
  answer.
- The toolbar shows the bitrate in kbit/s below 1 Mbit/s. A still screen
  streams at a few dozen kbit/s, which read as "0.0 MBPS".

## 0.6.1 — 2026-10-17

### Faster video from the Windows service
- With the service, the host captured the screen as a full GDI screenshot
  every frame, through a library call that made a new screen-sized bitmap
  each time and swapped every pixel's colour bytes. On a machine without
  a graphics card that capped video at about 20 frames a second. Now:
  - DXGI Desktop Duplication on the normal desktop, as the app already
    uses without the service. It's fast, and costs nothing while the
    screen is still.
  - On the login screen and UAC prompts, which duplication can't follow,
    a GDI capturer that keeps one bitmap and hands frames on as they are.
  - The host switches between them as the desktop changes.
- The host logs its pace every 30 seconds (frames a second and
  milliseconds per frame, for capture and for encoding), so a slow stage
  shows in the log. *Config → Service log* opens it.

## 0.6.0 — 2026-10-17

### Service install, the remote pointer, lighter software drawing
- Installing the service over an older one no longer fails when the
  installed program is still running (the tray icon at sign-in, or the
  old service's host): it's moved aside and replaced, and the leftover
  is removed next time. When an install or removal does fail, the app
  now shows the actual reason instead of an exit code.
- The remote pointer no longer vanishes on a computer with no mouse
  plugged in (a server or VM reached only remotely). Windows hides the
  pointer there unless another remote tool's virtual mouse is present,
  so it disappeared once TeamViewer had left. It's now drawn as the arrow.
- On the software renderer (Mesa llvmpipe), the console animates at 8
  frames a second (2 when not focused) instead of the display's rate.
  Clicks, typing and remote video still redraw at once. Before, even
  an idle window kept the processor busy.
- The log reads better: local time, no module paths, an identical
  repeating line written once with "… repeated N more times". Windows
  refusing remote input (an administrator window in front, which only
  the service can control) is reported once, with that explanation,
  instead of an error per mouse move.
- System information: each adapter's IPv4 address, subnet mask, IPv6
  addresses (link-local marked) and gateway on lines of their own under
  it. A virtual machine shows as one (VMware, Hyper-V, VirtualBox,
  QEMU/KVM, Xen, Parallels): its "motherboard" is the hypervisor's
  made-up one (VMware's Intel 440BX), not the host's.
- Scrollbars are wider and solid (lavender, orange on hover or drag).
- Progress bars (update download, file transfers) are console bars whose
  text reads black over the fill and light over the track. Before, it was
  light orange on bright green. The update bar shows percent and size.
- Config → Windows service shows the service's real state (Running,
  Starting…, Installed but not running, Not installed), kept current.
  Before, a stopped service read "Not installed". A stopped one offers
  *Start* and *Remove*. Install now checks that the service keeps
  running, and if it doesn't, says so with the end of the service's
  log. An app started while the service is still starting no longer
  hosts beside it, where the two would push each other off the station.
- A computer no longer gets a new ID when its identity file can't be read
  for a moment (Windows antivirus scanning the copy the service install
  just made). Before, any failed read made a new identity, so the
  service turned up on the station under a different ID from the app's,
  and the app's ID read offline. Now only a missing file makes a new one;
  an unreadable one is retried and then reported. Install also checks
  its copy matches.
- While the service hosts, the Bridge shows the ID the *service* is
  registered under (it publishes it, readable by every user, in
  `ProgramData\Slipstream Remote\public`). If that differs from the
  app's own ID, the Bridge says so and how to make them match. Before,
  it showed the app's ID, which partners then found offline.
- A failed link is written to the log, with its reason.
- One host per computer: once the service is installed it is the host,
  whether or not it's running at that moment. Before, an app started
  while the service was stopped hosted too, under the same key. The two
  pushed each other off the relay, and links failed with both saying
  they were connected. Quitting such an app also marked the computer
  offline. Apps that only connect out (the app while the service
  hosts, `slipstream connect` and other command-line tools) use a
  throwaway key, so they never collide with the computer's host.
- The app keeps an installed service running: if it's stopped, the app
  starts it (no administrator prompt) and logs that. The Bridge shows
  the service's live state with *Start the service* when it's down, and
  Config's buttons follow the live state too.
- The service logs to `ProgramData\Slipstream Remote\public`, readable
  by every user. *Config → Service log* opens it (or the old,
  administrators-only log from before build 34).
- The app no longer starts the service while it's being installed,
  started or removed. An install stops the service to replace the
  program, and starting it in between ran the old program and failed the
  install's own start.
- Reinstalling the service failed with "Access is denied" on the
  identity, and older builds could give the computer a new ID. Each
  install set the profile's permissions file by file (`icacls /T`). On a
  reinstall that left the files already there with no permissions at
  all, so the install couldn't replace the identity and the service
  couldn't read it. The folder's permissions are now set on the folder
  alone and everything inside is reset to inherit them. The service runs
  that repair whenever it starts, so damaged installs heal. The identity
  is now swapped in as a fresh file instead of copied over the old one.
- Versions: semantic versioning from here on (see the top of this file).
  Each station build is a release with its own version.
  `scripts/release-version.sh` raises it, and the station build refuses
  unreleased changes. The Windows .exe's version info now comes from
  Cargo.toml, with the build number as its fourth part.
- When the service won't install or start, Config (and the Bridge) shows
  Windows' own explanation, selectable and with *Copy*: the service's
  state and exit code, its command line, and the Service Control
  Manager's messages about it from the System event log. Console tools
  the service code runs no longer flash a window.
- The service may be started by signed-in users (not stopped or changed),
  so *Start* on a stopped service works without the administrator
  prompt, falling back to reinstalling if needed. After an install the
  app also checks that the service is running and starts it if not.
  `slipstream service start` does the same from a command line. The
  service log records its build when it starts and why it stopped.

### Windows, file transfer and the console look
- With the Slipstream service installed, the app starts hidden in the
  tray at every user's sign-in and stays there when its window is closed;
  *Config → Tray icon* turns that off per user. Removing the service
  removes the sign-in entry.
- About → *Check for updates* shows that it's checking, and a found
  update right there (with *Install & restart*): before, the banner only
  appeared on the Bridge, so from About nothing seemed to happen.
- System information: subnet masks, default gateways and DNS servers
  (Windows adapter table; Linux routing tables and the resolver's real
  upstream servers; macOS `route`/`scutil`).
- The file transfer window no longer grows back to the bottom of the
  screen: a fraction of a pixel of overshoot each frame (the panes'
  footer and text heights) fed back into its size. It's laid out with
  panels and keeps slack now.
- Dialogs have a console frame: header band with the title and a Close
  segment, a rail down the left joined by elbows, and a footer band.
  Scrollbars are a solid lavender bar on a dark track (orange while
  dragged).

### Technician accounts, saved devices, several stations
- Stations have technician accounts (admin page → **Technicians**). In the
  app, *Config → Stations* signs in to any number of stations, also other
  organisations', whose access key the sign-in hands over.
- **Saved devices** on the Bridge: each technician's list per station,
  kept on the station (follows you to any computer), with online lamps,
  notes, and optionally the device's password for one-click connecting.
  Saved passwords are sealed in the app (Argon2id key from the sign-in
  password, XChaCha20-Poly1305, bound to the device ID): the station
  stores them without being able to read them. ★ on a recent link saves
  it. Station admins manage a **shared** list, from the admin page or the
  app.
- Connecting goes through the device's own station, several at once;
  Reconnect remembers which.
- New API ops `login`, `account`, `device_save`, `device_delete`,
  `shared_save`, `shared_delete`, `logout` (before the access-key check;
  tokens stored hashed; rate-limited). CLI: `sign-in`, `sign-out`,
  `saved`, `save`, `connect --station`.
- Dialogs have console headers (colour cap, title, rule, Close pill)
  instead of a grey title bar, and text sits centred in input fields.

### System information
- *Tools ▾ → System information…* shows the remote computer's name, make
  and model, motherboard, BIOS, operating system and build, processor
  (model, cores, speed, use), memory and page file, graphics cards (with
  their memory and driver), drives and free space, temperatures and
  network adapters. It updates every 3 s while open; *Copy all* puts it
  on the clipboard as text, e.g. for a ticket. Windows usually shows
  temperatures only to administrators and the Slipstream service.
- Collected by the host with `sysinfo` (MIT) plus the registry on Windows,
  `/sys` (and `lspci`, `nvidia-smi` when installed) on Linux, and
  `system_profiler` on macOS. A new `StreamOpen::SystemInfo` request,
  appended to the enum, so no protocol bump: older hosts just don't
  answer it.

### From testing build 19
- **The full window on Windows Server 2016** and other machines whose
  graphics can't run it, with nothing to download or press: the Windows
  app carries Mesa's CPU OpenGL driver (llvmpipe; 23 MB more in the .exe)
  and uses it by itself when there's no Direct3D 12, Vulkan or OpenGL it
  can use. The system's OpenGL is tested in a separate process, so older
  graphics cards still draw in hardware. If the software renderer crashes
  or hangs, the next start uses the compact window, with a *Full window*
  button to try again. `SLIPSTREAM_SOFTWARE_RENDERER=1` forces it. The DLLs
  are pinned by checksum (`packaging/windows/softgl.txt`), and OpenGL is
  delay-loaded so Mesa's copy is used rather than System32's.
- Closing Slipstream on Windows ends the process. Before, it could stay in
  Task Manager without a window: the compact window's Quit button, a
  relaunch after an update, or closing during a session left its message
  loop running (the "destroyed" message arrived while its handler was
  busy), and exiting could hang in a DLL's cleanup or while the async
  runtime waited for blocking work.
- When the software renderer can't draw from the app where it's installed
  (seen on a real Windows Server 2016: Windows then takes System32's
  OpenGL for the window's pixel format), the app copies itself next to
  the Mesa files, Mesa's supported layout, and restarts from there. If
  even that fails, the compact window shows OpenGL's own error.
- Restarting after an update from the compact window no longer depends on
  the old copy finishing its shutdown, which could leave a windowless
  process behind; shutdown itself now gives up after 3 s.
- **Full screen**: the toolbar's menus no longer vanish as you move into
  them; Ctrl+Alt+Enter leaves (or enters) full screen and is never sent
  to the remote computer; leaving the session for the Bridge or another
  page brings the window back, instead of a full-screen Bridge with no way
  out.
- When the remote computer is at its lock screen or a UAC prompt, or
  Ctrl+Alt+Del is sent, and it doesn't run the Slipstream service, the
  viewer is told why the screen is black or nothing happened, and what
  fixes it (Windows hides those screens from normal apps).
- The compact window's ID and password can be selected and copied.
- The compact window's title fits long organisation names on one line
  ("SLIPSTREAM REMOTE · SECTION 31 - TECH" lost its last word), and the
  window says why the full window couldn't start.

### Session tools
- **Copy and paste files** between the computers, like text. Copy files
  in Explorer, Finder or a Linux file manager, click into the remote
  screen and press Ctrl+V: they're uploaded onto the remote clipboard and
  pasted there. Files copied on the remote computer are fetched onto this
  computer's clipboard (up to 64 MB / 500 files at a time; more than that
  is left to *Files*). Needs *Clipboard* and *Files* allowed on the host.
- **Privacy mode** (*Tools ▾* in the session bar): blacks out the remote
  computer's own screens while you work, with a note saying who is
  connected. The black screen is hidden from capture, so you still see the
  desktop. Its keyboard and mouse are blocked too when the host runs as
  the Slipstream service. Windows 10 2004 or later; it switches off when
  the session ends.
- **Port forwarding** (*Tools ▾ → Port forwarding…*, or
  `slipstream connect --forward 13389:localhost:3389`): a port on this
  computer that reaches a service on the remote computer or its network,
  such as Remote Desktop or a router's admin page. Each connection gets a
  QUIC stream of its own. Off unless the host allows it under *Config →
  Permissions → Port forwarding*.
- `PROTOCOL_VERSION` 5: every computer needs this version.

### Sound
- The remote computer's sound can be played on the viewer: a **Sound**
  toggle in the session bar, and a default in *Config → Viewing* (off
  unless you switch it on). The host can refuse it under *Permissions*.
- Opus at 96 kbit/s in 20 ms QUIC datagrams (a lost packet is concealed,
  never waited for), with a 60 ms jitter buffer. libopus is vendored and
  built with `cc`, like OpenH264.
- Hosts: Windows (WASAPI loopback) and Linux (PulseAudio, also on PipeWire
  desktops; loaded at runtime, so the binary still needs no audio
  libraries). Mac hosts can't share sound yet; Macs can play it.
- `PROTOCOL_VERSION` 4: both computers need this version.

### Session bar
- The screen buttons are labelled *SCREEN*, with each screen's name and
  size in the tooltip.
- The Bridge button shows the Slipstream delta pointing back, not "◀".
- The bar adapts to the window width instead of overlapping: compact stats
  first, then tighter buttons, then a screen menu.

### Windows
- **Slipstream service** (*Config → Incoming access → Windows service*, or
  `slipstream service install`): unattended access that includes UAC
  prompts, administrator windows and the login screen, from boot. A
  LocalSystem supervisor keeps a host running in the console session as
  SYSTEM; the host follows the input desktop, and Ctrl+Alt+Del is generated
  for real (`SendSAS`). Same ID as before; settings in a profile only SYSTEM
  and administrators can read; updates install themselves.
- Windows Server 2016 and other machines wgpu can't draw on (its Direct3D
  12 backend needs Shader Model 6, which Windows 10 1607 doesn't have)
  get a compact window instead of nothing: built from plain Win32 controls
  in the console style (the app's fonts, pill buttons, colour strips). It
  shows the ID, password and link status, takes *Connect this app* links
  and installs updates; the computer can be controlled as usual.
  `SLIPSTREAM_LITE=1` forces it.
- Elsewhere the app falls back to a software renderer when there's no GPU,
  and any start-up failure shows a message box.
- The C runtime is linked in (no Visual C++ redistributable needed), and
  the .exe has a manifest (themed controls, per-monitor DPI, Windows 10/11).

### Security
- Updates are signed. The station build script signs every app in the
  manifest with a release key that stays on the build machine, and apps
  install only updates signed by the key they were built with. Before
  this, anyone who got into the web host could have pushed their own app
  to every client.
- Password guesses sent over many connections at once are now counted one
  by one, so they hit the lockout like any others. Before, parallel
  connections could get several extra guesses in before it started. A
  viewer that doesn't answer the password challenge within 10 s is
  dropped.

### Performance
- OpenH264 is now built with its SIMD assembly (builds need `nasm`; the
  build script refuses to run without it). Encoding is 2.2x faster, decoding
  about 1.3x (4K: 27 → 12.5 ms per frame).
- A fully moving picture streams at up to 60 fps instead of about 17: the
  encoder keeps every frame while the link keeps up, and only drops frames
  once the connection is congested or a fixed bitrate was chosen.
- Bitrate changes no longer rebuild the encoder or force a keyframe.
- The in-flight frame limit follows the link's base round trip, not one
  inflated by queueing.
- Control and input go before video, and video before file transfers.
- Capture reuses frame buffers instead of allocating one per frame, and the
  X11 host skips unchanged frames.
- PipeWire is asked for no more frames than the session uses.
- The viewer shows frames one display refresh sooner.

### Fixes
- Sessions could break when a large message (clipboard text) arrived over a
  slow link while video was flowing: a half-read message was dropped.
- Screens bigger than 4K (5120×1440 ultrawides, 5K) couldn't be shared;
  they are now scaled to fit.
- A frame the encoder skipped could leave the viewer with a stale picture
  once the screen stopped changing.
- Raising the frame rate (e.g. *Low bandwidth* → *Balanced*) didn't speed
  up capture; it now restarts at the new rate.
- On a Windows PC in light mode, the app used egui's default (small) text
  sizes.
- A normal disconnect showed as "connection lost: closed by peer". The
  goodbye message now arrives first, and either side says who ended it.
- "Waiting for the remote side to allow screen sharing" only appears when
  there is a prompt.
- `slipstream update` and `connect` close their connection on errors
  (no more "Endpoint dropped" error lines).

### Downloads and setup
- Signed apps and the Mac app are served exactly as released (one file for
  everyone, so signatures stay valid and browsers stop flagging every
  download as "uncommon"). They connect to their station by themselves,
  from the download address the browser recorded on the file. Failing that,
  there's a **Connect this app** button (a `slipstream://` link, registered
  on Windows and Linux) and a **setup code** on the download page. Codes
  last 30 days and are cancelled by renewing the access key. Unsigned builds
  still carry the settings inside the download.
- New on the Bridge when no station is set: a *Connect to your station* form.
  Config has a *Setup code* field.
- macOS: `scripts/build-macos.sh` builds a universal, ad-hoc signed
  `Slipstream.app`. The app compiles for macOS for the first time, after a
  fix to the capture thread. Updates replace the bundle's contents instead
  of writing a zip over the executable.
- Releases: `.github/workflows/release.yml` builds all three platforms from
  a tag and has SignPath sign the Windows app. `build-station.sh
  --from-release DIR` assembles a station from such a release, checking the
  apps trust this machine's release key.

### Interface
- The local computer is "This device" ("station" now always means the
  organisation's server). Network settings explain themselves without
  developer jargon.
- Station pages use the app's body font, and themed checkboxes.

### Tools
- `tools/slipstream-release` creates the release key and writes the
  signed manifest; `build-station.sh` uses it.
- `slipstream info` shows which release keys the app trusts.

## 0.5.0 — 2026-10-16

The first working release. It was built from scratch in a day and tested
between Linux (KDE Wayland) and Windows 11.

### Remote control
- TeamViewer-style access: permanent 9-digit IDs, one-time passwords that
  change after every session, optional unattended password.
- End-to-end encrypted QUIC (iroh) with NAT hole punching and relay
  fallback. Passwords are checked with SPAKE2 bound to both device keys, so
  they never cross the network and the server can't learn them.
- H.264 (OpenH264, multi-threaded) with GPU colour conversion, ack-paced
  frames (no queueing lag) and adaptive bitrate. Presets: Balanced, Speed,
  Quality, Low bandwidth.
- Mouse, wheel and keyboard by physical key (works across layouts); special
  keys menu (Ctrl+Alt+Del, Alt+Tab, Windows key, …); multi-monitor
  switching; full screen.
- The host's mouse pointer is shown in the video on every platform. On
  Windows it is drawn in by Slipstream, because Windows capture leaves it
  out.

### Files, clipboard, chat
- Two-pane file manager: browse both computers, send and receive files and
  whole folders, make folders, progress and cancel.
- Drag files from your desktop onto the remote screen; they land in the
  folder under the pointer (Explorer windows on Windows hosts).
- Clipboard text sync both ways; chat both ways. On the controlled
  computer, chat opens in its own window.

### Stations (self-hosted service)
- A station is one PHP web folder per organisation. It has a download page
  with preconfigured apps, a private device directory, its own relay
  (started by PHP, routed through `.htaccess`) and an admin page with
  setup, health checks, devices, settings and access-key rotation.
- Runs on ordinary hosting (Virtualmin, cPanel) without Docker, root or a
  database server. Also available as a standalone `slipstream-server`
  binary.
- Private stations: apps carry the station's access key, and outsiders
  can't use the directory or relay.
- Downloads are named after the organisation
  ("Slipstream Remote - Acme IT.exe").

### Updates
- Apps update themselves from their own station: they check 20 s after
  start and every 6 h, verify the SHA-256, swap themselves in and restart,
  keeping their ID and settings. `slipstream update` does the same from the
  command line.

### Platforms and robustness
- Linux: one portable binary (glibc 2.31+) with no required system
  libraries. Wayland through the desktop portal (permission remembered),
  X11 through MIT-SHM and XTest.
- Windows 10/11: single .exe with icon and version info. SmartScreen warns
  because it isn't signed yet.
- Works with a wrong system clock: certificates are checked against the
  station's time.
- Single instance per profile. Closing the window quits; staying in the
  tray is opt-in (and turned on with *Start with system*). Log file in the
  settings folder.

### Interface
- Starship-console theme with its own logo. Animates at the display's
  refresh rate; readouts roll smoothly; live session timer.
