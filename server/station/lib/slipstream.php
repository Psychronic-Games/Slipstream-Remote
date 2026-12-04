<?php
/**
 * Slipstream Station — shared library.
 *
 * A station is one self-contained web folder that gives an organisation its
 * own private Slipstream service: a directory of its devices (this PHP), a
 * relay (a small program the PHP starts and supervises), preconfigured
 * client downloads and an admin page.
 *
 * Speaks the directory protocol in crates/slipstream-core/src/directory.rs.
 * MIT License.
 */

if (realpath($_SERVER['SCRIPT_FILENAME'] ?? '') === realpath(__FILE__)) {
    http_response_code(404);
    exit;
}

const SLIP_VERSION = 2;                 // directory protocol version
const SLIP_SIGNING_CONTEXT = "slipstream-directory-v2\n";
const SLIP_ONLINE_WINDOW = 75;          // seconds without heartbeat => offline
const SLIP_MAX_SKEW = 600;              // signed request freshness (seconds)
const SLIP_ID_MIN = 100000000;
const SLIP_ID_MAX = 999999999;
const SLIP_ROOT = __DIR__ . '/..';

// ── Configuration ──────────────────────────────────────────────────────────

/** Static overrides from config.php (all optional). */
function slip_config(): array
{
    static $config = null;
    if ($config !== null) {
        return $config;
    }
    $defaults = [
        'db' => null,
        // Connection lookups and batched online-status polls have separate
        // per-IP budgets. Signed host traffic is counted per device key.
        'lookups_per_minute' => 600,
        'presence_per_minute' => 120,
        // Device IDs asked about per IP and minute, across presence batches.
        'presence_ids_per_minute' => 10000,
        'registers_per_minute' => 30,
        // Devices registering for the first time, per IP and minute.
        'new_devices_per_minute' => 20,
        'inventory_per_minute' => 6,
        'relay_bytes_per_second' => 0,
        'relay_max_connections' => 0,
        // UDP port of the relay's address-discovery service, which lets
        // devices behind routers connect directly. Open it in the firewall.
        // 0 turns the service off (every link between networks is relayed).
        'discovery_port' => 7842,
    ];
    $file = SLIP_ROOT . '/config.php';
    $user = is_file($file) ? (include $file) : [];
    $config = array_merge($defaults, is_array($user) ? $user : []);
    // Worked out (and remembered) only when config.php doesn't say.
    if (empty($config['data_dir'])) {
        $config['data_dir'] = slip_default_data_dir();
    }
    return $config;
}

/**
 * Prefer a folder *outside* the web root (e.g. /home/site/slipstream-data
 * next to public_html) so records can never be downloaded; fall back to
 * ./data protected by .htaccess.
 */
function slip_default_data_dir(): string
{
    // The folder chosen before, remembered beside the code (lib/ is closed to
    // web visitors): the command-line updater has no document root, and
    // whether the parent folder can be written may change. Worked out anew
    // each time, a station could switch to an empty folder and look
    // unconfigured (its admin page then offering setup to anyone).
    $remembered = SLIP_ROOT . '/lib/.data-dir';
    $remember = function (string $dir) use ($remembered): string {
        if (@file_get_contents($remembered) !== $dir) {
            @file_put_contents($remembered, $dir, LOCK_EX);
        }
        return $dir;
    };
    $inside = realpath(SLIP_ROOT) . '/data';
    $root = (string)($_SERVER['DOCUMENT_ROOT'] ?? '');
    $docRoot = ($root !== '' ? realpath($root) : false) ?: realpath(SLIP_ROOT);
    $outside = $docRoot ? dirname($docRoot) . '/slipstream-data' : null;
    // A folder that already holds a station wins.
    foreach ([$outside, $inside] as $dir) {
        if ($dir !== null && is_file("$dir/station.json")) {
            return $remember($dir);
        }
    }
    $saved = trim((string)@file_get_contents($remembered));
    if ($saved !== '' && is_dir($saved)) {
        return $saved;
    }
    if ($outside !== null && (is_dir($outside) || (is_writable(dirname($docRoot)) && @mkdir($outside, 0750)))) {
        return $remember($outside);
    }
    return $remember($inside);
}

function slip_data_dir(): string
{
    $dir = rtrim(slip_config()['data_dir'], '/');
    if (!is_dir($dir)) {
        @mkdir($dir, 0750, true);
    }
    if (is_dir($dir) && !is_file("$dir/.htaccess")) {
        @file_put_contents("$dir/.htaccess", slip_deny_htaccess());
        @file_put_contents("$dir/index.html", '');
    }
    return $dir;
}

function slip_deny_htaccess(): string
{
    return "<IfModule mod_authz_core.c>\n  Require all denied\n</IfModule>\n<IfModule !mod_authz_core.c>\n  Deny from all\n</IfModule>\n";
}

/**
 * Station settings, managed from the admin page and kept in the data
 * folder (station.json). Empty until first-run setup.
 */
function slip_station(): array
{
    if (!isset($GLOBALS['slip_station_cache'])) {
        $raw = @file_get_contents(slip_data_dir() . '/station.json');
        $GLOBALS['slip_station_cache'] = $raw ? (json_decode($raw, true) ?: []) : [];
    }
    return $GLOBALS['slip_station_cache'];
}

function slip_station_ready(): bool
{
    return !empty(slip_station()['admin_hash']) || !empty(slip_station()['admin_account']);
}

function slip_station_save(array $changes): array
{
    $path = slip_data_dir() . '/station.json';
    $fh = fopen("$path.lock", 'c');
    flock($fh, LOCK_EX);
    $cur = json_decode((string)@file_get_contents($path), true) ?: [];
    $new = array_merge($cur, $changes);
    try {
        slip_save_json($path, $new);
    } finally {
        flock($fh, LOCK_UN);
        fclose($fh);
    }
    $GLOBALS['slip_station_cache'] = $new;
    return $new;
}

/** Defaults for a brand-new station. */
function slip_new_station(string $org, string $adminPassword): array
{
    return [
        'org' => $org,
        'admin_hash' => password_hash($adminPassword, PASSWORD_DEFAULT),
        'access_key' => bin2hex(random_bytes(16)),
        'private' => true,
        'public_relays' => true,
        'motd' => '',
        'relay_port' => slip_pick_port(),
        'download_password_hash' => null,
        'created' => time(),
    ];
}

function slip_pick_port(): int
{
    for ($i = 0; $i < 30; $i++) {
        $port = random_int(20000, 45000);
        $s = @fsockopen('127.0.0.1', $port, $errno, $errstr, 0.2);
        if (!$s) {
            return $port;
        }
        fclose($s);
    }
    return 21117;
}

function slip_access_key(): ?string
{
    $s = slip_station();
    return !empty($s['private']) && !empty($s['access_key']) ? $s['access_key'] : null;
}

function slip_same_key(string $a, string $b): bool
{
    return hash_equals($b, $a);
}

// ── Storage ────────────────────────────────────────────────────────────────

interface SlipStore
{
    /** Returns the device's ID, assigning a new one if needed. */
    public function register(string $endpoint, array $info, string $addrJson): int;
    public function unregister(string $endpoint): void;
    /** Whether this key has registered here before. */
    public function known(string $endpoint): bool;
    /** ['status' => 'online'|'offline'|'not_found', 'addr' => json?, 'info' => array?] */
    public function lookup(int $id): array;
    /** [['id' => int, 'status' => 'online'|'offline'|'not_found'], ...] */
    public function presence(array $ids): array;
    /** [total, online] */
    public function counts(): array;
    /** All devices: [['id','endpoint','name','os','app_version','last_seen','created'], …] */
    public function all(): array;
    public function delete(int $id): void;
    public function name(): string;
}

/** Zero-setup storage: one small JSON file per device. */
class SlipFileStore implements SlipStore
{
    private string $dir;

    public function __construct(string $dir)
    {
        $this->dir = $dir;
        foreach (['devices', 'ids'] as $sub) {
            if (!is_dir("$dir/$sub")) {
                @mkdir("$dir/$sub", 0750, true);
            }
        }
        if (!is_writable("$dir/devices")) {
            throw new RuntimeException("data folder is not writable: $dir");
        }
    }

    public function name(): string
    {
        return 'files';
    }

    private function devicePath(string $endpoint): string
    {
        return "{$this->dir}/devices/$endpoint.json";
    }

    private function load(string $endpoint): ?array
    {
        $raw = @file_get_contents($this->devicePath($endpoint));
        $d = $raw === false ? null : json_decode($raw, true);
        return is_array($d) ? $d : null;
    }

    private function save(string $endpoint, array $d): void
    {
        slip_save_json($this->devicePath($endpoint), $d, JSON_UNESCAPED_SLASHES);
    }

    public function register(string $endpoint, array $info, string $addrJson): int
    {
        $d = $this->load($endpoint);
        if ($d === null) {
            $id = null;
            // Claim a free ID atomically: creating ids/<id> with 'x' fails if taken.
            for ($i = 0; $i < 50 && !$id; $i++) {
                $try = random_int(SLIP_ID_MIN, SLIP_ID_MAX);
                $fh = @fopen("{$this->dir}/ids/$try", 'x');
                if ($fh) {
                    fwrite($fh, $endpoint);
                    fclose($fh);
                    $id = $try;
                }
            }
            if (!$id) {
                throw new RuntimeException('could not allocate an ID');
            }
            $d = ['id' => $id, 'endpoint' => $endpoint, 'created' => time()];
        }
        $d = array_merge($d, $info, ['addr' => $addrJson, 'last_seen' => time()]);
        $this->save($endpoint, $d);
        return (int)$d['id'];
    }

    public function known(string $endpoint): bool
    {
        return is_file($this->devicePath($endpoint));
    }

    public function unregister(string $endpoint): void
    {
        $d = $this->load($endpoint);
        if ($d !== null) {
            $d['last_seen'] = 0;
            $this->save($endpoint, $d);
        }
    }

    private function byId(int $id): ?array
    {
        $endpoint = @file_get_contents("{$this->dir}/ids/$id");
        return ($endpoint !== false && preg_match('/^[0-9a-f]{64}$/', $endpoint)) ? $this->load($endpoint) : null;
    }

    public function lookup(int $id): array
    {
        $d = $this->byId($id);
        if ($d === null) {
            return ['status' => 'not_found'];
        }
        $info = ['name' => $d['name'] ?? '', 'os' => $d['os'] ?? '', 'app_version' => $d['app_version'] ?? ''];
        if (!empty($d['addr']) && time() - ($d['last_seen'] ?? 0) <= SLIP_ONLINE_WINDOW) {
            return ['status' => 'online', 'addr' => $d['addr'], 'info' => $info];
        }
        return ['status' => 'offline', 'info' => $info];
    }

    public function presence(array $ids): array
    {
        return array_map(fn($id) => ['id' => $id, 'status' => $this->lookup($id)['status']], $ids);
    }

    public function all(): array
    {
        $out = [];
        foreach (glob("{$this->dir}/devices/*.json") ?: [] as $f) {
            $d = json_decode((string)@file_get_contents($f), true);
            if (is_array($d)) {
                $d['endpoint'] = $d['endpoint'] ?? basename($f, '.json');
                $out[] = $d;
            }
        }
        return $out;
    }

    public function counts(): array
    {
        $all = $this->all();
        $cut = time() - SLIP_ONLINE_WINDOW;
        return [count($all), count(array_filter($all, fn($d) => ($d['last_seen'] ?? 0) >= $cut))];
    }

    public function delete(int $id): void
    {
        $d = $this->byId($id);
        if ($d) {
            @unlink($this->devicePath($d['endpoint'] ?? ''));
        }
        @unlink("{$this->dir}/ids/$id");
    }
}

/** MariaDB/MySQL or SQLite via PDO, for bigger installs. */
class SlipPdoStore implements SlipStore
{
    private PDO $db;
    private string $driver;

    public function __construct(array $cfg)
    {
        $this->db = new PDO($cfg['dsn'], $cfg['user'] ?? null, $cfg['pass'] ?? null, [
            PDO::ATTR_ERRMODE => PDO::ERRMODE_EXCEPTION,
        ]);
        $this->driver = $this->db->getAttribute(PDO::ATTR_DRIVER_NAME);
        $text = $this->driver === 'mysql' ? 'VARCHAR(255)' : 'TEXT';
        $this->db->exec("CREATE TABLE IF NOT EXISTS slipstream_devices (
            endpoint CHAR(64) PRIMARY KEY,
            device_id INTEGER NOT NULL UNIQUE,
            name $text NOT NULL DEFAULT '',
            os $text NOT NULL DEFAULT '',
            app_version $text NOT NULL DEFAULT '',
            addr TEXT,
            created BIGINT NOT NULL,
            last_seen BIGINT NOT NULL
        )");
    }

    public function name(): string
    {
        return $this->driver;
    }

    public function register(string $endpoint, array $info, string $addrJson): int
    {
        $q = $this->db->prepare('SELECT device_id FROM slipstream_devices WHERE endpoint = ?');
        $q->execute([$endpoint]);
        $id = $q->fetchColumn();
        if ($id !== false) {
            $this->db->prepare('UPDATE slipstream_devices SET name=?, os=?, app_version=?, addr=?, last_seen=? WHERE endpoint=?')
                ->execute([$info['name'], $info['os'], $info['app_version'], $addrJson, time(), $endpoint]);
            return (int)$id;
        }
        for ($i = 0; $i < 50; $i++) {
            $id = random_int(SLIP_ID_MIN, SLIP_ID_MAX);
            try {
                $this->db->prepare('INSERT INTO slipstream_devices (endpoint, device_id, name, os, app_version, addr, created, last_seen) VALUES (?,?,?,?,?,?,?,?)')
                    ->execute([$endpoint, $id, $info['name'], $info['os'], $info['app_version'], $addrJson, time(), time()]);
                return $id;
            } catch (PDOException $e) {
                $q->execute([$endpoint]);
                $existing = $q->fetchColumn();
                if ($existing !== false) {
                    return (int)$existing;
                }
            }
        }
        throw new RuntimeException('could not allocate an ID');
    }

    public function unregister(string $endpoint): void
    {
        $this->db->prepare('UPDATE slipstream_devices SET last_seen = 0 WHERE endpoint = ?')->execute([$endpoint]);
    }

    public function known(string $endpoint): bool
    {
        $q = $this->db->prepare('SELECT 1 FROM slipstream_devices WHERE endpoint = ?');
        $q->execute([$endpoint]);
        return $q->fetchColumn() !== false;
    }

    public function lookup(int $id): array
    {
        $q = $this->db->prepare('SELECT name, os, app_version, addr, last_seen FROM slipstream_devices WHERE device_id = ?');
        $q->execute([$id]);
        $d = $q->fetch(PDO::FETCH_ASSOC);
        if (!$d) {
            return ['status' => 'not_found'];
        }
        $info = ['name' => $d['name'], 'os' => $d['os'], 'app_version' => $d['app_version']];
        if (!empty($d['addr']) && time() - (int)$d['last_seen'] <= SLIP_ONLINE_WINDOW) {
            return ['status' => 'online', 'addr' => $d['addr'], 'info' => $info];
        }
        return ['status' => 'offline', 'info' => $info];
    }

    public function presence(array $ids): array
    {
        if (!$ids) return [];
        $placeholders = implode(',', array_fill(0, count($ids), '?'));
        $q = $this->db->prepare("SELECT device_id,last_seen,(addr IS NOT NULL AND addr <> '') AS has_addr FROM slipstream_devices WHERE device_id IN ($placeholders)");
        $q->execute($ids);
        $statuses = [];
        foreach ($q->fetchAll(PDO::FETCH_ASSOC) as $row) {
            $statuses[(int)$row['device_id']] = !empty($row['has_addr']) && time() - (int)$row['last_seen'] <= SLIP_ONLINE_WINDOW ? 'online' : 'offline';
        }
        return array_map(fn($id) => ['id' => $id, 'status' => $statuses[$id] ?? 'not_found'], $ids);
    }

    public function all(): array
    {
        $rows = $this->db->query('SELECT device_id AS id, endpoint, name, os, app_version, last_seen, created FROM slipstream_devices')->fetchAll(PDO::FETCH_ASSOC);
        return array_map(fn($r) => array_merge($r, ['id' => (int)$r['id'], 'last_seen' => (int)$r['last_seen']]), $rows);
    }

    public function counts(): array
    {
        $total = (int)$this->db->query('SELECT COUNT(*) FROM slipstream_devices')->fetchColumn();
        $q = $this->db->prepare('SELECT COUNT(*) FROM slipstream_devices WHERE last_seen >= ?');
        $q->execute([time() - SLIP_ONLINE_WINDOW]);
        return [$total, (int)$q->fetchColumn()];
    }

    public function delete(int $id): void
    {
        $this->db->prepare('DELETE FROM slipstream_devices WHERE device_id = ?')->execute([$id]);
    }
}

function slip_store(): SlipStore
{
    static $store = null;
    if ($store === null) {
        $db = slip_config()['db'];
        $store = is_array($db) && !empty($db['dsn']) ? new SlipPdoStore($db) : new SlipFileStore(slip_data_dir());
    }
    return $store;
}

// ── Technician accounts ────────────────────────────────────────────────────
//
// Technicians sign in from the app, including to other organisations'
// stations (whose access key their app doesn't carry), and keep their list
// of devices here so it follows them to any computer. One JSON file per
// account in <data>/accounts/; sign-in tokens are kept only as hashes, with
// an index in <data>/tokens/. Saved device passwords arrive already
// encrypted by the app, with a key derived from the technician's password
// (crates/slipstream-core/src/vault.rs): this station stores them but has
// no key to read them. Devices in <data>/shared.json are everyone's.

const SLIP_USER_RE = '/^[a-z0-9][a-z0-9._-]{1,31}$/';
const SLIP_MAX_DEVICES = 500;

function slip_acct_dir(string $sub): string
{
    $dir = slip_data_dir() . "/$sub";
    if (!is_dir($dir)) {
        @mkdir($dir, 0750, true);
    }
    return $dir;
}

function slip_user_norm($u): string
{
    return strtolower(trim(is_string($u) ? $u : ''));
}

function slip_user_valid(string $u): bool
{
    return (bool)preg_match(SLIP_USER_RE, $u);
}

function slip_user_load(string $u): ?array
{
    if (!slip_user_valid($u)) {
        return null;
    }
    $d = json_decode((string)@file_get_contents(slip_acct_dir('accounts') . "/$u.json"), true);
    return is_array($d) ? $d : null;
}

/** Runs $fn on the account under a lock and saves what it returns. */
function slip_user_update(string $u, callable $fn): ?array
{
    // The name becomes a path: never a lock file outside the accounts.
    if (!slip_user_valid($u)) return null;
    $path = slip_acct_dir('accounts') . "/$u.json";
    $fh = fopen("$path.lock", 'c');
    flock($fh, LOCK_EX);
    try {
        $cur = slip_user_load($u);
        if ($cur === null) {
            return null;
        }
        $new = $fn($cur);
        slip_save_json($path, $new);
        return $new;
    } finally {
        flock($fh, LOCK_UN);
        fclose($fh);
    }
}

/** All accounts, by username. */
function slip_users(): array
{
    $out = [];
    foreach (glob(slip_acct_dir('accounts') . '/*.json') ?: [] as $f) {
        $d = json_decode((string)@file_get_contents($f), true);
        if (is_array($d) && isset($d['username'])) {
            $out[$d['username']] = $d;
        }
    }
    ksort($out);
    return $out;
}

function slip_user_create(string $u, string $name, string $pw, bool $admin): void
{
    if (strlen($pw) < 10) {
        throw new InvalidArgumentException('Use a password of at least 10 characters.');
    }
    slip_user_create_hashed($u, $name, password_hash($pw, PASSWORD_DEFAULT), $admin);
}

/** Also used to migrate the old station password without knowing its plaintext. */
function slip_user_create_hashed(string $u, string $name, string $hash, bool $admin): void
{
    $u = slip_user_norm($u);
    if (!slip_user_valid($u)) {
        throw new InvalidArgumentException('Usernames are 2–32 characters: letters, digits, dot, dash or underscore.');
    }
    $path = slip_acct_dir('accounts') . "/$u.json";
    $fh = @fopen($path, 'x'); // fails if the name is taken
    if (!$fh) {
        throw new InvalidArgumentException("There is already a technician called $u.");
    }
    fwrite($fh, json_encode([
        'username' => $u,
        'name' => slip_clip($name !== '' ? $name : $u, 64),
        'hash' => $hash,
        'admin' => $admin,
        'created' => time(),
        'vault_salt' => bin2hex(random_bytes(16)),
        'devices' => [],
        'sessions' => (object)[],
    ], JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES));
    fclose($fh);
    @chmod($path, 0640);
}

/** Serialize migration and removal of admin privileges to retain one administrator. */
function slip_admin_change(callable $fn)
{
    $fh = fopen(slip_data_dir() . '/admins.lock', 'c');
    flock($fh, LOCK_EX);
    try { return $fn(); }
    finally { flock($fh, LOCK_UN); fclose($fh); }
}

/** Convert the shared station login once; existing technician accounts are preserved. */
function slip_migrate_admin_account(): string
{
    return slip_admin_change(function () {
        unset($GLOBALS['slip_station_cache']);
        $station = slip_station();
        if (!empty($station['admin_account'])) return $station['admin_account'];
        if (empty($station['admin_hash'])) throw new RuntimeException('Station has not been set up.');
        $username = 'admin';
        for ($i = 1; slip_user_load($username) !== null; $i++) {
            // A prior attempt may have created the account before its settings write.
            $existing = slip_user_load($username);
            if (!empty($existing['admin']) && hash_equals($station['admin_hash'], $existing['hash'])) break;
            $username = $i === 1 ? 'station-admin' : "station-admin-$i";
        }
        if (slip_user_load($username) === null) {
            slip_user_create_hashed($username, 'Station administrator', $station['admin_hash'], true);
        }
        slip_station_save(['admin_account' => $username, 'admin_hash' => null]);
        return $username;
    });
}

function slip_require_other_admin(string $u): void
{
    $account = slip_user_load($u);
    if (!empty($account['admin']) && !array_filter(slip_users(), fn($a) => $a['username'] !== $u && !empty($a['admin']))) {
        throw new InvalidArgumentException('Keep at least one station admin. Make another technician an admin first.');
    }
}

function slip_user_set_admin(string $u, bool $on): void
{
    slip_admin_change(function () use ($u, $on) {
        if (!$on) slip_require_other_admin($u);
        if (slip_user_update($u, function ($a) use ($on) { $a['admin'] = $on; return $a; }) === null) {
            throw new InvalidArgumentException('That technician no longer exists.');
        }
    });
}

/** A new password from the admin: saved device passwords can't be opened
 *  with it, so they're dropped (with a new vault salt), and every sign-in
 *  ends. */
function slip_user_set_password(string $u, string $pw): void
{
    if (strlen($pw) < 10) {
        throw new InvalidArgumentException('Use a password of at least 10 characters.');
    }
    slip_user_signout_all($u);
    slip_user_update($u, function (array $a) use ($pw) {
        $a['hash'] = password_hash($pw, PASSWORD_DEFAULT);
        $a['vault_salt'] = bin2hex(random_bytes(16));
        foreach ($a['devices'] as &$d) {
            $d['secret'] = null;
        }
        return $a;
    });
}

function slip_user_signout_all(string $u): void
{
    $a = slip_user_load($u);
    foreach (array_keys((array)($a['sessions'] ?? [])) as $hash) {
        @unlink(slip_acct_dir('tokens') . "/$hash");
    }
    slip_user_update($u, function (array $a) {
        $a['sessions'] = (object)[];
        return $a;
    });
}

function slip_user_delete(string $u): void
{
    if (!slip_user_valid($u)) {
        return;
    }
    slip_admin_change(function () use ($u) {
        slip_require_other_admin($u);
        slip_user_signout_all($u);
        @unlink(slip_acct_dir('accounts') . "/$u.json");
        @unlink(slip_acct_dir('accounts') . "/$u.json.lock");
        slip_shared_state_update(function (array $state) use ($u) {
            $state['group_assignments'] = array_values(array_filter($state['group_assignments'], fn($a) => $a['owner'] !== $u));
            foreach ($state['group_assignments'] as &$assignment) {
                $assignment['usernames'] = array_values(array_filter($assignment['usernames'], fn($name) => $name !== $u));
            }
            unset($assignment);
            $state['group_assignments'] = array_values(array_filter($state['group_assignments'], fn($a) => !empty($a['usernames'])));
            return $state;
        });
    });
}

/** Signs a technician in from an app: a new token (returned once). */
function slip_token_issue(string $u, string $device): string
{
    $token = bin2hex(random_bytes(32));
    $hash = hash('sha256', $token);
    file_put_contents(slip_acct_dir('tokens') . "/$hash", $u);
    slip_user_update($u, function (array $a) use ($hash, $device) {
        $sessions = (array)($a['sessions'] ?? []);
        $sessions[$hash] = ['created' => time(), 'used' => time(), 'device' => $device];
        // The oldest sign-ins go past 20 (each app keeps its own).
        uasort($sessions, fn($x, $y) => $y['used'] <=> $x['used']);
        foreach (array_slice(array_keys($sessions), 20) as $old) {
            unset($sessions[$old]);
            @unlink(slip_acct_dir('tokens') . "/$old");
        }
        $a['sessions'] = $sessions;
        return $a;
    });
    return $token;
}

/** The account a token belongs to, or null if it's unknown or revoked. */
function slip_token_user($token): ?array
{
    if (!is_string($token) || !preg_match('/^[0-9a-f]{64}$/', $token)) {
        return null;
    }
    $hash = hash('sha256', $token);
    $u = (string)@file_get_contents(slip_acct_dir('tokens') . "/$hash");
    $a = slip_user_load($u);
    $s = ((array)($a['sessions'] ?? []))[$hash] ?? null;
    if (!$a || !$s) {
        return null;
    }
    // Note use now and then, for the admin page (not on every request).
    if (time() - (int)($s['used'] ?? 0) > 600) {
        $a = slip_user_update($u, function (array $a) use ($hash) {
            $sessions = (array)$a['sessions'];
            if (isset($sessions[$hash])) {
                $sessions[$hash]['used'] = time();
            }
            $a['sessions'] = $sessions;
            return $a;
        }) ?? $a;
    }
    return $a;
}

function slip_token_revoke($token): void
{
    $a = slip_token_user($token);
    if (!$a) {
        return;
    }
    $hash = hash('sha256', $token);
    @unlink(slip_acct_dir('tokens') . "/$hash");
    slip_user_update($a['username'], function (array $a) use ($hash) {
        $sessions = (array)$a['sessions'];
        unset($sessions[$hash]);
        $a['sessions'] = $sessions;
        return $a;
    });
}

/** What the app may know about an account. */
function slip_user_public(array $a): array
{
    return ['username' => $a['username'], 'name' => $a['name'] ?? $a['username'], 'admin' => !empty($a['admin'])];
}

/** A device entry as sent by the app, checked and trimmed; null if unusable. */
function slip_clean_device($d, bool $withSecret = true): ?array
{
    if (!is_array($d)) {
        return null;
    }
    $id = $d['id'] ?? null;
    if (!is_int($id) || $id < SLIP_ID_MIN || $id > SLIP_ID_MAX) {
        return null;
    }
    $out = ['id' => $id, 'name' => slip_clip(trim((string)($d['name'] ?? '')), 64), 'notes' => slip_clip(trim((string)($d['notes'] ?? '')), 500)];
    // Absence means an older client: retain the existing group on updates.
    // An explicit empty string moves the device back to Ungrouped.
    if (array_key_exists('group', $d)) {
        if (!is_string($d['group'])) {
            throw new InvalidArgumentException('The device group must be text.');
        }
        $out['group'] = slip_clip(trim($d['group']), 64);
    }
    if (array_key_exists('groups', $d)) $out = slip_set_device_groups($out, slip_clean_device_groups($d['groups']));
    $secret = $d['secret'] ?? null;
    if ($withSecret) {
        $out['secret'] = slip_clean_sealed($secret);
        // Personal entries only: absent means an older client (kept as it
        // was), null clears it.
        if (array_key_exists('management', $d)) $out['management'] = slip_clean_management($d['management']);
    }
    return $out;
}

/** A sealed secret as the app makes it (XChaCha20 nonce and ciphertext), or null. */
function slip_clean_sealed($secret): ?array
{
    $ok = is_array($secret) && is_string($secret['n'] ?? null) && is_string($secret['c'] ?? null)
        && preg_match('/^[0-9a-f]{48}$/', $secret['n']) && preg_match('/^[0-9a-f]{32,1024}$/', $secret['c']);
    return $ok ? ['n' => $secret['n'], 'c' => $secret['c']] : null;
}

/** Out-of-band access to a device: a gateway device, a Wake-on-LAN MAC and a
 * management controller. The station stores it for the technician; the
 * controller's password stays sealed by the app. */
function slip_clean_management($m): ?array
{
    if ($m === null) return null;
    if (!is_array($m)) throw new InvalidArgumentException('Remote management settings are invalid.');
    $out = [];
    if (isset($m['gateway'])) {
        if (!is_int($m['gateway']) || $m['gateway'] < SLIP_ID_MIN || $m['gateway'] > SLIP_ID_MAX) throw new InvalidArgumentException('Choose a valid gateway device.');
        $out['gateway'] = $m['gateway'];
    }
    $mac = $m['wake_mac'] ?? '';
    if (!is_string($mac) || ($mac !== '' && !preg_match('/^[0-9A-Fa-f]{2}([:-]?[0-9A-Fa-f]{2}){5}$|^[0-9A-Fa-f]{4}\.[0-9A-Fa-f]{4}\.[0-9A-Fa-f]{4}$/', $mac))) {
        throw new InvalidArgumentException('Enter the Wake-on-LAN address like 00:11:22:33:44:55.');
    }
    if ($mac !== '') $out['wake_mac'] = $mac;
    $c = $m['controller'] ?? null;
    if ($c !== null) {
        if (!is_array($c) || !in_array($c['kind'] ?? null, ['redfish', 'intel_amt', 'web'], true)) throw new InvalidArgumentException('Choose the kind of management controller.');
        $address = $c['address'] ?? '';
        if (!is_string($address) || trim($address) === '' || strlen($address) > 255 || preg_match('/[\x00-\x20\x7f@]/', trim($address))) {
            throw new InvalidArgumentException('Enter the management controller\'s address, like 10.0.0.20.');
        }
        $user = $c['username'] ?? '';
        if (!is_string($user) || strlen($user) > 64 || preg_match('/[\x00-\x1f\x7f]/', $user)) throw new InvalidArgumentException('The controller username is invalid.');
        $out['controller'] = ['kind' => $c['kind'], 'address' => trim($address)];
        if ($user !== '') $out['controller']['username'] = $user;
        if ($sealed = slip_clean_sealed($c['secret'] ?? null)) $out['controller']['secret'] = $sealed;
    }
    return $out ?: null;
}

function slip_shared(): array
{
    return slip_shared_state()['devices'];
}

/** Accept the original list format; migrate atomically on the next change.
 * Enrollment history shares the same transaction so removing an automatic
 * entry cannot cause its next heartbeat to put it back. */
function slip_shared_state(): array
{
    $d = json_decode((string)@file_get_contents(slip_data_dir() . '/shared.json'), true);
    if (!is_array($d)) {
        return ['devices' => [], 'enrolled' => [], 'groups' => [], 'group_assignments' => []];
    }
    return isset($d['devices']) && is_array($d['devices'])
        ? ['devices' => array_values($d['devices']), 'enrolled' => (array)($d['enrolled'] ?? []), 'groups' => array_values($d['groups'] ?? []), 'group_assignments' => array_values($d['group_assignments'] ?? [])]
        : ['devices' => array_values($d), 'enrolled' => [], 'groups' => [], 'group_assignments' => []];
}

/** Changes the shared list under a lock: $fn gets and returns it. */
function slip_shared_update(callable $fn): array
{
    return slip_shared_state_update(function (array $state) use ($fn) {
        $previousGroups = slip_shared_groups($state);
        $state['devices'] = array_values($fn($state['devices']));
        $state['groups'] = array_values(array_unique(array_merge($previousGroups, slip_shared_groups($state))));
        if (count($state['groups']) > 100) throw new InvalidArgumentException('The station already has 100 groups.');
        return $state;
    })['devices'];
}

function slip_shared_state_update(callable $fn): array
{
    $path = slip_data_dir() . '/shared.json';
    $fh = fopen("$path.lock", 'c');
    flock($fh, LOCK_EX);
    try {
        $old = slip_shared_state();
        $new = $fn($old);
        if ($new !== $old) {
            slip_save_json($path, $new);
        }
        return $new;
    } finally {
        flock($fh, LOCK_UN);
        fclose($fh);
    }
}

/**
 * Replaces `$path` with `$value` as JSON, or leaves it as it was: a full disk
 * (easy on shared hosting) must never leave a cut-off file in its place.
 */
function slip_save_json(string $path, array $value, int $flags = JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES): void
{
    $tmp = $path . '.' . bin2hex(random_bytes(4)) . '.tmp';
    try {
        $json = json_encode($value, $flags | JSON_THROW_ON_ERROR);
        if (file_put_contents($tmp, $json) !== strlen($json)) {
            throw new RuntimeException('could not write station data (is the disk full?)');
        }
        @chmod($tmp, 0640);
        if (!rename($tmp, $path)) {
            throw new RuntimeException('could not save station data');
        }
    } finally {
        if (is_file($tmp)) @unlink($tmp);
    }
}

/** Enrollment is discovery only. Never accepts or creates a password. */
function slip_enroll_device(string $endpoint, int $id, string $name): void
{
    if (slip_access_key() === null) return;
    // Every heartbeat comes here: a small per-device marker answers the
    // common case without reading the whole shared list.
    $markers = slip_data_dir() . '/enrolled';
    $marker = "$markers/$endpoint";
    if (@file_get_contents($marker) === (string)$id) return;
    if ((slip_shared_state()['enrolled'][$endpoint] ?? null) === $id) {
        if (!is_dir($markers)) @mkdir($markers, 0750, true);
        @file_put_contents($marker, (string)$id);
        return;
    }
    slip_shared_state_update(function (array $state) use ($endpoint, $id, $name) {
        if (($state['enrolled'][$endpoint] ?? null) === $id) return $state;
        $exists = array_filter($state['devices'], fn($d) => ($d['id'] ?? 0) === $id);
        if (!$exists) {
            $state['devices'][] = [
                'id' => $id, 'name' => $name, 'notes' => '', 'group' => '',
                'added_by' => 'Automatic enrollment', 'added' => time(),
            ];
        }
        $state['enrolled'][$endpoint] = $id;
        return $state;
    });
}

function slip_shared_groups(?array $state = null): array
{
    $state ??= slip_shared_state();
    $groups = $state['groups'];
    foreach ($state['devices'] as $device) $groups = array_merge($groups, slip_device_groups($device));
    $groups = array_values(array_unique(array_filter($groups, fn($g) => is_string($g) && $g !== '')));
    natcasesort($groups);
    return array_values($groups);
}

function slip_group_name($name): string
{
    if (!is_string($name) || trim($name) === '') throw new InvalidArgumentException('Enter a group name.');
    return slip_clip(trim($name), 64);
}

function slip_station_group(string $action, $name, $newName = null): void
{
    $name = slip_group_name($name);
    $newName = $action === 'rename' ? slip_group_name($newName) : $name;
    slip_shared_state_update(function (array $state) use ($action, $name, $newName) {
        $known = slip_shared_groups($state);
        if ($action !== 'create' && !in_array($name, $known, true)) throw new InvalidArgumentException('That station group no longer exists.');
        if ($action === 'delete') {
            foreach ($state['devices'] as $device) {
                if (slip_device_in_group($device, $name)) throw new InvalidArgumentException('Move workstations out of the group before removing it.');
            }
            $state['groups'] = array_values(array_filter($state['groups'], fn($g) => $g !== $name));
            $state['group_assignments'] = array_values(array_filter($state['group_assignments'], fn($a) => $a['owner'] !== '' || $a['group'] !== $name));
            return $state;
        }
        if ($action === 'rename' && $newName !== $name && in_array($newName, $known, true)) throw new InvalidArgumentException('A station group already has that name.');
        $groups = array_values(array_filter($state['groups'], fn($g) => $g !== $name));
        if (!in_array($newName, $groups, true)) $groups[] = $newName;
        if (count($groups) > 100) throw new InvalidArgumentException('The station already has 100 groups.');
        foreach ($state['devices'] as &$device) {
            if ($action === 'rename' && slip_device_in_group($device, $name)) {
                $device = slip_set_device_groups($device, array_map(fn($g) => $g === $name ? $newName : $g, slip_device_groups($device)));
            }
        }
        $state['groups'] = $groups;
        if ($action === 'rename') {
            foreach ($state['group_assignments'] as &$assignment) {
                if ($assignment['owner'] === '' && $assignment['group'] === $name) $assignment['group'] = $newName;
            }
        }
        return $state;
    });
}

function slip_move_shared_devices(array $ids, $group): int
{
    if (!is_string($group)) throw new InvalidArgumentException('Choose a station group.');
    $group = trim($group) === '' ? '' : slip_group_name($group);
    $selected = [];
    foreach ($ids as $id) {
        if ((!is_int($id) && !is_string($id)) || !preg_match('/^[0-9]+$/D', (string)$id)) throw new InvalidArgumentException('Choose valid workstations.');
        $selected[(int)$id] = true;
    }
    if (!$selected) throw new InvalidArgumentException('Choose at least one workstation.');
    $moved = 0;
    slip_shared_state_update(function (array $state) use ($selected, $group, &$moved) {
        if ($group !== '' && !in_array($group, slip_shared_groups($state), true)) throw new InvalidArgumentException('Choose an existing station group.');
        $state['groups'] = slip_shared_groups($state);
        $seen = [];
        foreach ($state['devices'] as &$device) {
            if (isset($selected[$device['id']])) {
                $seen[$device['id']] = true;
                if (slip_device_groups($device) !== ($group === '' ? [] : [$group])) { $device = slip_set_device_groups($device, $group === '' ? [] : [$group]); $moved++; }
            }
        }
        if (array_diff_key($selected, $seen)) throw new InvalidArgumentException('A selected workstation is no longer shared.');
        return $state;
    });
    return $moved;
}

function slip_assignment_users(array $usernames): array
{
    $users = [];
    foreach ($usernames as $username) {
        $username = slip_user_norm($username);
        if (!slip_user_valid($username)) throw new InvalidArgumentException('Choose at least one technician.');
        if (!slip_user_load($username)) throw new InvalidArgumentException("That technician no longer exists: $username.");
        $users[$username] = true;
    }
    if (!$users) throw new InvalidArgumentException('Choose at least one technician.');
    return array_map('strval', array_keys($users));
}

/** Add missing personal entries and groups under each account's lock. Existing
 * personal names, notes, membership and sealed passwords remain untouched. */
function slip_assign_personal(array $users, array $devices, array $groups = []): array
{
    $result = ['added' => [], 'existing' => [], 'failed' => []];
    foreach ($users as $username) {
        try {
            $added = false;
            $account = slip_user_update($username, function (array $account) use ($devices, $groups, &$added) {
                $present = array_column($account['devices'] ?? [], null, 'id');
                $new = array_values(array_filter($devices, fn($d) => !isset($present[$d['id']])));
                $folders = array_values(array_unique(array_merge($account['groups'] ?? [], $groups)));
                if (count($present) + count($new) > SLIP_MAX_DEVICES) throw new InvalidArgumentException('This technician’s device list is full.');
                if (count($folders) > 100) throw new InvalidArgumentException('This technician’s group list is full.');
                $added = !empty($new) || count($folders) !== count($account['groups'] ?? []);
                if ($added) {
                    $account['devices'] = array_merge($account['devices'] ?? [], $new);
                    $account['groups'] = $folders;
                }
                return $account;
            });
            if ($account === null) throw new InvalidArgumentException('That technician no longer exists.');
            $result[$added ? 'added' : 'existing'][] = $username;
        } catch (InvalidArgumentException $e) {
            $result['failed'][$username] = $e->getMessage();
        } catch (Throwable $e) {
            error_log('slipstream assignment: ' . $e->getMessage());
            $result['failed'][$username] = 'Could not update their device list.';
        }
    }
    return $result;
}

function slip_assign_devices(array $usernames, int $id): array
{
    $users = slip_assignment_users($usernames);
    $found = slip_store()->lookup($id);
    if (($found['status'] ?? 'not_found') === 'not_found') throw new InvalidArgumentException('Choose a registered device.');
    $shared = array_values(array_filter(slip_shared(), fn($d) => ($d['id'] ?? 0) === $id))[0] ?? [];
    $device = [
        'id' => $id, 'name' => $shared['name'] ?? $found['info']['name'] ?? '',
        'notes' => $shared['notes'] ?? '', 'group' => $shared['group'] ?? '',
        'secret' => null, 'added' => time(),
    ];
    if (array_key_exists('groups', $shared)) $device = slip_set_device_groups($device, slip_device_groups($shared));
    return slip_assign_personal($users, [$device]);
}

/** Groups keep their source identity: identical names in two accounts are
 * different groups. The catalog is admin-only; never send it to account clients. */
function slip_group_catalog(?array $state = null, ?array $users = null): array
{
    $state ??= slip_shared_state();
    $users ??= slip_users();
    $catalog = [];
    $append = function (string $owner, array $groups, array $devices) use (&$catalog, $state) {
        foreach ($devices as $device) $groups = array_merge($groups, slip_device_groups($device));
        foreach ($state['group_assignments'] as $assignment) {
            if ($assignment['owner'] === $owner) $groups[] = $assignment['group'];
        }
        if (array_filter($devices, fn($d) => slip_device_in_group($d, ''))) $groups[] = '';
        $groups = array_values(array_unique(array_filter($groups, 'is_string')));
        natcasesort($groups);
        foreach ($groups as $group) {
            $recipients = [];
            foreach ($state['group_assignments'] as $assignment) {
                if (($assignment['owner'] ?? '') === $owner && ($assignment['group'] ?? '') === $group) {
                    $recipients = $assignment['usernames'];
                    break;
                }
            }
            $catalog[] = ['owner' => $owner, 'group' => $group, 'usernames' => $recipients,
                'devices' => array_values(array_filter($devices, fn($d) => slip_device_in_group($d, $group)))];
        }
    };
    // Keep Ungrouped editable even before the first workstation enrolls.
    $append('', array_merge([''], slip_shared_groups($state)), $state['devices']);
    foreach ($users as $username => $account) $append($username, $account['groups'] ?? [], $account['devices'] ?? []);
    return $catalog;
}

/** Replace one group's recipients, including clearing every assignment.
 * No personal entries or vault data are ever copied, modified or deleted. */
function slip_set_group_assignment($owner, $group, array $usernames): void
{
    if (!is_string($owner) || !is_string($group)) throw new InvalidArgumentException('Choose a valid group.');
    if ($owner !== '' && (!slip_user_valid($owner) || !slip_user_load($owner))) throw new InvalidArgumentException('The group owner no longer exists.');
    $group = $group === '' ? '' : slip_group_name($group);
    $users = $usernames ? slip_assignment_users($usernames) : [];
    // The source account always owns its personal group; it needs no shared copy.
    $users = array_values(array_filter($users, fn($u) => $u !== $owner));
    slip_shared_state_update(function (array $state) use ($owner, $group, $users) {
        $exists = false;
        $source = $owner === '' ? [] : [$owner => slip_user_load($owner)];
        foreach (slip_group_catalog($state, $source) as $entry) {
            if ($entry['owner'] === $owner && $entry['group'] === $group) { $exists = true; break; }
        }
        if (!$exists) throw new InvalidArgumentException('That group no longer exists.');
        $state['group_assignments'] = array_values(array_filter($state['group_assignments'],
            fn($a) => $a['owner'] !== $owner || $a['group'] !== $group));
        if ($users) $state['group_assignments'][] = ['owner' => $owner, 'group' => $group, 'usernames' => $users];
        return $state;
    });
}

function slip_forget_group_assignments(string $owner, string $group): void
{
    slip_shared_state_update(function (array $state) use ($owner, $group) {
        $state['group_assignments'] = array_values(array_filter($state['group_assignments'],
            fn($a) => $a['owner'] !== $owner || $a['group'] !== $group));
        return $state;
    });
}

/** Sharing an inferred personal folder keeps its empty folder visible to
 * its owner too, without rewriting their devices or vault. */
function slip_personal_groups(array $account): array
{
    $groups = $account['groups'] ?? [];
    foreach (slip_shared_state()['group_assignments'] as $assignment) {
        if ($assignment['owner'] === $account['username'] && $assignment['group'] !== '') $groups[] = $assignment['group'];
    }
    $groups = array_values(array_unique($groups));
    natcasesort($groups);
    return array_values($groups);
}

/** Only explicitly assigned groups enter a technician's shared section.
 * Refreshes follow current membership; an empty allowlist shares nothing. */
function slip_shared_for_user(string $username): array
{
    $state = slip_shared_state();
    $sources = ['' => $state['devices']]; $accounts = [];
    $devices = []; $groups = []; $seen = [];
    $assignments = $state['group_assignments'];
    usort($assignments, fn($a, $b) => strcmp($a['owner'], $b['owner']) ?: strcmp($a['group'], $b['group']));
    foreach ($assignments as $assignment) {
        if (!in_array($username, $assignment['usernames'] ?? [], true)) continue;
        $owner = $assignment['owner']; $group = $assignment['group'];
        if ($owner === $username) continue;
        if ($owner !== '' && !array_key_exists($owner, $sources)) {
            $accounts[$owner] = slip_user_load($owner);
            $sources[$owner] = $accounts[$owner]['devices'] ?? [];
        }
        // Explicit deletion clears grants. A grant also keeps an inferred
        // personal folder manageable when its last device is moved out.
        if ($owner === '') {
            if ($group !== '' && !in_array($group, slip_shared_groups($state), true)) continue;
        } else {
            $account = $accounts[$owner];
            if (!$account) continue;

        }
        if (!in_array($group, $groups, true)) $groups[] = $group;
        foreach ($sources[$owner] as $device) {
            if (!slip_device_in_group($device, $group)) continue;
            $copy = slip_clean_device($device, false);
            if (!$copy) continue;
            unset($copy['groups']);
            $copy['group'] = $group;
            // One workstation may be shared through several source accounts.
            $key = $copy['id'] . ':' . $group;
            if (isset($seen[$key])) continue;
            $seen[$key] = true;
            $copy['added_by'] = $owner === '' ? 'Station' : $owner;
            $devices[] = $copy;
        }
    }
    natcasesort($groups);
    return ['devices' => $devices, 'groups' => array_values($groups)];
}

/** Signed inventory from private workstations; only known report fields are retained. */
function slip_clean_inventory($inventory): array
{
    if (!is_object($inventory)) throw new InvalidArgumentException('missing inventory');
    $out = [];
    foreach (['computer_name' => 64, 'model' => 128, 'serial_number' => 128, 'motherboard' => 128, 'motherboard_serial' => 128, 'os_version' => 128, 'architecture' => 32, 'processor' => 128] as $key => $limit) {
        $value = $inventory->$key ?? null;
        if ($value !== null && !is_string($value)) throw new InvalidArgumentException('inventory fields must be text');
        $out[$key] = $value === null ? null : slip_clip(trim(preg_replace('/[\x00-\x1F\x7F]/u', ' ', $value)), $limit);
    }
    $memory = $inventory->memory_bytes ?? 0;
    if (!is_int($memory) || $memory < 0) throw new InvalidArgumentException('invalid memory size');
    $out['memory_bytes'] = $memory;
    $out['reported_at'] = time();
    if (isset($inventory->report)) {
        $report = $inventory->report;
        if (!is_array($report) || count($report) > 64 || strlen(json_encode($report)) > 1048576) {
            throw new InvalidArgumentException('system report is too large or invalid');
        }
        $out['report'] = [];
        $rows = 0;
        foreach ($report as $section) {
            if (!is_object($section) || !is_string($section->title ?? null) || strlen($section->title) > 256 || !is_array($section->rows ?? null)) {
                throw new InvalidArgumentException('invalid system report section');
            }
            $clean = ['title' => $section->title, 'rows' => []];
            foreach ($section->rows as $row) {
                if (++$rows > 8192 || !is_array($row) || count($row) !== 2 || !is_string($row[0]) || !is_string($row[1]) || strlen($row[0]) > 1024 || strlen($row[1]) > 8192) {
                    throw new InvalidArgumentException('invalid system report row');
                }
                $clean['rows'][] = [$row[0], $row[1]];
            }
            $out['report'][] = $clean;
        }
        $out['report_at'] = time();
    }
    return $out;
}

function slip_inventory_save(string $endpoint, array $inventory): void
{
    // A legacy client can refresh its summary without erasing a fuller report.
    if (!array_key_exists('report', $inventory)) {
        $previous = slip_device_inventory($endpoint);
        foreach (['report', 'report_at'] as $field) {
            if (isset($previous[$field])) $inventory[$field] = $previous[$field];
        }
    }
    slip_save_json(slip_acct_dir('inventory') . "/$endpoint.json", $inventory);
}

function slip_device_inventory(string $endpoint): array
{
    if (slip_access_key() === null || !preg_match('/^[0-9a-f]{64}$/', $endpoint)) return [];
    $d = json_decode((string)@file_get_contents(slip_acct_dir('inventory') . "/$endpoint.json"), true);
    return is_array($d) ? $d : [];
}

/** How the app draws its window, from the report's Graphics section (apps that report it). */
function slip_inventory_graphics(array $inventory): ?string
{
    foreach ($inventory['report'] ?? [] as $section) {
        if (($section['title'] ?? '') !== 'Graphics') continue;
        foreach ($section['rows'] ?? [] as $row) {
            if (($row[0] ?? '') === 'Slipstream window' && is_string($row[1] ?? null)) return $row[1];
        }
    }
    return null;
}

/** Days without contact after which a device counts as long unseen. */
const SLIP_STALE_DAYS = 30;

/**
 * What the device list filters on, and the fleet summary counts:
 * status (online, offline, or stale after SLIP_STALE_DAYS), OS family,
 * and flags for what may need attention: `outdated` (an older app than this
 * station serves), `graphics` (the app fell back from the graphics driver:
 * software rendering, the compact window, or a driver passed over),
 * `inventory` (private stations: no hardware report yet) and `ungrouped`.
 */
function slip_device_facts(array $device, array $inventory, array $groups, ?string $current, bool $private): array
{
    $seen = (int)($device['last_seen'] ?? 0);
    $status = $seen >= time() - SLIP_ONLINE_WINDOW ? 'online' : ($seen && $seen < time() - SLIP_STALE_DAYS * 86400 ? 'stale' : 'offline');
    $os = (string)($device['os'] ?? '');
    $family = 'Other';
    foreach (['Windows' => 'windows', 'macOS' => 'mac', 'Linux' => 'linux', 'Android' => 'android'] as $name => $needle) {
        if (stripos($os, $needle) !== false) { $family = $name; break; }
    }
    $graphics = slip_inventory_graphics($inventory);
    $version = (string)($device['app_version'] ?? '');
    $flags = [];
    if ($current !== null && preg_match('/^\d+(\.\d+)*/', $version, $m) && version_compare($m[0], $current, '<')) $flags[] = 'outdated';
    if ($graphics !== null && preg_match('/passed over|compact window|drawn on the processor/i', $graphics)) $flags[] = 'graphics';
    if ($private && !$inventory) $flags[] = 'inventory';
    if (!$groups) $flags[] = 'ungrouped';
    return ['status' => $status, 'os' => $family, 'flags' => $flags, 'graphics' => $graphics];
}

const SLIP_DEVICE_FLAGS = ['outdated' => 'Outdated app', 'graphics' => 'Graphics fallback', 'inventory' => 'Awaiting inventory', 'ungrouped' => 'Ungrouped'];

// ── Relay supervisor ───────────────────────────────────────────────────────
//
// The relay is the slipstream-server program in bin/, run as this site's
// own user on a private loopback port. Apache forwards /relay to it via the
// managed block in .htaccess. It is started on demand and restarted
// automatically whenever it isn't answering (e.g. after a reboot).

function slip_relay_binary(): ?string
{
    $arch = php_uname('m');
    $arch = ['amd64' => 'x86_64', 'arm64' => 'aarch64'][$arch] ?? $arch;
    $bin = realpath(SLIP_ROOT) . "/bin/slipstream-server-linux-$arch";
    return is_file($bin) ? $bin : null;
}

function slip_can_exec(): bool
{
    $disabled = array_map('trim', explode(',', (string)ini_get('disable_functions')));
    return function_exists('proc_open') && !in_array('proc_open', $disabled, true) && PHP_OS_FAMILY === 'Linux';
}

function slip_relay_running(): bool
{
    return slip_relay_probe() === 'ours';
}

/**
 * What answers on the relay's port: 'ours', 'none', or 'other'. Asked, not
 * just connected to: after a reboot another program (another site's, on
 * shared hosting) can take the port first, and the station then sent its
 * relay traffic, access key and all, to it.
 */
function slip_relay_probe(): string
{
    $port = (int)(slip_station()['relay_port'] ?? 0);
    if (!$port) {
        return 'none';
    }
    $s = @fsockopen('127.0.0.1', $port, $errno, $errstr, 0.3);
    if (!$s) {
        return 'none';
    }
    stream_set_timeout($s, 1);
    @fwrite($s, "GET / HTTP/1.0\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n");
    $answer = (string)@stream_get_contents($s, 8192);
    fclose($s);
    return str_contains($answer, 'Slipstream Remote server') ? 'ours' : 'other';
}

/** relay.log size at which it moves to relay.log.1 (the previous one goes). */
const SLIP_RELAY_LOG_MAX = 32 * 1024 * 1024;

/** Keeps relay.log bounded. The relay appends (O_APPEND), so truncating the
 * file in place is safe while it runs; its next line starts the new log. */
function slip_relay_log_rotate(): void
{
    $log = slip_data_dir() . '/relay.log';
    clearstatcache(true, $log);
    if ((@filesize($log) ?: 0) < SLIP_RELAY_LOG_MAX) return;
    $fh = @fopen($log, 'c');
    if (!$fh || !flock($fh, LOCK_EX | LOCK_NB)) return;
    clearstatcache(true, $log);
    if ((@filesize($log) ?: 0) >= SLIP_RELAY_LOG_MAX) {
        @copy($log, "$log.1");
        ftruncate($fh, 0);
    }
    flock($fh, LOCK_UN);
    fclose($fh);
}

/** Supervisor events contain fixed operational fields, never command lines or keys. */
function slip_relay_note(string $level, string $event, string $message, array $fields = []): void
{
    slip_relay_log_rotate();
    $line = gmdate('Y-m-d\TH:i:s\Z') . " $level slipstream_station: $message event=$event "
        . json_encode($fields, JSON_UNESCAPED_SLASHES) . "\n";
    @file_put_contents(slip_data_dir() . '/relay.log', $line, FILE_APPEND | LOCK_EX);
}

/** Starts the relay if it isn't running. Returns true if it's up. */
function slip_relay_ensure(bool $force = false, string $reason = 'automatic_recovery'): bool
{
    slip_relay_log_rotate();
    if (!$force && slip_relay_running()) {
        return true;
    }
    $bin = slip_relay_binary();
    // Someone else holds our port: move to a free one.
    if (slip_relay_probe() === 'other') {
        $taken = (int)(slip_station()['relay_port'] ?? 0);
        slip_station_save(['relay_port' => slip_pick_port()]);
        slip_write_htaccess(); // /relay goes to the new port
        slip_relay_note('WARN', 'relay_port_taken', 'Another program holds the relay port: moving the relay', [
            'listen_port' => $taken, 'new_port' => (int)slip_station()['relay_port'],
        ]);
    }
    $port = (int)(slip_station()['relay_port'] ?? 0);
    if (!$bin || !$port || !slip_can_exec()) {
        slip_relay_note('ERROR', 'relay_start_failed', 'Relay cannot start', [
            'reason' => !$bin ? 'binary_missing' : (!$port ? 'listen_port_unset' : 'process_execution_unavailable'),
            'requested_by' => $reason, 'listen_port' => $port,
        ]);
        return false;
    }
    $data = slip_data_dir();
    $lock = fopen("$data/relay.lock", 'c');
    if (!$lock || !flock($lock, LOCK_EX | LOCK_NB)) {
        return false; // someone else is starting it right now
    }
    try {
        if ($force) {
            slip_relay_note('INFO', 'relay_restart_requested', 'Relay restart requested', ['reason' => $reason, 'listen_port' => $port]);
            slip_relay_stop($reason);
            if (slip_relay_running()) return false;
        } elseif (slip_relay_running()) {
            return true;
        }
        slip_relay_note('INFO', 'relay_start_requested', 'Starting relay process', ['reason' => $reason, 'listen' => "127.0.0.1:$port"]);
        if (!is_executable($bin)) {
            @chmod($bin, 0755);
        }
        @mkdir("$data/relay", 0750, true);
        $args = [$bin, '--relay-only', '--listen', "127.0.0.1:$port", '--data-dir', "$data/relay"];
        if (is_executable('/usr/bin/setsid')) {
            array_unshift($args, '/usr/bin/setsid');   // own session: survives PHP worker recycling
        }
        $env = ['PATH' => '/usr/bin:/bin', 'RUST_LOG' => 'warn,slipstream_server=info,slipstream_relay=info,iroh_relay::server::client=info', 'NO_COLOR' => '1'];
        if ($key = slip_access_key()) {
            $env['SLIPSTREAM_ACCESS_KEY'] = $key;    // env, not argv: invisible to `ps`
            $env['SLIPSTREAM_STATION_DATA_DIR'] = $data; // device names only on private stations
        }
        $cfg = slip_config();
        $env['SLIPSTREAM_RELAY_BYTES_PER_SECOND'] = (string)max(0, (int)$cfg['relay_bytes_per_second']);
        $env['SLIPSTREAM_RELAY_MAX_CONNECTIONS'] = (string)max(0, (int)$cfg['relay_max_connections']);
        // Relays before 0.40 ignore these.
        $discovery = max(0, min(65535, (int)($cfg['discovery_port'] ?? 7842)));
        if ($discovery > 0) {
            $env['SLIPSTREAM_DISCOVERY_PORT'] = (string)$discovery;
        } else {
            $env['SLIPSTREAM_NO_DISCOVERY'] = '1';
        }
        $spec = [0 => ['file', '/dev/null', 'r'], 1 => ['file', "$data/relay.log", 'a'], 2 => ['file', "$data/relay.log", 'a']];
        $proc = @proc_open($args, $spec, $pipes, $data, $env);
        if (!is_resource($proc)) {
            slip_relay_note('ERROR', 'relay_start_failed', 'Operating system did not launch the relay', ['reason' => 'process_launch_failed', 'listen_port' => $port]);
            return false;
        }
        $status = proc_get_status($proc);
        @file_put_contents("$data/relay.pid", (string)$status['pid']);
        for ($i = 0; $i < 30; $i++) {
            usleep(100000);
            if (slip_relay_running()) {
                slip_relay_note('INFO', 'relay_started', 'Relay listener is ready', ['launch_pid' => $status['pid'], 'listen' => "127.0.0.1:$port", 'reason' => $reason]);
                return true;
            }
        }
        slip_relay_note('ERROR', 'relay_start_failed', 'Relay did not begin listening within 3 seconds', ['reason' => 'startup_timeout', 'launch_pid' => $status['pid'], 'listen_port' => $port]);
        return false;
    } finally {
        flock($lock, LOCK_UN);
        fclose($lock);
    }
}

/** Bounded, complete-line log tail, without terminal color/control codes. */
function slip_relay_log_tail(): string
{
    $stream = @fopen(slip_data_dir() . '/relay.log', 'rb');
    if (!$stream) return '';
    try {
        $size = (int)(fstat($stream)['size'] ?? 0);
        $offset = max(0, $size - 8192);
        if (fseek($stream, $offset) !== 0) return '';
        $text = (string)fread($stream, 8192);
        // Do not begin with a fragment such as the last word "exiting".
        if ($offset > 0) {
            $newline = strpos($text, "\n");
            $text = $newline === false ? '' : substr($text, $newline + 1);
        }
        return preg_replace('/\x1b\[[0-?]*[ -\/]*[@-~]/', '', $text) ?? '';
    } finally {
        fclose($stream);
    }
}

function slip_relay_stop(string $reason = 'admin_stop'): void
{
    if (!slip_relay_running()) {
        @unlink(slip_data_dir() . '/relay.pid');
        slip_relay_note('INFO', 'relay_already_stopped', 'Relay listener is already stopped', ['reason' => $reason]);
        return;
    }
    $pidFile = slip_data_dir() . '/relay.pid';
    $pid = (int)@file_get_contents($pidFile);
    if ($pid > 1 && function_exists('posix_kill')) {
        @posix_kill($pid, 15);
    } elseif ($pid > 1 && slip_can_exec()) {
        @proc_close(@proc_open(['kill', (string)$pid], [], $p));
    }
    // Give the listener time to close after signaling the launched process.
    for ($i = 0; $i < 20 && slip_relay_running(); $i++) {
        usleep(100000);
    }
    if (slip_relay_running()) {
        slip_relay_note('ERROR', 'relay_stop_failed', 'Relay is still listening after the stop request', ['reason' => $reason, 'launch_pid' => $pid]);
        return; // Keep its PID so a later stop attempt can still address it.
    }
    @unlink($pidFile);
    slip_relay_note('INFO', 'relay_stopped', 'Relay listener stopped', ['reason' => $reason, 'launch_pid' => $pid]);
}

/**
 * Keeps the managed block in the site's .htaccess in sync: it forwards the
 * relay URLs to the relay's port and protects the internal folders.
 */
function slip_write_htaccess(): bool
{
    $port = (int)(slip_station()['relay_port'] ?? 0);
    $path = realpath(SLIP_ROOT) . '/.htaccess';
    $block = "# BEGIN Slipstream (managed by the admin page — do not edit)\n"
        . "<IfModule mod_rewrite.c>\n"
        . "RewriteEngine On\n"
        // ws:// makes Apache (2.4.47+, mod_proxy_http) tunnel the WebSocket upgrade.
        . ($port ? "RewriteRule ^relay$ ws://127.0.0.1:$port/relay [P,L]\n"
            . "RewriteRule ^(ping|generate_204)$ http://127.0.0.1:$port/$1 [P,L]\n" : '')
        . "RewriteRule ^(lib|bin|clients|data)(/|$) - [F,L]\n"
        . "</IfModule>\n"
        . "# END Slipstream\n";
    $cur = (string)@file_get_contents($path);
    $new = preg_match('/# BEGIN Slipstream.*?# END Slipstream\n?/s', $cur)
        ? preg_replace('/# BEGIN Slipstream.*?# END Slipstream\n?/s', str_replace('$', '\$', $block), $cur)
        : $block . ($cur !== '' ? "\n" . $cur : '');
    if ($new === $cur) {
        return true;
    }
    return @file_put_contents($path, $new) !== false;
}

// ── Helpers ────────────────────────────────────────────────────────────────

/** Truncates to $max characters (works without the mbstring extension). */
function slip_clip($s, int $max): string
{
    $s = is_scalar($s) ? (string)$s : '';
    if (function_exists('mb_substr')) {
        return mb_substr($s, 0, $max);
    }
    preg_match('/^.{0,' . $max . '}/us', $s, $m);
    return $m[0] ?? '';
}

function slip_client_ip(): string
{
    return $_SERVER['REMOTE_ADDR'] ?? '0.0.0.0';
}

/** Per-IP by default; a verified device can use its own signed identity. */
function slip_rate_ok(string $kind, int $perMinute, ?string $identity = null, int $cost = 1): bool
{
    $dir = slip_data_dir() . '/rate';
    if (!is_dir($dir)) {
        @mkdir($dir, 0750, true);
    }
    $file = $dir . '/' . sha1($kind . '|' . ($identity ?? slip_client_ip()));
    $fh = @fopen($file, 'c+');
    if (!$fh) {
        // Can't count (a full disk, no inodes left): guesses at passwords
        // and codes aren't let through unlimited; everything else is.
        return !preg_match('/^(login|applogin|adminlogin|link|dlpass|badkey)/', $kind);
    }
    flock($fh, LOCK_EX);
    $parts = explode(' ', trim((string)stream_get_contents($fh)) ?: '0 0');
    $start = (int)($parts[0] ?? 0);
    $count = (int)($parts[1] ?? 0);
    if (time() - $start >= 60) {
        [$start, $count] = [time(), 0];
    }
    $count += max(1, $cost);
    ftruncate($fh, 0);
    rewind($fh);
    fwrite($fh, "$start $count");
    flock($fh, LOCK_UN);
    fclose($fh);
    // Old counters are swept once a minute at most: the folder holds one per
    // device and address, and a sweep now and then at random stat'ed them
    // all far too often on a big station.
    $swept = "$dir/.swept";
    if (time() - (int)@filemtime($swept) >= 60 && @touch($swept)) {
        foreach (glob("$dir/*") ?: [] as $f) {
            if (filemtime($f) < time() - 120) {
                @unlink($f);
            }
        }
    }
    return $count <= $perMinute;
}

function slip_scheme(): string
{
    if (!empty($_SERVER['HTTP_X_FORWARDED_PROTO'])) {
        return explode(',', $_SERVER['HTTP_X_FORWARDED_PROTO'])[0] === 'https' ? 'https' : 'http';
    }
    return (!empty($_SERVER['HTTPS']) && $_SERVER['HTTPS'] !== 'off') ? 'https' : 'http';
}

/**
 * Whether this request came over HTTPS for certain: TLS here, or a proxy on
 * this machine or its private network saying so (X-Forwarded-Proto from
 * anywhere else could be anyone's).
 */
function slip_https_verified(): bool
{
    if (!empty($_SERVER['HTTPS']) && $_SERVER['HTTPS'] !== 'off') {
        return true;
    }
    $proto = strtolower(trim(explode(',', (string)($_SERVER['HTTP_X_FORWARDED_PROTO'] ?? ''))[0]));
    $ip = (string)($_SERVER['REMOTE_ADDR'] ?? '');
    return $proto === 'https'
        && filter_var($ip, FILTER_VALIDATE_IP) !== false
        && filter_var($ip, FILTER_VALIDATE_IP, FILTER_FLAG_NO_PRIV_RANGE | FILTER_FLAG_NO_RES_RANGE) === false;
}

function slip_host(): string
{
    return preg_replace('/[^A-Za-z0-9.\-:\[\]]/', '', $_SERVER['HTTP_HOST'] ?? 'localhost');
}

/** The station's public root URL, e.g. https://relay.example.com/ */
function slip_base_url(): string
{
    // config.php can say outright (a proxy that serves HTTPS but doesn't
    // tell PHP so, which would hand apps an http:// address).
    $base = trim((string)(slip_config()['base_url'] ?? ''));
    if (preg_match('#^https?://[^/\s]+#i', $base)) {
        return rtrim($base, '/') . '/';
    }
    return slip_scheme() . '://' . slip_host() . '/';
}

/** What the apps should type/store as the server address. */
function slip_server_address(): string
{
    $url = slip_base_url();
    return str_starts_with($url, 'https://') ? rtrim(substr($url, 8), '/') : rtrim($url, '/');
}

/** Restarts the relay if it isn't running, checked at most once a minute. */
function slip_relay_check_now_and_then(): void
{
    $stamp = slip_data_dir() . '/relay-checked';
    $last = @filemtime($stamp);
    if ($last !== false && time() - $last < 60) {
        return;
    }
    @touch($stamp);
    if (function_exists('fastcgi_finish_request')) {
        fastcgi_finish_request();
    }
    slip_relay_ensure();
}

/**
 * The relay's address-discovery service (UDP), as the relay recorded it
 * when it started: ['port' => int, 'sha256' => hex], or null if it isn't
 * running (an older relay, the port couldn't be taken, or it's turned off).
 * Apps accept the service's certificate only by this SHA-256.
 */
function slip_discovery(): ?array
{
    $raw = @file_get_contents(slip_data_dir() . '/relay/discovery.json');
    $d = is_string($raw) ? json_decode($raw, true) : null;
    if (!is_array($d)) return null;
    $port = (int)($d['port'] ?? 0);
    $sha = (string)($d['sha256'] ?? '');
    if ($port < 1 || $port > 65535 || !preg_match('/^[0-9a-f]{64}$/', $sha)) return null;
    return ['port' => $port, 'sha256' => $sha];
}

/** Relays to advertise: ours (with the access key) if it's running. */
function slip_relays(): array
{
    if (!slip_relay_ensure()) {
        return [];
    }
    $url = slip_base_url();
    $key = slip_access_key();
    return [$key ? $url . '?token=' . $key : $url];
}

/** Checks a signed register/unregister request; returns the decoded payload. */
function slip_verify(array $req, string $op): object
{
    $payload = $req['payload'] ?? null;
    $sig = $req['sig'] ?? null;
    if (!is_string($payload) || !is_string($sig) || !preg_match('/^[0-9a-f]{128}$/', $sig)) {
        throw new InvalidArgumentException('missing payload or signature');
    }
    $p = json_decode($payload);
    if (!is_object($p) || !isset($p->endpoint, $p->time, $p->op) || !preg_match('/^[0-9a-f]{64}$/', (string)$p->endpoint)) {
        throw new InvalidArgumentException('bad payload');
    }
    if ($p->op !== $op) {
        throw new InvalidArgumentException('op mismatch');
    }
    if (!sodium_crypto_sign_verify_detached(hex2bin($sig), SLIP_SIGNING_CONTEXT . $payload, hex2bin($p->endpoint))) {
        throw new DomainException('signature does not match');
    }
    if (abs((int)$p->time - time()) > SLIP_MAX_SKEW) {
        throw new DomainException("request expired — check this computer's clock");
    }
    if (isset($p->addr) && (!is_object($p->addr) || ($p->addr->id ?? '') !== $p->endpoint)) {
        throw new DomainException('address belongs to a different key');
    }
    return $p;
}

/** Starts a PHP session, falling back to our data folder for storage if
 *  the host's session directory isn't usable. */
function slip_session_start(string $name): void
{
    $path = session_save_path();
    $dir = $path !== '' ? (strpos($path, ';') !== false ? substr($path, strrpos($path, ';') + 1) : $path) : sys_get_temp_dir();
    if (!is_dir($dir) || !is_writable($dir)) {
        $own = slip_data_dir() . '/sessions';
        if (!is_dir($own)) {
            @mkdir($own, 0700, true);
        }
        session_save_path($own);
    }
    session_name($name);
    session_set_cookie_params(['httponly' => true, 'samesite' => 'Lax', 'secure' => slip_scheme() === 'https']);
    session_start();
}

function h($s): string
{
    return htmlspecialchars((string)$s, ENT_QUOTES);
}

/** One filename for the HTTP attachment and the browser's download hint. */
function slip_download_name(string $os): string
{
    $org = preg_replace('/[\x00-\x1F<>:"\/\\\\|?*]+/u', ' ', (string)(slip_station()['org'] ?? ''));
    $org = trim(preg_replace('/\s+/u', ' ', $org), " .");
    $base = 'Slipstream Remote' . ($org !== '' && strcasecmp($org, 'Slipstream Remote') !== 0 ? " - $org" : '');
    return match ($os) {
        'windows' => "$base.exe",
        'macos' => "$base (macOS).zip",
        'android' => "$base.apk",
        default => $base,
    };
}

/** Client builds the station can hand out, keyed by platform. */
function slip_client_builds(): array
{
    $dir = realpath(SLIP_ROOT) . '/clients';
    $map = [
        'windows' => ['file' => 'slipstream-windows-x86_64.exe', 'label' => 'Windows', 'note' => 'Windows 7 SP1 to 11'],
        'macos' => ['file' => 'slipstream-macos.zip', 'label' => 'macOS', 'note' => 'macOS 12 or newer'],
        'linux' => ['file' => 'slipstream-linux-x86_64', 'label' => 'Linux', 'note' => '64-bit, X11 or Wayland'],
        'android' => ['file' => 'slipstream-android.apk', 'label' => 'Android', 'note' => 'Android 8 or newer'],
    ];
    $manifest = slip_client_manifest()['platforms'] ?? [];
    foreach ($map as $os => &$b) {
        $path = "$dir/{$b['file']}";
        $b['path'] = is_file($path) ? $path : null;
        $b['size'] = $b['path'] ? filesize($path) : 0;
        // Signed apps are served untouched (see download.php). An APK is
        // always signed.
        $b['signed'] = $os === 'android';
        foreach ($manifest as $entry) {
            if (($entry['file'] ?? '') === $b['file'] && !empty($entry['signed'])) {
                $b['signed'] = true;
            }
        }
    }
    return $map;
}

/*
 * Setup codes link an app to this station without changing the app (signed
 * apps must stay byte-for-byte as released). A code is derived from the
 * access key and the day, so there is nothing to store, every code lasts
 * SLIP_CODE_DAYS, and renewing the key cancels them all. See
 * crates/slipstream-core/src/provision.rs.
 */
const SLIP_CODE_ALPHABET = 'ABCDEFGHJKMNPQRSTUVWXYZ23456789';
const SLIP_CODE_DAYS = 30;

function slip_link_code(int $daysAgo = 0): string
{
    $day = intdiv(time(), 86400) - $daysAgo;
    $h = hash_hmac('sha256', "slipstream link $day", (string)(slip_station()['access_key'] ?? ''), true);
    $code = '';
    for ($i = 0; $i < 8; $i++) {
        $code .= SLIP_CODE_ALPHABET[ord($h[$i]) % strlen(SLIP_CODE_ALPHABET)];
    }
    return $code;
}

function slip_link_ok(string $code): bool
{
    $code = strtoupper((string)preg_replace('/[^A-Za-z0-9]/', '', $code));
    $ok = false;
    for ($d = 0; $d <= SLIP_CODE_DAYS; $d++) {
        $ok = hash_equals(slip_link_code($d), $code) || $ok;
    }
    return $ok && strlen($code) === 8;
}

/** "K7MQ2XPA" → "K7MQ-2XPA" */
function slip_code_display(string $code): string
{
    return substr($code, 0, 4) . '-' . substr($code, 4);
}

/** The download page's one-click link for the app. */
function slip_link_url(): string
{
    return 'slipstream://link?s=' . rawurlencode(slip_base_url()) . '&c=' . slip_link_code();
}

/** The update manifest written by scripts/build-station.sh, if any. */
function slip_client_manifest(): ?array
{
    $m = json_decode((string)@file_get_contents(realpath(SLIP_ROOT) . '/clients/manifest.json'), true);
    return is_array($m) && isset($m['version'], $m['build'], $m['platforms']) ? $m : null;
}

/** Station config embedded into downloaded clients. */
function slip_client_config(): array
{
    $s = slip_station();
    return array_filter([
        'server' => slip_server_address(),
        'key' => slip_access_key(),
        'org' => ($s['org'] ?? '') !== '' ? $s['org'] : null,
    ], fn($v) => $v !== null);
}

/** The trailer appended to executables (see crates/slipstream-core/src/provision.rs). */
function slip_trailer(): string
{
    $json = json_encode(slip_client_config(), JSON_UNESCAPED_SLASHES);
    return $json . pack('V', strlen($json)) . 'SLIPCFG1';
}

/**
 * The looks a station's pages can have. LCARS is station.css itself; each
 * other theme is assets/theme-<key>.css on top of it.
 */
const SLIP_THEMES = ['lcars' => 'LCARS', 'wasteland' => 'Wasteland'];
const SLIP_THEME_DEFAULT = 'lcars';

/** A known theme's key, or '' (which means "the default" wherever it's stored). */
function slip_theme_key($theme): string
{
    return is_string($theme) && isset(SLIP_THEMES[$theme]) ? $theme : '';
}

/**
 * The theme for a page: the signed-in technician's own choice, else the
 * station's, else LCARS.
 */
function slip_theme(?array $user = null): string
{
    return slip_theme_key($user['theme'] ?? null)
        ?: slip_theme_key(slip_station()['theme'] ?? null)
        ?: SLIP_THEME_DEFAULT;
}

/** A theme picker's options; `$inherit` labels the "no choice of my own" entry. */
function slip_theme_options(string $current, ?string $inherit = null): string
{
    $html = $inherit !== null ? '<option value=""' . ($current === '' ? ' selected' : '') . '>' . h($inherit) . '</option>' : '';
    foreach (SLIP_THEMES as $key => $name) {
        $html .= '<option value="' . h($key) . '"' . ($current === $key ? ' selected' : '') . '>' . h($name) . '</option>';
    }
    return $html;
}

/** Shared page chrome (the frame every theme draws its own way). */
function slip_page_start(string $title, string $root = '', string $bodyClass = '', ?array $user = null): void
{
    $org = slip_station()['org'] ?? '';
    $theme = slip_theme($user);
    echo '<!doctype html><html lang="en" data-theme="' . h($theme) . '"><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">';
    $cssVersion = (string)(@filemtime(SLIP_ROOT . '/assets/station.css') ?: 0);
    echo '<title>' . h($title) . '</title><link rel="stylesheet" href="' . h($root) . 'assets/station.css?v=' . h($cssVersion) . '">';
    if ($theme !== SLIP_THEME_DEFAULT) {
        $themeVersion = (string)(@filemtime(SLIP_ROOT . "/assets/theme-$theme.css") ?: 0);
        echo '<link rel="stylesheet" href="' . h($root) . 'assets/theme-' . h($theme) . '.css?v=' . h($themeVersion) . '">';
    }
    echo '<link rel="icon" type="image/svg+xml" href="' . h($root) . 'assets/logo.svg">';
    echo '<body class="' . h($bodyClass) . '"><div class="frame"><header><div class="elbow"></div><div class="seg s1"></div><div class="seg s2"></div>'
        . '<img class="logo" src="' . h($root) . 'assets/logo.svg" alt=""><h1>' . h($org !== '' ? $org : 'Slipstream Remote') . '</h1></header>';
    echo '<main>';
}

function slip_page_end(): void
{
    echo '</main><footer><div class="elbow"></div><div class="seg"></div><span>Powered by Slipstream Remote · open source</span></footer></div></body></html>';
}

require_once __DIR__ . '/groups.php';
require_once __DIR__ . '/relay-history.php';
require_once __DIR__ . '/update.php';

/**
 * Plain HTTP would expose the admin sign-in, the download password and the
 * apps' access key. Once this station has been reached over HTTPS under a
 * name, HTTP requests for that name go to HTTPS instead. A station without
 * HTTPS keeps working over HTTP until it has it. Browsers can still click
 * past a certificate warning. HSTS (browsers then refuse plain HTTP, and
 * refuse to let anyone past a certificate error) only with 'hsts' => true,
 * for stations with a proper certificate. Set 'force_https' => false for a
 * station behind a proxy that talks plain HTTP to it without saying so
 * (X-Forwarded-Proto).
 */
function slip_enforce_https(): void
{
    if (PHP_SAPI === 'cli' || (slip_config()['force_https'] ?? true) === false) {
        return;
    }
    $name = strtolower(preg_replace('/:\d+$/', '', slip_host()));
    $file = slip_data_dir() . '/https-hosts.json';
    $hosts = is_file($file) ? (json_decode((string)@file_get_contents($file), true) ?: []) : [];
    if (slip_scheme() === 'https') {
        // Remember the name only for HTTPS that really reached us: anyone can
        // send X-Forwarded-Proto, and one forged request turned plain HTTP
        // away for good on a station without HTTPS. Most recent first, so
        // made-up Host names can't fill the list and keep the real one out.
        if (slip_https_verified() && ($hosts[0] ?? null) !== $name) {
            $hosts = array_slice(array_values(array_merge([$name], array_diff($hosts, [$name]))), 0, 20);
            @file_put_contents($file, json_encode($hosts), LOCK_EX);
        }
        if ((slip_config()['hsts'] ?? false) === true) {
            header('Strict-Transport-Security: max-age=31536000');
        }
        return;
    }
    if (!in_array($name, $hosts, true)) {
        return;
    }
    // 308 keeps an app's POST (and its body) as it is; browsers get 301.
    $method = $_SERVER['REQUEST_METHOD'] ?? 'GET';
    header('Location: https://' . $name . ($_SERVER['REQUEST_URI'] ?? '/'), true, in_array($method, ['GET', 'HEAD'], true) ? 301 : 308);
    header('Cache-Control: no-store');
    exit;
}

slip_enforce_https();
