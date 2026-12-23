use std::net::SocketAddr;
use std::sync::Arc;

use axum::Router;
use axum::extract::ws::{WebSocketUpgrade, rejection::WebSocketUpgradeRejection};
use axum::extract::{ConnectInfo, State};
use axum::http::{Request, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::get;

use crate::AppContext;
use crate::gateway;

/// No `/media` route on purpose: blobs travel over the identified socket
/// (`FetchEmoji`), so the server is not an anonymous file host by URL. No CORS
/// layer either: the one answer a page may read is `page_refused`.
pub fn router(ctx: Arc<AppContext>) -> Router {
    Router::new()
        .route("/", get(root))
        .route("/gateway", get(gateway_upgrade))
        .route("/sfu/*rest", get(crate::sfu_proxy::proxy))
        .with_state(ctx)
        .layer(middleware::from_fn(log_request))
}

async fn log_request(req: Request<axum::body::Body>, next: Next) -> impl IntoResponse {
    let method = req.method().clone();
    let path = req.uri().path().to_string();
    let upgrade = req
        .headers()
        .get("upgrade")
        .and_then(|h| h.to_str().ok())
        .unwrap_or("-")
        .to_string();
    let response = next.run(req).await;
    tracing::info!(?method, ?path, ?upgrade, status = %response.status(), "request");
    response
}

async fn root() -> &'static str {
    "gromi-server. Connect a WebSocket to /gateway."
}

/// A page's WebSocket never says why it failed, so the web client asks again over
/// HTTP. Readable only behind a proxy: a self-host must not answer every website.
fn page_refused(behind_proxy: bool) -> Response {
    let refusal = (StatusCode::FORBIDDEN, gromi_protocol::gateway::PAGE_REFUSED);
    if behind_proxy {
        ([(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")], refusal).into_response()
    } else {
        refusal.into_response()
    }
}

/// A browser always sends `Origin` and the native client never does, so the
/// header alone marks a web page reaching for a gateway on someone's machine
/// or LAN — which CORS would not stop, since it does not cover WebSockets.
/// Only a page the operator named gets past it (`Admission::web_origins`).
///
/// `peer` is absent over relayed QUIC, which is charged to its relaying peer's
/// key instead (`admission::origin_of`).
async fn gateway_upgrade(
    ws: Result<WebSocketUpgrade, WebSocketUpgradeRejection>,
    State(ctx): State<Arc<AppContext>>,
    headers: axum::http::HeaderMap,
    peer: Option<ConnectInfo<SocketAddr>>,
    relay: Option<axum::Extension<crate::admission::RelayPeer>>,
    route: Option<axum::Extension<crate::connection_routes::RouteSource>>,
) -> Response {
    let from_a_stranger = headers
        .get_all(header::ORIGIN)
        .iter()
        .any(|origin| !origin.to_str().is_ok_and(|o| ctx.admission.accepts_page(o)));
    let peer_ip = peer.map(|ConnectInfo(addr)| addr.ip());
    if from_a_stranger {
        return page_refused(peer_ip.is_some_and(|ip| ctx.admission.trusts(ip)));
    }
    let ws = match ws {
        Ok(ws) => ws,
        Err(not_an_upgrade) => return not_an_upgrade.into_response(),
    };
    let client_host = headers
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .map(String::from);
    let origin = crate::admission::origin_of(
        &ctx.admission,
        peer_ip,
        forwarded_for(&headers),
        relay.as_ref().map(|r| &r.0),
    );
    tracing::info!(?client_host, ?peer_ip, ?origin, "gateway upgrade requested");
    ws.max_message_size(gateway::MAX_FRAME_BYTES)
        .max_frame_size(gateway::MAX_FRAME_BYTES)
        .on_upgrade(move |socket| {
            gateway::handle_connection_with_route(
                socket,
                ctx,
                client_host,
                peer_ip,
                origin,
                route.map(|route| route.0),
            )
        })
        .into_response()
}

pub(crate) fn forwarded_for(headers: &axum::http::HeaderMap) -> Option<&str> {
    headers.get("x-forwarded-for").and_then(|v| v.to_str().ok())
}
