//! The HTTP side on 127.0.0.1: the portal and dashboard pages with the per-launch token put in,
//! the vendored grid library, and the portal WebSocket for pages this server served (checked by
//! Origin here and by the token in the hello).
//!
//! The pages are pages/ at the repository root, embedded at build time. The MFD page (`/mfd`) and
//! its `/mip` socket are not served.
//!
//! The dashboard page's built-in theme colours are put in here from [`built_in_css`], in place of
//! the block between the theme markers (the RSI colours).

use std::path::Path;
use std::sync::Arc;

use axum::Router;
use axum::extract::ws::{WebSocketUpgrade, rejection::WebSocketUpgradeRejection};
use axum::extract::{State, ws::WebSocket};
use axum::http::{HeaderMap, HeaderValue, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use include_dir::{Dir, include_dir};
use percent_encoding::percent_decode_str;

use crate::dashboard::built_in_css;
use crate::json::to_text;
use crate::portal;
use crate::relay::{Mode, companion};
use crate::service::App;
use crate::widgets;

pub(crate) static PUBLIC: Dir<'static> = include_dir!("$CARGO_MANIFEST_DIR/../../pages");

/// Written as `<script nonce="__NONCE__">` in a page; the service puts the launch's nonce in.
pub const NONCE_PLACEHOLDER: &str = "__NONCE__";

/// Scripts run only from a tag carrying the launch's nonce: no inline handler, no injected tag.
fn content_security_policy(nonce: &str) -> String {
    format!(
        "script-src 'nonce-{nonce}'; img-src 'self' data: blob:; object-src 'none'; base-uri 'none'; \
         frame-ancestors 'none'"
    )
}

const THEMES_START: &str = "/*__THEMES__*/";
const THEMES_END: &str = "/*__END_THEMES__*/";

/// The page with the built-in themes' CSS in place of the marked block; unchanged without one.
fn with_themes(html: &str) -> String {
    let start = html.find(THEMES_START);
    let end = html.find(THEMES_END).map(|i| i + THEMES_END.len());
    match (start, end) {
        (Some(start), Some(end)) if start < end => {
            format!("{}{}{}", &html[..start], built_in_css(), &html[end..])
        }
        _ => html.to_owned(),
    }
}

/// Room for an imported dashboard file (the session caps the file itself).
pub const MAX_PAGE_MESSAGE_BYTES: usize = 1 << 20;

pub fn router(app: Arc<App>) -> Router {
    Router::new()
        .route("/", get(portal_page))
        .route("/portal", get(portal_route))
        .route("/dash", get(dash_page))
        .route("/vendor/{*path}", get(vendor))
        .route("/unit-grid.js", get(|| script("unit-grid.js")))
        .route("/gauges.js", get(|| script("gauges.js")))
        .route("/dash-grid.js", get(|| script("dash-grid.js")))
        .route("/controls.js", get(|| script("controls.js")))
        .route("/fleet-reads.js", get(|| script("fleet-reads.js")))
        .route("/looks-library.js", get(|| script("looks-library.js")))
        .route("/widget-engine.js", get(|| script("widget-engine.js")))
        .route("/widget-key.js", get(|| script("widget-key.js")))
        .route("/widget-editor.js", get(|| script("widget-editor.js")))
        .route("/widgets/{file}", get(built_in_widget))
        .route("/widgets/images/{file}", get(built_in_image))
        .route("/api/looks/{look}/images/{file}", get(look_image))
        .route("/api/widgets/{id}/images/{file}", get(widget_image))
        .route("/tabs/{file}", get(tab_file))
        .route("/icons/{name}", get(icon))
        .route("/api/widgets", get(widgets_get))
        .route("/api/widgets/reload", post(widgets_reload))
        .route("/api/widgets/folders", get(widgets_folders))
        .route("/api/widgets/duplicate", post(widgets_duplicate))
        .route("/api/widgets/{id}/source", get(widget_source))
        .route("/api/widgets/{id}/save", post(widget_save))
        .fallback(not_found)
        .with_state(app)
}

async fn not_found() -> StatusCode {
    StatusCode::NOT_FOUND
}

fn page(name: &str, app: &App, headers: &HeaderMap) -> Response {
    // A WebSocket is only taken at /portal.
    if headers.contains_key(header::UPGRADE) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let Some(html) = PUBLIC.get_file(name).and_then(|f| f.contents_utf8()) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let html = with_themes(html)
        .replacen("__TOKEN__", app.token.as_str(), 1)
        .replace(NONCE_PLACEHOLDER, app.nonce.as_str());
    let headers = [
        (header::CONTENT_TYPE, "text/html; charset=utf-8".to_owned()),
        (header::CACHE_CONTROL, "no-store".to_owned()),
        (header::X_FRAME_OPTIONS, "DENY".to_owned()),
        (
            header::CONTENT_SECURITY_POLICY,
            content_security_policy(app.nonce.as_str()),
        ),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff".to_owned()),
    ];
    (headers, html).into_response()
}

async fn portal_page(State(app): State<Arc<App>>, headers: HeaderMap) -> Response {
    page("portal.html", &app, &headers)
}

async fn dash_page(State(app): State<Arc<App>>, headers: HeaderMap) -> Response {
    page("dash.html", &app, &headers)
}

async fn portal_route(
    State(app): State<Arc<App>>,
    uri: Uri,
    headers: HeaderMap,
    upgrade: Result<WebSocketUpgrade, WebSocketUpgradeRejection>,
) -> Response {
    if !headers.contains_key(header::UPGRADE) {
        return page("portal.html", &app, &headers);
    }
    let allowed = [
        format!("http://127.0.0.1:{}", app.port),
        format!("http://localhost:{}", app.port),
    ];
    let origin_ok = headers
        .get(header::ORIGIN)
        .and_then(|o| o.to_str().ok())
        .is_some_and(|o| allowed.iter().any(|a| a == o));
    match upgrade {
        Ok(ws) if origin_ok && uri.query().is_none() => ws
            .max_message_size(MAX_PAGE_MESSAGE_BYTES)
            .max_frame_size(MAX_PAGE_MESSAGE_BYTES)
            .on_upgrade(move |socket: WebSocket| async move {
                // On a companion every page is the game PC's, over the relay link.
                if app.relay.mode() == Mode::Companion {
                    companion::bridge(Arc::clone(&app.relay), socket, app.token.clone()).await;
                } else {
                    portal::session::serve(socket, app).await;
                }
            }),
        _ => StatusCode::FORBIDDEN.into_response(),
    }
}

/// The API takes the page's token as `Authorization: Bearer <token>`, and no other site's page.
fn api_allowed(app: &App, headers: &HeaderMap) -> bool {
    let token_ok = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .is_some_and(|t| app.token.matches(t));
    token_ok && origin_allowed(app, headers) && host_allowed(headers)
}

/// The service listens on 127.0.0.1 only, so a request naming any other host comes from a page
/// on a name pointed here (DNS rebinding): a same-origin GET carries no Origin to refuse it by.
fn host_allowed(headers: &HeaderMap) -> bool {
    headers
        .get(header::HOST)
        .and_then(|h| h.to_str().ok())
        .map(|h| h.rsplit_once(':').map_or(h, |(name, _)| name))
        .is_some_and(|name| name == "127.0.0.1" || name.eq_ignore_ascii_case("localhost"))
}

fn origin_allowed(app: &App, headers: &HeaderMap) -> bool {
    headers.get(header::ORIGIN).is_none_or(|o| {
        let o = o.to_str().unwrap_or_default();
        o == format!("http://127.0.0.1:{}", app.port)
            || o == format!("http://localhost:{}", app.port)
    })
}

fn json_response(body: String) -> Response {
    let headers = [
        (header::CONTENT_TYPE, "application/json; charset=utf-8"),
        (header::CACHE_CONTROL, "no-store"),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
    ];
    (headers, body).into_response()
}

/// The format 3 widgets model: `{ format, format3, errors, fallbacks, states, ... }`.
async fn widgets_get(State(app): State<Arc<App>>, headers: HeaderMap) -> Response {
    if !api_allowed(&app, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    json_response(to_text(&widgets::page_model(&app.widgets, false).await))
}

/// Reread the player's widgets folder, then answer as GET does.
async fn widgets_reload(State(app): State<Arc<App>>, headers: HeaderMap) -> Response {
    if !api_allowed(&app, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    app.widgets.reload().await;
    app.dashboards.reconvert();
    json_response(to_text(&widgets::page_model(&app.widgets, false).await))
}

/// Where the player fixes a widget in JSON: `{ shipped, player }`, the shipped files beside the exe
/// and the settings folder that holds the player's widgets/ and catalog/, each null when unknown.
async fn widgets_folders(State(app): State<Arc<App>>, headers: HeaderMap) -> Response {
    if !api_allowed(&app, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let shown = |p: Option<&std::path::Path>| p.map(|p| p.display().to_string());
    let player = app.widgets.folder().and_then(std::path::Path::parent);
    let body = serde_json::json!({
        "shipped": shown(sc_core::shipped::folder()),
        "player": shown(player),
    });
    json_response(to_text(&body))
}

/// The body of an editor request, read only once the token and origin have passed.
fn body_json<T: serde::de::DeserializeOwned>(body: &[u8]) -> Option<T> {
    serde_json::from_slice(body).ok()
}

fn edit_answer(done: Result<serde_json::Value, Vec<widgets::LoadError>>) -> Response {
    let body = match done {
        Ok(mut ok) => {
            ok["ok"] = true.into();
            ok
        }
        Err(errors) => serde_json::json!({ "ok": false, "errors": errors }),
    };
    json_response(to_text(&body))
}

#[derive(serde::Deserialize)]
struct Duplicate {
    from: String,
    to: String,
}

/// Copies a widget into a new folder of the player's: `{ from, to }`, answering
/// `{ ok, id, source, path }` (path: the new file's, for the player to open) or
/// `{ ok: false, errors }`.
async fn widgets_duplicate(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> Response {
    if !api_allowed(&app, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let Some(ask) = body_json::<Duplicate>(&body) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let done = app.widgets.duplicate(&ask.from, &ask.to).await;
    let path = app
        .widgets
        .folder()
        .map(|f| f.join(format!("{}.json", ask.to)).display().to_string());
    edit_answer(
        done.map(|source| serde_json::json!({ "id": ask.to, "source": source, "path": path })),
    )
}

/// A widget's file as text, built-in or the player's: `{ ok, id, source, builtIn }`.
async fn widget_source(
    State(app): State<Arc<App>>,
    axum::extract::Path(id): axum::extract::Path<String>,
    headers: HeaderMap,
) -> Response {
    if !api_allowed(&app, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    match app.widgets.source(&id) {
        Ok(s) => edit_answer(Ok(
            serde_json::json!({ "id": id, "source": s.text, "builtIn": s.built_in }),
        )),
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}

#[derive(serde::Deserialize)]
struct Save {
    source: String,
}

/// Replaces a player's widget file with `{ source }` when it passes the loader's own checks:
/// `{ ok }` or `{ ok: false, errors }`, the file unchanged.
async fn widget_save(
    State(app): State<Arc<App>>,
    axum::extract::Path(id): axum::extract::Path<String>,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> Response {
    if !api_allowed(&app, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let Some(ask) = body_json::<Save>(&body) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let done = app.widgets.save(&id, &ask.source).await;
    edit_answer(done.map(|()| serde_json::json!({ "id": id })))
}

/// A script at the top of pages/: the Fleet tab's layout rules, shared with the CIC Live board
/// (unit-grid.js, copied from cic-panel), the dashboard gauges' logic (gauges.js) and its grid's
/// size while editing (dash-grid.js), the port lock and ATC buttons' logic (controls.js), and
/// the widget library's looks (looks-library.js) and what a widget that reads a crewmate draws
/// (fleet-reads.js).
async fn script(name: &'static str) -> Response {
    let Some(file) = PUBLIC.get_file(name) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let headers = [
        (header::CONTENT_TYPE, "text/javascript; charset=utf-8"),
        (header::CACHE_CONTROL, "no-cache"),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
    ];
    (headers, file.contents()).into_response()
}

/// The Cargo and Map tabs' scripts and styles, pages/tabs: a plain file name, `.js` or `.css`.
async fn tab_file(axum::extract::Path(file): axum::extract::Path<String>) -> Response {
    let content_type = if file.ends_with(".js") {
        "text/javascript; charset=utf-8"
    } else if file.ends_with(".css") {
        "text/css; charset=utf-8"
    } else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let plain = file
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.')
        && !file.contains("..");
    let Some(f) = PUBLIC.get_file(format!("tabs/{file}")).filter(|_| plain) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let headers = [
        (header::CONTENT_TYPE, content_type),
        (header::CACHE_CONTROL, "no-cache"),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
    ];
    (headers, f.contents()).into_response()
}

/// One of the built-in widget files (pages/widgets), by a plain name only: `[a-z0-9-]+.json`.
/// The page falls back to these when the service sends no widgets model.
async fn built_in_widget(axum::extract::Path(file): axum::extract::Path<String>) -> Response {
    let plain = file
        .strip_suffix(".json")
        .is_some_and(crate::widgets::is_plain_id);
    let Some(f) = PUBLIC.get_file(format!("widgets/{file}")).filter(|_| plain) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let headers = [
        (header::CONTENT_TYPE, "application/json"),
        (header::CACHE_CONTROL, "no-cache"),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
    ];
    (headers, f.contents()).into_response()
}

/// A built-in widget's picture (pages/widgets/images), by a plain name only.
async fn built_in_image(axum::extract::Path(file): axum::extract::Path<String>) -> Response {
    let Some(kind) = widgets::images::Kind::of_name(&file) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Some(f) = PUBLIC.get_file(format!("widgets/images/{file}")) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    image_response(kind, f.contents().to_vec())
}

/// A PNG or WebP picture one of a widget's types names, from the widget's own folder.
async fn widget_image(
    State(app): State<Arc<App>>,
    axum::extract::Path((id, file)): axum::extract::Path<(String, String)>,
    headers: HeaderMap,
) -> Response {
    if !api_allowed(&app, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let plain_file = !file.contains(['/', '\\']) && !file.starts_with('.');
    if !widgets::is_widget_id(&id) || !plain_file || widgets::images::Kind::of_name(&file).is_none()
    {
        return StatusCode::NOT_FOUND.into_response();
    }
    let lib = Arc::clone(&app.widgets);
    match tokio::task::spawn_blocking(move || lib.widget_image(&id, &file)).await {
        Ok(Some((kind, bytes))) => image_response(kind, bytes),
        _ => StatusCode::NOT_FOUND.into_response(),
    }
}

/// A PNG or WebP picture or mask a loaded drawing names (pages/widgets/images for a built-in
/// one, the images folder beside the player's types.json for theirs).
async fn look_image(
    State(app): State<Arc<App>>,
    axum::extract::Path((look, file)): axum::extract::Path<(String, String)>,
    headers: HeaderMap,
) -> Response {
    if !api_allowed(&app, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    if !widgets::is_look_name(&look) || widgets::images::Kind::of_name(&file).is_none() {
        return StatusCode::NOT_FOUND.into_response();
    }
    let lib = Arc::clone(&app.widgets);
    match tokio::task::spawn_blocking(move || lib.look_image(&look, &file)).await {
        Ok(Some((kind, bytes))) => image_response(kind, bytes),
        _ => StatusCode::NOT_FOUND.into_response(),
    }
}

fn image_response(kind: widgets::images::Kind, bytes: Vec<u8>) -> Response {
    let headers = [
        (header::CONTENT_TYPE, kind.content_type()),
        (header::CACHE_CONTROL, "no-cache"),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
    ];
    (headers, bytes).into_response()
}

/// One of our line icons (pages/icons), by a plain name only: `[a-z0-9-]+.svg`.
async fn icon(axum::extract::Path(name): axum::extract::Path<String>) -> Response {
    let plain = name.strip_suffix(".svg").is_some_and(|stem| {
        !stem.is_empty()
            && stem
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    });
    let Some(file) = PUBLIC.get_file(format!("icons/{name}")).filter(|_| plain) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let headers = [
        (header::CONTENT_TYPE, "image/svg+xml"),
        (header::CACHE_CONTROL, "no-cache"),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
    ];
    (headers, file.contents()).into_response()
}

/// A file under public/vendor, or 404 for anything else (including `..` and encoded escapes).
async fn vendor(uri: Uri) -> Response {
    let Some(rel) = uri.path().strip_prefix("/vendor/") else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Ok(rel) = percent_decode_str(rel).decode_utf8() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let safe = rel.split('/').all(|seg| {
        !seg.is_empty() && seg != "." && seg != ".." && !seg.contains(['\\', ':', '\0'])
    });
    let content_type = match Path::new(rel.as_ref()).extension().and_then(|e| e.to_str()) {
        None | Some("txt") => "text/plain; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("woff2") => "font/woff2",
        Some(_) => return StatusCode::NOT_FOUND.into_response(),
    };
    let Some(file) = PUBLIC.get_file(format!("vendor/{rel}")).filter(|_| safe) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let headers = [
        (header::CONTENT_TYPE, HeaderValue::from_static(content_type)),
        (header::CACHE_CONTROL, HeaderValue::from_static("no-cache")),
        (
            header::X_CONTENT_TYPE_OPTIONS,
            HeaderValue::from_static("nosniff"),
        ),
    ];
    (headers, file.contents()).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dashboard::{built_in_themes, theme_css};

    fn dash_html() -> &'static str {
        PUBLIC
            .get_file("dash.html")
            .and_then(|f| f.contents_utf8())
            .expect("dash.html is embedded")
    }

    #[test]
    fn the_page_fallback_is_the_rsi_theme_and_the_service_puts_in_every_built_in() {
        let html = dash_html();
        let start = html.find(THEMES_START).expect("start marker") + THEMES_START.len();
        let end = html.find(THEMES_END).expect("end marker");
        assert_eq!(html[start..end].trim(), theme_css(&built_in_themes()[0]));
        let served = with_themes(html);
        assert!(!served.contains(THEMES_START) && !served.contains(THEMES_END));
        for t in built_in_themes().iter() {
            assert_eq!(served.matches(&theme_css(t)).count(), 1, "{}", t.id);
        }
    }

    #[tokio::test]
    async fn serves_an_icon_by_its_plain_name_only() {
        let ok = icon(axum::extract::Path("lights.svg".to_owned())).await;
        assert_eq!(ok.status(), StatusCode::OK);
        assert_eq!(ok.headers()[header::CONTENT_TYPE], "image/svg+xml");
        for bad in [
            "README.md",
            "lights",
            "../dash.html",
            "Lights.svg",
            ".svg",
            "none.svg",
        ] {
            let r = icon(axum::extract::Path(bad.to_owned())).await;
            assert_eq!(r.status(), StatusCode::NOT_FOUND, "{bad}");
        }
    }

    #[test]
    fn every_icon_the_page_asks_for_is_embedded() {
        let html = dash_html();
        let start = html.find("const ICON_NAMES = [").expect("the icon list") + 20;
        let list = &html[start..start + html[start..].find(']').expect("the list ends")];
        let names: Vec<&str> = list
            .split(',')
            .map(|n| n.trim().trim_matches('\''))
            .filter(|n| !n.is_empty())
            .collect();
        assert!(names.len() > 10, "{names:?}");
        for n in names {
            assert!(PUBLIC.get_file(format!("icons/{n}.svg")).is_some(), "{n}");
        }
    }

    #[test]
    fn widget_css_names_no_colour_of_its_own() {
        // Every colour comes from the theme tokens: none is written in the page's CSS or script
        // outside the marked fallback block.
        let html = dash_html();
        let start = html.find(THEMES_START).expect("start marker");
        let end = html.find(THEMES_END).expect("end marker");
        let rest = format!("{}{}", &html[..start], &html[end..]);
        let hex = |s: &str| {
            s.char_indices().any(|(i, c)| {
                let after = &s[i + c.len_utf8()..];
                let digits = after.chars().take_while(char::is_ascii_hexdigit).count();
                let next = after[digits..].chars().next();
                c == '#'
                    && matches!(digits, 3 | 4 | 6 | 8)
                    && !next.is_some_and(|n| n.is_alphanumeric() || n == '-' || n == '_')
            })
        };
        let lines: Vec<&str> = rest
            .lines()
            .filter(|l| hex(l) || l.contains("rgb(") || l.contains("rgba(") || l.contains("hsl("))
            .collect();
        assert!(lines.is_empty(), "colours outside the theme: {lines:#?}");
    }
}
