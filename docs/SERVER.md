# Running your own Slipstream Station

Slipstream includes a public station at `https://public.slipstreamremote.com`
for downloads without a configured provider. Anyone — an IT firm, a company,
a family — can run their own **station**: one self-contained web folder that
gives them a private remote-support service:

- **Download page** — clients get apps that connect to your
  station by themselves: unsigned builds carry its address, access key and
  your organisation's name; signed builds and the Mac app pick them up from
  the download address, a *Connect this app* button or a setup code shown on
  the page. Usually nothing to type.
- **Private directory** — the 9-digit IDs of *your* clients' devices, listed
  in your admin page with their online status. Apps from other stations
  can't use yours.
- **Relay** — when two computers can't reach each other directly (strict
  firewalls), traffic goes through your station instead of someone else's.
  It's end-to-end encrypted; the station can't see screens or passwords.
- **Technician accounts** — your technicians sign in from the app (any
  app, even one from another organisation's station) and keep their own
  list of devices here, plus a shared list you manage.
- **Admin page** — setup, health checks, devices, technicians, settings,
  access key.

Move it to another server any time: copy the folder and the data folder,
repoint DNS, done. Apps only know your domain.

New to Slipstream? [GETTING-STARTED.md](GETTING-STARTED.md) walks through
the whole setup step by step. This page is the reference.

## Public and self-hosted IDs

The built-in public station and every self-hosted station have separate ID
registries. An ID is meaningful only on the station that issued it; the same
number can exist on different stations. A configured self-hosted station is
the default on Bridge, including after installing a generic public download.
Shared tabs above **Your ID** and **Establish link** show one station's ID
at a time and look up the partner on that selected station. New link
also offers a station picker. The tabs retain separate partner ID/password
drafts and recent lists. Saved devices and recent links keep their station.

Clients maintain a separate, stable public endpoint derived from their local
identity. Both endpoints use the same local passwords, permissions, session
state and authentication throttle. The public directory sees the public
endpoint's address and device information, never the private relay token or
station access key. The Windows service supplies its own public ID to the GUI.
The public ID remains available when a self-hosted station is configured.

The two IDs reach the same computer and currently accept the same temporary
code and unattended password. A private station's access key protects that
station's directory; it does not prevent a valid login through the public ID.
Failed password guesses share one host-side lockout across both listeners.
The temporary code changes when a session ends or the user selects New code.
Station separation protects routing and station credentials, rather than
creating separate permission sets on the computer.

The optional **Public backup relay** setting lets the private endpoint use
Slipstream's relay as well, when permitted by both client and station. It is
separate from the public ID. No n0-operated relay is added to new endpoints;
iroh remains the networking library. Direct sessions avoid relay media traffic.

Public hosting has infrastructure costs. `config.php` can set
`relay_bytes_per_second` per connection and `relay_max_connections` for the
managed relay (zero means unlimited). The standalone server exposes matching
`--relay-bytes-per-second` and `--relay-max-connections` options. Capacity counts
idle relay connections too, including both endpoints of a relayed session;
it does not mean that many simultaneous sessions. Limits do not cap monthly
transfer or replace host-level monitoring. Private station defaults stay unlimited.

## Requirements

- A domain or subdomain with HTTPS, e.g. `support.example.com`. The station
  must live at the **root** of it (not in a subfolder). Once it has been
  reached over HTTPS under a name, plain HTTP requests for that name are
  redirected to HTTPS (301, or 308 for the apps' POSTs). Until then HTTP
  keeps working, so a station without a certificate isn't locked out. With
  a proper certificate, `'hsts' => true` in `config.php` also tells browsers
  to use only HTTPS for a year; don't set it with a self-signed one, because
  browsers then refuse to let anyone past a certificate warning. The apps
  always check the certificate: they need a valid one (Let's Encrypt is
  fine), with no way to click past.
  Behind a proxy that terminates HTTPS, pass `X-Forwarded-Proto` (trusted
  only from the same machine or a private network); if it can't, set
  `'force_https' => false` and `'base_url' => 'https://support.example.com/'`
  in `config.php`, so apps are given the HTTPS address. Apps never move a
  station from `https://` to `http://` on its say-so.
- PHP 8.0+ with the `sodium` extension (standard).
- Linux web host where PHP may start programs (`proc_open`), Apache with
  `mod_rewrite` + `mod_proxy_http` (2.4.47+) and `.htaccess` allowed. That's
  the default on Virtualmin, cPanel/WHM and most VPS setups.

Without the last point the directory and download page still work. Relay-only
connections need public fallback enabled by both the station and client, or a
separately managed relay. (See *Other web servers* below.)

## Install

The [station setup guide](STATION-SETUP.md) walks through it step by step.
In short:

1. Download `slipstream-station.zip` from the
   [latest release](https://github.com/Psychronic-Games/Slipstream-Remote/releases/latest)
   (or build it: `scripts/build-station.sh` creates `dist/slipstream-station/`).
2. Upload the *contents* of its `slipstream-station` folder to your site's
   web root (`public_html`), keeping the folder structure.
3. Open `https://support.example.com/admin/`, enter your organisation's name
   and a password for its first **admin** account. The station creates its settings, its access key,
   its relay routing (in `.htaccess`) and starts the relay.
4. Check the **Status** tab: every line should be green.
5. Send your clients to `https://support.example.com/`.

### Virtualmin example

Create the virtual server (e.g. `relay.example.com`), request a Let's
Encrypt certificate (*Server Configuration → SSL Certificate*), upload the
files to `/home/<site>/public_html` as the site's user, open `/admin/`.
No Apache or root changes are needed.

## Updating

Stations update themselves from the project's GitHub releases
(`server/station/lib/update.php`):

- Each release has a `station-update.json`: every station file with its
  size and SHA-256, signed with the project's Ed25519 release key. The
  station checks the signature against `lib/release-keys.txt` before it
  downloads anything, then checks every file against the list.
- Installing runs in resumable steps (one download each). Station files,
  the relay and the apps are swapped in with `rename`, apps before
  `clients/manifest.json`, the station's `lib/version.json` last. The relay is
  restarted if its program changed. Replaced files go to
  `slipstream-data/update/previous/`.
- `config.php`, the managed `.htaccess` and the data folder are never touched.
- **Automatic** (Settings, on by default): every 6 hours, after answering an
  app's request, the station checks GitHub and installs a newer release in
  the background: with PHP-FPM or LiteSpeed after finishing the request,
  elsewhere (fcgid, mod_php) through PHP's command-line program started
  detached like the relay (`php_cli` in `config.php` if it isn't found).
  Without either, the admin page shows the release and **Install update**
  does it.
- Downloads use PHP's curl extension, or HTTPS streams with `allow_url_fopen`.
  `update_repo`, `update_releases_url` (a mirror of the GitHub releases API)
  and extra `release_keys` can be set in `config.php`.

To update by hand instead, upload a new package's files over the old ones,
the apps before `clients/manifest.json`, and press **Restart relay** if
`bin/` changed. Stations from before 0.27 have no updater: upload a current
package once.

`clients/manifest.json` (written by the build script) records the version,
build number, checksums and release signatures. Desktop apps check your station about 20 seconds after
they start and every 6 hours; when a newer build is there they offer
**Install & restart**. The update is downloaded from your station
(preconfigured, like the download page), checked against the release key
built into the app, swapped in, and the app restarts — keeping its settings, ID and passwords.
Headless machines can run `slipstream update`.

Android APKs use their own release certificate and are outside the desktop
update manifest. Users install the newer APK from the station over the existing
app; Android self-update is not implemented.

The release key stays on the machine that builds the package. Someone who
breaks into the web server can't push their own app as an update: the apps
refuse anything not signed with that key. See
[BUILDING.md](BUILDING.md#the-release-signing-key).

Apps installed in a protected folder (e.g. by a system package) can't
replace themselves and point users to the download page instead.

To restart the relay with a new `bin/` program, use **Restart relay** on
the admin page (otherwise it switches on its next restart).

## Where data lives

Device records and station settings go in `slipstream-data/` **next to**
the web root (`/home/<site>/slipstream-data`), outside public reach. If that
isn't writable, `./data` inside the site is used, protected by `.htaccess`.
The folder chosen is remembered in `lib/.data-dir`, and a folder that
already holds the station's settings is always kept, so a station can't
switch to an empty one when permissions change (or when the command-line
updater runs without a web server's document root).
Copy `config.sample.php` to `config.php` to choose another folder or to use
MariaDB/MySQL instead of files.

Connection lookups and background online-status polling have independent
budgets: `lookups_per_minute` defaults to 600 and `presence_per_minute` to
120 per network IP. Updated apps check online lamps in batches of up to 500
unique devices every 30 seconds, rather than looking up each group row. A
failed or throttled background refresh never falls back to spending the
connection budget. Only an older station reporting `unknown op` uses legacy
per-device lookups; older apps also keep using the legacy path until updated.
Presence is also counted per device ID asked about: `presence_ids_per_minute`
(10,000 per network IP by default) keeps batches from scanning the ID space
far faster than lookups. Raise it if many technicians behind one router
watch large lists.

Hosts report their own heartbeat about twice per minute. Heartbeat/sign-off
requests are limited per **verified device key**, not per office IP, so adding
computers does not consume another host's allowance. `registers_per_minute`
defaults to 30 per device; `inventory_per_minute` defaults to 6 per device in a
separate bucket. Signatures are checked before using a device's budget, and
invalid signatures have a separate IP bucket. Keys are free to make, so a
device's **first** registration also counts against `new_devices_per_minute`
(20 per network IP by default; a large fleet installed at once registers over
a few minutes, retrying by itself). Inventory reports are accepted only from
devices that have registered. The admin web sign-in is limited per address
and per account. Existing configuration overrides
are preserved. These settings do not change technician sign-in limits or the
host's wrong-password lockout.

Back up `slipstream-data/`: it holds the access key, the device IDs, and the
technicians (`accounts/`, `tokens/`, `shared.json`).

## The relay

The relay is the `slipstream-server` program in `bin/`. The PHP starts it as
your site's own user on a private local port, restarts it automatically if
it stops (e.g. after a reboot, the next app check-in revives it), and
`.htaccess` forwards `/relay` to it. Start, stop and its log are on the
admin page. `relay.log` in the data folder moves to `relay.log.1` once it
reaches 32 MiB (the previous `relay.log.1` is replaced), so it can't fill
the disk; the admin page shows and exports the current file.

### Themes

A station's pages come in themes: **LCARS** (the default) and **Wasteland**,
a green phosphor terminal. **Settings → Theme** in the admin console sets
the station's (its download page, and the console for technicians who
haven't chosen); **Settings → My theme** is each technician's own choice
for the console, kept with their account. A theme is one stylesheet,
`assets/theme-<name>.css`, loaded after `station.css`, which takes every
colour from variables; themes are listed in `SLIP_THEMES`
(`lib/slipstream.php`). The standalone server's status page takes
`--theme wasteland` (or `SLIPSTREAM_THEME=wasteland`). Apps follow
their station's theme (its `hello` names it) unless one is chosen under
**Config → Theme** in the app.

### Direct connections (UDP 7842)

Beside the relay, the same program runs an **address-discovery service** on
UDP port **7842**. Apps ask it which address and port their router gives
them on the internet; two computers behind routers need that to connect to
each other directly, and without it every link between two networks goes
through the relay. It carries no session traffic.

- **Open UDP 7842 in the server's firewall** (and in the hosting provider's
  network firewall or security group, if there is one). The station can't
  test this from the inside: check a link between two networks, whose stats
  should change from RELAY to DIRECT a few seconds after it starts. On
  RELAY, the stats tooltip says whether the app learned its address.
- The admin page's checks show the port in use. If 7842 is taken (a second
  station on the same machine), the relay takes the next free port up to
  7849 and the checks say which: open that one.
- `'discovery_port' => 7843` in `config.php` chooses another port; `0`
  turns the service off. Restart the relay afterwards.
- It needs no certificate set up. The relay makes its own (kept as
  `relay/discovery.cert` and `.key` in the data folder) and the directory
  tells apps its fingerprint over HTTPS.
- Shared hosting that allows no UDP ports can't offer it: links through
  such a station stay relayed unless apps may also use Slipstream Public as
  a backup relay, whose service then answers.

Needs station and apps from 0.40.

## Meetings

Private-station meeting guests need the scoped relay-lease support introduced
in 0.23.0. Upgrade both the station API and managed relay binary, then restart
the relay when upgrading a pre-meetings station. A client-only update does not
add this server support. The production station received that runtime upgrade
with 0.23.0; 0.23.1, 0.23.2 and 0.24.0 were client-only publications.

The authenticated `meeting_relay` operation issues expiring relay-only guest
credentials. These do not authorize directory/account access and keep the
station-wide access key out of invitations. Admission remains the organizer's
responsibility. Media is forwarded by the organizer's client; the station
provides directory/relay services rather than a meeting media server. See
[meeting usage](MEETINGS.md) for limits.

## Access control

Stations are **private** by default: every request must carry the station's
access key, which is built into the apps from its download page. If an app
gets into the wrong hands, make a new key on the Settings tab — everyone then
needs to download the app again. You can also put a password on the
download page.

## Technicians

The **Technicians** tab of the admin page adds technician accounts
(username, name, password of 10+ characters) and makes some of them station
admins. Station admins also sign in to `/admin/` with those same credentials;
ordinary technicians cannot use the web console. The first account on a new
station is **admin**. Existing shared passwords migrate to a named admin account
without changing existing technician credentials (see [migration](STATION-SETUP.md#administrator-sign-in)).
Removing the role, deleting the account, resetting its password or signing it
out everywhere revokes its browser sessions. At least one admin must remain.
A technician signs in from the app under *Config → Stations* with
the station's address, username and password. That gives their app the
station's access key, so it works even from an app downloaded from another
station, and a sign-in token (kept on the station only as a hash).

Each technician keeps a list of devices on the station. Passwords they save
for devices arrive encrypted by the app with a key made from their sign-in
password (Argon2id, then XChaCha20-Poly1305, bound to the device's ID): the
data folder alone can't reveal them. Setting a new password for a technician
signs them out everywhere and clears the passwords they had saved, which
can't be opened any more. *Sign out everywhere* ends every sign-in at once.

The **Station devices** list is administered on the station: its Devices
page filters by status, group, system and what needs attention, exports the
shown devices as CSV, and groups, assigns or removes several at once (see
[Getting started](GETTING-STARTED.md#technicians-saved-devices-and-other-stations)). The **Groups** tab
shows both station and personal technician groups and their recipients. Each
group is visible in the apps of explicitly assigned technicians; unassigned
station groups, including Ungrouped, are hidden by default. Personal groups
remain with their owner and can be shared with selected recipients. Changes
to group membership follow the source on refresh, without copying passwords.
A device may belong to multiple groups; the Workstations and Visible to pickers
search their checkbox lists without changing hidden selections. Save each picker
to apply changes. Device editors can create groups inline and select several at
once. Membership removal preserves other folders and personal credentials.
Existing apps receive one compatible row per authorized folder; other group
names and passwords are not exposed.
Revocation removes shared visibility while preserving independently saved
personal entries. Station admins can also edit station devices from the app.

Sign-ins are rate-limited per address and per account. The standalone
`slipstream-server` station doesn't have accounts.

## Other web servers

**Nginx (+ PHP-FPM):** `.htaccess` isn't read, so add the relay routing and
the folder protections to the server block — see
[`packaging/server/nginx-relay.conf`](../packaging/server/nginx-relay.conf),
using the port shown on the admin page.

**No PHP at all:** run the `slipstream-server` binary on its own — it serves
the same directory API, the relay and a status page on one port:

```sh
slipstream-server --listen [::]:8080 --access-key <random-string> --org-name "Acme IT"
```

and put HTTPS in front of it (e.g. Caddy: `reverse_proxy 127.0.0.1:8080`).
Open UDP 7842 as well, for direct connections (`--discovery-port`,
`--no-discovery`; see *Direct connections* above).
Configure apps with `slipstream set-server your.host --key <random-string>`.
`packaging/server/slipstream-server.service` keeps it running under systemd.

## Troubleshooting

- `SLIPSTREAM_RELAY_ONLY=1 slipstream connect <ID> --password …` forces a
  connection through the relay — the stats line then says `RELAY`.
- Links between two networks stay on **RELAY**: UDP 7842 isn't open on the
  server (see *Direct connections*), the station or apps are older than
  0.40, or a router at one end lets nothing direct through.
- Relay shows **NOT ROUTED**: Apache isn't forwarding `/relay` — check that
  `mod_proxy_http` and `mod_rewrite` are enabled and `.htaccess` is allowed.
