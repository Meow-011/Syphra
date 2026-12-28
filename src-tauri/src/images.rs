//! The `img` scheme: the window asks for a picture as `img://localhost/<the
//! picture's address, encoded>` (`http://img.localhost/…` on Windows), and
//! Syphra fetches it through the proxy set in Syphra (syphra_core::images). The
//! window's CSP allows no other remote pictures.

use tauri::{
    AppHandle, Manager, Runtime, UriSchemeContext, UriSchemeResponder,
    http::{Request, Response, StatusCode, header},
};

use crate::state::AppState;

/// The scheme's name, as `imageSrc` in src/lib/images.ts writes it.
pub const SCHEME: &str = "img";

/// Answers a request for a picture, without holding up the window's thread.
pub fn handle<R: Runtime>(
    ctx: UriSchemeContext<'_, R>,
    request: Request<Vec<u8>>,
    responder: UriSchemeResponder,
) {
    let app = ctx.app_handle().clone();
    tauri::async_runtime::spawn(async move {
        responder.respond(respond(&app, request.uri().path()).await);
    });
}

async fn respond<R: Runtime>(app: &AppHandle<R>, path: &str) -> Response<Vec<u8>> {
    let Some(address) = syphra_core::images::percent_decode(path.trim_start_matches('/')) else {
        return empty(StatusCode::BAD_REQUEST);
    };
    let Some(state) = app.try_state::<AppState>() else {
        return empty(StatusCode::SERVICE_UNAVAILABLE);
    };
    let network = state.network().await;
    match state.images.get(&address, network.proxy_url()).await {
        Ok(image) => Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, image.content_type)
            .header(header::CACHE_CONTROL, "private, max-age=3600")
            .header("X-Content-Type-Options", "nosniff")
            .body(image.bytes.clone())
            .unwrap_or_else(|_| empty(StatusCode::INTERNAL_SERVER_ERROR)),
        Err(e) => {
            // Rows and cards show their own icon instead; not worth more than this.
            tracing::debug!(error = %e, "picture not shown");
            empty(StatusCode::NOT_FOUND)
        }
    }
}

fn empty(status: StatusCode) -> Response<Vec<u8>> {
    let mut response = Response::new(Vec::new());
    *response.status_mut() = status;
    response
}
