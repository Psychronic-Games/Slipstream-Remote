//! The address-discovery service beside the relay (QUIC, UDP).
//!
//! It tells a device the public address and port its packets arrive from,
//! which two devices behind routers need before they can connect directly
//! (see `slipstream_core::discovery`). It runs with a certificate made
//! here and kept in the data folder; the directory announces its SHA-256,
//! and apps accept only that one.

use std::{
    net::{Ipv4Addr, Ipv6Addr, SocketAddr, UdpSocket},
    path::Path,
    sync::Arc,
};

use anyhow::{Context, Result, bail};
use iroh_relay::server::QuicConfig;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use slipstream_core::discovery::Discovery;

/// The port apps try before a station has told them another.
pub const DEFAULT_PORT: u16 = 7842;
/// How many ports above the asked-for one to try when it's taken (a second
/// station on the same machine).
const PORT_TRIES: u16 = 8;

const CERT_FILE: &str = "discovery.cert";
const KEY_FILE: &str = "discovery.key";
/// What the PHP station reads to announce the service.
pub const STATE_FILE: &str = "discovery.json";

/// The certificate and key, made on first use and kept: apps remember the
/// certificate between their checks with the directory.
fn identity(data_dir: &Path) -> Result<(CertificateDer<'static>, PrivateKeyDer<'static>)> {
    let (cert_path, key_path) = (data_dir.join(CERT_FILE), data_dir.join(KEY_FILE));
    if let (Ok(cert), Ok(key)) = (std::fs::read(&cert_path), std::fs::read(&key_path))
        && !cert.is_empty()
        && !key.is_empty()
    {
        return Ok((cert.into(), PrivatePkcs8KeyDer::from(key).into()));
    }
    let made = rcgen::generate_simple_self_signed(vec!["slipstream-discovery".to_string()])
        .context("making the discovery certificate")?;
    let cert = made.cert.der().to_vec();
    let key = made.signing_key.serialize_der();
    write_private(&key_path, &key)?;
    std::fs::write(&cert_path, &cert).with_context(|| format!("writing {}", cert_path.display()))?;
    Ok((cert.into(), PrivatePkcs8KeyDer::from(key).into()))
}

fn write_private(path: &Path, bytes: &[u8]) -> Result<()> {
    use std::io::Write;
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path).and_then(|mut file| file.write_all(bytes)).with_context(|| format!("writing {}", path.display()))
}

/// A free UDP address for the service: every address of the machine, IPv6
/// and IPv4 on one socket where the system allows it. `port` 0 takes any
/// free port; otherwise the next few are tried when it's taken.
fn free_address(port: u16) -> Result<SocketAddr> {
    let tries = if port == 0 { 1 } else { PORT_TRIES };
    let mut last = None;
    for port in (0..tries).filter_map(|n| port.checked_add(n)) {
        for ip in [Ipv6Addr::UNSPECIFIED.into(), Ipv4Addr::UNSPECIFIED.into()] {
            // Bound and let go: the service binds it again at once.
            match UdpSocket::bind(SocketAddr::new(ip, port)).and_then(|socket| socket.local_addr()) {
                Ok(addr) => return Ok(addr),
                Err(error) => last = Some(error),
            }
        }
    }
    bail!("no free UDP port from {port}: {}", last.map(|e| e.to_string()).unwrap_or_default())
}

/// The service's settings for the relay server, and what to announce once
/// it has started (with the port it really got).
pub fn prepare(data_dir: &Path, port: u16) -> Result<(QuicConfig, String)> {
    let (cert, key) = identity(data_dir)?;
    let sha256 = slipstream_core::discovery::fingerprint(&cert);
    let tls = rustls::ServerConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .with_protocol_versions(&[&rustls::version::TLS13])?
        .with_no_client_auth()
        .with_single_cert(vec![cert], key)
        .context("discovery certificate")?;
    let mut config = QuicConfig::new(free_address(port)?);
    config.server_config = Some(tls);
    Ok((config, sha256))
}

/// Records the running service for the PHP station's directory.
pub fn announce(data_dir: &Path, discovery: Option<&Discovery>) {
    let path = data_dir.join(STATE_FILE);
    let result = match discovery {
        Some(d) => {
            // Whole or not at all: the directory reads it on every hello.
            let tmp = data_dir.join(format!("{STATE_FILE}.tmp"));
            std::fs::write(&tmp, serde_json::to_vec(d).unwrap_or_default()).and_then(|_| std::fs::rename(&tmp, &path))
        }
        None => match std::fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        },
    };
    if let Err(error) = result {
        tracing::warn!(event="discovery_state_write_failed", %error, "Could not record the address-discovery state");
    }
}
