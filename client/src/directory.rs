//! The rendezvous directory: who is listed, and how a row reads it.

use crate::protocol::rendezvous::DiscoverEntry;

pub(crate) const HOST_STALE_AFTER_SECS: u64 = 45;

/// The rendezvous drops a host at 60s, so a listed entry can already be gone;
/// saying *when* it last answered lets the reader judge that themselves.
pub(crate) fn freshness(idle_secs: u64) -> (String, bool) {
    match idle_secs {
        0..=25 => ("active now".to_string(), true),
        s if s < HOST_STALE_AFTER_SECS => (format!("active {s}s ago"), true),
        s if s < 3600 => (format!("quiet {}m", s / 60), false),
        s => (format!("quiet {}h", s / 3600), false),
    }
}

pub(crate) async fn discover(rendezvous: &str) -> Result<Vec<DiscoverEntry>, String> {
    let url = format!("{}/discover", http_base(rendezvous));
    reqwest::Client::new()
        .get(&url)
        .timeout(std::time::Duration::from_secs(5))
        .send()
        .await
        .map_err(|e| format!("fetch: {e}"))?
        .json::<Vec<DiscoverEntry>>()
        .await
        .map_err(|e| format!("decode: {e}"))
}

/// Every host is reached over encrypted QUIC; what differs is whether it
/// has an address of its own or only the relay to be introduced through.
pub(crate) fn direct(entry: &DiscoverEntry) -> bool {
    entry
        .transport_addrs
        .iter()
        .any(|a| a.parse::<std::net::SocketAddr>().is_ok())
}

/// Where a rendezvous's `/discover` and `/resolve` are asked.
pub(crate) fn http_base(url: &str) -> String {
    #[cfg(target_family = "wasm")]
    if crate::page::is_secure()
        && let Some(base) = tls_base(url)
    {
        return base;
    }
    if let Some(rest) = url.strip_prefix("wss://") {
        format!("https://{rest}")
    } else if let Some(rest) = url.strip_prefix("ws://") {
        format!("http://{rest}")
    } else {
        url.to_string()
    }
}

/// An `https://` page may not open the plain port, and invites and saved servers name it,
/// so the page asks the same host on 443, where a TLS proxy may answer for it.
#[cfg(any(test, target_family = "wasm"))]
fn tls_base(url: &str) -> Option<String> {
    let parts = crate::settings::split_rendezvous(url)?;
    let plain = parts.secure == Some(false)
        && parts
            .port
            .is_none_or(|port| port == crate::settings::RENDEZVOUS_PORT);
    let local = matches!(parts.host.as_str(), "localhost" | "127.0.0.1" | "[::1]");
    (plain && !local).then(|| format!("https://{}", parts.host))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_plain_rendezvous_elsewhere_moves_to_tls() {
        assert_eq!(
            tls_base("ws://rendezvous.example:7700").as_deref(),
            Some("https://rendezvous.example")
        );
        for kept in [
            "wss://rendezvous.example",
            "ws://rendezvous.example:8000",
            "ws://127.0.0.1:7700",
            "ws://localhost:7700",
            "ws://[::1]:7700",
        ] {
            assert_eq!(tls_base(kept), None, "{kept}");
        }
    }

    #[test]
    fn an_app_asks_the_address_it_was_given() {
        assert_eq!(http_base("ws://r.example:7700"), "http://r.example:7700");
        assert_eq!(http_base("wss://r.example"), "https://r.example");
    }
}
