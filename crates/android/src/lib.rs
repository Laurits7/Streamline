//! Streamline for Android (D-120): the web app in a window, connected to the user's own
//! Streamline server with a per-device token, like the desktop app (D-78) but online only:
//! no local replica or outbox, and no "this computer only" mode. The page reaches the
//! server only through the commands here, the same ones the desktop app has, so the web
//! app runs unchanged. Reminders and other notifications from the server are shown as
//! Android notifications while the app runs (also in the background, until Android stops it).

use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_opener::OpenerExt;

#[path = "../../desktop/src/remote.rs"]
#[allow(dead_code)]
mod remote;

/// What's kept on disk, in the app's private storage (no other app can read it).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Config {
    server: Option<String>,
    token_id: Option<String>,
    username: Option<String>,
    #[serde(default)]
    token: Option<String>,
}

#[derive(Default)]
struct App {
    config: Mutex<Config>,
    events: Mutex<Option<tauri::async_runtime::JoinHandle<()>>>,
    /// The page follows the live events (it opened them and hasn't closed them).
    page_listening: AtomicBool,
}

/// What the page asks for at start (the desktop app's shape; `mode` is never `local`).
#[derive(Serialize)]
struct Status {
    server: Option<String>,
    username: Option<String>,
    signed_in: bool,
    mode: Option<String>,
}

/// The answer to a request from the page (the desktop app's shape).
#[derive(Serialize)]
struct ApiResponse {
    status: u16,
    body: Value,
    /// The server couldn't be reached.
    offline: bool,
}

/// The desktop app's outbox report; there's no outbox here, so nothing is ever waiting.
#[derive(Serialize, Default)]
struct Report {
    pending: i64,
    sent: usize,
    conflicts: Vec<Value>,
    dropped: Vec<Value>,
}

fn config_path(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app
        .path()
        .app_data_dir()
        .map_err(|e| e.to_string())?
        .join("config.json"))
}

fn save_config(app: &AppHandle, c: &Config) -> Result<(), String> {
    let p = config_path(app)?;
    std::fs::create_dir_all(p.parent().unwrap()).map_err(|e| e.to_string())?;
    std::fs::write(&p, serde_json::to_vec_pretty(c).unwrap()).map_err(|e| e.to_string())
}

fn status_of(state: &App) -> Status {
    let c = state.config.lock().unwrap();
    Status {
        server: c.server.clone(),
        username: c.username.clone(),
        signed_in: c.token.is_some(),
        mode: c.server.as_ref().map(|_| "server".into()),
    }
}

fn credentials(state: &App) -> Option<(String, String)> {
    let c = state.config.lock().unwrap();
    Some((c.server.clone()?, c.token.clone()?))
}

#[tauri::command]
fn status(state: State<'_, App>) -> Status {
    status_of(&state)
}

/// Sign in once with the password to create a device token, then forget the password and
/// the session.
#[tauri::command]
async fn connect(
    app: AppHandle,
    state: State<'_, App>,
    server: String,
    username: String,
    password: String,
) -> Result<Status, String> {
    let server = remote::normalize_server(&server)?;
    let http = remote::client(Some(Duration::from_secs(20)));
    let unreachable = |e: reqwest::Error| format!("Can't reach {server}: {}", e.without_url());
    let res = http
        .post(remote::api_url(&server, "/auth/login")?)
        .json(&json!({"username": username, "password": password}))
        .send()
        .await
        .map_err(unreachable)?;
    match res.status().as_u16() {
        200 => {}
        401 | 403 => return Err("Wrong user name or password".into()),
        404 => return Err(format!("{server} doesn't look like a Streamline server")),
        429 => return Err("Too many attempts; wait a minute and try again".into()),
        s => return Err(format!("The server answered {s}")),
    }
    let cookie = res
        .headers()
        .get_all(reqwest::header::SET_COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .find(|v| v.starts_with("sl_session="))
        .and_then(|v| v.split(';').next())
        .ok_or("The server didn't start a session")?
        .to_string();
    let read = |bytes: Vec<u8>| serde_json::from_slice::<Value>(&bytes).map_err(|e| e.to_string());
    let res = http
        .post(remote::api_url(&server, "/tokens")?)
        .header(reqwest::header::COOKIE, &cookie)
        .json(&json!({"name": "Android app"}))
        .send()
        .await
        .map_err(unreachable)?
        .error_for_status()
        .map_err(|e| format!("Couldn't create a device token: {}", e.without_url()))?;
    let created = read(remote::read_limited(res).await?)?;
    let _ = http
        .post(remote::api_url(&server, "/auth/logout")?)
        .header(reqwest::header::COOKIE, &cookie)
        .send()
        .await;
    let token = created["token"]
        .as_str()
        .ok_or("No token in the answer")?
        .to_string();
    let config = Config {
        server: Some(server),
        token_id: created["info"]["id"].as_str().map(String::from),
        username: Some(username),
        token: Some(token),
    };
    save_config(&app, &config)?;
    *state.config.lock().unwrap() = config;
    start_events(&app);
    Ok(status_of(&state))
}

/// Sign out: revoke the device token on the server (if it can be reached), forget it here.
#[tauri::command]
async fn sign_out(app: AppHandle, state: State<'_, App>) -> Result<(), String> {
    if let Some(h) = state.events.lock().unwrap().take() {
        h.abort();
    }
    let c = state.config.lock().unwrap().clone();
    if let (Some(server), Some(token), Some(id)) = (&c.server, &c.token, &c.token_id) {
        let _ = remote::client(Some(Duration::from_secs(10)))
            .delete(remote::api_url(server, &format!("/tokens/{id}"))?)
            .bearer_auth(token)
            .send()
            .await;
    }
    let config = Config {
        server: c.server,
        ..Default::default()
    };
    save_config(&app, &config)?;
    *state.config.lock().unwrap() = config;
    Ok(())
}

/// A request from the page to the server's `/api/v1{path}`. Status 0 (`offline`) means the
/// server couldn't be reached.
#[tauri::command]
async fn api(
    state: State<'_, App>,
    method: String,
    path: String,
    body: Option<Value>,
) -> Result<ApiResponse, String> {
    if !matches!(method.as_str(), "GET" | "POST" | "PUT" | "PATCH" | "DELETE") {
        return Err("refused method".into());
    }
    remote::check_path(&path)?;
    let Some((server, token)) = credentials(&state) else {
        return Ok(ApiResponse {
            status: 401,
            body: json!({"title": "Not signed in"}),
            offline: false,
        });
    };
    let offline = || ApiResponse {
        status: 0,
        body: Value::Null,
        offline: true,
    };
    let url = remote::api_url(&server, &path)?;
    let method = reqwest::Method::from_bytes(method.as_bytes()).map_err(|e| e.to_string())?;
    let mut req = remote::client(Some(Duration::from_secs(60)))
        .request(method, url)
        .bearer_auth(token);
    if let Some(b) = &body {
        req = req.json(b);
    }
    let Ok(res) = req.send().await else {
        return Ok(offline());
    };
    let status = res.status().as_u16();
    let Ok(bytes) = remote::read_limited(res).await else {
        return Ok(offline());
    };
    let body = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap_or(Value::Null)
    };
    Ok(ApiResponse {
        status,
        body,
        offline: false,
    })
}

#[tauri::command]
fn outbox_status() -> Report {
    Report::default()
}

/// Files (exports, backups) aren't saved by the Android app yet.
#[tauri::command]
fn download() -> Result<String, String> {
    Err(
        "Downloads aren't available in the Android app yet; use Streamline in a browser for them"
            .into(),
    )
}

/// Links to other sites open in the browser.
#[tauri::command]
fn open_external(app: AppHandle, url: String) -> Result<(), String> {
    let parsed = reqwest::Url::parse(&url).map_err(|e| e.to_string())?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err("Only web links can be opened".into());
    }
    app.opener()
        .open_url(parsed.as_str(), None::<&str>)
        .map_err(|e| e.to_string())
}

/// The page follows live events: a fresh stream, so the server's `hello` reaches it and
/// it catches up.
#[tauri::command]
fn events_open(app: AppHandle, state: State<'_, App>) {
    state.page_listening.store(true, Ordering::Relaxed);
    start_events(&app);
}

/// The page stops following; the stream stays up for notifications.
#[tauri::command]
fn events_close(state: State<'_, App>) {
    state.page_listening.store(false, Ordering::Relaxed);
}

/// A notification from the server (`change` of kind `notification`), as an Android one.
/// Focus notifications are left to the timer on the screen, as in the web app.
fn notify(app: &AppHandle, data: &str) {
    let Ok(change) = serde_json::from_str::<Value>(data) else {
        return;
    };
    if change["kind"] != "notification" || change["data"]["kind"] == "focus" {
        return;
    }
    let n = &change["data"];
    let _ = app
        .notification()
        .builder()
        .title(n["title"].as_str().unwrap_or("Streamline"))
        .body(n["body"].as_str().unwrap_or(""))
        .show();
}

/// Follow the server's live events: pass them to the page while it listens
/// (`server-event`, with `server-stream` telling whether the stream is up) and show
/// notifications. Reconnects with a growing pause.
fn start_events(app: &AppHandle) {
    let state = app.state::<App>();
    if let Some(h) = state.events.lock().unwrap().take() {
        h.abort();
    }
    let app2 = app.clone();
    let handle = tauri::async_runtime::spawn(async move {
        let mut wait = 1u64;
        loop {
            let Some((server, token)) = credentials(&app2.state::<App>()) else {
                return;
            };
            let Ok(url) = remote::api_url(&server, "/events") else {
                return;
            };
            let listening = || app2.state::<App>().page_listening.load(Ordering::Relaxed);
            if let Ok(res) = remote::client(None)
                .get(url)
                .bearer_auth(&token)
                .send()
                .await
            {
                if res.status().as_u16() == 401 {
                    let _ = app2.emit(
                        "server-stream",
                        json!({"open": false, "unauthorized": true}),
                    );
                    return;
                }
                if res.status().is_success() {
                    let mut parser = remote::SseParser::default();
                    let mut stream = res.bytes_stream();
                    let mut opened = false;
                    while let Ok(Some(Ok(chunk))) =
                        tokio::time::timeout(Duration::from_secs(90), stream.next()).await
                    {
                        if !opened {
                            opened = true;
                            wait = 1;
                            let _ = app2.emit("server-stream", json!({"open": true}));
                        }
                        for (event, data) in parser.feed(&String::from_utf8_lossy(&chunk)) {
                            if event == "change" {
                                notify(&app2, &data);
                            }
                            if listening() {
                                let _ = app2
                                    .emit("server-event", json!({"event": event, "data": data}));
                            }
                        }
                    }
                }
            }
            let _ = app2.emit("server-stream", json!({"open": false}));
            tokio::time::sleep(Duration::from_secs(wait)).await;
            wait = (wait * 2).min(60);
        }
    });
    *state.events.lock().unwrap() = Some(handle);
}

/// Pages the window may show: the app's own (bundled) ones. Other web links open in the
/// browser.
fn own_page(url: &reqwest::Url) -> bool {
    matches!(url.scheme(), "tauri" | "asset")
        || matches!(url.host_str(), Some("tauri.localhost" | "localhost"))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(
            tauri::plugin::Builder::<tauri::Wry, ()>::new("navigation")
                .on_navigation(|webview, url| {
                    if own_page(url) {
                        return true;
                    }
                    if matches!(url.scheme(), "http" | "https") {
                        let _ = webview
                            .app_handle()
                            .opener()
                            .open_url(url.as_str(), None::<&str>);
                    }
                    false
                })
                .build(),
        )
        .manage(App::default())
        .invoke_handler(tauri::generate_handler![
            status,
            connect,
            sign_out,
            api,
            outbox_status,
            download,
            open_external,
            events_open,
            events_close
        ])
        .setup(|app| {
            let handle = app.handle().clone();
            if let Ok(p) = config_path(&handle)
                && let Ok(bytes) = std::fs::read(p)
                && let Ok(c) = serde_json::from_slice::<Config>(&bytes)
            {
                *app.state::<App>().config.lock().unwrap() = c;
            }
            // Ask once for permission to show notifications (Android 13 and later).
            if app.notification().permission_state().ok()
                != Some(tauri::plugin::PermissionState::Granted)
            {
                let _ = app.notification().request_permission();
            }
            start_events(&handle);
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while starting Streamline");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn own_pages_stay_in_the_app() {
        let u = |s: &str| reqwest::Url::parse(s).unwrap();
        assert!(own_page(&u("http://tauri.localhost/today")));
        assert!(own_page(&u("tauri://localhost/")));
        assert!(!own_page(&u("https://example.org/")));
    }

    #[test]
    fn config_keeps_the_token_and_forgets_unknown_fields() {
        let c: Config =
            serde_json::from_str(r#"{"server":"https://s","token":"t","extra":1}"#).unwrap();
        assert_eq!(c.token.as_deref(), Some("t"));
        assert_eq!(c.server.as_deref(), Some("https://s"));
    }
}
