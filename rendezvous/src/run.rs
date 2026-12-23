use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use axum::Extension;
use axum::extract::{ConnectInfo, Request};
use axum::http::{HeaderMap, StatusCode};
use axum::middleware::Next;
use axum::response::IntoResponse;
use serde::{Deserialize, Serialize};

use crate::registry::{self, Registry};
use crate::{AppCtx, Config, relay_server, router, turn_relay};

/// One setting, three spellings: `--flag`, the variable beside it, and the key in a
/// config file's `[rendezvous]` table — in that order of precedence.
#[derive(Debug, Default, Clone, PartialEq, clap::Args, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Options {
    /// HTTP bind: /control, /discover, /resolve, /config, /voice-token, /voice-evict [default: 0.0.0.0:7700]
    #[arg(long, env = "GROMI_RENDEZVOUS_ADDR")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub addr: Option<SocketAddr>,
    /// A second bind for a TLS proxy only: each request's X-Forwarded-For names the client, so nothing else may reach it [default: none]
    #[arg(long, env = "GROMI_RENDEZVOUS_PROXY_ADDR")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub proxy_addr: Option<SocketAddr>,
    /// Persisted name reservations [default: ./rendezvous-data]
    #[arg(long, env = "GROMI_RENDEZVOUS_DATA_DIR")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data_dir: Option<PathBuf>,
    /// iroh relay bind, carrying ciphertext for hosts behind NAT [default: 0.0.0.0:7701]
    #[arg(long, env = "GROMI_RENDEZVOUS_RELAY_ADDR")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub relay_addr: Option<SocketAddr>,
    /// How clients reach that relay, e.g. http://rendezvous.example:7701; unset runs no relay
    #[arg(long, env = "GROMI_RENDEZVOUS_RELAY_URL")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub relay_url: Option<String>,
    /// Enables the TURN relay: what clients dial, e.g. turn:rendezvous.example:7702
    #[arg(long, env = "GROMI_RENDEZVOUS_TURN_URL")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub turn_url: Option<String>,
    /// UDP bind for the TURN control socket [default: 0.0.0.0:7702]
    #[arg(long, env = "GROMI_RENDEZVOUS_TURN_ADDR")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub turn_addr: Option<SocketAddr>,
    /// UDP range relayed media is allocated from, low-high [default: 7710-7809]
    #[arg(long, env = "GROMI_RENDEZVOUS_TURN_PORTS")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub turn_ports: Option<String>,
    /// Public IPv4 handed out in allocations [default: resolved from the TURN URL]
    #[arg(long, env = "GROMI_RENDEZVOUS_TURN_RELAY_IP")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub turn_relay_ip: Option<IpAddr>,
    /// HMAC secret behind TURN credentials [default: random per start]
    #[arg(long, env = "GROMI_RENDEZVOUS_TURN_SECRET", hide_env_values = true)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub turn_secret: Option<String>,
    /// Comma-separated host names (or URLs) hosts dial this rendezvous by; loopback and interface addresses are always included
    #[arg(long, env = "GROMI_RENDEZVOUS_PUBLIC_HOSTS")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub public_hosts: Option<String>,
    /// Shared SFU for hosts nobody can reach and that have no relay
    #[arg(long, env = "LIVEKIT_URL")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub livekit_url: Option<String>,
    #[arg(long, env = "LIVEKIT_API_KEY")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub livekit_api_key: Option<String>,
    #[arg(long, env = "LIVEKIT_API_SECRET", hide_env_values = true)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub livekit_api_secret: Option<String>,
}

impl Options {
    /// `self` wins; `file` fills only what `self` leaves unset.
    pub fn or(self, file: Options) -> Options {
        Options {
            addr: self.addr.or(file.addr),
            proxy_addr: self.proxy_addr.or(file.proxy_addr),
            data_dir: self.data_dir.or(file.data_dir),
            relay_addr: self.relay_addr.or(file.relay_addr),
            relay_url: self.relay_url.or(file.relay_url),
            turn_url: self.turn_url.or(file.turn_url),
            turn_addr: self.turn_addr.or(file.turn_addr),
            turn_ports: self.turn_ports.or(file.turn_ports),
            turn_relay_ip: self.turn_relay_ip.or(file.turn_relay_ip),
            turn_secret: self.turn_secret.or(file.turn_secret),
            public_hosts: self.public_hosts.or(file.public_hosts),
            livekit_url: self.livekit_url.or(file.livekit_url),
            livekit_api_key: self.livekit_api_key.or(file.livekit_api_key),
            livekit_api_secret: self.livekit_api_secret.or(file.livekit_api_secret),
        }
    }

    /// The `[rendezvous]` table of a config file; other tables are another role's.
    pub fn from_file(path: &Path) -> Result<Options, String> {
        #[derive(Deserialize)]
        struct File {
            #[serde(default)]
            rendezvous: Options,
        }
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        toml::from_str::<File>(&text)
            .map(|f| f.rendezvous)
            .map_err(|e| format!("{}: {e}", path.display()))
    }
}

/// Unset and empty read the same, so a compose file may pass `${VAR:-}`.
fn set(value: Option<String>) -> Option<String> {
    value
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

pub async fn run(opts: Options) -> Result<(), String> {
    // 7700, not 7000: macOS reserves 7000 for AirPlay Receiver.
    let addr = opts.addr.unwrap_or(([0, 0, 0, 0], 7700).into());
    let relay_url = set(opts.relay_url);
    let relay_bind = opts
        .relay_addr
        .unwrap_or(([0, 0, 0, 0], relay_server::DEFAULT_RELAY_PORT).into());
    let _relay = relay_server::spawn(relay_bind, relay_url.clone()).await;

    let (turn, _turn_server) = match set(opts.turn_url) {
        Some(url) => {
            let bind = opts
                .turn_addr
                .unwrap_or(([0, 0, 0, 0], turn_relay::DEFAULT_PORT).into());
            let relay_ip = match opts.turn_relay_ip {
                Some(ip) => ip,
                None => turn_relay::resolve_relay_ip(&url).await.map_err(|e| {
                    format!("the TURN URL must name this machine's public address: {e}")
                })?,
            };
            // Credentials are minted per registration and renewed over the control
            // stream, so a secret that changes with the process costs nothing.
            let secret =
                set(opts.turn_secret).unwrap_or_else(|| hex::encode(rand::random::<[u8; 32]>()));
            let ports = match set(opts.turn_ports) {
                Some(spec) => turn_relay::parse_ports(&spec)?,
                None => turn_relay::DEFAULT_PORTS,
            };
            let issuer = turn_relay::Issuer::new(vec![url], secret);
            match turn_relay::spawn(bind, relay_ip, ports, &issuer).await {
                Ok(server) => (Some(issuer), Some(server)),
                Err(e) => {
                    tracing::error!(%e, "turn relay not started; hosts behind NAT fall back to the shared SFU");
                    (None, None)
                }
            }
        }
        None => (None, None),
    };

    let mut audiences = crate::local_audiences();
    for host in set(opts.public_hosts).iter().flat_map(|l| l.split(',')) {
        let host = host.trim();
        let parsed = if host.contains("://") {
            gromi_protocol::rendezvous::rendezvous_audience(host)
        } else {
            gromi_protocol::rendezvous::rendezvous_audience(&format!("ws://{host}"))
        };
        match parsed {
            Some(a) => {
                audiences.insert(a);
            }
            None if host.is_empty() => {}
            None => return Err(format!("not a host name: {host}")),
        }
    }

    let config = Config {
        relay_url,
        audiences,
        livekit_url: set(opts.livekit_url),
        livekit_api_key: set(opts.livekit_api_key),
        livekit_api_secret: set(opts.livekit_api_secret),
        turn,
        ..Config::default()
    };
    tracing::info!(
        ?config.relay_url,
        ?config.livekit_url,
        shared_credentials = config.livekit_api_secret.is_some(),
        turn = config.turn.as_ref().map(|t| t.urls().to_vec()).unwrap_or_default().join(","),
        audiences = ?config.audiences,
        "rendezvous configured"
    );

    let data_dir = opts
        .data_dir
        .unwrap_or_else(|| PathBuf::from("./rendezvous-data"));
    let ctx = AppCtx {
        registry: Arc::new(Registry::open(&data_dir.join("reservations.db"))?),
        config: Arc::new(config),
    };
    let sweeper = ctx.registry.clone();
    tokio::spawn(async move {
        let mut every = tokio::time::interval(std::time::Duration::from_secs(60 * 60));
        loop {
            every.tick().await;
            sweeper.sweep(registry::now_unix());
        }
    });

    let listener = bind(addr).await?;
    tracing::info!(%addr, "gromi-rendezvous listening");
    let proxied = match opts.proxy_addr {
        Some(addr) => {
            let listener = bind(addr).await?;
            tracing::info!(%addr, "listening for a TLS proxy, trusting its X-Forwarded-For");
            Some(listener)
        }
        None => None,
    };
    let app = router(ctx);
    let connections = Arc::new(crate::limits::Connections::default());
    let shutdown = shutdown_signal();
    tokio::pin!(shutdown);
    let mut tasks = tokio::task::JoinSet::new();
    let (stop, draining) = tokio::sync::watch::channel(());
    loop {
        let accepted = tokio::select! {
            _ = &mut shutdown => break,
            _ = tasks.join_next(), if !tasks.is_empty() => continue,
            result = listener.accept() => result.map(|(stream, peer)| (stream, peer, false)),
            result = accept_proxied(proxied.as_ref()) => result.map(|(stream, peer)| (stream, peer, true)),
        };
        let Ok((stream, peer, proxied)) = accepted else {
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            continue;
        };
        let slot = if proxied {
            connections.take_proxy()
        } else {
            connections.take(peer.ip())
        };
        let Some(slot) = slot else {
            continue;
        };
        let app = if proxied {
            behind_proxy(app.clone(), connections.clone())
        } else {
            app.clone()
        };
        tasks.spawn(serve_connection(
            stream,
            peer,
            app,
            slot,
            std::time::Duration::from_secs(10),
            draining.clone(),
        ));
    }
    drop(stop);
    while tasks.join_next().await.is_some() {}
    Ok(())
}

async fn bind(addr: SocketAddr) -> Result<tokio::net::TcpListener, String> {
    tokio::net::TcpListener::bind(addr)
        .await
        .map_err(|e| format!("cannot bind {addr}: {e}"))
}

async fn accept_proxied(
    listener: Option<&tokio::net::TcpListener>,
) -> std::io::Result<(tokio::net::TcpStream, SocketAddr)> {
    match listener {
        Some(listener) => listener.accept().await,
        None => std::future::pending().await,
    }
}

/// The hop the proxy itself wrote: the last one. Those before it are the client's claim.
fn forwarded_client(headers: &HeaderMap) -> Option<IpAddr> {
    let value = headers.get_all("x-forwarded-for").iter().next_back()?;
    value.to_str().ok()?.rsplit(',').next()?.trim().parse().ok()
}

fn behind_proxy(app: axum::Router, connections: Arc<crate::limits::Connections>) -> axum::Router {
    app.layer(axum::middleware::from_fn(
        move |Extension(carrier): Extension<Arc<crate::limits::Slot>>,
              mut request: Request,
              next: Next| {
            let connections = connections.clone();
            async move {
                // Refused, not counted as the proxy: else everyone shares one budget unnoticed.
                let Some(client) = forwarded_client(request.headers()) else {
                    tracing::warn!("a proxied request without a usable X-Forwarded-For");
                    return (
                        StatusCode::BAD_REQUEST,
                        "the proxy must set X-Forwarded-For",
                    )
                        .into_response();
                };
                let Some(slot) = connections.take_behind(carrier, client) else {
                    return StatusCode::TOO_MANY_REQUESTS.into_response();
                };
                let extensions = request.extensions_mut();
                extensions.insert(ConnectInfo(SocketAddr::new(client, 0)));
                extensions.insert(slot);
                next.run(request).await
            }
        },
    ))
}

async fn serve_connection(
    stream: tokio::net::TcpStream,
    peer: SocketAddr,
    app: axum::Router,
    slot: Arc<crate::limits::Slot>,
    timeout: std::time::Duration,
    mut draining: tokio::sync::watch::Receiver<()>,
) {
    let service = hyper_util::service::TowerToHyperService::new(
        app.layer(axum::Extension(axum::extract::ConnectInfo(peer)))
            .layer(axum::Extension(slot)),
    );
    let mut http = hyper::server::conn::http1::Builder::new();
    http.timer(hyper_util::rt::TokioTimer::new())
        .header_read_timeout(timeout);
    let connection = http
        .serve_connection(hyper_util::rt::TokioIo::new(stream), service)
        .with_upgrades();
    tokio::pin!(connection);
    tokio::select! {
        _ = &mut connection => {},
        _ = draining.changed() => {
            connection.as_mut().graceful_shutdown();
            let _ = tokio::time::timeout(timeout, connection).await;
        }
    }
}

/// Compose passes `${VAR:-}` for every knob, and clap parses an empty variable
/// as a value. Must run before any thread exists: it removes variables.
pub fn drop_empty_env(cmd: &clap::Command) {
    for arg in cmd.get_arguments() {
        if let Some(name) = arg.get_env()
            && std::env::var_os(name).is_some_and(|v| v.to_string_lossy().trim().is_empty())
        {
            // SAFETY: the caller is single-threaded, so nothing reads the environment concurrently.
            unsafe { std::env::remove_var(name) };
        }
    }
    for sub in cmd.get_subcommands() {
        drop_empty_env(sub);
    }
}

/// SIGTERM too: it is what systemd and `docker stop` send.
pub async fn shutdown_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let mut term = signal(SignalKind::terminate()).expect("SIGTERM handler");
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = term.recv() => {}
        }
    }
    #[cfg(not(unix))]
    tokio::signal::ctrl_c().await.ok();
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn incomplete_headers_release_the_connection() {
        use std::time::Duration;
        use tokio::io::AsyncWriteExt;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mut socket = tokio::net::TcpStream::connect(listener.local_addr().unwrap())
            .await
            .unwrap();
        let (stream, peer) = listener.accept().await.unwrap();
        socket.write_all(b"GET / HTTP/1.1\r\n").await.unwrap();
        let slots = Arc::new(crate::limits::Connections::default());
        let slot = slots.take(peer.ip()).unwrap();
        let weak = Arc::downgrade(&slot);
        let (_stop, drain) = tokio::sync::watch::channel(());
        tokio::time::timeout(
            Duration::from_secs(2),
            serve_connection(
                stream,
                peer,
                axum::Router::new(),
                slot,
                Duration::from_millis(50),
                drain,
            ),
        )
        .await
        .unwrap();
        assert!(weak.upgrade().is_none());
    }

    async fn serve_proxied() -> SocketAddr {
        let listener = bind(([127, 0, 0, 1], 0).into()).await.unwrap();
        let addr = listener.local_addr().unwrap();
        let ctx = AppCtx {
            registry: Arc::new(Registry::new()),
            config: Arc::new(Config::default()),
        };
        tokio::spawn(async move {
            let connections = Arc::new(crate::limits::Connections::default());
            loop {
                let (stream, peer) = listener.accept().await.unwrap();
                let (stop, drain) = tokio::sync::watch::channel(());
                let app = behind_proxy(router(ctx.clone()), connections.clone());
                let slot = connections.take_proxy().unwrap();
                tokio::spawn(async move {
                    let _stop = stop;
                    let timeout = std::time::Duration::from_secs(5);
                    serve_connection(stream, peer, app, slot, timeout, drain).await
                });
            }
        });
        addr
    }

    async fn discover_as(addr: SocketAddr, forwarded: Option<&str>) -> u16 {
        let request = reqwest::Client::new().get(format!("http://{addr}/discover"));
        let request = match forwarded {
            Some(hops) => request.header("x-forwarded-for", hops),
            None => request,
        };
        request.send().await.unwrap().status().as_u16()
    }

    #[tokio::test]
    async fn each_client_behind_the_proxy_has_its_own_budget() {
        let addr = serve_proxied().await;
        while discover_as(addr, Some("198.51.100.4")).await == 200 {}
        assert_eq!(discover_as(addr, Some("198.51.100.4")).await, 429);
        assert_eq!(
            discover_as(addr, Some("203.0.113.9, 198.51.100.4")).await,
            429,
            "a hop the client wrote buys no new budget"
        );
        assert_eq!(discover_as(addr, Some("203.0.113.9")).await, 200);
        assert_eq!(discover_as(addr, None).await, 400);
        assert_eq!(discover_as(addr, Some("unknown")).await, 400);
    }

    #[tokio::test]
    async fn a_host_may_register_through_the_proxy() {
        use futures_util::StreamExt;
        use tokio_tungstenite::tungstenite::client::IntoClientRequest;
        let addr = serve_proxied().await;
        let mut request = format!("ws://{addr}/control")
            .into_client_request()
            .unwrap();
        request
            .headers_mut()
            .insert("x-forwarded-for", "198.51.100.4".parse().unwrap());
        let (mut socket, _) = tokio_tungstenite::connect_async(request).await.unwrap();
        let first = socket.next().await.unwrap().unwrap();
        assert!(first.to_text().unwrap().contains("nonce"), "{first}");
    }

    #[test]
    fn earlier_source_wins_and_later_fills_gaps() {
        let flag = Options {
            relay_url: Some("http://flag:7701".into()),
            ..Options::default()
        };
        let file = Options {
            relay_url: Some("http://file:7701".into()),
            turn_ports: Some("8000-8010".into()),
            ..Options::default()
        };
        let merged = flag.or(file);
        assert_eq!(merged.relay_url.as_deref(), Some("http://flag:7701"));
        assert_eq!(merged.turn_ports.as_deref(), Some("8000-8010"));
    }

    #[test]
    fn a_misspelt_key_is_refused_and_other_tables_ignored() {
        let dir = std::env::temp_dir().join(format!("rv-opts-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("gromi.toml");
        std::fs::write(
            &path,
            "[server]\nquic_port = 9001\n[rendezvous]\nturn_url = \"turn:x:7702\"\n",
        )
        .unwrap();
        assert_eq!(
            Options::from_file(&path).unwrap().turn_url.as_deref(),
            Some("turn:x:7702")
        );
        std::fs::write(&path, "[rendezvous]\nturn_ulr = \"turn:x:7702\"\n").unwrap();
        assert!(Options::from_file(&path).unwrap_err().contains("turn_ulr"));
        std::fs::remove_dir_all(&dir).ok();
    }
}
