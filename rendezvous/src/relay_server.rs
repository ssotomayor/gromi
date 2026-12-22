use std::net::SocketAddr;

use iroh_relay::server::{
    Access, AccessControl, ClientRateLimit, ClientRequest, ConnectionId, RelayConfig, Server,
    ServerConfig,
};
use std::{
    collections::HashSet,
    num::NonZeroU32,
    sync::{Arc, Mutex},
};

const RELAY_SEATS: usize = 512;
#[derive(Debug, Default)]
struct RelayAccess(Mutex<HashSet<ConnectionId>>);
impl AccessControl for RelayAccess {
    async fn on_connect(&self, request: &ClientRequest) -> Access {
        let mut active = self.0.lock().unwrap();
        if active.len() >= RELAY_SEATS {
            return Access::Deny {
                reason: Some("Relay full".into()),
            };
        }
        active.insert(request.connection_id());
        Access::Allow
    }
    fn on_disconnect(&self, _: iroh_base::EndpointId, id: ConnectionId) {
        self.0.lock().unwrap().remove(&id);
    }
}

fn relay_config(bind: SocketAddr) -> RelayConfig {
    let mut relay = RelayConfig::new(bind);
    let mut rate = ClientRateLimit::new(NonZeroU32::new(2 * 1024 * 1024).unwrap());
    rate.max_burst_bytes = NonZeroU32::new(4 * 1024 * 1024);
    relay.limits.client_rx = Some(rate);
    relay.key_cache_capacity = Some(RELAY_SEATS);
    relay.access = Arc::new(RelayAccess::default());
    relay
}

pub const DEFAULT_RELAY_PORT: u16 = 7701;

pub struct RelayHandle {
    pub url: String,
    _server: Server,
}

impl RelayHandle {
    pub fn http_addr(&self) -> Option<SocketAddr> {
        self._server.http_addr()
    }
}

pub async fn spawn(bind: SocketAddr, public_url: Option<String>) -> Option<RelayHandle> {
    let url = public_url?;

    let mut config = ServerConfig::default();
    config.relay = Some(relay_config(bind));

    match Server::spawn(config).await {
        Ok(server) => {
            tracing::info!(%url, %bind, "iroh relay listening — this rendezvous coordinates its own hole punching");
            Some(RelayHandle {
                url,
                _server: server,
            })
        }
        Err(e) => {
            tracing::error!(error = %e, "could not start the iroh relay — hole punching will be unavailable");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn a_relay_seat_returns_only_on_disconnect() {
        let access = RelayAccess::default();
        let key = iroh_base::SecretKey::from_bytes(&[7; 32]).public();
        let request = || {
            ClientRequest::new(
                key,
                Default::default(),
                axum::http::Request::new(()).into_parts().0,
            )
        };
        let first = request();
        assert_eq!(access.on_connect(&first).await, Access::Allow);
        for _ in 1..RELAY_SEATS {
            assert_eq!(access.on_connect(&request()).await, Access::Allow);
        }
        assert!(matches!(
            access.on_connect(&request()).await,
            Access::Deny { .. }
        ));
        access.on_disconnect(key, first.connection_id());
        assert_eq!(access.on_connect(&request()).await, Access::Allow);
    }
    #[test]
    fn bounded_relay_traffic() {
        let config = relay_config("127.0.0.1:0".parse().unwrap());
        let rate = config.limits.client_rx.unwrap();
        assert_eq!(rate.bytes_per_second.get(), 2097152);
        assert_eq!(rate.max_burst_bytes.unwrap().get(), 4194304);
        assert_eq!(config.key_cache_capacity, Some(RELAY_SEATS));
    }
    use iroh::endpoint::presets;
    use iroh::{Endpoint, EndpointAddr, RelayMap, RelayMode, TransportAddr};

    async fn endpoint(url: &str) -> Endpoint {
        let url: iroh::RelayUrl = url.parse().unwrap();
        Endpoint::builder(presets::Minimal)
            .alpns(vec![b"gromi-relay-test".to_vec()])
            .relay_mode(RelayMode::Custom(RelayMap::from_iter([url])))
            .clear_ip_transports()
            .bind()
            .await
            .unwrap()
    }

    async fn exchange(conn: &iroh::endpoint::Connection, payload: &[u8]) {
        let (mut send, mut recv) = conn.open_bi().await.unwrap();
        send.write_all(payload).await.unwrap();
        send.finish().unwrap();
        assert_eq!(recv.read_to_end(1024).await.unwrap(), payload);
    }

    #[tokio::test]
    async fn relay_only_streams_resume_after_the_relay_restarts() {
        tokio::time::timeout(std::time::Duration::from_secs(45), async {
            let relay = spawn(
                "127.0.0.1:0".parse().unwrap(),
                Some("http://localhost/".into()),
            )
            .await
            .unwrap();
            let bind = relay.http_addr().unwrap();
            let url = format!("http://{bind}/");
            let server = endpoint(&url).await;
            let client = endpoint(&url).await;
            server.online().await;
            client.online().await;
            let accept = server.clone();
            let echo = tokio::spawn(async move {
                let conn = accept.accept().await.unwrap().await.unwrap();
                for _ in 0..2 {
                    let (mut send, mut recv) = conn.accept_bi().await.unwrap();
                    let payload = recv.read_to_end(1024).await.unwrap();
                    send.write_all(&payload).await.unwrap();
                    send.finish().unwrap();
                }
                conn.closed().await;
            });
            let addr = EndpointAddr::new(server.id())
                .with_addrs([TransportAddr::Relay(url.parse().unwrap())]);
            let conn = client.connect(addr, b"gromi-relay-test").await.unwrap();
            exchange(&conn, b"before restart").await;
            assert!(
                conn.paths()
                    .iter()
                    .any(|path| path.is_selected() && path.is_relay())
            );

            relay._server.shutdown().await.unwrap();
            let restarted = spawn(bind, Some(url)).await.unwrap();
            exchange(&conn, b"after restart").await;
            conn.close(0_u32.into(), b"test finished");
            echo.await.unwrap();
            client.close().await;
            server.close().await;
            restarted._server.shutdown().await.unwrap();
        })
        .await
        .expect("relay restart did not recover within 45 seconds");
    }
}
