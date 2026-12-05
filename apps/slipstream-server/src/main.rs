//! slipstream-server: the ID directory and relay for Slipstream Remote, as
//! one self-contained binary on one HTTP port.
//!
//! * `POST /api/` — directory (same protocol as the PHP drop-in server)
//! * `/relay`, `/ping`, `/generate_204` — iroh relay for when two devices
//!   can't connect directly
//! * UDP 7842 — address discovery, so devices behind routers can connect
//!   directly (the one port that isn't HTTP: open it in the firewall)
//! * `GET /` — status page
//!
//! Run it directly, or behind Apache/Nginx/Caddy for HTTPS.

mod api;
mod db;
mod discovery;
mod relay;
mod relay_log;

use std::{
    collections::HashSet,
    io::IsTerminal,
    net::SocketAddr,
    path::PathBuf,
    sync::{Arc, Mutex},
};

use anyhow::{Context, Result};
use axum::{
    Router,
    extract::State,
    response::Html,
    routing::{any, get, post},
    serve::ListenerExt,
};
use clap::Parser;
use tracing::info;

#[derive(Debug, Parser)]
#[command(version, about = "Slipstream Remote ID directory and relay server")]
struct Cli {
    /// Where to keep the device database.
    #[arg(long, default_value = "./slipstream-data", env = "SLIPSTREAM_DATA")]
    data_dir: PathBuf,

    /// Address to listen on. Use 127.0.0.1:21117 behind a reverse proxy.
    #[arg(long, default_value = "[::]:8080", env = "SLIPSTREAM_LISTEN")]
    listen: SocketAddr,

    /// Public URL of this server (e.g. https://relay.example.com/). Used to
    /// advertise the relay; by default it's taken from each request's Host.
    #[arg(long, env = "SLIPSTREAM_PUBLIC_URL")]
    public_url: Option<String>,

    /// Directory only — don't run a relay (clients use public relays).
    #[arg(long)]
    no_relay: bool,

    /// Relay only — don't serve the directory API (e.g. next to the PHP directory).
    #[arg(long, conflicts_with = "no_relay")]
    relay_only: bool,

    /// Extra relay URLs to advertise to clients (other regions).
    #[arg(long)]
    advertise_relay: Vec<String>,

    /// Message shown on clients' Bridge page.
    #[arg(long, env = "SLIPSTREAM_MOTD")]
    motd: Option<String>,

    /// Make this a private station: clients must present this key to use
    /// the directory and the relay.
    #[arg(long, env = "SLIPSTREAM_ACCESS_KEY")]
    access_key: Option<String>,

    /// Organisation name shown in clients ("Acme IT Support").
    #[arg(long, env = "SLIPSTREAM_ORG_NAME")]
    org_name: Option<String>,

    /// Tell clients not to fall back to Slipstream Public.
    #[arg(long)]
    no_public_relays: bool,

    /// Protected PHP station data, for private relay device names in diagnostics.
    #[arg(long, env = "SLIPSTREAM_STATION_DATA_DIR")]
    station_data_dir: Option<PathBuf>,

    /// Maximum received bytes/second per relay connection (0: unlimited).
    #[arg(long, env = "SLIPSTREAM_RELAY_BYTES_PER_SECOND", default_value_t = 0)]
    relay_bytes_per_second: u32,

    /// Maximum simultaneous relay connections (0: unlimited).
    #[arg(long, env = "SLIPSTREAM_RELAY_MAX_CONNECTIONS", default_value_t = 0)]
    relay_max_connections: usize,

    /// UDP port of the address-discovery service, which lets devices behind
    /// routers connect directly, not through the relay. Open it in the
    /// firewall. If it's taken, the next few ports are tried.
    #[arg(long, env = "SLIPSTREAM_DISCOVERY_PORT", default_value_t = discovery::DEFAULT_PORT)]
    discovery_port: u16,

    /// Don't run the address-discovery service.
    #[arg(long, env = "SLIPSTREAM_NO_DISCOVERY")]
    no_discovery: bool,

    /// How this server's own page looks: lcars (the default) or wasteland
    /// (a green phosphor terminal), as on a station.
    #[arg(long, env = "SLIPSTREAM_THEME", value_enum, default_value_t = Theme::Lcars)]
    theme: Theme,
}

/// The looks of the server's own page (the station's themes).
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
enum Theme {
    Lcars,
    Wasteland,
}

impl Theme {
    /// Its name in `hello`, which apps follow unless they have their own.
    pub(crate) fn key(self) -> &'static str {
        match self {
            Theme::Lcars => "lcars",
            Theme::Wasteland => "wasteland",
        }
    }

    /// The page's stylesheet: no files to serve, so no web fonts.
    fn css(self) -> &'static str {
        match self {
            Theme::Lcars => {
                "body{background:#020308;color:#ffd6aa;font:18px/1.5 system-ui,sans-serif;margin:0;padding:24px}\
                 .bar{background:#ff9900;border-radius:28px 0 0 0;height:28px;margin-bottom:24px}\
                 h1{color:#ff9900;letter-spacing:.06em;text-transform:uppercase;margin:0 0 12px}\
                 .k{color:#cc99cc;text-transform:uppercase;font-size:14px;letter-spacing:.08em}\
                 .ok{color:#66ffaa}"
            }
            Theme::Wasteland => {
                "body{background:#030a05;color:#a6ffc8;font:17px/1.5 ui-monospace,'DejaVu Sans Mono',Consolas,monospace;\
                 margin:0;padding:24px}\
                 body::after{content:'';position:fixed;inset:0;pointer-events:none;background:\
                 repeating-linear-gradient(to bottom,rgba(0,0,0,.16) 0 1px,transparent 1px 3px),\
                 radial-gradient(ellipse at center,transparent 62%,rgba(0,0,0,.32) 100%)}\
                 .bar{background:#1aff7a;height:2px;margin-bottom:24px}\
                 h1{color:#1aff7a;font-weight:400;letter-spacing:.08em;text-transform:uppercase;margin:0 0 12px;\
                 text-shadow:0 0 6px rgba(26,255,122,.45)}h1::before{content:'> '}\
                 .k{color:#6be79c;text-transform:uppercase;font-size:14px;letter-spacing:.08em}\
                 .ok{color:#7dff5a}\
                 @media (prefers-contrast:more){body::after{display:none}h1{text-shadow:none}}"
            }
        }
    }
}

pub struct App {
    db: Arc<db::Db>,
    relay_log: Arc<relay_log::RelayLog>,
    relay_enabled: bool,
    relay_addr: Option<SocketAddr>,
    /// The address-discovery service, as `hello` announces it.
    discovery: Option<slipstream_core::discovery::Discovery>,
    public_url: Option<String>,
    extra_relays: Vec<String>,
    motd: Option<String>,
    access_key: Option<String>,
    org_name: Option<String>,
    public_relays: bool,
    theme: Theme,
    limits: api::RateLimiter,
    seen: Mutex<HashSet<String>>,
}

impl App {
    /// True the first time an endpoint registers in this process (for logs).
    fn seen_once(&self, endpoint: &str) -> bool {
        let mut seen = self.seen.lock().unwrap();
        // Only for logs: bounded, at the cost of logging some hosts again.
        if seen.len() >= 100_000 {
            seen.clear();
        }
        seen.insert(endpoint.to_string())
    }
}

/// When a station's PHP starts us, we inherit whatever the web server had
/// open (FastCGI pipes, listening sockets). Holding those would pin ports
/// and confuse the web server's process management, so close everything
/// beyond stdin/stdout/stderr before doing anything else.
#[cfg(target_os = "linux")]
fn close_inherited_fds() {
    let fds: Vec<i32> = std::fs::read_dir("/proc/self/fd")
        .map(|rd| rd.flatten().filter_map(|e| e.file_name().to_str()?.parse().ok()).collect())
        .unwrap_or_default();
    for fd in fds.into_iter().filter(|&fd| fd > 2) {
        // SAFETY: nothing in this process uses these yet (we haven't opened
        // anything); the read_dir handle itself is already closed.
        unsafe { libc::close(fd) };
    }
}

fn main() -> Result<()> {
    #[cfg(target_os = "linux")]
    close_inherited_fds();
    tokio::runtime::Builder::new_multi_thread().enable_all().build()?.block_on(run())
}

async fn run() -> Result<()> {
    let relay_log = Arc::new(relay_log::RelayLog::default());
    relay_log::init(relay_log.clone());
    slipstream_core::init_crypto();
    let cli = Cli::parse();
    let app = build(&cli, relay_log.clone()).await?;
    let router = router(app.clone(), cli.relay_only);

    // Relay traffic is small packets that must go at once: with Nagle's
    // algorithm each one waited for the last to be acknowledged, and delayed
    // acknowledgements made that up to 40 ms a hop (a relayed round trip
    // on one machine measured 37 ms instead of 1).
    let listener = tokio::net::TcpListener::bind(cli.listen)
        .await
        .with_context(|| format!("binding {}", cli.listen))?
        .tap_io(|tcp| {
            let _ = tcp.set_nodelay(true);
        });
    let (total, online) = app.db.counts()?;
    info!(event="server_started", version=slipstream_core::VERSION_STRING, process_id=std::process::id(), listen=%cli.listen, directory_enabled=!cli.relay_only, relay_enabled=app.relay_enabled, private=app.access_key.is_some(), relay_bytes_per_second=cli.relay_bytes_per_second, max_relay_connections=cli.relay_max_connections, "Slipstream server listening");
    if !cli.relay_only {
        info!(event = "directory_state", known_devices = total, online_devices = online, "Directory registry loaded");
    }
    let shown = cli.public_url.clone().unwrap_or_else(|| format!("http://{}/", cli.listen));
    if std::io::stdout().is_terminal() {
        println!();
        println!("  ╭─ SLIPSTREAM SERVER ONLINE ──────────────────────────────");
        println!("  │ Listening on {}", cli.listen);
        println!("  │ Directory: {}", if cli.relay_only { "off" } else { "on" });
        println!("  │ Relay:     {}", if app.relay_enabled { "on" } else { "off (public relays)" });
        match &app.discovery {
            Some(d) => println!("  │ Direct:    address discovery on UDP port {} (open it in the firewall)", d.port),
            None => println!("  │ Direct:    address discovery off (links between networks use the relay)"),
        }
        println!("  │ Access:    {}", if app.access_key.is_some() { "private (access key required)" } else { "open" });
        println!("  │");
        println!("  │ In each app: CONFIG → Server address → {shown}");
        println!("  ╰─────────────────────────────────────────────────────────");
        println!();
    }
    axum::serve(listener, router.into_make_service_with_connect_info::<SocketAddr>())
        .with_graceful_shutdown(async move {
            match shutdown_signal().await {
                Ok(signal) => info!(
                    event = "server_shutdown_requested",
                    signal,
                    active_relay_connections = relay_log.active_count(),
                    "Server shutdown requested"
                ),
                Err(error) => {
                    tracing::error!(event="server_signal_listener_failed", %error, "Shutdown signal listener failed")
                }
            }
        })
        .await?;
    info!(event = "server_stopped", process_id = std::process::id(), "Server listener stopped");
    Ok(())
}

async fn shutdown_signal() -> Result<&'static str> {
    #[cfg(unix)]
    {
        let mut terminate = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
        tokio::select! {
            result = tokio::signal::ctrl_c() => { result?; Ok("SIGINT") },
            _ = terminate.recv() => Ok("SIGTERM"),
        }
    }
    #[cfg(not(unix))]
    {
        tokio::signal::ctrl_c().await?;
        Ok("interrupt")
    }
}

async fn build(cli: &Cli, relay_log: Arc<relay_log::RelayLog>) -> Result<Arc<App>> {
    std::fs::create_dir_all(&cli.data_dir).context("creating data dir")?;
    let db = Arc::new(db::Db::open(&cli.data_dir.join("directory.sqlite3"))?);
    relay_log.configure(
        db.clone(),
        cli.station_data_dir.clone(),
        cli.access_key.as_ref().is_some_and(|k| !k.is_empty()),
    );
    let mut discovery = None;
    let relay_addr = if cli.no_relay {
        None
    } else {
        // Without the service the relay still works: every link between
        // two networks then goes through it.
        let service = if cli.no_discovery {
            None
        } else {
            discovery::prepare(&cli.data_dir, cli.discovery_port)
                .inspect_err(|error| tracing::warn!(event="discovery_unavailable", error=%format!("{error:#}"), "Address discovery is off: devices on different networks will use the relay"))
                .ok()
        };
        let (quic, sha256) = service.unzip();
        let (server, addr) = relay::spawn(
            cli.access_key.clone().filter(|k| !k.is_empty()),
            cli.relay_bytes_per_second,
            cli.relay_max_connections,
            relay_log.clone(),
            quic,
        )
        .await?;
        if let (Some(bound), Some(sha256)) = (server.quic_addr(), sha256) {
            if bound.port() != cli.discovery_port && cli.discovery_port != 0 {
                tracing::warn!(
                    event = "discovery_port_moved",
                    asked = cli.discovery_port,
                    port = bound.port(),
                    "The address-discovery port was taken: open this one in the firewall"
                );
            }
            info!(event="discovery_started", listen=%bound, "Address discovery listening (UDP)");
            discovery = Some(slipstream_core::discovery::Discovery { port: bound.port(), sha256 });
        }
        // Keep the relay alive for the life of the process.
        Box::leak(Box::new(server));
        Some(addr)
    };
    discovery::announce(&cli.data_dir, discovery.as_ref());
    Ok(Arc::new(App {
        db,
        relay_log,
        relay_enabled: relay_addr.is_some(),
        relay_addr,
        discovery,
        public_url: cli.public_url.clone().map(|u| if u.ends_with('/') { u } else { format!("{u}/") }),
        extra_relays: cli.advertise_relay.clone(),
        motd: cli.motd.clone(),
        access_key: cli.access_key.clone().filter(|k| !k.is_empty()),
        org_name: cli.org_name.clone(),
        public_relays: !cli.no_public_relays,
        theme: cli.theme,
        limits: Default::default(),
        seen: Mutex::new(HashSet::new()),
    }))
}

fn router(app: Arc<App>, relay_only: bool) -> Router {
    let mut r = Router::new()
        .route("/relay", any(relay::proxy))
        .route("/ping", any(relay::proxy))
        .route("/generate_204", any(relay::proxy))
        .route("/", get(status));
    if !relay_only {
        r = r.route("/api/", post(api::handle)).route("/api", post(api::handle));
    }
    r.with_state(app)
}

async fn status(State(app): State<Arc<App>>) -> Html<String> {
    // Anyone may load this page: the counts are worked out at most every
    // 10 s, not on every request (they lock the device database).
    static COUNTS: std::sync::Mutex<Option<(std::time::Instant, (i64, i64))>> = std::sync::Mutex::new(None);
    let (total, online) = {
        let mut cached = COUNTS.lock().unwrap_or_else(|e| e.into_inner());
        match *cached {
            Some((at, counts)) if at.elapsed() < std::time::Duration::from_secs(10) => counts,
            _ => {
                let counts = app.db.counts().unwrap_or_default();
                *cached = Some((std::time::Instant::now(), counts));
                counts
            }
        }
    };
    Html(format!(
        r#"<!doctype html><meta charset="utf-8"><meta name="viewport" content="width=device-width">
<title>Slipstream server</title>
<style>{}</style>
<div class="bar"></div><h1>Slipstream Remote server</h1>
<p class="ok">● ONLINE · v{}</p>
<p><span class="k">Devices known</span><br>{total}</p>
<p><span class="k">Online now</span><br>{online}</p>
<p><span class="k">Relay</span><br>{}</p>
<p>Enter this site's address in the Slipstream app under CONFIG → Server address.</p>"#,
        app.theme.css(),
        slipstream_core::APP_VERSION,
        if app.relay_enabled { "built-in relay active" } else { "public relays" }
    ))
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use iroh::{Endpoint, RelayMap, RelayMode, endpoint::presets};
    use slipstream_core::directory::{DeviceId, DeviceInfo, DirectoryClient, Lookup, PresenceStatus};

    use super::*;

    async fn start() -> (String, Arc<App>) {
        static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("slipstream-server-test-{}-{n}", std::process::id()));
        // Any free UDP port for address discovery, not the well-known one.
        let cli = Cli::parse_from(["slipstream-server", "--data-dir", dir.to_str().unwrap(), "--discovery-port", "0"]);
        let app = build(&cli, Arc::new(relay_log::RelayLog::default())).await.unwrap();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        let r = router(app.clone(), false);
        tokio::spawn(async move {
            axum::serve(listener, r.into_make_service_with_connect_info::<SocketAddr>()).await.unwrap();
        });
        (url, app)
    }

    /// Directory over HTTP: hello, signed register, lookup, unregister.
    #[tokio::test]
    async fn directory_roundtrip() {
        let (url, _app) = start().await;
        let mut dc = DirectoryClient::new(&url, None).unwrap();
        let hello = dc.hello().await.unwrap();
        assert_eq!(hello.relays.len(), 1, "relay should be advertised");
        let secret = iroh::SecretKey::generate();
        let addr = iroh::EndpointAddr::from_parts(secret.public(), []);
        let info = DeviceInfo { name: "test-host".into(), os: "Linux".into(), app_version: "0".into() };
        let id = dc.register(&secret, addr.clone(), info.clone()).await.unwrap();
        assert_eq!(dc.register(&secret, addr, info).await.unwrap(), id, "IDs are stable");
        let lamps = dc.presence(&[id, id]).await.unwrap().unwrap();
        assert_eq!(lamps.len(), 1);
        assert_eq!(lamps[0].status, PresenceStatus::Online);
        match dc.lookup(id).await.unwrap() {
            Lookup::Online { addr, info } => {
                assert_eq!(addr.id, secret.public());
                assert_eq!(info.name, "test-host");
            }
            other => panic!("expected online, got {other:?}"),
        }
        dc.unregister(&secret).await.unwrap();
        assert_eq!(dc.presence(&[id]).await.unwrap().unwrap()[0].status, PresenceStatus::Offline);
        assert!(matches!(dc.lookup(id).await.unwrap(), Lookup::Offline { .. }));
        assert!(matches!(dc.lookup(slipstream_core::directory::DeviceId(123456789)).await.unwrap(), Lookup::NotFound));
    }

    #[tokio::test]
    async fn fleet_status_and_device_heartbeats_do_not_block_connections() {
        let (url, _app) = start().await;
        let dc = DirectoryClient::new(&url, None).unwrap();
        // Crossing 500 requires multiple bounded batch requests. Duplicate
        // group memberships must not add duplicate checks or rows.
        let mut ids: Vec<_> = (100_000_000..100_001_101).map(DeviceId).collect();
        ids.extend_from_within(..100);
        let lamps = dc.presence(&ids).await.unwrap().unwrap();
        assert_eq!(lamps.len(), 1101);
        assert!(lamps.iter().all(|lamp| lamp.status == PresenceStatus::NotFound));
        // Consume the remainder of the background budget (three used above).
        for _ in 3..120 {
            dc.presence(&[DeviceId(123456789)]).await.unwrap().unwrap();
        }
        assert!(dc.presence(&[DeviceId(123456789)]).await.unwrap_err().to_string().contains("refresh limit"));
        assert!(matches!(dc.lookup(DeviceId(123456789)).await.unwrap(), Lookup::NotFound));
        let first = iroh::SecretKey::generate();
        for _ in 0..30 {
            dc.register(&first, first.public().into(), DeviceInfo::default()).await.unwrap();
        }
        assert!(
            dc.register(&first, first.public().into(), DeviceInfo::default())
                .await
                .unwrap_err()
                .to_string()
                .contains("heartbeats for this device")
        );
        let second = iroh::SecretKey::generate();
        let id = dc.register(&second, second.public().into(), DeviceInfo::default()).await.unwrap();
        assert!(matches!(dc.lookup(id).await.unwrap(), Lookup::Online { .. }));
    }

    /// An app that has said hello learns the address its packets come from
    /// (here 127.0.0.1) from the discovery service, through the certificate
    /// the directory announced; one that hasn't doesn't trust the service.
    #[tokio::test]
    async fn address_discovery_tells_a_device_its_address() {
        let (url, app) = start().await;
        let announced = app.discovery.clone().expect("discovery runs beside the relay");
        let relay_url: iroh::RelayUrl = url.parse().unwrap();
        let settings =
            slipstream_core::config::ServerSettings { relays: vec![relay_url.clone()], ..Default::default() };
        let sees_loopback = |endpoint: Endpoint| async move {
            tokio::time::timeout(Duration::from_secs(4), async {
                loop {
                    if endpoint.addr().ip_addrs().any(|a| a.ip().is_loopback()) {
                        break;
                    }
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
            })
            .await
            .is_ok()
        };
        let stranger = slipstream_core::net::bind_client(iroh::SecretKey::generate(), &settings, false).await.unwrap();
        assert!(!sees_loopback(stranger.clone()).await, "an unannounced certificate isn't trusted");
        let mut dc = DirectoryClient::new(&url, None).unwrap();
        let hello = dc.hello().await.unwrap();
        assert_eq!(hello.discovery, Some(announced));
        slipstream_core::net::add_relays(&stranger, &hello.relays).await;
        assert!(sees_loopback(stranger.clone()).await, "after hello the device learns its address");
        stranger.close().await;
        let fresh = slipstream_core::net::bind_client(iroh::SecretKey::generate(), &settings, false).await.unwrap();
        assert!(sees_loopback(fresh.clone()).await, "a new endpoint uses the announced port from the start");
        fresh.close().await;
    }

    /// Two endpoints that can only talk through our proxied relay.
    #[tokio::test]
    async fn relay_through_proxy() {
        let (url, app) = start().await;
        let capture = relay_log::tests::Capture::default();
        let _guard =
            tracing::subscriber::set_default(relay_log::tests::subscriber(app.relay_log.clone(), capture.clone()));
        let relay_url: iroh::RelayUrl = url.parse().unwrap();
        let ep = |alpn: bool| {
            let map = RelayMap::from_iter([relay_url.clone()]);
            let b = Endpoint::builder(presets::Minimal).relay_mode(RelayMode::Custom(map)).clear_ip_transports(); // relay only: no direct path possible
            let b = if alpn { b.alpns(vec![b"test".to_vec()]) } else { b };
            b.bind()
        };
        let a = ep(true).await.unwrap();
        let b = ep(false).await.unwrap();
        tokio::time::timeout(Duration::from_secs(10), a.online()).await.expect("a reached the relay");
        let addr = iroh::EndpointAddr::from_parts(a.id(), [iroh::TransportAddr::Relay(relay_url)]);
        let accept = tokio::spawn(async move {
            let conn = a.accept().await.unwrap().await.unwrap();
            let (mut s, mut r) = conn.accept_bi().await.unwrap();
            let msg = r.read_to_end(100).await.unwrap();
            s.write_all(&msg).await.unwrap();
            s.finish().unwrap();
            conn.closed().await;
            a.close().await;
        });
        let conn = tokio::time::timeout(Duration::from_secs(10), b.connect(addr, b"test")).await.unwrap().unwrap();
        let (mut s, mut r) = conn.open_bi().await.unwrap();
        s.write_all(b"hello via relay").await.unwrap();
        s.finish().unwrap();
        let echo = r.read_to_end(100).await.unwrap();
        assert_eq!(echo, b"hello via relay");
        conn.close(0u32.into(), b"done");
        let _ = tokio::time::timeout(Duration::from_secs(2), accept).await;
        b.close().await;
        tokio::time::timeout(Duration::from_secs(2), async {
            while app.relay_log.active_count() > 0 {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            while capture.text().matches("relay_client_disconnected").count() < 2 {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("both relay connections were logged and released");
        let text = capture.text();
        assert!(
            text.contains("relay_client_connected")
                && text.contains("client_stream_ended")
                && text.contains("bytes_from_client=")
        );
        assert!(!text.contains("actor errored Stream terminated, exiting"));
    }
}
