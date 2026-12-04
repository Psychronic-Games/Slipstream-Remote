<?php
/**
 * Optional station overrides. Everything works without this file — settings
 * like the organisation name live on the admin page. Copy to config.php to
 * change where data is kept or to use a database.
 */
return [
    // HTTP goes to HTTPS once the station has been reached over HTTPS. Turn
    // this off only for a proxy that speaks plain HTTP to the station without
    // an X-Forwarded-Proto header.
    // 'force_https' => true,
    // With a proper certificate (e.g. Let's Encrypt), also tell browsers to
    // use only HTTPS for a year (HSTS). Don't with a self-signed or expiring
    // one: browsers then refuse to let anyone past a certificate warning.
    // 'hsts' => true,
    // The address apps are given, when the station can't tell for itself
    // (a proxy that serves HTTPS without saying so to PHP).
    // 'base_url' => 'https://support.example.com/',

    // Where device records and station settings are kept. By default a
    // "slipstream-data" folder next to the web root, or ./data if that
    // isn't writable; the folder chosen is remembered (lib/.data-dir), and
    // one that already holds a station is always kept.
    // 'data_dir' => '/home/example/slipstream-data',

    // Independent per-network-IP budgets, per minute. Presence checks are
    // batched (up to 500 unique devices); they never consume connection lookups.
    // 'lookups_per_minute' => 600,
    // 'presence_per_minute' => 120,
    // Device IDs asked about in presence batches, per IP:
    // 'presence_ids_per_minute' => 10000,
    // Signed heartbeats/inventory are counted per verified device key, so
    // the number of computers behind an office router does not share a cap.
    // Sign-in and wrong-password protections are separate.
    // 'registers_per_minute' => 30,
    // 'inventory_per_minute' => 6,
    // First registrations of new device keys, per IP:
    // 'new_devices_per_minute' => 20,

    // Optional relay capacity controls; 0 keeps the self-hosted default unlimited.
    // 'relay_bytes_per_second' => 5242880,  // 5 MiB/s per connection
    // 'relay_max_connections' => 256,

    // UDP port of the relay's address-discovery service. With it, devices
    // behind routers connect directly to each other instead of through the
    // relay. The port must be open in the server's firewall. If it's taken
    // (another station on this machine) the relay uses the next free one
    // and the admin page says which. 0 turns the service off.
    // 'discovery_port' => 7842,

    // Station updates come from the project's GitHub releases, verified with
    // the release keys in lib/release-keys.txt. Point them at a fork or a
    // mirror of the releases API, or trust an extra key (hex, comma separated).
    // Automatic installs are switched on or off on the admin page.
    // 'update_repo' => 'Psychronic-Games/Slipstream-Remote',
    // 'update_releases_url' => 'https://mirror.example.com/releases/latest.json',
    // 'release_keys' => '',
    // PHP's command-line program, for background installs without PHP-FPM
    // (found by itself in the usual places).
    // 'php_cli' => '/usr/bin/php8.4',

    // Use a database instead of files (for very large installs).
    // 'db' => [
    //     'dsn'  => 'mysql:host=localhost;dbname=slipstream;charset=utf8mb4',
    //     'user' => 'slipstream',
    //     'pass' => 'change-me',
    // ],
];
