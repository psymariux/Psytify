//! One-click desktop Spotify sign-in: opens Spotify's own login page in a clean, isolated browser
//! window (Chromium / Chrome / Brave / Edge / Vivaldi) using a private temporary profile and reads
//! the `sp_dc` cookie over loopback DevTools Protocol (`127.0.0.1`) the moment the listener finishes
//! signing in. The window closes and the temporary profile is deleted immediately afterward.
//!
//! No cookies from the listener's normal browser profile are ever read, and `sp_dc` is never
//! printed or included in errors. Manual `sp_dc` paste stays available as a fallback when no
//! Chromium-based browser is installed.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::sync::Notify;
use tokio_tungstenite::{connect_async, tungstenite::Message};
use uuid::Uuid;

use crate::error::AppError;

use super::{clean_cookie, error};

/// Prefix of ephemeral login profile folders inside the system temp directory.
const DATA_PREFIX: &str = "psytify-spotify-login-";
/// Stale folders left behind by a killed process are removed once older than this.
const STALE_AFTER: Duration = Duration::from_secs(60 * 60);
/// How long to wait for the browser to write `DevToolsActivePort`.
const STARTUP_TIMEOUT: Duration = Duration::from_secs(15);
/// Overall cap on one login window before giving up.
const LOGIN_TIMEOUT: Duration = Duration::from_secs(10 * 60);
/// How often to check `Storage.getCookies` while the listener signs in.
const POLL_EVERY: Duration = Duration::from_millis(400);
/// Timeout for a single CDP cookie query over loopback.
const CDP_REPLY_TIMEOUT: Duration = Duration::from_secs(3);

/// Kills the spawned login browser and wipes its temporary profile folder on drop.
struct BrowserGuard {
    child: Option<Child>,
    dir: PathBuf,
}

impl BrowserGuard {
    fn exited(&mut self) -> bool {
        self.child.as_mut().is_none_or(|child| matches!(child.try_wait(), Ok(Some(_))))
    }
}

impl Drop for BrowserGuard {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        remove_dir_best_effort(&self.dir);
    }
}

fn remove_dir_best_effort(dir: &Path) {
    for attempt in 0..5 {
        if std::fs::remove_dir_all(dir).is_ok() || !dir.exists() {
            return;
        }
        if attempt < 4 {
            std::thread::sleep(Duration::from_millis(80));
        }
    }
}

fn cleanup_stale_dirs() {
    let Ok(entries) = std::fs::read_dir(std::env::temp_dir()) else { return };
    let now = SystemTime::now();
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else { continue };
        if !name.starts_with(DATA_PREFIX) {
            continue;
        }
        let stale = entry
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| now.duration_since(t).ok())
            .is_some_and(|age| age > STALE_AFTER);
        if stale {
            let _ = std::fs::remove_dir_all(&path);
        }
    }
}

fn create_private_dir() -> Result<PathBuf, AppError> {
    let dir = std::env::temp_dir().join(format!("{DATA_PREFIX}{}", Uuid::new_v4()));
    std::fs::create_dir_all(&dir)
        .map_err(|_| error(0, "spotify_login", "Non riesco a preparare la finestra di accesso a Spotify."))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700));
    }
    Ok(dir)
}

/// Spotify's login page that redirects to `open.spotify.com` (setting `sp_dc`).
pub(crate) fn login_url(lang: &str) -> String {
    let safe = if !lang.is_empty()
        && lang.len() <= 12
        && lang.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
    {
        lang
    } else {
        "it"
    };
    format!("https://accounts.spotify.com/{safe}/login?continue=https%3A%2F%2Fopen.spotify.com%2F")
}

/// Parses Chromium's `DevToolsActivePort` file (`<port>\n<ws_path>`).
fn parse_devtools_active_port(text: &str) -> Option<(u16, String)> {
    let mut lines = text.lines();
    let port: u16 = lines.next()?.trim().parse().ok()?;
    let path = lines.next()?.trim();
    if port == 0 || !path.starts_with("/devtools/") {
        return None;
    }
    Some((port, path.to_owned()))
}

/// Extracts a valid `sp_dc` cookie for `.spotify.com` from a CDP `Storage.getCookies` response.
fn extract_sp_dc(response: &Value) -> Option<String> {
    let cookies = response["result"]["cookies"].as_array()?;
    cookies.iter().find_map(|cookie| {
        if cookie["name"].as_str()? != "sp_dc" {
            return None;
        }
        let domain = cookie["domain"].as_str().unwrap_or("").trim_start_matches('.');
        if domain != "spotify.com" && !domain.ends_with(".spotify.com") {
            return None;
        }
        clean_cookie(cookie["value"].as_str()?)
    })
}

/// Whether a Chromium-based browser is available for one-click login on this machine.
pub fn available() -> bool {
    find_browser().is_some()
}

fn find_browser() -> Option<PathBuf> {
    #[cfg(target_os = "linux")]
    {
        const NAMES: &[&str] = &[
            "chromium",
            "chromium-browser",
            "google-chrome",
            "google-chrome-stable",
            "brave",
            "brave-browser",
            "microsoft-edge",
            "microsoft-edge-stable",
            "vivaldi",
            "vivaldi-stable",
            "opera",
        ];
        if let Some(found) = find_in_path(NAMES) {
            return Some(found);
        }
        for name in NAMES {
            let candidate = PathBuf::from("/usr/bin").join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
        None
    }
    #[cfg(target_os = "macos")]
    {
        const PATHS: &[&str] = &[
            "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
            "/Applications/Chromium.app/Contents/MacOS/Chromium",
            "/Applications/Brave Browser.app/Contents/MacOS/Brave Browser",
            "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
            "/Applications/Vivaldi.app/Contents/MacOS/Vivaldi",
        ];
        PATHS.iter().map(PathBuf::from).find(|p| p.is_file())
    }
    #[cfg(target_os = "windows")]
    {
        const REL: &[&str] = &[
            r"Google\Chrome\Application\chrome.exe",
            r"Microsoft\Edge\Application\msedge.exe",
            r"BraveSoftware\Brave-Browser\Application\brave.exe",
            r"Vivaldi\Application\vivaldi.exe",
        ];
        for env_key in ["PROGRAMFILES", "PROGRAMFILES(X86)", "LOCALAPPDATA"] {
            if let Ok(base) = std::env::var(env_key) {
                for rel in REL {
                    let candidate = PathBuf::from(&base).join(rel);
                    if candidate.is_file() {
                        return Some(candidate);
                    }
                }
            }
        }
        find_in_path(&["chrome.exe", "msedge.exe", "brave.exe", "chromium.exe"])
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    {
        None
    }
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
fn find_in_path(names: &[&str]) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        for name in names {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

/// Opens a clean Spotify login window and resolves with the cleaned `sp_dc` cookie as soon as
/// Spotify sets it. Returns [`AppError::AuthCancelled`] if the listener closes the window or
/// cancels.
pub(crate) async fn sign_in(lang: &str, cancel: Arc<Notify>) -> Result<String, AppError> {
    let browser = find_browser().ok_or_else(|| {
        error(
            0,
            "spotify_no_browser",
            "Nessun browser Chromium trovato (Chrome, Chromium, Brave o Edge): incolla il cookie sp_dc qui sotto.",
        )
    })?;
    cleanup_stale_dirs();
    let dir = create_private_dir()?;
    let url = login_url(lang);
    let child = Command::new(&browser)
        .arg(format!("--app={url}"))
        .arg("--window-size=480,760")
        .arg(format!("--user-data-dir={}", dir.display()))
        .arg("--remote-debugging-port=0")
        .arg("--no-first-run")
        .arg("--no-default-browser-check")
        .arg("--disable-extensions")
        .arg("--disable-sync")
        .arg("--disable-default-apps")
        .arg("--new-window")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| error(0, "spotify_login", "Non riesco ad aprire la finestra di accesso a Spotify."))?;

    let mut guard = BrowserGuard { child: Some(child), dir: dir.clone() };
    let port_file = dir.join("DevToolsActivePort");
    let (port, ws_path) = wait_for_devtools_port(&port_file, &mut guard, &cancel).await?;
    let ws_url = format!("ws://127.0.0.1:{port}{ws_path}");
    poll_cdp_for_sp_dc(&ws_url, || guard.exited(), &cancel).await
}

async fn wait_for_devtools_port(
    port_file: &Path,
    guard: &mut BrowserGuard,
    cancel: &Notify,
) -> Result<(u16, String), AppError> {
    let deadline = tokio::time::Instant::now() + STARTUP_TIMEOUT;
    loop {
        if let Ok(text) = tokio::fs::read_to_string(port_file).await
            && let Some(parsed) = parse_devtools_active_port(&text)
        {
            return Ok(parsed);
        }
        if guard.exited() {
            return Err(AppError::AuthCancelled);
        }
        if tokio::time::Instant::now() >= deadline {
            return Err(error(
                0,
                "spotify_login",
                "La finestra del browser non risponde: riprova oppure incolla il cookie sp_dc.",
            ));
        }
        tokio::select! {
            () = cancel.notified() => return Err(AppError::AuthCancelled),
            () = tokio::time::sleep(Duration::from_millis(100)) => {}
        }
    }
}

async fn poll_cdp_for_sp_dc<F>(ws_url: &str, mut exited: F, cancel: &Notify) -> Result<String, AppError>
where
    F: FnMut() -> bool,
{
    let (mut ws, _) = tokio::select! {
        () = cancel.notified() => return Err(AppError::AuthCancelled),
        res = connect_async(ws_url) => res.map_err(|_| {
            error(0, "spotify_login", "Non riesco a leggere l'accesso dal browser: incolla il cookie sp_dc.")
        })?,
    };
    let deadline = tokio::time::Instant::now() + LOGIN_TIMEOUT;
    let mut seq: u64 = 0;

    loop {
        if exited() {
            return Err(AppError::AuthCancelled);
        }
        if tokio::time::Instant::now() >= deadline {
            return Err(AppError::Timeout);
        }
        seq += 1;
        let query = json!({ "id": seq, "method": "Storage.getCookies", "params": {} }).to_string();
        if ws.send(Message::Text(query.into())).await.is_err() {
            return Err(AppError::AuthCancelled);
        }
        let reply = read_cdp_reply(&mut ws, seq, cancel).await?;
        if let Some(cookie) = extract_sp_dc(&reply) {
            let _ = ws.close(None).await;
            return Ok(cookie);
        }
        tokio::select! {
            () = cancel.notified() => {
                let _ = ws.close(None).await;
                return Err(AppError::AuthCancelled);
            }
            () = tokio::time::sleep(POLL_EVERY) => {}
        }
    }
}

async fn read_cdp_reply<S>(ws: &mut S, expected_id: u64, cancel: &Notify) -> Result<Value, AppError>
where
    S: futures_util::Stream<Item = Result<Message, tokio_tungstenite::tungstenite::Error>> + Unpin,
{
    let deadline = tokio::time::Instant::now() + CDP_REPLY_TIMEOUT;
    loop {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        if remaining.is_zero() {
            return Ok(Value::Null);
        }
        let next = tokio::select! {
            () = cancel.notified() => return Err(AppError::AuthCancelled),
            msg = tokio::time::timeout(remaining, ws.next()) => msg,
        };
        match next {
            Ok(Some(Ok(Message::Text(text)))) => {
                if let Ok(value) = serde_json::from_str::<Value>(&text)
                    && value["id"].as_u64() == Some(expected_id)
                {
                    return Ok(value);
                }
            }
            Ok(Some(Ok(Message::Close(_))) | None) | Ok(Some(Err(_))) => {
                return Err(AppError::AuthCancelled);
            }
            Ok(Some(Ok(_))) => {}
            Err(_) => return Ok(Value::Null),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::net::TcpListener;
    use tokio_tungstenite::accept_async;

    #[test]
    fn devtools_port_and_sp_dc_cookie_are_parsed_strictly() {
        assert_eq!(
            parse_devtools_active_port("42501\n/devtools/browser/abc\n"),
            Some((42501, "/devtools/browser/abc".into()))
        );
        assert!(parse_devtools_active_port("0\n/devtools/browser/abc").is_none());
        assert!(parse_devtools_active_port("42501\n/not-devtools").is_none());

        let unrelated = json!({
            "id": 1,
            "result": { "cookies": [{ "name": "sp_dc", "value": "AQ1234567890", "domain": "evilspotify.com" }] }
        });
        assert!(extract_sp_dc(&unrelated).is_none());

        let valid = json!({
            "id": 2,
            "result": {
                "cookies": [
                    { "name": "other", "value": "123", "domain": ".spotify.com" },
                    { "name": "sp_dc", "value": "AQtest-cookie-1234567890", "domain": ".spotify.com" }
                ]
            }
        });
        assert_eq!(extract_sp_dc(&valid).as_deref(), Some("AQtest-cookie-1234567890"));
    }

    #[tokio::test]
    async fn cdp_polling_returns_sp_dc_as_soon_as_login_sets_it() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let mut ws = accept_async(stream).await.unwrap();
            let mut polls = 0u32;
            while let Some(Ok(Message::Text(text))) = ws.next().await {
                let req: Value = serde_json::from_str(&text).unwrap();
                let id = req["id"].as_u64().unwrap();
                polls += 1;
                let cookies = if polls < 2 {
                    json!([])
                } else {
                    json!([{ "name": "sp_dc", "value": "AQlive-cookie-987654321", "domain": ".spotify.com" }])
                };
                let reply = json!({ "id": id, "result": { "cookies": cookies } }).to_string();
                let _ = ws.send(Message::Text(reply.into())).await;
            }
        });

        let cancel = Notify::new();
        let url = format!("ws://{addr}/devtools/browser/test");
        let cookie = poll_cdp_for_sp_dc(&url, || false, &cancel).await.unwrap();
        assert_eq!(cookie, "AQlive-cookie-987654321");
    }

    #[tokio::test]
    async fn cancelling_stops_cdp_polling_promptly() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let mut ws = accept_async(stream).await.unwrap();
            while let Some(Ok(Message::Text(text))) = ws.next().await {
                let req: Value = serde_json::from_str(&text).unwrap();
                let reply = json!({ "id": req["id"], "result": { "cookies": [] } }).to_string();
                let _ = ws.send(Message::Text(reply.into())).await;
            }
        });

        let cancel = Arc::new(Notify::new());
        let trigger = Arc::clone(&cancel);
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(80)).await;
            trigger.notify_one();
        });
        let url = format!("ws://{addr}/devtools/browser/test");
        let result = poll_cdp_for_sp_dc(&url, || false, &cancel).await;
        assert_eq!(result, Err(AppError::AuthCancelled));
    }
}
