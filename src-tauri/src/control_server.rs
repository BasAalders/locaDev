//! The one HTTP endpoint (design §7): `POST /__locadev/turn-on` from a site's
//! off page, proxied by nginx. Everything else is 404.

use axum::Router;
use axum::http::{HeaderMap, Method, StatusCode};
use axum::routing::any;
use std::sync::Arc;

/// The request's site header, Origin and token, in that order.
pub type TurnOn = Arc<dyn Fn(Option<&str>, Option<&str>, Option<&str>) -> StatusCode + Send + Sync>;

pub fn router(turn_on: TurnOn) -> Router {
    Router::new()
        .route(
            "/__locadev/turn-on",
            any(move |method: Method, headers: HeaderMap| {
                let turn_on = turn_on.clone();
                async move {
                    if method != Method::POST {
                        return StatusCode::NOT_FOUND;
                    }
                    let h = |n: &str| {
                        headers
                            .get(n)
                            .and_then(|v| v.to_str().ok())
                            .map(str::to_string)
                    };
                    let (site, origin, token) =
                        (h("x-locadev-site"), h("origin"), h("x-locadev-token"));
                    // Turning on runs nginx and php-cgi: off the async threads.
                    tokio::task::spawn_blocking(move || {
                        turn_on(site.as_deref(), origin.as_deref(), token.as_deref())
                    })
                    .await
                    .unwrap_or(StatusCode::INTERNAL_SERVER_ERROR)
                }
            }),
        )
        .fallback(|| async { StatusCode::NOT_FOUND })
}

/// Serves on `127.0.0.1:<port>` until the app exits.
pub async fn serve(port: u16, turn_on: TurnOn) -> Result<(), String> {
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port))
        .await
        .map_err(|e| format!("port {port} for the off pages' Turn on button is in use: {e}"))?;
    axum::serve(listener, router(turn_on))
        .await
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::Request;
    use tower::ServiceExt;

    fn app() -> Router {
        router(Arc::new(|site, origin, token| {
            if site == Some("shop") && origin == Some("https://shop.bas") && token == Some("t") {
                StatusCode::NO_CONTENT
            } else {
                StatusCode::FORBIDDEN
            }
        }))
    }

    async fn status(req: Request<Body>) -> StatusCode {
        app().oneshot(req).await.unwrap().status()
    }

    fn post(path: &str) -> axum::http::request::Builder {
        Request::builder().method("POST").uri(path)
    }

    #[tokio::test]
    async fn authorized_turn_on_is_204() {
        let req = post("/__locadev/turn-on")
            .header("X-Locadev-Site", "shop")
            .header("Origin", "https://shop.bas")
            .header("X-Locadev-Token", "t")
            .body(Body::empty())
            .unwrap();
        assert_eq!(status(req).await, StatusCode::NO_CONTENT);
    }

    #[tokio::test]
    async fn unauthorized_is_403() {
        let req = post("/__locadev/turn-on")
            .header("X-Locadev-Site", "shop")
            .header("Origin", "https://evil.example")
            .header("X-Locadev-Token", "t")
            .body(Body::empty())
            .unwrap();
        assert_eq!(status(req).await, StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn other_methods_and_paths_are_404() {
        for (m, p) in [
            ("GET", "/__locadev/turn-on"),
            ("OPTIONS", "/__locadev/turn-on"),
            ("POST", "/"),
            ("POST", "/__locadev/turn-off"),
        ] {
            let req = Request::builder()
                .method(m)
                .uri(p)
                .body(Body::empty())
                .unwrap();
            assert_eq!(status(req).await, StatusCode::NOT_FOUND, "{m} {p}");
        }
    }
}
