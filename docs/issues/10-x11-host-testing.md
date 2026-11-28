---
title: "Linux X11: test the host on a real X11 session"
labels: [platform:linux, testing]
---

## Background

X11 capture (MIT-SHM with a GetImage fallback, XFixes pointer, RandR
monitors) and XTest input are implemented, and unit tests cover the
pointer blending. The dev machine runs Wayland.

**Confirmed (user, 2026-11-08):** hosting from a real X11 session works. The
detailed checks below weren't recorded one by one.

Since 0.39 capture follows the screen's size and monitor layout (checked
every 2 s, and at once on a failed grab), with input mapping following;
tested by resizing an Xvfb screen mid-session. Before, a resize (a VM
following its window, xrandr) ended the session.

## Checklist

On an X11 session (e.g. Xfce, MATE, Cinnamon, or KDE/GNOME "on Xorg"):

- [ ] The host starts without prompts; the stats show about 60 fps on a
      busy screen.
- [ ] The pointer is visible and shapes change.
- [ ] Multi-monitor: switching screens; the offsets of a monitor not at
      0,0 are right for both picture and input.
- [ ] Keyboard: non-US layout, AltGr characters, the special-keys menu.
- [ ] Clipboard both ways; file manager; drag and drop to the Desktop.
- [ ] Without MIT-SHM (e.g. a remote X display over `ssh -X`, where shared
      memory isn't available) it still works through GetImage.
- [ ] HiDPI (`Xft.dpi` 144).
- [ ] Changing the resolution with xrandr mid-session (0.39).

## Pointers

- `crates/slipstream-platform/src/x11.rs`
- `crates/slipstream-platform/src/generic.rs` (enigo input on Linux)
