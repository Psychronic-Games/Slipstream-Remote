# Getting started with Slipstream Remote

This guide takes you from nothing to your first remote-support session:

For a quick connection, download the app from
[Slipstream Public](https://public.slipstreamremote.com). It connects to the
public station automatically. Share the ID and one-time code with your partner.
When using a self-hosted download, its station is selected by default. Tabs
above **Your ID** and **Establish link** switch both panels to **Slipstream Public**;
use the same station on both computers when entering an ID. Each station issues
its own ID, so the numbers can differ. Public and private IDs use the same local
passwords and permissions.

To run your own service:

1. [Set up your station](#1-set-up-your-station) — once, on your web server.
2. [Get the app onto your clients' computers](#2-install-the-app-on-your-clients-computers).
3. [Connect and take control](#3-connect-to-a-computer).
4. [Keep everything up to date](#4-keeping-up-to-date).

Plus [unattended access](#unattended-access), [settings](#app-settings) and
[troubleshooting](#troubleshooting).

**Who does what?** The *station* is your own small website (for example
`support.yourcompany.com`). It hands out the app, keeps a private list of
your clients' computers, and relays connections that can't go direct.
Whoever runs IT sets it up once. Everyone else just downloads the app from
it.

---

## 1. Set up your station

Follow the **[station setup guide](STATION-SETUP.md)**: download
`slipstream-station.zip` from the latest GitHub release, upload it to a
(sub)domain with PHP 8 and HTTPS, open `/admin/`, and check that the status
page is green. It takes about 15 minutes, and the station keeps itself up to
date after that.

---

## 2. Install the app on your clients' computers

Send your clients to your station's address, e.g.
`https://support.example.com/`. The page offers the right download for their
computer. Desktop downloads normally link to the station automatically;
Android uses **Connect this app** or a setup code:

- Unsigned Linux/Windows apps carry your station's settings inside the download.
- Apps marked as code-signed and Mac bundles are served unchanged. Supported
  desktop browsers record the download address on the file, which the app
  uses to link to the station. Android APKs are also served unchanged.
- If that didn't work (say the file was copied to a USB stick), the app
  asks for a station. The download page has a **Connect this app** button,
  and also shows your station's address and a **setup code** (like
  `K7MQ-2XPA`) to type in instead. Codes last 30 days; renewing the access
  key cancels them.
- An app already linked to another private station asks before a
  **Connect this app** link moves it (*Switch station?*), so a link on some
  other web page can't take a computer away from its provider. Typing an
  address and code into **Link to my organisation** switches straight away.

### Windows (7 SP1, 8.x, 10, 11)

1. Download and open `Slipstream Remote - <your org>.exe`. It is a single
   file and doesn't need installing.
2. The app is not code-signed yet, so Windows SmartScreen may warn about it.
   Choose **More info → Run anyway**.

### Linux

1. Download `Slipstream Remote - <your org>`.
2. Make it executable: right-click → *Properties* → *Allow executing as
   program*, or run `chmod +x "Slipstream Remote - "*`.
3. Run it. The first start adds Slipstream to the application menu.

The portable Linux build targets x86_64 with glibc 2.31+ (Debian 11,
Ubuntu 20.04 and newer). Optional capture libraries do not need installing
alongside it. ARM Linux builds are not distributed yet, and the older
Debian-server startup check remains open.

- **Wayland** (KDE, GNOME, …): Slipstream prepares screen access at startup,
  before anyone connects. Choose a screen and *Share/Allow* in the desktop's
  prompt. You can also use **Config → Screen permission → Approve now**;
  **Reset / approve again** lets you change the selection when no incoming
  viewer is connected. Access remains ready while Slipstream runs in the tray.
  Permission is remembered across starts when the desktop supplies a restore
  token; some desktops require approval again after a restart or reboot.
- **X11**: works without any prompt.

On KDE, an update can leave the desktop's screen-sharing process running
against old Qt libraries. Slipstream detects that mismatch and refreshes the
portal automatically when it reports no active sessions or dialogs. If
another application is using it, close that sharing session and choose
**Approve now**, or sign out and back in. A stalled approval now times out
with recovery instructions; **Cancel request** releases it immediately.

After its first normal launch, Slipstream installs a per-user file icon as
well as its application-menu/tray icons. Supporting file managers recognize
the executable even when the station renames it. A fresh download on a new
Linux account may show a generic executable icon until it has run once;
refresh the folder if its icon is cached.

Debian uses the same `.desktop` launcher and MIME icon standards as other Linux
desktops. On a minimal Debian installation, install the desktop helpers with
`sudo apt install shared-mime-info desktop-file-utils xdg-utils`, then close and
reopen Slipstream as your normal desktop user (without `sudo`). This registers
icons for that user; running only the headless host does not install a launcher.
The application menu is the reliable place to launch it with its icon. A raw
executable's file icon depends on the file manager's MIME support and may stay
generic until registration and a folder refresh. With an older Slipstream build
that already ran before the helpers were installed, refresh its registration
manually: `update-mime-database "${XDG_DATA_HOME:-$HOME/.local/share}/mime"`.

### macOS (12 or newer, Apple Silicon or Intel)

One universal app runs natively on both kinds of Mac. It runs on a real
Intel Mac; sharing and controlling a Mac are still being verified
([issue 03](issues/03-macos-app.md)).

1. Download the zip, open it and move **Slipstream** to *Applications*.
2. Open it. The app isn't notarised by Apple yet, so macOS refuses the
   first time: go to *System Settings → Privacy & Security* and choose
   **Open Anyway**.
3. Allow **Screen Recording** and **Accessibility** when asked (also under
   *Privacy & Security*). Both are needed for someone to see and control
   the Mac. Restart the app after granting them.
4. To use your organisation's station, press *Connect this app* on its
   download page once the app has been opened, or choose **Link to my
   organisation** on Bridge and enter the address and setup code shown on
   the page.

Until the app is notarised, macOS may ask for these permissions again after
an update.

### Android (8 or newer): preview

The Android app can control computers and share the phone's screen with a
computer. It works on real phones; sound, clipboard and files from a phone
and self-updates are still to come ([issue 09](issues/09-android.md)).

In a viewer session the phone works as a **trackpad**: a pointer of its own
that you slide with one finger anywhere on the screen. Tap to click where
the pointer is, tap and then slide to drag, and tap with two fingers (or
hold one) to right-click. Two fingers scroll the remote screen, and a pinch
zooms in; zoomed in, the view follows the pointer, and **FIT** puts the
whole screen back. The pinch works anywhere, the black bars included. The
button beside the keyboard switches to **direct touch** (tap exactly where
you want to click, hold to right-click, drag to drag; two fingers then move
a zoomed view) and back.

The **keyboard** button types on the remote computer with the phone's
keyboard, and adds a bar of keys a phone doesn't have: Ctrl, Alt, Shift and
Win (tap one, then the key or letter it goes with, for shortcuts like
Ctrl+C), Esc, Tab, arrows, Delete, Home/End, Page Up/Down and F1–F12.
Hosts before 0.38 type what a US keyboard would. Screens, Files, Tools and
the rest are under **Console**.

1. Open the station's page on the phone and tap **Download** (the page
   picks Android by itself).
2. Open the downloaded file. The first time, Android asks to let your
   browser install apps: choose *Settings*, turn on **Allow from this
   source**, go back and choose **Install**. No developer options are
   needed. Play Protect may offer to scan the app; let it.
3. Back on the station's page, tap **Connect this app**: the app opens and
   links to the station. (Or type the address and setup code in it.)

To let a computer see the phone, tap **Start sharing**, approve Android's
screen-sharing prompt and give the viewer the phone's ID and password.
After linking the station, **Bridge → This device → Enable remote control**
opens Android Accessibility settings while remote input is disabled. The nearby
**App info** button opens Slipstream's own Android settings, where **Permissions**
manages its app permissions. On Android 13+, sideloaded apps may first need
**App info → ⋮ → Allow restricted settings**. Input also requires active
full-display sharing; partial-app capture is view-only.

The foreground notification can stop sharing. New capture after an app or
phone restart needs approval again, even with a saved password. Android
hosting currently uses software H.264; host audio, clipboard, files and
self-update are pending. To update, download and install the newer APK from
the station using the same signing certificate; settings and identity are kept.

### What your client sees

The **Bridge** page shows:

- **Your ID**: a 9-digit number, e.g. `829 918 930`. It stays the same for
  this computer.
- **One-time password**: changes after every session, so an old password
  can't be reused. (If the network cuts a link off, the person who was
  connected can reconnect with it once, within a couple of minutes, without
  being asked to allow it again.)
- A status light: **Online — ready for link** when the station has
  registered the computer.

Your client reads both to you over the phone. While someone is connected, a
red **Inbound link** banner shows who it is and for how long. It also has
**Chat** and **Terminate** buttons, so the client can end the session at any
time. A technician who only opened a chat (see
[Chatting without connecting](#chatting-without-connecting)) shows as
**Inbound chat** and *linked for chat only (screen not shared)*; if they then
connect, the banner changes and the client is told that they can now see the
screen.

---

For voice/video calls, group chat and Android camera assistance, open
**Meetings**. See [Meetings and Show me](MEETINGS.md) for invitations, incoming
calls, device selection and screen-sharing previews. Meetings and remote
support links run independently.

## 3. Connect to a computer

**Allowing a link.** On Slipstream Public, a link made with the one-time
code waits until the person at the computer presses **Allow**. The prompt
names the connecting device (a name its owner chose, so it proves nothing)
and warns about phone scams. It declines by itself after a minute, and a
declined code is replaced straight away. Station admins can ask for the same
on their station (**Settings → Ask the person at the computer**), and anyone
can switch it on for their own computer (**Config → Ask before links**). The
unattended password never asks, so computers nobody sits at keep working.
On the Windows service, the prompt appears in the signed-in user's session;
at the login screen, use the unattended password.

The device's one-time code and its optional unattended password both work
with the same ID. A code changes after a session ends; changing it does not
change the unattended password or disconnect an existing controller. Windows
service hosts show their code in the signed-in user's app, with Copy and New
controls. The desktop app updates an older installed service automatically;
Windows may ask for administrator approval. **Config → Windows service →
Apply settings** sends saved station and unattended-access settings to it.
The service doesn't need an unattended password: while someone is signed
in, the one-time code shown in their app works. For access at the login
screen after a restart, set an unattended password and press **Apply
settings** (connected through the service, you can answer that Windows
prompt yourself).

Desktop links start as tabs by default. Switch workstations from the strip
below the title bar, or select **Bridge** to return to the console. Drag a tab
along the strip to reorder it; drag it outside the strip and release to open
a floating window. Drag tabs between the console and any floating window,
or between floating windows, to combine them into groups at the highlighted
position. Tear a tab out of any group to create another window. These moves
keep the existing link.

Choose **Config → Viewing → New links → Tabs / Separate windows**, then
**Save configuration**, to set the default for future connections. Existing
links keep their current layout. You can mix tabbed and floating sessions.
**Pop out**, **Dock**, and the tab's right-click menu provide the same moves
without dragging; at compact widths, Pop out / Dock are under Console.
**Links → Open window / Focus window** remains available. Closing one tab
ends that workstation's link and retains the other tabs in its group.
Phones keep embedded tabs; separate native windows require desktop support. On systems that withhold
cross-window pointer positions, use the Dock action if dragging back is
unavailable. The title bar identifies the workstation; picture quality and
FPS/latency sit together on the session toolbar.

The **+** follows the last session tab, or sits beside **Bridge** when no
sessions are open. It opens **New link** in the console or from a floating
session window. The new connection opens in the group where you pressed +,
including after a password prompt, even when the default is Separate windows.
Saved systems appear in their private/shared groups, including
empty groups; expand **Recent links** or **Link by ID** for other connections.
Search systems by name, ID, group or station. Online lamps show cached
presence; **Refresh devices** fetches the lists again. Saved passwords use
the existing one-click connection; other devices ask for their password.
You can also enter an ID/password directly and choose a signed-in station.
New recent links remember their station, including identical IDs on different
stations; older recent entries use this app's station.

On Bridge, each signed-in station's **Saved devices** panel has **+ Group**
and **+ Device** controls. New groups can be empty and follow your technician
account to other computers. Expand a group and choose **Add device** to start
with that group selected. **Remove empty group** removes an unused group;
move its devices elsewhere first. Changing a shared device's name, group or
notes still requires a station administrator; anyone can change their own
saved password for it. Configuring a relay address alone does not sign in a
technician; use **Config → Stations** if its saved list is not visible.

The search field at the top of **Saved devices** filters all signed-in stations'
private and shared lists by device name, ID, group or station. Searches ignore
case; use several words to narrow the results. Matching groups open while you
search. **Clear** restores the full list. The **+ / New link** picker also has
search.

1. Open Slipstream on your own computer. You download it from the same
   station page.
2. On the **Bridge** page, under **Establish link**, enter the client's
   **Partner ID** and **Password**, then press **Engage**.
3. Their screen appears. **Click into it to take control.** Your mouse and
   keyboard now go to the remote computer.
4. To get your keyboard back, click the toolbar or switch to another window.

The toolbar along the top:

| Button | What it does |
|---|---|
| **Bridge** (the delta pointing back) | Back to your home page. The session keeps running and is listed under *Links*. |
| **Screens ▾** | Shown when the remote computer has several screens. Each ticked screen has a **tab of its own** (a monitor with the screen's number), so a two-screen computer opens as two tabs. Untick a screen (or close its tab) to leave it out. Drag a screen's tab out, or use **Pop out**, to see it in a window of its own: one remote screen on each of your monitors. Only the screens on view stream; the others pause until you look at them again. A host before 0.38 shows one screen at a time: the other tab then offers to switch to it. |
| **Full** | Full screen. Move the mouse to the top edge to bring the toolbar back; **Ctrl+Alt+Enter** leaves full screen too. |
| **Keys** | Send keys your own computer would catch: Ctrl+Alt+Del, Alt+Tab, the Windows key, Alt+F4, Print Screen, Ctrl+Esc. |
| **Chat** | Text chat with the person at the remote computer. On their side it opens in its own window. |
| **Files** | The two-pane file manager: your computer on the left, theirs on the right. Select files or folders and send them either way, or make folders. |
| **Sound** | Play the remote computer's sound here, or stop. The default is under *Config → Remote sound*. |
| **Tools ▾** | **Privacy mode** blacks out the remote computer's own screen while you work (Windows 10 2004 and later). **Port forwarding** opens tunnels, see below. **System information** shows its hardware, manufacturer serial number, OS, drives, temperatures and network, updating live, with *Copy all* for tickets. |
| **Balanced ▾** | Quality preset: *Balanced*, *Speed* (lowest delay), *Quality* (sharpest picture) and *Low bandwidth* (slow connections). |
| Stats | Frames per second, bandwidth (kbit/s below 1 Mbit/s), round-trip time, and **DIRECT** or **RELAY** (whether traffic goes peer-to-peer or through your station). Hover for decode time and, from 0.6.2 hosts, the remote computer's own figures: capture, encoding, and waiting for a new screen frame or for you. Every 30 s the same figures go to this app's log. The Speed preset can reduce moving-picture resolution on a slow host and sharpen it once motion stops. Balanced and Quality retain full picture resolution. |
| **End link** | Disconnect. |

The remote computer's **Serial number** appears under **Computer** and is
included in **Copy all**. The remote host must run a version with serial-number
collection. Windows and macOS read the manufacturer's system serial; Linux
reads it when firmware access permissions allow. Missing, placeholder or
inaccessible values show **Unavailable (not reported or access denied)**.
In a virtual machine, any reported serial belongs to the VM.

**Control an Android phone from a PC:** update both apps, open Slipstream on
the phone and configure/link its station. Its ID and one-time password appear
on Bridge. Tap **Enable remote control** and enable **Slipstream Remote
control** in Android Accessibility settings. If Android blocks the switch,
open **App info**, use its menu to **Allow restricted settings**, then return
to Accessibility. This permission is optional for viewing only.

Tap **Start sharing**, approve Android's capture prompt, then connect from
your PC using the phone's ID and password. After approval Slipstream moves
to the background; tap its sharing notification to return. Mouse clicks tap; held left-button
drags swipe/hold, the wheel swipes, and keyboard typing edits a focused field.
**Keys → Android Back / Home / Recents** navigates the phone. You can switch
phone apps while sharing. **Stop sharing** in Slipstream or its notification
ends access and disconnects viewers. A new capture session requires approval
on the phone; a saved password does not skip that prompt. Protected apps may
hide their content. Android host audio, clipboard and files are not available
in this initial host implementation.

Drops onto a remote desktop or folder automatically open a small LCARS
**Transfers** window. It shows the destination, bytes and progress, then keeps
**Complete**, **Failed** or **Cancelled** receipts. **Confirming** means the
bytes have been sent and Slipstream is waiting for the host's save receipt.
Close hides this window while work continues; **Cancel** stops a job, **Clear
finished** removes old receipts, and **Files** opens the full browser.

**File Transfer** opens in its own resizable LCARS window. Each pane has
**Name** and **Modified** sorting; click the active choice again to reverse it.
Folders stay at the top. Images show mini thumbnails; hover for a larger view.
PNG, JPEG, GIF (first frame), WebP, BMP, ICO and TIFF are supported, along with
passive text previews for common notes, logs and source files. Large,
unsupported or unreadable files keep their console icon. Remote thumbnails
require an updated host as well as an updated viewer.

You can also:

- **Drag and drop** files from your desktop onto the remote screen. They are
  saved into the folder under the mouse pointer: an open Explorer window, or
  the desktop.
- **Copy and paste** text between the two computers. The clipboard syncs both
  ways while connected, unless switched off in Settings. Long text copied
  over there (over 1 MB, up to 32 MB, such as a big log) comes over in the
  background and the session says when it's ready to paste (both computers
  need 0.44 or later). Text you paste onto the remote screen can be up to
  8 MB.
- **Copy and paste files.** Copy files or folders on your computer, click
  into the remote screen and press Ctrl+V (Cmd+V on a Mac): they're
  uploaded and pasted into whatever is in front over there, such as an
  Explorer window or the desktop. The session shows a progress bar while
  they go.
- **Copy files over there, paste them here.** Copy files or folders on the
  remote computer (Ctrl+C in its file manager), then paste them anywhere on
  your computer: the desktop, a file manager, another app. On Linux
  nothing moves until you paste, whatever the size; the files then come
  over straight to where you pasted them, with a progress bar in the
  session window, so keep the link open until the paste is done. On
  Windows and Mac viewers, and Linux without FUSE, copies of up to 64 MB or
  500 files come over as soon as they're copied, ready to paste; use
  *Files* for more.
- **Run several sessions** at once. Each one is listed on the *Links* page.

Files sent without choosing a folder (for example dropped on the remote
window when no folder is under the pointer) land on the receiving computer's
Desktop, or in *Downloads* if there is no Desktop folder.

### Port forwarding

A tunnel makes a service on the remote computer, or on its network,
reachable from yours: its Remote Desktop, a web admin page, a printer or
router. In *Tools ▾ → Port forwarding*, enter a local port (or leave it
empty for any free one), the host as the remote computer sees it
(`localhost` for the computer itself, or an address on its network) and
the port. Then point your program at `127.0.0.1:<local port>`; for
Remote Desktop, `mstsc /v:127.0.0.1:13389`. Tunnels close with the session.

From the command line: `slipstream connect <ID> --forward
13389:localhost:3389` (repeat `--forward` for more).

The remote computer has to allow it: *Config → Permissions → Port
forwarding*, which is off by default.

---

## Technicians: saved devices and other stations

Your station's admin page has a **Technicians** tab: add an account for each
technician there. In the app, under **Config → Stations**, each technician
signs in with the station's address, their username and password. You can
be signed in to several stations at once, including other organisations'
(you don't need their app or access key, only an account there).

The Bridge then shows **Saved devices**, per station:

- **+ Add device**, or **★** on a recent link, saves a device with a name
  and notes. It's kept on the station, so it follows you to any computer.
- Optionally save its **unattended password** too: **Connect** then works
  in one click (🔑 marks those). The password is encrypted on your computer
  with a key made from your sign-in password before being stored on the station.
  If an admin resets your sign-in password, saved passwords are cleared. The
  station receives your sign-in password when you sign in, so someone in
  control of the station itself could open saved passwords: save them only on
  stations you trust.
- Each device has **Connect**, **Chat**, **Meeting** and **Edit**, next to
  its name however wide the window is.
- **Edit** changes your saved password at any time, including for shared
  devices (shown as **Your password**; it's saved in your own list only).
  Technicians who aren't station admins can open **Edit** on a shared device to
  change their password; its name, group and notes stay read-only.
- When a saved password is refused (the workstation's unattended password
  changed, or it was mistyped), the app asks for the current one, with
  **Remember** ticked so it replaces the saved one.
- The lamp shows which devices are online right now.
- **Shared by …** lists groups assigned to your technician account, from the
  station or another technician. On a **private station**, workstations enroll
  automatically in the station when they first register, using their computer
  name in **Ungrouped**. They appear in your shared list only when the group is
  assigned to you; enrollment alone does not share them with everyone. A station
  admin can rename them or change groups using **Edit** in the app or
  **Devices → Edit shared device** on the station. Later heartbeats preserve
  these edits; removing a shared entry keeps it removed.

Automatic enrollment adds a way to find the workstation; connecting still
requires its one-time or unattended password. **Remember unattended password
in my list** also works for shared devices: it saves a personal copy encrypted
with your technician vault key. It never gives the password to other technicians.

The station's **Devices** page shows each workstation's last reported model,
serial number, OS, architecture, processor and RAM.
Click the device ID or **System report** to read its complete last
reported System information, including storage, graphics, networks and connected
devices. Updated hosts send it at startup and every 15 minutes; the station shows
the report time and retains it while the workstation is offline. A live support
session provides current readings. Custom PCs can show a motherboard model and
motherboard serial when system firmware has no usable model or serial.
**Public stations** do not automatically share devices or collect these reports.

**Finding devices.** Beside the search (name, group, ID, serial, version),
the Devices page filters by:

- **Status**: online, offline, or not seen for 30 days.
- **Group** and **System** (Windows, macOS, Linux, Android).
- **Needs attention**: an app older than the station serves (also marked
  *outdated* in the row), a **graphics fallback** (the app on that computer
  is drawing in software, in the compact window, or passed over a graphics
  driver that crashed), no hardware inventory yet, or no group.

Each choice shows how many devices it has, and filters combine with each
other and the search. The view is part of the page's address: bookmark it or
send it to a colleague. **Export CSV** downloads the devices shown, for a
spreadsheet. The Status page's **Fleet** panel counts the same things, and
each figure opens the matching devices.

**Several devices at once.** Tick devices, or press **Select shown** to tick
everything the filters show; then add them to groups, take them out of
groups, assign them to technicians or remove them together. A device a
filter hides is never part of the selection. To clear out computers that
are gone, filter by *Not seen for 30 days*, select what's shown and remove
(or use **Remove** on a single row). A removed device that connects again
simply gets a new ID.

**How a computer draws Slipstream.** A report's Graphics section has a
**Slipstream window** row: the graphics API and adapter the app uses there
("Direct3D 12 · Intel(R) HD Graphics 4600"), and any driver it had to pass
over. A live session's System information shows the same row. With the
Windows service it appears once the signed-in user's app has started.

In the station web console, **Edit workstation → Groups** searches existing
groups and can create another. A workstation can belong to several groups.
The **Groups** page has searchable checkbox pickers for workstations and
technician visibility; save after selecting. Filtering preserves checked choices.
The notes editor has a themed bottom resize bar with mouse, touch and keyboard
control. The Status page presents searchable relay events with wrapped details.

To prepare a particular technician's personal list, open the station's
**Devices** tab and the workstation's **Edit workstation** dialog, use
**Assign to technicians** to search and check accounts, then press **Assign**
(or tick several workstations and assign them together). They can be signed out and the device can be
offline. It appears when they next sign in or refresh their list, with the
station's current name, group and notes. Assigning an existing entry preserves
that technician's custom details and encrypted password; a new assignment
contains no password. The station's **Edit workstation** action changes the
station name/group without overwriting personal labels.

The station's **Groups** tab lists station groups and each technician's personal
groups, including empty folders. Each row identifies its source, workstations,
and the technicians who can see it. Open **Edit assignments**, select one or
more technicians and press **Save group assignments**. The checkboxes show the
saved recipients. Clearing them removes shared visibility; a personal group's
owner always keeps their own group. New and previously unassigned station
groups are hidden from every technician's shared list, including admins, until
explicitly assigned. Ungrouped has its own assignment too.

Assignments follow the source group's current membership on the next app list
refresh, including new workstations, moves and station group renames. A shared
personal group never includes its owner's saved passwords. Group assignments
do not create personal copies; personal devices and passwords that a technician
saved separately or received through an older copy action are preserved when
an assignment is removed. Use **Move station workstations** to organize station
devices. Nonempty station groups must be emptied before removal.

### Chatting without connecting

**Chat** beside a saved device opens a chat-only link: it signs in with the
device's password as usual (saved, or asked for), but the workstation shares
nothing: no picture, sound, clipboard or control. The person there sees
**Inbound chat** and gets the usual chat window when you write. A message
out of nowhere brings that window up in front of whatever they're doing
(minimized or buried, it comes back on top); once they click into it, it's
an ordinary window again. Some desktops (KDE on Wayland) may only flash it
in the taskbar.

The **Subspace chat** panel appears when you open a chat: to the right of
Saved devices on a wide Bridge, above them on a narrow window. It goes away
when you close the last chat. Beside a long list it fits the window and moves
with you as you scroll, so the message box is always in view. Each workstation you chat with gets its own
tab, with a status lamp (green connected, gold connecting, grey closed) and
**◆** for unread messages; **×** closes it. A message arriving while you are
elsewhere shows a notice and marks the tab and the device's **Chat** button.
Messages are labelled with each side's Slipstream (device) name.

The workstation enforces this too: anything beyond chat (files, tools, the
picture) switches its banner to an ordinary inbound link.

**Connect**, in the chat or beside the device, turns the chat into a full
session in place: no new password and no reconnection, and the messages carry
on in the session's chat panel. **Reconnect** reopens a closed chat; **End**
closes it. Chats aren't saved: closing a tab or the app discards them.

### Remote management: restarts, waking, BIOS-level access

**Manage** beside a saved device restarts and wakes it, and reaches its
management controller. That's the separate small computer on servers and
business PCs (Supermicro IPMI/Redfish, Dell iDRAC, HPE iLO, Intel vPro) that
works while the system is off, in the BIOS, or when the operating system
won't start. Set it up under **Edit → Remote management**:

- **Gateway:** another of your saved Slipstream computers on the *same
  network* that stays on, such as a server, an always-on PC or a small box
  running `slipstream host`. It needs its password saved in your list and
  **Port forwarding** allowed. For waking it also needs **Control**,
  **Network scan** and **Wake-on-LAN** allowed (its Config → Permissions).
- **Wake MAC:** the device's network adapter address, for Wake-on-LAN (its
  BIOS and adapter must have wake enabled). System information or a network
  scan from the gateway shows it.
- **Controller:** its kind, its address as seen from the gateway (e.g.
  `10.0.0.20`, or `https://10.0.0.20:8443`), username and password. The
  password is encrypted like saved device passwords.

The Manage menu then offers:

- **Restart**, **Restart in Safe Mode with Networking** and **Restart into
  BIOS setup** (the device must be online, with its password saved and
  Control allowed). Safe Mode needs the Slipstream service on Windows; it
  applies once, and the next restart is normal. BIOS setup needs a UEFI
  computer, and you only see it through a management controller.
- **Wake (Wake-on-LAN)**, sent from the gateway's network adapters.
- **Open management console:** the controller's own web page opens in your
  browser, through the gateway, with its remote console (KVM) for the BIOS,
  boot screens and a system that won't start. Its certificate is
  self-signed, so allow it in the browser. The console stays reachable until
  **Close management console** (Manage shows ◆ while it's open). **Copy
  controller password** helps with its sign-in page.
- **Power on**, **Shut down**, **Restart**, **Power cycle** and **Force power
  off** for Redfish controllers, sent through the gateway.

Controllers never need to be exposed to the internet: their traffic crosses it
only inside the gateway's encrypted Slipstream link. In a session, **Tools**
also offers the three restarts; the tab then waits up to ten minutes for the
computer to come back and reconnects.

From the command line: `slipstream sign-in relay.example.com jsmith`,
`slipstream saved`, `slipstream save 482913077 --station relay.example.com
--name "Front desk" --password …` and `slipstream connect 482913077
--station relay.example.com`.

---

## Unattended access

To reach a computer when nobody is in front of it (servers, your own PCs,
regular clients), set this up on that computer, under **Config**:

1. **Unattended password**: a permanent password of 8 characters or more. It
   works next to the one-time password and doesn't change.
2. **Start with system**: launches Slipstream hidden in the tray at login.
3. **Close button → keep running in the tray**: closing the window then
   keeps the computer reachable. This is switched on automatically together
   with *Start with system*.

Then connect with the ID and the unattended password.

On Linux, autostart points to the app's current file location. After moving or
renaming the app, launch it once from its new location to refresh an enabled
startup entry. Saving Config with **Start with system** checked also refreshes
it. Keep the executable in that location for the next login. If the desktop's
Autostart settings disable the entry, launching the app leaves it disabled;
enable it again in Config when wanted.

### Windows: the Slipstream service

Without the service, Slipstream runs as the logged-in user, so Windows
keeps it away from UAC prompts, windows running as administrator, and the
login screen. For servers and machines you look after unattended, install
the service: **Config → Incoming access → Windows service → Install**
(Windows asks for administrator rights). It uses this computer's station
and unattended password, if it has one, and keeps the same ID. Without an
unattended password, the one-time code in the signed-in user's app works
through it; set one (then **Apply settings**) to reach the login screen
after a restart.

A station can have its Windows apps do this by themselves the first time
they're opened (**Settings → Finish setting up Windows apps** in the
station's admin console): the person at the computer answers Windows'
permission prompt once and the app says *Setup finished*. If they say no,
it isn't asked again; **Install** in Config still works.

With the service:

- you can approve UAC prompts, type into administrator windows, and log in
  at the login screen; *Keys → Ctrl + Alt + Del* sends the real thing;
- it runs from boot, before anyone logs in, and survives logging off;
- it installs updates by itself;
- the service is the computer's one host, under the app's ID (install
  hands the ID over). The app on that computer stops hosting but can
  still control others. Its Bridge shows the ID and whether the service
  is running. If the service is stopped, the app starts it (no
  administrator prompt needed) and offers *Start the service*;
- the app starts hidden in the tray at every sign-in, so the service's
  presence shows there (*Config → Tray icon* turns that off).

Install/reinstall and hosting work on real Windows, including UAC prompts,
the login screen and Ctrl+Alt+Del. The remaining finer checks (session
switching, service-update recovery) are in [issue 04](issues/04-windows-service.md).

The service keeps its own copy of the settings: after changing the
unattended password or permissions, press **Update** next to it. From an
administrator command prompt: `slipstream service install [--password …]`,
`slipstream service uninstall`, `slipstream service status`, and (as any
user) `slipstream service start`. The service's log is under *Config →
Service log* (`C:\ProgramData\Slipstream Remote\public\slipstream.log`).

### Linux: the Slipstream service

Without the service, Slipstream runs inside your desktop session. When
that session locks, or nobody is logged in, a Wayland desktop keeps the
lock and login screens out of screen sharing and the remote picture is
black. For servers and machines you look after unattended, install the
service: **Config → Incoming access → Linux service → Install** (your
desktop asks for an administrator password), or in a terminal
`sudo slipstream service install`. It uses this computer's station and
unattended password, and keeps the same ID.

With the service:

- you see and control whatever is on the computer's displays: the login
  screen, a locked session, a Wayland or X11 desktop, a text console;
- it runs from boot, before anyone logs in, and survives logging out;
- it needs no screen-sharing approval;
- it installs updates by itself;
- the service is the computer's one host, with one ID. While someone is
  signed in with Slipstream running, and their session is in front and
  unlocked, links go through that desktop instead (its own screen
  sharing, with the clipboard, sound and that person's folders), as
  before the service was installed. The service takes over when the
  session locks or ends, and an open link reconnects by itself across the
  change. The Bridge shows the ID and which of the two is in use.

What it needs, and what it doesn't do yet:

- **systemd**, and a graphics driver whose picture can be read as plain
  memory. That covers virtual machines (VMware, VirtualBox, QEMU/KVM,
  Hyper-V) and simple server graphics. Intel, AMD and NVIDIA cards usually
  keep the picture in their own layout, which the service reports rather
  than showing garbage. `sudo slipstream service check` says what it finds
  on a computer without installing anything (`--picture screen.png` saves
  what it captured). On a computer whose screen the service can't read,
  the login screen and locked sessions can't be shown (the Bridge there
  says so), but a signed-in desktop is still shared as above.
- On **VMware**, the kernel's driver only hands the picture out from Linux
  6.11: Debian 13 works, Debian 12 (Linux 6.1) doesn't unless it runs a
  newer kernel, such as the one in `bookworm-backports`. The virtual
  machine's 3D acceleration setting makes no difference.
- A display that is on: a monitor, a dummy plug or a virtual machine's
  display. A blanked screen is woken when you connect.
- Connect with the **unattended password**. One-time codes, link approval,
  chat on the host's screen and incoming meeting calls aren't available
  under the service yet. Remove the service to get those back.
- The clipboard and sound work while a signed-in desktop is shared, not at
  the login screen or a locked session.
- At the login screen or a locked session, files are read and written as
  root: the Files window starts in root's home, and nothing on the
  computer is off limits (turn file transfer off under Config →
  Permissions if you don't want that).
- With several displays on Wayland, their arrangement isn't known to the
  service: it takes them to sit left to right.

The service keeps its own copy of the settings: after changing the
unattended password or permissions, press **Apply settings** next to it.
In a terminal: `sudo slipstream service install [--password …]`,
`sudo slipstream service uninstall`, `slipstream service status`. Its log
is `/var/log/slipstream-remote/slipstream.log` (*Config → Service log*).

Without the service, `slipstream host --password …` runs a host from the
command line (it needs a logged-in graphical session to capture).

---

## App settings

The **Config** page on each computer:

| Setting | Meaning |
|---|---|
| Device name | How this computer is labelled in your station's device list and to people connecting. |
| Server address / Access key | Filled in by the download; change only to move to another station. |
| Public backup relay | Allow the private endpoint to use Slipstream Public as a backup, if your station permits it. The Public tab has its own ID and route. |
| Accept connections | Turn off to make this computer unreachable. It can still connect out. |
| Permissions | What connected people may do: **Control** (mouse and keyboard), **Clipboard**, **Files**, **Sound** (hear this computer) and **Port forwarding** (off by default). Untick any to allow view-only, no clipboard, or no file access. |
| Network scan / Wake-on-LAN | Network discovery and diagnostics are allowed by default on supported desktop hosts. Wake-on-LAN is off by default and also requires network scan and remote control permission. |
| One-time password length | Longer means harder to guess. |
| Unattended password, Start with system, Close button | See [Unattended access](#unattended-access). |
| Screen permission / access | Wayland: Approve now, or Reset / approve again to change the selection. Prepared at startup and kept ready in the tray; persistence depends on the desktop. Windows: no screen-sharing approval is needed, including for the background service. |
| Max frame rate | Upper limit for the video you *receive*. |
| Clipboard sync | Share copied text and files with remote computers. |
| Remote sound | Whether sessions start with the remote computer's sound on. |

Settings, the computer's identity (its ID) and passwords are stored in the
user's settings folder: `~/.config/slipstream` on Linux,
`%APPDATA%\Slipstream\Slipstream\config` on Windows and
`~/Library/Application Support/dev.Slipstream.Slipstream` on macOS.
`slipstream info` prints the exact location. Settings survive
updates and re-downloads.

---

## 4. Keeping up to date

**Updating the station.** Stations install new releases from GitHub by
themselves, after checking the release signature (see
[Updates](STATION-SETUP.md#updates)). **Admin → Status → Station software**
shows the installed version and has **Install update** and **Check now**.
Stations from before 0.27 need one manual upload of a current package.

**Updating desktop apps.** Apps check your station about 20 seconds after they
start and then every 6 hours. When a newer build is there, a banner offers
**Install & restart**. The app then:

- downloads the update from your station,
- checks its signature against the release key the app was built with,
  and its checksum,
- swaps it in and restarts,
- keeps its ID, passwords and settings.

*About → Check for updates* checks right away, and `slipstream
update` does the same on the command line.

**Updating an installed Windows service.** Updating the app also updates the
service, keeping its machine identity, IDs, station and unattended password.
Windows may ask for administrator approval; active connections pause while the
service restarts. After an upgrade from an older app, the new app also detects
and updates an older installed service using the app already on disk. It fetches
only matching signed release information, without another app download,
replacement or restart. Normal updates download once, update the app and service,
then restart the app once. A failed replacement/restart restores
the previous executables. If no service is installed, updating does not add one.
Use **Config → Windows service → Apply settings** only when you want to send
saved app settings to the service.

If an older app reports a checksum mismatch, check for updates again or close
and reopen it, then retry. If it still fails, download the current app directly
from your station and run that copy; retain your existing settings folder.
Current apps refresh the signed offer immediately before downloading and retry
a publication race once with a newer verified release. Hash/signature checks
remain mandatory.

**Updating Android.** From 0.34.2 the Android app offers updates like the
desktop apps: **Install update** downloads the new APK from the station,
checks it against the signed manifest, and hands it to Android, which asks
you to confirm. The first time, Android asks you to allow Slipstream to
install apps (*Install unknown apps*); turn it on and press back. Android
then closes the app and replaces it; open it again. Older versions update
by downloading the APK from the station and installing it over the app (it
must carry the same Android signing certificate).

When an update changes the connection protocol, both computers need the new
version. The older side gets a clear "please update" message instead of a
broken session.

---

## Troubleshooting

| Problem | What to do |
|---|---|
| App says **Server unreachable** | Check the computer's internet connection and that the station's address opens in a browser. A computer clock that is wrong does *not* matter: Slipstream corrects for it. |
| **"This is a private Slipstream station"** | The app wasn't downloaded from this station, or the access key was renewed. Download the app again from the station page. |
| **Partner not found / offline** | The other computer's app isn't running, has *Accept connections* off, or has no internet. Its status light should say *Online*. |
| Remote screen is **black** after the other person logs off, locks the computer or closes another remote tool | Windows is showing its lock screen, which normal apps can't see (the session bar says so). Install the [Slipstream service](#windows-the-slipstream-service) on that computer to reach the lock and login screens. |
| Remote **Linux** screen is black once it locks, or before anyone logs in | A Wayland desktop hides its lock and login screens from screen sharing. Install the [Linux service](#linux-the-slipstream-service) on that computer. |
| **Ctrl+Alt+Del does nothing** | Windows only accepts it from a service: install the [Slipstream service](#windows-the-slipstream-service) on the remote computer. |
| Service shows **Installed, not running** | Press **Start** (on the Bridge or in Config; no administrator prompt needed). If it won't start, Config shows Windows' own explanation with a *Copy* button, and *Config → Service log* opens the service's log (`C:\ProgramData\Slipstream Remote\public\slipstream.log`). |
| **Two Slipstream processes** in Task Manager with the service installed | Expected. The service runs in the background where it can't see the screen, and starts a helper in the signed-in session that captures and controls it. The tray icon is a third, unless *Config → Tray icon* is off. |
| The app **doesn't open on a Windows computer**, or opens a few seconds late | A graphics driver there is broken (seen with older Intel integrated graphics and Vulkan). Slipstream tries each driver in a separate process and starts with one that works; if the window still fails while starting, it starts again by itself with the next option. `slipstream.log` in the settings folder names what was tried and which driver crashed, and the computer's System information shows it under Graphics → **Slipstream window**. Updating the graphics driver usually cures it. |
| A **small window** instead of the full app (Windows Server 2016, some VMs) | Slipstream draws the full window in software on machines without usable graphics, by itself. You get the small window only if nothing could draw the full one on this computer; press **Full window** in it to try everything again (an update does too). The small window still lets others control the computer. |
| **Wrong password** | One-time passwords change after every session. Ask for the current one. |
| **"Too many wrong passwords"** | After three wrong tries the computer waits before it checks another password, longer each time (up to 5 minutes). Wait the time shown, then try the right one. |
| Update not offered, log says **"signature doesn't match"** | The station's apps were built with a different release key from yours. Download the app from the station page again. |
| Connection works but is slow, stats say **RELAY** | Traffic is going through your station. Links start that way and should change to **DIRECT** within a few seconds. If they never do, hover over the stats: either this computer hasn't learned its public address (the station needs 0.40 and UDP port 7842 open, see [Running a station](SERVER.md#direct-connections-udp-7842)), or a router or firewall at one end lets nothing direct through. Try the *Speed* or *Low bandwidth* preset meanwhile. |
| A direct link authenticates but stalls as video or a large transfer starts | Update both ends. Android uses individual UDP datagrams for compatibility. On other platforms, starting the affected app with `SLIPSTREAM_DISABLE_GSO=1` disables UDP segmentation offload for drivers that mishandle it. |
| Low frame rate, stats say **DIRECT** | Hover over the stats. Long *video encoding* times mean the remote computer's processor is the limit. Long *screen capture* times point at capture. Long *waiting for the viewer* times mean the network. The 30-second lines in the log show the same, over time. |
| Black or frozen screen from a Wayland computer | Check *Config → Screen permission*. Approve the desktop dialog, use *Cancel request* / *Approve now* for a stalled request, or reset the selection. KDE's stale Qt services are refreshed automatically only when idle; if another sharing session prevents repair, close it or sign out and back in. |
| Mac shows a black screen or ignores the mouse | Grant **Screen Recording** and **Accessibility** to Slipstream in *System Settings → Privacy & Security*, then restart the app. |
| An older app says "installed in a protected folder" | Download the current app from your station once. Current Windows apps request administrator approval to update protected installations and an installed service. |
| Station relay is red | See [Step 4](#step-4-check-the-status-page). The relay log on the admin page usually says why. |

Each app writes a log file, `slipstream.log`, in its settings folder.
`slipstream info` shows where. Send it along with any bug report.


## Subspace Relay: a computer online through a phone

When a computer has no connection of its own (a power cut, travel), the
**Relay** page lets it use an Android phone's mobile data as the phone's own
app data rather than hotspot data, which many plans cap far lower.

1. **On the phone** (Android 10 or newer), open **Relay**, choose a network
   name and password (or keep the ones offered) and press **Start relay**.
   Allow *Nearby devices* when Android asks. The phone starts a Wi-Fi
   network called `DIRECT-ss-<name>`; Wi-Fi has to be on, but needn't be
   connected to anything. The relay keeps running with the screen off and
   with the app closed, until you stop it on the Relay page or from its
   notification.
2. **On the computer**, join that Wi-Fi network with the password shown.
   Windows and Linux report it as having no internet: that's expected,
   because the internet comes through Slipstream.
3. Open **Relay** on the computer and press **Connect**. It asks for
   administrator rights (it changes the computer's routes and DNS), then
   sends everything through the phone. **Disconnect** puts the network
   settings back as they were.

After the first time, Slipstream connects by itself whenever the computer
joins that phone's network (the administrator prompt still appears). It
does this only for phones it has connected through before. **Advanced** on
the computer turns this off, and changes the phone's address or the DNS
server (the defaults suit Android). **Advanced** on the phone chooses the
Wi-Fi band: Automatic by default (the channel the phone's own Wi-Fi uses),
or 2.4 GHz (every device) or 5 GHz (faster).

If a computer associates but then "the password is wrong" for every
network, its Wi-Fi card has probably hung, not the phone: check that it can
still join another network. On Linux, reload the Wi-Fi driver or shut down
fully (a Qualcomm Wi-Fi 7 card on the `ath12k` driver was seen hanging when
a relay network went away). Linux also logs `Limiting TX power to 0` for
Android hotspots and relay networks alike; it doesn't stop them working.
From a terminal, run `slipstream relay connect` as administrator (root)
instead, until Ctrl+C.

A device without Slipstream can join the phone's network but gets no
internet through it: Android only lets its own hotspot pass other devices'
traffic on, and that's what carriers count as hotspot data.

Carriers' terms often count any data another device uses as hotspot data,
whatever carries it, and some can detect it: check your plan first. Pings
(ICMP) don't go through; IPv6 is off while connected, so apps use IPv4.

## Scan the remote network

During a session, open **Tools → Network scan** (on a phone, **Console →
Tools**). The adapters come from the remote computer. Choose its connected
IPv4 adapter; the app fills in its subnet and shows its subnet mask and
gateway. Edit the subnet to narrow a large network, choose common TCP ports
or enter ports/ranges (e.g. `22,80,443,3389` or `1-1024`), then press
**Scan network**. Scans support at most 4096 addresses, 1024 ports and
262144 probes; larger ranges need narrowing.

**Table** lists devices, MAC addresses when available, discovery evidence,
and open TCP ports. **Topology** charts the reported gateway and devices
on the subnet. It shows logical membership, not physical switch links.
Select a device for its ports; filter by address, MAC, port or service, or
**Copy results** for a ticket. Service names describe conventional ports,
not verified software. A device listed only by the neighbor cache is marked
as unconfirmed. Firewalls can hide devices, and only selected TCP ports are
checked. IPv6 and UDP scans are not included.

**Stop scan**, closing the window, or ending the session stops the scan and
keeps partial results while the session tab exists. The remote computer's
**Config → Incoming access → Permissions → Network scan** controls access.

For sharp text during movement, choose **Balanced** or **Quality**. These
preserve full picture resolution; on a slow VM the frame rate may be lower.
**Speed** and **Low bandwidth** can reduce resolution while moving and
sharpen the picture when still. Hover the session statistics to see the
encoded picture dimensions. Both computers need session protocol 6.


## Support tools

Under a live session's **Tools → Support report**, you can collect system
inventory/public IP, add technician notes, review the text and copy it or
save a new local report folder. Pick an existing destination folder. Each
export has its own folder and `report.txt`; the screenshot checkbox adds
`screen.png` from the latest received frame. Screenshots are off by default
and may be stale after an interruption. Reports omit credentials, chat and
raw logs. Network scan/filter results and completed diagnostics are retained
snapshots, not an automatic fresh scan. Closing the report cancels pending
remote collection/status requests; a local export already started finishes
in its own report folder.

The same panel has **Message shown to the person being helped**. Choose a
message or type up to 160 characters, then Show status / Clear status. The
host app shows a small support window with Dismiss and Stop support. Stop
ends that session without automatic reconnect. Remote control permission is
required. The host app must be running in the signed-in desktop; updated
Windows service hosts can launch it through the authenticated local bridge.
A headless CLI host cannot display a desktop banner. The compact Windows app
shows the message in its note area with Dismiss / Stop support for that
session; when several technicians send statuses, it shows the newest one.
Clearing or ending one message retains another session's status. Closing a
service session clears its status. A message neither grants consent nor
executes a change.

In **Tools → Network scan**, select a discovered device and expand
**Connect through / Wake-on-LAN / Diagnostics**:

- **Connect from my computer** checks the selected TCP service, then creates
  a loopback endpoint on your computer through the workstation. Port forwarding
  must be enabled on the host. TCP 80/443 open in your local browser; for other
  ports, Copy endpoint into the appropriate client. Web interfaces using their
  original hostnames, certificates, absolute redirects or multiple ports may
  need additional configuration. Closing the scanner retains tunnels; closing
  a tunnel or ending/interruption of its link closes its forwarded connections.
- **Send wake packet** broadcasts three magic packets through the selected
  remote adapter. Enter a MAC, or use a discovered device's MAC. The remote
  host must allow Wake-on-LAN, Network scan and Control. Wake-on-LAN is off
  by default. Configure firmware/adapter wake support on the sleeping device;
  a sent packet is not confirmation it woke. /31 and /32 interfaces have no
  supported broadcast, and requests are limited to one every two seconds.
  This first version uses the connected workstation; it does not automatically
  find another awake peer or save wake targets to the station.
- **Run diagnostics** checks gateway ICMP, IPv4/A answers from configured DNS
  resolvers, an optional numeric comparison resolver, and a verified station
  API hello from the host. Your query name is sent to those resolvers. ICMP
  silence may be filtering, and DNS/CDN answers may differ legitimately.
  Gateway/DNS probes use the selected adapter where supported; station HTTPS
  uses OS routing. This is not a relay throughput or video-relay health test.
  Copy diagnostics exports the results. Closing/stopping a request cancels
  pending checks; an already-sent packet or launch cannot be recalled.

Save host permissions and update an installed Windows service, then reconnect
so the new session uses those permissions. Older hosts can continue ordinary
sessions; new optional support requests may require updating the host.

## Imaging and automatic device IDs

Update Slipstream on the master laptop, **update/start its installed Windows
service**, and run the updated app/service once **before capturing the image**.
This records a hardware binding. Config → Device identity shows whether the
app can recognize stable hardware, under **Unique device detection**. Both the
service's machine profile and any user profile included in the image need
their baseline established.

At startup, a profile compares locally hashed firmware evidence. Windows uses
the SMBIOS system UUID, with a system serial fallback; Linux uses readable
DMI UUID/serial files and macOS uses platform firmware identifiers. When
Linux firmware files require root, a locally hashed permanent built-in PCI
network-adapter address provides a fallback. Randomized/user-assigned addresses,
virtual network interfaces and removable USB adapters are ignored. Firmware
still takes priority when readable. Model names, hostnames and OS installation
IDs are not the binding.
On different hardware, Slipstream creates a fresh random private key, clears
the cached station ID and stale public service ID/pin, and registers a new ID.
The original laptop retains its identity. Repeated starts on the clone keep
its new identity. Station settings, unattended password and service installation
are preserved. Custom device labels remain; a label matching the old system
hostname follows the new host name. Ordinary service updates/reinstalls retain
the service's identity even if its user profile has a separate key.

On a private station, the clone's first registration creates a separate shared
entry in **Ungrouped**, using its new computer name; the master's entry remains.
Leave the master's Slipstream name at its default if clones should use their
Windows computer names, and set each clone's Windows name before Slipstream
first starts. Install/start the Windows service on the master for automatic
registration after reboot, without needing someone to launch the app.

Missing/unreadable identifiers retain the current ID instead of guessing.
Duplicated firmware identifiers, VMs cloned with the same hardware UUID, and
old images with no recorded binding cannot reliably establish a different
device. Some Linux systems restrict DMI identifiers to privileged processes.
Adding/removing an adapter preserves the ID while any recognized built-in
adapter remains. Learning this fallback for an existing profile also preserves
its current ID. Changing/replacing firmware identity (including a motherboard),
or replacing all recognized built-in adapters when firmware is unreadable, can
trigger a new ID. Android has no desktop firmware binding in this
implementation. Real Windows clone/service behavior still needs confirmation
on the intended laptops.
