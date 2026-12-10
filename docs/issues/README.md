# Open issues

The work queue, reviewed 2026-12-09 against published **0.44.0, build 257**. Each
file is one issue: background, tasks or a test checklist, a "done when" where
it applies, and pointers into the code.
The repository is public on GitHub, but these haven't been filed there yet:
`scripts/file-issues.sh` files them all as GitHub issues (it skips any already
filed), and GitHub then becomes the place to track them.

| # | Issue | Labels |
|---|---|---|
| 01 | [Verify desktop sessions on real machines](01-verify-0.5.0-on-real-machines.md) | testing, **high** |
| 02 | [Get CI green on Linux, Windows and macOS](02-github-and-ci.md) (green since 2026-10-23; rustfmt and Clippy on Linux since 0.39; Clippy on Windows/macOS, release secrets and issue filing open) | infra |
| 03 | [macOS: build Slipstream.app on a Mac and test it](03-macos-app.md) (built on GitHub's Macs; sharing and control confirmed on a real Mac 2026-11-08) | macOS |
| 04 | [Windows service: verify UAC, elevated apps and the login screen](04-windows-service.md) (UAC, login screen and Ctrl+Alt+Del confirmed on real Windows 2026-11-08; copied files read as the signed-in user since 0.43.3, confirmed; 0.43's first-start setup and password-free install still to try) | Windows, testing |
| 05 | [Code signing, and downloads browsers trust](05-code-signing.md) | Windows, macOS, infra, **high** |
| 06 | [Hardware video encoding](06-hardware-encoding.md) (NVENC on Windows and Linux, VA-API; Media Foundation opt-in; slow links switch to OpenH264's screen-content mode since 0.39; VideoToolbox open) | performance, feature |
| 07 | [Stream the host's audio](07-audio.md) (Windows and Linux done and heard between real machines; Mac hosts left) | feature |
| 08 | [Verify station-saved devices and passwords on the live station](08-address-book.md) (in production use; recorded checklist open) | testing |
| 09 | [Android app](09-android.md) (works on a real phone; trackpad and keyboard 0.38, self-updates 0.34.2; phase 1/3 features open) | Android, feature |
| 10 | [Test the X11 host for real](10-x11-host-testing.md) (hosting confirmed 2026-11-08; follows screen resizes since 0.39; detailed checklist open) | Linux, testing |
| 11 | [Wayland unattended access after reboot](11-wayland-unattended-after-reboot.md) (survives a reboot on the user's machines; other desktops open) | Linux, testing |
| 12 | [Resume interrupted file transfers](12-resumable-transfers.md) (folders skip finished files since 0.39; single files from an offset open) | feature |
| 13 | [ARM builds](13-arm-builds.md) | infra |
| 15 | [Windows: measure direct DXGI capture on real hardware](15-windows-capture-dxgi.md) (implemented in 0.7.1; one read per sent frame since 0.39) | Windows, performance |
| 16 | [Verify session windows and support tools on real machines](16-session-tools-real-machines.md) (copying files and long text from a Windows host onto a Linux viewer confirmed 2026-12-09) | testing |
| 17 | [Group meetings with incoming calls and mobile Show me](17-group-meetings-and-show-me.md) (implemented in 0.23.0; physical room measurements open) | feature, testing |
| 18 | [Verify remote management on real hardware](18-remote-management.md) (implemented in 0.33.0; restarts confirmed on real machines; Wake-on-LAN, BMC/vPro consoles and Redfish open) | feature, testing |
| 19 | [Subspace Relay: a computer's connection through a phone's mobile data](19-subspace-relay.md) (0.34.0; works on several real phones 2026-11-15; detailed checklist and optional modes open) | feature, Android, testing |
| 20 | [Linux service: login screen and locked sessions](20-linux-service.md) (built; real virtual machine to try, session bridge and tiled framebuffers open) | Linux, feature, testing |

For meetings, see the [usage guide](../MEETINGS.md).

Start with the current priorities in [status](../STATUS.md#next-steps). The
broad real-machine checks were confirmed by the user on 2026-11-08 (see
status); issues 01, 04, 10, 11 and 16 keep their finer-grained checklists,
and 18 has the remaining Wake-on-LAN and controller checks. Issue 01 retains
the laptop and Debian-server checks; 02 covers GitHub/CI. Open findings from
the code audits that aren't issues of their own are listed in
[AUDIT-2026-11-05.md](../AUDIT-2026-11-05.md#open) and
[AUDIT-2026-11-19.md](../AUDIT-2026-11-19.md#open).

Checked tasks describe implemented work or recorded verification. Unchecked
tasks remain open; implementation does not complete a real-device checklist.
Run current verification against the latest published release on both peers.
Historical version numbers identify when a feature was introduced. Existing
filenames are retained so links and issue-filing references stay valid.
