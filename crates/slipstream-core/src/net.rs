//! iroh endpoint construction.

use std::sync::Arc;

use anyhow::Result;
use iroh::{Endpoint, RelayConfig, RelayMap, RelayMode, RelayUrl, SecretKey, endpoint::presets};
use iroh_relay::RelayQuicConfig;

use crate::{config::ServerSettings, proto::ALPN_REMOTE};

/// A relay, with its address-discovery service on the port its station
/// announced (see `discovery`), or the usual one until it has.
fn relay_config(url: &RelayUrl) -> RelayConfig {
    let port =
        url.host_str().zip(url.port_or_known_default()).and_then(|(host, web)| crate::discovery::port_for(host, web));
    RelayConfig::new(url.clone(), Some(port.map(RelayQuicConfig::new).unwrap_or_default()))
}

/// Station relays, with Slipstream's public relay as an optional backup.
pub fn relay_map(server: &ServerSettings) -> RelayMap {
    let map = RelayMap::empty();
    if server.public_relays_enabled() {
        let url = crate::config::PUBLIC_STATION_URL.parse::<RelayUrl>().expect("public relay URL");
        map.insert(url.clone(), Arc::new(relay_config(&url)));
    }
    for url in &server.relays {
        map.insert(url.clone(), Arc::new(relay_config(url)));
    }
    map
}

/// Binds the endpoint every Slipstream client uses, both to host and to view.
pub async fn bind_client(secret: SecretKey, server: &ServerSettings, accept_sessions: bool) -> Result<Endpoint> {
    let map = relay_map(server);
    let mode = if map.is_empty() { RelayMode::Disabled } else { RelayMode::Custom(map) };
    let alpns = if accept_sessions { vec![ALPN_REMOTE.to_vec(), crate::meeting::CALL_ALPN.to_vec()] } else { vec![] };
    // Relay TLS uses our clock-corrected verifier too (see `clock`).
    let ca = iroh::tls::CaTlsConfig::custom_server_cert_verifier(Arc::new(|provider| {
        crate::clock::relay_verifier(provider).map_err(std::io::Error::other)
    }));
    let mut builder =
        Endpoint::builder(presets::Minimal).secret_key(secret).alpns(alpns).relay_mode(mode).ca_tls_config(ca);
    // Some Android UDP stacks advertise segmentation offload but stall
    // when a connection first sends a batch. Use individual datagrams on
    // phones to avoid that first-keyframe fallback failure (iroh issue 4555).
    // Datagrams carry sound, which is useless late: queue a second or two at
    // most (the default megabyte held over a minute, played out in a rush
    // after a stall). A full queue drops the new packet, as it should.
    let mut transport = iroh::endpoint::QuicTransportConfig::builder().datagram_send_buffer_size(16 * 1024);
    if cfg!(target_os = "android") || std::env::var_os("SLIPSTREAM_DISABLE_GSO").is_some() {
        transport = transport.enable_segmentation_offload(false);
        tracing::info!("UDP segmentation offload disabled for compatibility");
    }
    builder = builder.transport_config(transport.build());
    // Troubleshooting aid: force every connection through the relay.
    if std::env::var_os("SLIPSTREAM_RELAY_ONLY").is_some() {
        tracing::warn!("SLIPSTREAM_RELAY_ONLY set: direct connections disabled");
        builder = builder.clear_ip_transports();
    }
    let endpoint = builder.bind().await?;
    Ok(endpoint)
}

/// Does this device know an address it can be reached at from the
/// internet? Behind a router that comes from a station's address discovery
/// (or a port mapping the router granted); without one, links to other
/// networks can only go through a relay.
pub fn public_address_known(endpoint: &Endpoint) -> bool {
    endpoint.addr().ip_addrs().any(|addr| is_public(addr.ip()))
}

fn is_public(ip: std::net::IpAddr) -> bool {
    match ip.to_canonical() {
        std::net::IpAddr::V4(ip) => {
            let [a, b, ..] = ip.octets();
            !(ip.is_private()
                || ip.is_loopback()
                || ip.is_link_local()
                || ip.is_unspecified()
                || ip.is_broadcast()
                || ip.is_multicast()
                // Carrier-grade NAT (100.64.0.0/10).
                || (a == 100 && (64..128).contains(&b)))
        }
        std::net::IpAddr::V6(ip) => {
            let first = ip.segments()[0];
            // Global unicast (2000::/3) only: not link-local or unique-local.
            first & 0xe000 == 0x2000
        }
    }
}

/// Removes the Slipstream public backup when a private station forbids it.
pub async fn remove_public_relays(endpoint: &Endpoint) {
    endpoint.remove_relay(&crate::config::PUBLIC_STATION_URL.parse().expect("public relay URL")).await;
}

/// Adds relays the directory server told us about at runtime. Called after
/// every `hello`, changed or not: that is also when a station's
/// address-discovery port and certificate become known, and setting a relay
/// up again makes iroh look for this device's public address again.
pub async fn add_relays(endpoint: &Endpoint, relays: &[RelayUrl]) {
    for url in relays {
        endpoint.insert_relay(url.clone(), Arc::new(relay_config(url))).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_internet_addresses_count_as_public() {
        for private in [
            "192.168.1.20",
            "10.0.0.4",
            "172.20.1.1",
            "127.0.0.1",
            "169.254.3.3",
            "100.72.0.9",
            "fe80::1",
            "fd00::1",
            "::1",
        ] {
            assert!(!is_public(private.parse().unwrap()), "{private}");
        }
        for public in ["203.0.113.9", "8.8.8.8", "100.128.0.1", "2001:db8::1", "::ffff:8.8.8.8"] {
            assert!(is_public(public.parse().unwrap()), "{public}");
        }
        assert!(!is_public("::ffff:192.168.1.1".parse().unwrap()));
    }

    #[test]
    fn default_backup_is_slipstream_and_public_identity_has_no_private_routes() {
        let private: RelayUrl = "https://private.example/?token=private-key".parse().unwrap();
        let settings = ServerSettings { relays: vec![private.clone()], ..Default::default() };
        let map = relay_map(&settings);
        assert_eq!(map.urls::<Vec<_>>().len(), 2);
        assert!(map.urls::<Vec<_>>().contains(&private));
        assert!(map.urls::<Vec<_>>().iter().any(|url| crate::config::is_public_station(url.as_str())));
        let public = relay_map(&ServerSettings::public_station());
        assert_eq!(public.urls::<Vec<_>>().len(), 1);
        assert!(crate::config::is_public_station(public.urls::<Vec<_>>()[0].as_str()));
        let secret = SecretKey::generate();
        assert_ne!(crate::config::public_identity(&secret).public(), secret.public());
        assert_eq!(crate::config::public_identity(&secret).public(), crate::config::public_identity(&secret).public());
    }
}
