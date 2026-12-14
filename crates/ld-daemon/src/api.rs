//! The local HTTP + WebSocket API (`/v1/...`), bound to 127.0.0.1 only.
//!
//! Every request needs `Authorization: Bearer <token>` (or `?token=` for the
//! WebSocket, which browsers can't add headers to). Requests carrying an
//! `Origin` from a web page are refused, so a site open in the browser can't
//! drive the daemon.

use std::sync::Arc;

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path, Query, Request, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use ld_protocol::{
    AddDownload, ApiError, Download, DownloadId, MediaInfo, ProbeMedia, SegmentView, Settings, UpdateDownload,
};
use serde::Deserialize;
use tokio::sync::broadcast::error::RecvError;
use tower_http::cors::{AllowOrigin, CorsLayer};

use crate::manager::{Error, Manager};

#[derive(Clone)]
pub struct AppState {
    pub manager: Arc<Manager>,
    pub token: Arc<str>,
    /// Signalled by `POST /v1/shutdown`.
    pub stop: Arc<tokio::sync::Notify>,
}

/// Origins of the desktop app's webview; everything else is a web page.
const ALLOWED_ORIGINS: &[&str] = &["tauri://localhost", "http://tauri.localhost", "https://tauri.localhost"];

/// Extra origin allowed for UI development (the Vite dev server), e.g.
/// `LD_DEV_ORIGIN=http://localhost:1420`. The token is still required.
const DEV_ORIGIN_ENV: &str = "LD_DEV_ORIGIN";

fn origin_allowed(origin: &str) -> bool {
    ALLOWED_ORIGINS.contains(&origin) || std::env::var(DEV_ORIGIN_ENV).is_ok_and(|dev| dev == origin)
}

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/v1/health", get(health))
        .route("/v1/downloads", get(list).post(add))
        .route("/v1/downloads/{id}", get(get_one).patch(update).delete(remove))
        .route("/v1/downloads/{id}/pause", post(pause))
        .route("/v1/downloads/{id}/resume", post(resume))
        .route("/v1/downloads/{id}/segments", get(segments))
        .route("/v1/media/probe", post(probe_media))
        .route("/v1/settings", get(get_settings).put(put_settings))
        .route("/v1/events", get(events))
        .route("/v1/shutdown", post(shutdown))
        .layer(middleware::from_fn_with_state(state.clone(), guard))
        // Outermost, so browser preflight requests are answered before the token check.
        .layer(
            CorsLayer::new()
                .allow_origin(AllowOrigin::predicate(|o, _| o.to_str().is_ok_and(origin_allowed)))
                .allow_methods([
                    axum::http::Method::GET,
                    axum::http::Method::POST,
                    axum::http::Method::PUT,
                    axum::http::Method::PATCH,
                    axum::http::Method::DELETE,
                ])
                .allow_headers([header::AUTHORIZATION, header::CONTENT_TYPE]),
        )
        .with_state(state)
}

#[derive(Deserialize)]
struct TokenQuery {
    token: Option<String>,
}

async fn guard(State(st): State<AppState>, Query(q): Query<TokenQuery>, req: Request, next: Next) -> Response {
    if let Some(origin) = req.headers().get(header::ORIGIN) {
        let ok = origin.to_str().is_ok_and(origin_allowed);
        if !ok {
            return err(StatusCode::FORBIDDEN, "requests from web pages are not allowed");
        }
    }
    let bearer = req
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(str::to_owned);
    let given = bearer.or(q.token);
    if !given.is_some_and(|t| constant_time_eq(t.as_bytes(), st.token.as_bytes())) {
        return err(StatusCode::UNAUTHORIZED, "missing or wrong API token");
    }
    next.run(req).await
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn err(status: StatusCode, msg: &str) -> Response {
    (status, Json(ApiError { error: msg.to_owned() })).into_response()
}

impl IntoResponse for Error {
    fn into_response(self) -> Response {
        let status = match &self {
            Error::NotFound => StatusCode::NOT_FOUND,
            Error::Conflict(_) => StatusCode::CONFLICT,
            Error::Invalid(_) => StatusCode::BAD_REQUEST,
            Error::Internal(e) => {
                tracing::error!("internal error: {e:#}");
                StatusCode::INTERNAL_SERVER_ERROR
            }
        };
        err(status, &self.to_string())
    }
}

type ApiResult<T> = Result<T, Error>;

async fn health() -> Json<serde_json::Value> {
    Json(serde_json::json!({ "name": "libre-downloader", "version": env!("CARGO_PKG_VERSION") }))
}

/// Stop the service (the app's "quit and stop downloads"). Running downloads
/// are saved and resume the next time the service starts.
async fn shutdown(State(st): State<AppState>) -> StatusCode {
    st.stop.notify_one();
    StatusCode::ACCEPTED
}

async fn list(State(st): State<AppState>) -> ApiResult<Json<Vec<Download>>> {
    Ok(Json(st.manager.list().await?))
}

async fn add(State(st): State<AppState>, Json(req): Json<AddDownload>) -> ApiResult<(StatusCode, Json<Download>)> {
    Ok((StatusCode::CREATED, Json(st.manager.add(req).await?)))
}

async fn probe_media(State(st): State<AppState>, Json(req): Json<ProbeMedia>) -> ApiResult<Json<MediaInfo>> {
    Ok(Json(st.manager.probe_media(req).await?))
}

async fn get_one(State(st): State<AppState>, Path(id): Path<DownloadId>) -> ApiResult<Json<Download>> {
    Ok(Json(st.manager.get(id).await?))
}

async fn update(
    State(st): State<AppState>,
    Path(id): Path<DownloadId>,
    Json(u): Json<UpdateDownload>,
) -> ApiResult<Json<Download>> {
    Ok(Json(st.manager.update(id, u).await?))
}

#[derive(Deserialize)]
struct RemoveQuery {
    #[serde(default)]
    delete_file: bool,
}

async fn remove(
    State(st): State<AppState>,
    Path(id): Path<DownloadId>,
    Query(q): Query<RemoveQuery>,
) -> ApiResult<StatusCode> {
    st.manager.remove(id, q.delete_file).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn pause(State(st): State<AppState>, Path(id): Path<DownloadId>) -> ApiResult<Json<Download>> {
    Ok(Json(st.manager.pause(id).await?))
}

async fn resume(State(st): State<AppState>, Path(id): Path<DownloadId>) -> ApiResult<Json<Download>> {
    Ok(Json(st.manager.resume(id).await?))
}

async fn segments(State(st): State<AppState>, Path(id): Path<DownloadId>) -> ApiResult<Json<Vec<SegmentView>>> {
    Ok(Json(st.manager.segments(id).await?))
}

async fn get_settings(State(st): State<AppState>) -> Json<Settings> {
    Json(st.manager.settings())
}

async fn put_settings(State(st): State<AppState>, Json(s): Json<Settings>) -> ApiResult<Json<Settings>> {
    Ok(Json(st.manager.set_settings(s).await?))
}

async fn events(State(st): State<AppState>, ws: WebSocketUpgrade, _h: HeaderMap) -> Response {
    ws.on_upgrade(move |socket| stream_events(socket, st.manager))
}

async fn stream_events(mut socket: WebSocket, manager: Arc<Manager>) {
    let mut rx = manager.subscribe();
    loop {
        tokio::select! {
            ev = rx.recv() => match ev {
                Ok(ev) => {
                    let Ok(text) = serde_json::to_string(&ev) else { continue };
                    if socket.send(Message::Text(text.into())).await.is_err() {
                        return;
                    }
                }
                // A slow client missed some progress events; it keeps going.
                Err(RecvError::Lagged(_)) => continue,
                Err(RecvError::Closed) => return,
            },
            msg = socket.recv() => match msg {
                Some(Ok(Message::Close(_))) | None | Some(Err(_)) => return,
                _ => {}
            }
        }
    }
}
