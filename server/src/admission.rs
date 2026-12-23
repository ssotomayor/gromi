//! Who a connection counts against (trap 4). One principal must not be able to
//! fill a cap alone, so every held connection is charged to where it came from:
//! the client's address, the proxy's client for proxied traffic, or the relaying
//! peer's iroh key for relayed QUIC, which has no address at all (trap 15).

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Origin {
    Ip(IpAddr),
    /// A relayed QUIC peer's endpoint id.
    Relayed(String),
}

impl Origin {
    /// An IPv6 host is handed a /64, so one address in it is not one machine.
    pub fn ip(ip: IpAddr) -> Self {
        let ip = match ip {
            IpAddr::V6(v6) => v6.to_ipv4_mapped().map_or(IpAddr::V6(v6), IpAddr::V4),
            v4 => v4,
        };
        match ip {
            IpAddr::V6(v6) => {
                let mut bits = v6.octets();
                bits[8..].fill(0);
                Origin::Ip(IpAddr::V6(bits.into()))
            }
            v4 => Origin::Ip(v4),
        }
    }
}

/// What the operator says about the transport, and the caps it is held to.
#[derive(Debug, Clone, Default)]
pub struct Admission {
    /// Peers whose `X-Forwarded-For` names the real client
    /// (`GROMI_TRUSTED_PROXIES`). Nobody's, by default.
    pub trusted_proxies: Vec<IpAddr>,
    /// Pages that may open a gateway socket, each as `page_origin` wrote it
    /// (`GROMI_WEB_ORIGINS`). None, by default: every page is refused.
    pub web_origins: Vec<String>,
    pub limits: Limits,
}

/// An origin as a browser sends it: scheme, host, and a port only when it is not the
/// scheme's own. Plain `http` is a page on this machine or nothing.
pub fn page_origin(raw: &str) -> Result<String, String> {
    let origin = raw.trim().to_ascii_lowercase();
    let refuse = |why: &str| Err(format!("'{raw}' is not a page origin: {why}"));
    let (scheme, rest) = match origin.split_once("://") {
        Some((scheme @ ("https" | "http"), rest)) => (scheme, rest),
        _ => return refuse("it must start with https://"),
    };
    let (host, port) = if let Some(v6) = rest.strip_prefix('[') {
        match v6.split_once(']') {
            Some((host, port)) if host.parse::<std::net::Ipv6Addr>().is_ok() => (host, port),
            _ => return refuse("the address in brackets is not IPv6"),
        }
    } else {
        rest.split_at(rest.find(':').unwrap_or(rest.len()))
    };
    let named = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '-');
    if host.is_empty() || !host.chars().all(|c| named(c) || c == ':') {
        return refuse("write scheme://host[:port] and nothing after it");
    }
    let numbered = |port: &str| {
        port.strip_prefix(':')
            .is_some_and(|p| p.parse::<u16>().is_ok())
    };
    if !(port.is_empty() || numbered(port)) {
        return refuse("the port is not a number");
    }
    let loopback = host == "localhost" || host.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback());
    if scheme == "http" && !loopback {
        return refuse("http is accepted only for this machine");
    }
    let own_port = if scheme == "https" { ":443" } else { ":80" };
    Ok(format!(
        "{scheme}://{}",
        rest.strip_suffix(own_port).unwrap_or(rest)
    ))
}

impl Admission {
    pub fn trusts(&self, peer: IpAddr) -> bool {
        self.trusted_proxies.contains(&peer)
    }

    /// Whether an `Origin` header names a page the operator let in. Exact, never a suffix.
    pub fn accepts_page(&self, origin: &str) -> bool {
        self.web_origins
            .iter()
            .any(|named| named.eq_ignore_ascii_case(origin))
    }

    /// The client behind `peer`: the right-most forwarded hop that is not itself
    /// a trusted proxy, and only when `peer` is one. Anyone else's header is a claim.
    pub fn client_ip(&self, peer: IpAddr, forwarded_for: Option<&str>) -> IpAddr {
        if !self.trusts(peer) {
            return peer;
        }
        forwarded_for
            .into_iter()
            .flat_map(|v| v.rsplit(','))
            .filter_map(|hop| hop.trim().parse::<IpAddr>().ok())
            .find(|hop| !self.trusts(*hop))
            .unwrap_or(peer)
    }
}

/// On a relayed QUIC connection's router, naming the peer for the gateway.
#[derive(Debug, Clone)]
pub struct RelayPeer(pub String);

/// The forwarded address counts only when `peer` is a trusted proxy.
pub fn origin_of(
    admission: &Admission,
    peer: Option<IpAddr>,
    forwarded_for: Option<&str>,
    relay: Option<&RelayPeer>,
) -> Option<Origin> {
    match (peer, relay) {
        (Some(ip), _) => Some(Origin::ip(admission.client_ip(ip, forwarded_for))),
        (None, Some(RelayPeer(id))) => Some(Origin::Relayed(id.clone())),
        (None, None) => None,
    }
}

/// Defaults are production's; tests lower them instead of saturating anything.
#[derive(Debug, Clone)]
pub struct Limits {
    pub sockets_per_origin: usize,
    /// Relayed QUIC peers together: fresh iroh keys are free, so their share is
    /// bounded as a whole as well as per key.
    pub relayed_sockets: usize,
    /// TCP connections that have not finished a request, per address and in all.
    pub pending_per_origin: usize,
    pub pending: usize,
    pub header_read: Duration,
    pub quic_connections_per_origin: usize,
    pub tunnels_per_key: usize,
    pub tunnels_per_origin: usize,
}

impl Default for Limits {
    fn default() -> Self {
        // One address can be a whole office or carrier NAT, so every per-origin
        // share is the socket share, not what one machine needs.
        let per_address = crate::state::MAX_CONNECTIONS_PER_IP as usize;
        Self {
            sockets_per_origin: per_address,
            relayed_sockets: crate::state::MAX_CONNECTIONS / 4,
            pending_per_origin: per_address,
            pending: 1024,
            header_read: Duration::from_secs(10),
            quic_connections_per_origin: per_address,
            // One person's call: the voice room and up to four screen-room
            // identities (trap 10), with room for a reconnect in flight.
            tunnels_per_key: 16,
            tunnels_per_origin: per_address,
        }
    }
}

/// Slots held per key and in all; a slot is given back when its guard drops,
/// so the count follows whatever task holds it.
#[derive(Debug)]
pub struct Budget<K> {
    per_key: usize,
    total: usize,
    held: Mutex<(usize, HashMap<K, usize>)>,
}

#[derive(Debug)]
pub struct Slot<K: std::hash::Hash + Eq> {
    budget: Arc<Budget<K>>,
    key: Option<K>,
}

impl<K: std::hash::Hash + Eq + Clone> Budget<K> {
    pub fn new(per_key: usize, total: usize) -> Arc<Self> {
        Arc::new(Self {
            per_key,
            total,
            held: Mutex::new((0, HashMap::new())),
        })
    }

    /// `None` charges the total only.
    pub fn take(self: &Arc<Self>, key: Option<K>) -> Option<Slot<K>> {
        let mut held = self.held.lock().unwrap_or_else(|e| e.into_inner());
        if held.0 >= self.total {
            return None;
        }
        if let Some(k) = &key {
            let n = held.1.entry(k.clone()).or_default();
            if *n >= self.per_key {
                return None;
            }
            *n += 1;
        }
        held.0 += 1;
        Some(Slot {
            budget: self.clone(),
            key,
        })
    }
}

impl<K: std::hash::Hash + Eq> Drop for Slot<K> {
    fn drop(&mut self) {
        let mut held = self.budget.held.lock().unwrap_or_else(|e| e.into_inner());
        held.0 = held.0.saturating_sub(1);
        if let Some(k) = &self.key
            && let Some(n) = held.1.get_mut(k)
        {
            *n = n.saturating_sub(1);
            if *n == 0 {
                held.1.remove(k);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_origin_is_written_as_a_browser_sends_it() {
        for (written, sent) in [
            ("https://app.example", "https://app.example"),
            (" HTTPS://App.Example:443 ", "https://app.example"),
            ("https://app.example:8443", "https://app.example:8443"),
            ("http://localhost:8080", "http://localhost:8080"),
            ("http://127.0.0.1:80", "http://127.0.0.1"),
            ("http://[::1]:8080", "http://[::1]:8080"),
        ] {
            assert_eq!(page_origin(written).as_deref(), Ok(sent), "{written}");
        }
        for refused in [
            "",
            "*",
            "https://*",
            "https://*.example",
            "app.example",
            "https://",
            "https://app.example/",
            "https://app.example/path",
            "https://user@app.example",
            "https://app.example:port",
            "http://app.example",
            "http://192.168.1.5:8080",
            "wss://app.example",
            "null",
        ] {
            assert!(page_origin(refused).is_err(), "{refused}");
        }
    }

    #[test]
    fn only_a_named_page_is_accepted_and_none_is_named_by_default() {
        assert!(!Admission::default().accepts_page("https://app.example"));
        let admission = Admission {
            web_origins: vec![page_origin("https://app.example").unwrap()],
            ..Default::default()
        };
        assert!(admission.accepts_page("https://app.example"));
        for stranger in [
            "https://evil.example",
            "https://app.example.evil.example",
            "https://sub.app.example",
            "http://app.example",
            "https://app.example:8443",
            "null",
            "",
        ] {
            assert!(!admission.accepts_page(stranger), "{stranger}");
        }
    }

    #[test]
    fn a_forwarded_address_counts_only_from_a_trusted_peer() {
        let proxy: IpAddr = "127.0.0.1".parse().unwrap();
        let admission = Admission {
            trusted_proxies: vec![proxy],
            ..Default::default()
        };
        let client: IpAddr = "198.51.100.4".parse().unwrap();
        let header = Some("203.0.113.9, 198.51.100.4");
        assert_eq!(
            admission.client_ip(proxy, header),
            client,
            "right-most untrusted hop"
        );
        let stranger: IpAddr = "192.0.2.1".parse().unwrap();
        assert_eq!(
            admission.client_ip(stranger, header),
            stranger,
            "nobody else's header"
        );
        assert_eq!(
            Admission::default().client_ip(proxy, header),
            proxy,
            "trusts nothing by default"
        );
        assert_eq!(admission.client_ip(proxy, Some("garbage")), proxy);
    }

    #[test]
    fn an_ipv6_host_is_one_origin_across_its_prefix() {
        let a = Origin::ip("2001:db8::1".parse().unwrap());
        let b = Origin::ip("2001:db8::ffff:2".parse().unwrap());
        assert_eq!(a, b);
        assert_ne!(a, Origin::ip("2001:db8:0:1::1".parse().unwrap()));
        assert_eq!(
            Origin::ip("::ffff:192.0.2.1".parse().unwrap()),
            Origin::ip("192.0.2.1".parse().unwrap())
        );
    }

    #[test]
    fn a_slot_comes_back_when_dropped() {
        let budget = Budget::new(2, 3);
        let a = budget.take(Some("a")).unwrap();
        let _a2 = budget.take(Some("a")).unwrap();
        assert!(budget.take(Some("a")).is_none(), "per key");
        let _b = budget.take(Some("b")).unwrap();
        assert!(budget.take(Some("c")).is_none(), "in all");
        drop(a);
        assert!(budget.take(Some("a")).is_some());
    }
}
