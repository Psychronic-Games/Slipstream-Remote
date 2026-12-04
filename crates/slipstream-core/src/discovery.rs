//! Public-address discovery through a station's relay.
//!
//! Two devices behind routers can only connect directly if each knows the
//! address and port its router gives it on the internet. iroh learns that
//! from a small QUIC service beside the relay (UDP, port 7842 by default),
//! which answers with the address a packet came from. Without it devices
//! only know their local addresses, and every link between two networks
//! goes through the relay.
//!
//! A station's relay runs behind the web server and has no access to the
//! site's certificate, so the service uses a certificate of its own. The
//! station's directory names it (port and SHA-256) in its `hello` reply,
//! which arrives over verified HTTPS; relay connections to that same host
//! then accept exactly that certificate (see `clock::relay_verifier`).

use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// A station's address-discovery service, as its directory announces it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Discovery {
    /// UDP port on the station's host.
    pub port: u16,
    /// SHA-256 of the service's certificate (DER), in hex.
    pub sha256: String,
}

struct Known {
    host: String,
    /// The port of the station's web address (443 as a rule): a host can
    /// carry more than one station.
    web_port: u16,
    port: u16,
    sha256: [u8; 32],
}

static KNOWN: Mutex<Vec<Known>> = Mutex::new(Vec::new());

fn parse_hex(text: &str) -> Option<[u8; 32]> {
    let text = text.as_bytes();
    if text.len() != 64 {
        return None;
    }
    let mut out = [0u8; 32];
    for (byte, pair) in out.iter_mut().zip(text.chunks(2)) {
        *byte = u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?;
    }
    Some(out)
}

/// Remembers what the directory at `host` (web port `web_port`) said about
/// its own discovery service (`None`: it has none). Returns true if that
/// changed.
pub fn learn(host: &str, web_port: u16, discovery: Option<&Discovery>) -> bool {
    let host = host.to_ascii_lowercase();
    let new = discovery.and_then(|d| Some((d.port, parse_hex(&d.sha256)?))).filter(|(port, _)| *port != 0);
    let mut known = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    let old = known.iter().position(|k| k.host == host && k.web_port == web_port);
    let same = match (old, &new) {
        (Some(i), Some((port, sha256))) => known[i].port == *port && known[i].sha256 == *sha256,
        (None, None) => true,
        _ => false,
    };
    if same {
        return false;
    }
    if let Some(i) = old {
        known.remove(i);
    }
    if let Some((port, sha256)) = new {
        known.push(Known { host, web_port, port, sha256 });
        // Stations signed in to over the app's life: bounded all the same.
        if known.len() > 64 {
            known.remove(0);
        }
    }
    true
}

/// The discovery port announced by the station at `host` and `web_port`.
pub fn port_for(host: &str, web_port: u16) -> Option<u16> {
    let host = host.to_ascii_lowercase();
    let known = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    known.iter().find(|k| k.host == host && k.web_port == web_port).map(|k| k.port)
}

/// Is `certificate` (DER) the one `host` announced for its discovery service?
pub fn is_pinned(host: &str, certificate: &[u8]) -> bool {
    let host = host.to_ascii_lowercase();
    let digest: [u8; 32] = Sha256::digest(certificate).into();
    KNOWN.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|k| k.host == host && k.sha256 == digest)
}

/// SHA-256 of a certificate, as `Discovery::sha256` carries it.
pub fn fingerprint(certificate: &[u8]) -> String {
    Sha256::digest(certificate).iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_host_pins_only_its_own_certificate() {
        let cert = b"certificate one";
        let d = Discovery { port: 7842, sha256: fingerprint(cert) };
        assert!(learn("Station.Example", 443, Some(&d)));
        assert!(!learn("station.example", 443, Some(&d)), "unchanged");
        assert_eq!(port_for("STATION.example", 443), Some(7842));
        assert_eq!(port_for("station.example", 8443), None, "another station on that host");
        assert!(is_pinned("station.example", cert));
        assert!(!is_pinned("station.example", b"another certificate"));
        assert!(!is_pinned("other.example", cert), "pins don't carry to other hosts");
        let moved = Discovery { port: 7843, sha256: fingerprint(b"certificate two") };
        assert!(learn("station.example", 443, Some(&moved)));
        assert!(!is_pinned("station.example", cert), "the old certificate is dropped");
        assert_eq!(port_for("station.example", 443), Some(7843));
        assert!(learn("station.example", 443, None));
        assert_eq!(port_for("station.example", 443), None);
        assert!(!is_pinned("station.example", b"certificate two"));
    }

    #[test]
    fn bad_announcements_are_ignored() {
        assert!(!learn("bad.example", 443, Some(&Discovery { port: 7842, sha256: "abc".into() })));
        assert!(!learn("bad.example", 443, Some(&Discovery { port: 0, sha256: fingerprint(b"x") })));
        assert_eq!(port_for("bad.example", 443), None);
    }
}
