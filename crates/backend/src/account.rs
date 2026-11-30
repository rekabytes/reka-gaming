//! Reka Bytes sign-in for the desktop app. The browser half follows Hibiscus
//! (`src/engine/reka.rs`): Authorization Code + PKCE (S256) with `state` and
//! `nonce`, in the system browser, with a loopback callback on
//! `http://127.0.0.1:{port}/oauth/callback`.
//!
//! The Reka API (`crates/api`) redeems the code, saves the user and returns
//! its own device session. The tokens go only to the Reka API and are kept in
//! `account.json` (owner-only on macOS) in Reka's settings folder.
//!
//! Every function here blocks. Call them from `async` Tauri commands.

use crate::{Code, Error, Result};
pub use reka_db::account::Me;
use reka_db::account::{ApiFailure, AuthConfig, Session, SessionRequest};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// The Reka API. A release build sets `REKA_API_URL` at compile time; a dev
/// build talks to `cargo run -p reka-api` on this machine.
pub fn api_url() -> String {
    std::env::var("REKA_API_URL")
        .ok()
        .or_else(|| option_env!("REKA_API_URL").map(str::to_owned))
        .unwrap_or_else(|| "http://127.0.0.1:50100".into())
        .trim_end_matches('/')
        .to_owned()
}

/// Loopback ports registered for the `reka-gaming` client. The issuer matches
/// redirect URIs exactly, so the first free one of these is used.
pub const PORTS: [u16; 3] = [50102, 50103, 50104];
const FILE: &str = "account.json";
const SIGN_IN_LIMIT: Duration = Duration::from_secs(600);

static CANCEL: AtomicBool = AtomicBool::new(false);

/// What `account.json` holds.
#[derive(Clone, Serialize, Deserialize)]
struct Stored {
    access: String,
    refresh: String,
    /// Unix seconds when the access token expires.
    expires: i64,
    me: Me,
    /// Unix seconds when the server last confirmed `me`.
    #[serde(default)]
    checked: i64,
    /// The server's message when the admin banned the account. Kept so the
    /// app stays locked offline too.
    #[serde(default)]
    banned: Option<String>,
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

// ---------- PKCE ----------

fn base64url(bytes: &[u8]) -> String {
    crate::install::base64(bytes)
        .trim_end_matches('=')
        .replace('+', "-")
        .replace('/', "_")
}

fn random() -> Result<String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| {
        Error::new(Code::Internal, "Reka could not start sign-in.").with_detail(e.to_string())
    })?;
    Ok(base64url(&bytes))
}

fn challenge(verifier: &str) -> String {
    base64url(&Sha256::digest(verifier.as_bytes()))
}

// ---------- this PC ----------

/// Pull `IOPlatformUUID` out of `ioreg -rd1 -c IOPlatformExpertDevice`.
#[cfg_attr(windows, allow(dead_code))] // used on macOS, tested everywhere
fn parse_ioreg(text: &str) -> Option<String> {
    let line = text.lines().find(|l| l.contains("\"IOPlatformUUID\""))?;
    let value = line.split('=').nth(1)?.trim().trim_matches('"').trim();
    (!value.is_empty()).then(|| value.to_owned())
}

/// Pull `MachineGuid` out of
/// `reg query HKLM\SOFTWARE\Microsoft\Cryptography /v MachineGuid`.
#[cfg_attr(not(windows), allow(dead_code))] // used on Windows, tested everywhere
fn parse_reg(text: &str) -> Option<String> {
    let line = text
        .lines()
        .find(|l| l.trim_start().starts_with("MachineGuid"))?;
    let value = line.split_whitespace().last()?;
    (value.len() >= 32).then(|| value.to_owned())
}

/// The operating system's ID for this PC, before hashing. It survives
/// reinstalling Reka and does not change with the network, unlike a MAC
/// address, which macOS and Windows randomise on Wi-Fi.
fn raw_machine_id() -> Option<String> {
    use std::process::Command;
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // reg.exe is a console program. Without this flag a black window
        // flashes on every launch, because the app asks for this ID at startup.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let out = Command::new("reg")
            .args([
                "query",
                r"HKLM\SOFTWARE\Microsoft\Cryptography",
                "/v",
                "MachineGuid",
                "/reg:64",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .ok()?;
        parse_reg(&String::from_utf8_lossy(&out.stdout))
    }
    #[cfg(not(windows))]
    {
        let out = Command::new("ioreg")
            .args(["-rd1", "-c", "IOPlatformExpertDevice"])
            .output()
            .ok()?;
        parse_ioreg(&String::from_utf8_lossy(&out.stdout))
    }
}

/// What the server sees of this PC: a salted SHA-256 of the OS machine ID, as
/// 64 lowercase hex characters. The raw ID never leaves the PC.
fn hash_machine(raw: &str) -> String {
    let digest = Sha256::digest(format!(
        "reka-gaming-machine-v1:{}",
        raw.trim().to_lowercase()
    ));
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

/// This PC's machine ID for the server, worked out once per run.
pub fn machine_id() -> Result<String> {
    static ID: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    ID.get_or_init(|| raw_machine_id().map(|raw| hash_machine(&raw)))
        .clone()
        .ok_or_else(|| {
            let mut error = Error::new(Code::Internal, "Reka could not identify this PC.");
            error.action = "Restart Reka. If it keeps happening, contact the Reka admin.".into();
            error
        })
}

// ---------- storage ----------

fn settings_dir() -> Result<PathBuf> {
    let base = if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("HOME")
            .map(|h| PathBuf::from(h).join("Library").join("Application Support"))
    };
    Ok(base
        .ok_or_else(|| Error::new(Code::Io, "Reka could not find its settings folder."))?
        .join("RekaGaming"))
}

fn file() -> Result<PathBuf> {
    Ok(settings_dir()?.join(FILE))
}

fn read() -> Option<Stored> {
    let text = std::fs::read_to_string(file().ok()?).ok()?;
    serde_json::from_str(&text).ok()
}

fn write(stored: &Stored) -> Result<()> {
    let path = file()?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let text = serde_json::to_string(stored).map_err(|e| {
        Error::new(Code::Internal, "Reka could not save the sign-in.").with_detail(e.to_string())
    })?;
    let temp = path.with_extension("json.tmp");
    {
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut out = options.open(&temp)?;
        out.write_all(text.as_bytes())?;
    }
    std::fs::rename(&temp, &path)?;
    Ok(())
}

fn forget() {
    if let Ok(path) = file() {
        let _ = std::fs::remove_file(path);
    }
}

// ---------- HTTP ----------

fn agent(secs: u64) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(secs)))
        .http_status_as_error(false)
        .max_redirects(0)
        .build()
        .into()
}

fn unreachable(detail: impl std::fmt::Display) -> Error {
    let mut error = Error::new(Code::Io, "Reka could not reach its account server.");
    error.action = "Check your connection, then try again.".into();
    error.with_detail(detail.to_string())
}

/// One JSON call. Returns the status and the body text.
fn call(
    method: &str,
    url: &str,
    bearer: Option<&str>,
    body: Option<String>,
) -> Result<(u16, String)> {
    let agent = agent(20);
    // The server ties each session to the PC that signed in, so every signed-in
    // request says which PC it comes from.
    let machine = bearer.and_then(|_| machine_id().ok());
    let mut response = match (method, body) {
        ("POST", body) => {
            let mut request = agent.post(url).header("content-type", "application/json");
            if let Some(token) = bearer {
                request = request.header("authorization", format!("Bearer {token}"));
            }
            if let Some(machine) = &machine {
                request = request.header(reka_db::account::MACHINE_HEADER, machine);
            }
            request.send(body.unwrap_or_default())
        }
        _ => {
            let mut request = agent.get(url);
            if let Some(token) = bearer {
                request = request.header("authorization", format!("Bearer {token}"));
            }
            if let Some(machine) = &machine {
                request = request.header(reka_db::account::MACHINE_HEADER, machine);
            }
            request.call()
        }
    }
    .map_err(|e| unreachable(format!("{url}: {e}")))?;
    let status = response.status().as_u16();
    let text = response
        .body_mut()
        .with_config()
        .limit(256 * 1024)
        .read_to_string()
        .map_err(|e| unreachable(format!("{url}: {e}")))?;
    Ok((status, text))
}

/// Turn a non-2xx API reply into our error, keeping the server's message and
/// next step when it sent one.
fn api_error(status: u16, text: &str) -> Error {
    match serde_json::from_str::<ApiFailure>(text) {
        Ok(failure) => {
            let code = if status == 429 {
                Code::RateLimited
            } else {
                Code::Io
            };
            let mut error = Error::new(code, failure.message);
            error.action = failure.action;
            error.with_detail(format!("HTTP {status} {}", failure.code))
        }
        Err(_) => unreachable(format!(
            "HTTP {status}: {}",
            text.chars().take(200).collect::<String>()
        )),
    }
}

fn parse<T: for<'de> Deserialize<'de>>(text: &str) -> Result<T> {
    serde_json::from_str(text).map_err(|e| {
        Error::new(
            Code::Internal,
            "The account server sent a reply Reka could not read.",
        )
        .with_detail(e.to_string())
    })
}

fn valid_session(session: &Session) -> bool {
    let token = |t: &str| {
        t.len() == 43
            && t.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
    };
    token(&session.access_token)
        && token(&session.refresh_token)
        && (1..=86400).contains(&session.expires_in)
}

// ---------- the browser callback ----------

struct Callback {
    code: Option<String>,
    state: Option<String>,
    error: Option<String>,
}

/// Read the query of `GET /oauth/callback?...`. Anything else is None.
fn parse_callback(request_line: &str) -> Option<Callback> {
    let mut parts = request_line.split_whitespace();
    if parts.next()? != "GET" {
        return None;
    }
    let target = parts.next()?;
    let url = url::Url::parse(&format!("http://127.0.0.1{target}")).ok()?;
    if url.path() != "/oauth/callback" {
        return None;
    }
    let mut callback = Callback {
        code: None,
        state: None,
        error: None,
    };
    for (key, value) in url.query_pairs() {
        match key.as_ref() {
            "code" => callback.code = Some(value.into_owned()),
            "state" => callback.state = Some(value.into_owned()),
            "error" => callback.error = Some(value.into_owned()),
            _ => {}
        }
    }
    Some(callback)
}

fn reply(stream: &mut TcpStream, status: &str, message: &str) {
    let body = format!(
        "<!doctype html><meta charset=utf-8><title>Reka Gaming</title>\
         <body style=\"background:#0b0d12;color:#e6e9f0;font:16px system-ui;display:grid;place-items:center;height:90vh\">\
         <p>{message}</p></body>"
    );
    let _ = write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\n\r\n{body}",
        body.len()
    );
}

fn bind() -> Result<(TcpListener, String)> {
    for port in PORTS {
        if let Ok(listener) = TcpListener::bind(("127.0.0.1", port)) {
            return Ok((listener, format!("http://127.0.0.1:{port}/oauth/callback")));
        }
    }
    let mut error = Error::new(
        Code::Io,
        "Sign-in needs a free port between 50102 and 50104.",
    );
    error.action = "Close other Reka windows that are signing in, then try again.".into();
    Err(error)
}

/// Wait for the browser to come back with a code for `state`.
fn wait_for_code(listener: &TcpListener, state: &str) -> Result<String> {
    listener.set_nonblocking(true)?;
    let deadline = Instant::now() + SIGN_IN_LIMIT;
    loop {
        if CANCEL.load(Ordering::SeqCst) {
            return Err(Error::new(Code::Cancelled, "Sign-in was cancelled."));
        }
        if Instant::now() > deadline {
            let mut error = Error::new(Code::Io, "Sign-in timed out.");
            error.action =
                "Start sign-in again and finish it in the browser within 10 minutes.".into();
            return Err(error);
        }
        let mut stream = match listener.accept() {
            Ok((stream, _)) => stream,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(200));
                continue;
            }
            Err(e) => return Err(e.into()),
        };
        let _ = stream.set_nonblocking(false);
        let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
        let mut buf = [0u8; 8192];
        let n = stream.read(&mut buf).unwrap_or(0);
        let text = String::from_utf8_lossy(&buf[..n]);
        let Some(callback) = text.lines().next().and_then(parse_callback) else {
            reply(&mut stream, "404 Not Found", "Nothing here.");
            continue;
        };
        if callback.state.as_deref() != Some(state) {
            // Not our sign-in: a stale tab or a forged link. Keep waiting.
            reply(
                &mut stream,
                "400 Bad Request",
                "This sign-in link is out of date. Go back to Reka Gaming.",
            );
            continue;
        }
        if let Some(error) = callback.error {
            reply(
                &mut stream,
                "200 OK",
                "Sign-in was not completed. You can close this tab.",
            );
            let mut failure =
                Error::new(Code::Cancelled, "Sign-in was not completed in the browser.");
            failure.action = "Start sign-in again when you are ready.".into();
            return Err(failure.with_detail(error));
        }
        match callback.code.filter(|c| !c.is_empty() && c.len() <= 4096) {
            Some(code) => {
                reply(
                    &mut stream,
                    "200 OK",
                    "Signed in. You can close this tab and go back to Reka Gaming.",
                );
                return Ok(code);
            }
            None => {
                reply(
                    &mut stream,
                    "400 Bad Request",
                    "The sign-in reply had no code. Go back to Reka Gaming and try again.",
                );
                return Err(Error::new(Code::Io, "The browser sent no sign-in code."));
            }
        }
    }
}

/// Open a URL in the default browser.
fn open_browser(url: &str) -> Result<()> {
    let status = if cfg!(windows) {
        std::process::Command::new("rundll32")
            .args(["url.dll,FileProtocolHandler", url])
            .status()
    } else {
        std::process::Command::new("open").arg(url).status()
    };
    match status {
        Ok(s) if s.success() => Ok(()),
        other => {
            let mut error = Error::new(Code::Io, "Reka could not open your browser.");
            error.action = "Set a default browser, then try again.".into();
            Err(error.with_detail(format!("{other:?}")))
        }
    }
}

fn device_name() -> String {
    let os = if cfg!(windows) { "Windows" } else { "Mac" };
    let host = std::env::var(if cfg!(windows) {
        "COMPUTERNAME"
    } else {
        "HOSTNAME"
    })
    .ok()
    .or_else(|| {
        std::process::Command::new("scutil")
            .args(["--get", "ComputerName"])
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
    })
    .unwrap_or_default();
    let host: String = host.chars().filter(|c| !c.is_control()).take(60).collect();
    if host.trim().is_empty() {
        format!("Reka Gaming on {os}")
    } else {
        format!("Reka Gaming on {}", host.trim())
    }
}

// ---------- the public surface ----------

/// Sign in with Reka Bytes in the browser. Blocks until the browser comes
/// back, the user cancels, or 10 minutes pass. Returns the account.
pub fn sign_in() -> Result<Me> {
    CANCEL.store(false, Ordering::SeqCst);
    let api = api_url();
    let (status, text) = call("GET", &format!("{api}/v1/auth"), None, None)?;
    if status != 200 {
        return Err(api_error(status, &text));
    }
    let config: AuthConfig = parse(&text)?;
    let (true, Some(issuer), Some(client_id)) = (config.enabled, config.issuer, config.client_id)
    else {
        let mut error = Error::new(Code::Io, "Reka Bytes sign-in is turned off on the server.");
        error.action = "Try again later.".into();
        return Err(error);
    };

    let discovery_url = format!(
        "{}/.well-known/openid-configuration",
        issuer.trim_end_matches('/')
    );
    let (status, text) = call("GET", &discovery_url, None, None)?;
    if status != 200 {
        return Err(unreachable(format!("{discovery_url}: HTTP {status}")));
    }
    let discovery: serde_json::Value = parse(&text)?;
    let mut url = discovery["authorization_endpoint"]
        .as_str()
        .and_then(|u| url::Url::parse(u).ok())
        .filter(|u| {
            u.scheme() == "https"
                || u.host_str() == Some("127.0.0.1")
                || u.host_str() == Some("localhost")
        })
        .ok_or_else(|| unreachable("the issuer sent no usable authorization_endpoint"))?;

    let (listener, redirect) = bind()?;
    let verifier = random()?;
    let state = random()?;
    let nonce = random()?;
    url.query_pairs_mut().extend_pairs([
        ("response_type", "code"),
        ("client_id", client_id.as_str()),
        ("redirect_uri", redirect.as_str()),
        ("scope", "openid profile email"),
        ("state", state.as_str()),
        ("nonce", nonce.as_str()),
        ("code_challenge", challenge(&verifier).as_str()),
        ("code_challenge_method", "S256"),
    ]);
    open_browser(url.as_str())?;
    let code = wait_for_code(&listener, &state)?;
    drop(listener);

    let body = serde_json::to_string(&SessionRequest {
        code,
        code_verifier: verifier,
        nonce,
        redirect_uri: redirect,
        device_name: device_name(),
        machine_id: machine_id()?,
    })
    .map_err(|e| {
        Error::new(Code::Internal, "Reka could not finish sign-in.").with_detail(e.to_string())
    })?;
    let (status, text) = call("POST", &format!("{api}/v1/auth/session"), None, Some(body))?;
    if status != 200 {
        return Err(api_error(status, &text));
    }
    let session: Session = parse(&text)?;
    if !valid_session(&session) {
        return Err(Error::new(
            Code::Internal,
            "The account server sent an invalid session.",
        ));
    }
    let me = match fetch_me(&api, &session.access_token)? {
        MeReply::Me(me) => me,
        MeReply::Banned(message) => {
            let mut error = Error::new(Code::InvalidInput, message);
            error.action = "Contact the Reka admin if you think this is a mistake.".into();
            return Err(error);
        }
        MeReply::SignedOut => {
            return Err(Error::new(
                Code::Io,
                "The new session was refused right away.",
            ))
        }
    };
    write(&Stored {
        access: session.access_token,
        refresh: session.refresh_token,
        expires: now() + session.expires_in,
        me: me.clone(),
        checked: now(),
        banned: None,
    })?;
    Ok(me)
}

/// Stop a sign-in that is waiting for the browser.
pub fn cancel_sign_in() {
    CANCEL.store(true, Ordering::SeqCst);
}

/// `GET /v1/me`. Ok(None) means the session is gone.
/// What `GET /v1/me` said.
enum MeReply {
    Me(Me),
    SignedOut,
    /// The admin banned the account; the server's message has the reason.
    Banned(String),
}

/// Read a 403 that means the account is banned.
fn banned_message(status: u16, text: &str) -> Option<String> {
    let failure: ApiFailure = serde_json::from_str(text).ok()?;
    (status == 403 && failure.code == reka_db::account::codes::ACCOUNT_BANNED)
        .then_some(failure.message)
}

fn fetch_me(api: &str, access: &str) -> Result<MeReply> {
    let (status, text) = call("GET", &format!("{api}/v1/me"), Some(access), None)?;
    if let Some(message) = banned_message(status, &text) {
        return Ok(MeReply::Banned(message));
    }
    match status {
        200 => parse(&text).map(MeReply::Me),
        401 => Ok(MeReply::SignedOut),
        _ => Err(api_error(status, &text)),
    }
}

/// Rotate the tokens. Ok(None) means the device was signed out elsewhere.
fn refresh(api: &str, stored: &Stored) -> Result<Option<Stored>> {
    let body = serde_json::json!({ "refresh_token": stored.refresh }).to_string();
    let (status, text) = call("POST", &format!("{api}/v1/auth/refresh"), None, Some(body))?;
    match status {
        200 => {
            let session: Session = parse(&text)?;
            if !valid_session(&session) {
                return Ok(None);
            }
            let next = Stored {
                access: session.access_token,
                refresh: session.refresh_token,
                expires: now() + session.expires_in,
                me: stored.me.clone(),
                checked: stored.checked,
                banned: stored.banned.clone(),
            };
            write(&next)?;
            Ok(Some(next))
        }
        401 => Ok(None),
        _ => Err(api_error(status, &text)),
    }
}

/// How long a saved activation keeps working while the server cannot be
/// reached. Past this the app asks to go online.
pub const OFFLINE_GRACE_SECONDS: i64 = 7 * 86400;
const GATE_FILE: &str = "gate.json";

/// What the app shows at launch. `locked` means the sign-in or key screen
/// comes before the tabs.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Gate {
    /// The server asks for an activated account.
    pub required: bool,
    pub me: Option<Me>,
    /// The server could not be reached; `me` is the saved copy.
    pub offline: bool,
    /// Offline for longer than the grace period.
    pub stale: bool,
    /// The admin banned the account: the server's message with the reason.
    /// The app is locked whether or not activation is required.
    pub banned: Option<String>,
    /// Activated, but this PC is not one the key is bound to.
    pub blocked: bool,
    pub locked: bool,
}

#[derive(Serialize, Deserialize, Default)]
struct GateCache {
    required: bool,
}

/// The server's `activation_required`, remembered so that blocking the server
/// does not unlock the app.
fn required() -> (bool, bool) {
    let path = settings_dir().map(|d| d.join(GATE_FILE));
    let cached = path
        .as_ref()
        .ok()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|t| serde_json::from_str::<GateCache>(&t).ok())
        .unwrap_or_default();
    match call("GET", &format!("{}/v1/auth", api_url()), None, None) {
        Ok((200, text)) => match serde_json::from_str::<AuthConfig>(&text) {
            Ok(config) => {
                if config.activation_required != cached.required {
                    if let Ok(path) = path {
                        if let Some(dir) = path.parent() {
                            let _ = std::fs::create_dir_all(dir);
                        }
                        let cache = GateCache {
                            required: config.activation_required,
                        };
                        let _ =
                            std::fs::write(path, serde_json::to_string(&cache).unwrap_or_default());
                    }
                }
                (config.activation_required, true)
            }
            Err(_) => (cached.required, false),
        },
        _ => (cached.required, false),
    }
}

/// Whether `me` holds an activation that has not run out on this clock.
pub fn is_active(me: &Me, at: i64) -> bool {
    match &me.activation {
        None => false,
        Some(activation) => activation.expires_at.map_or(true, |end| end > at),
    }
}

/// Decide the launch screen from what the server and the saved file said.
fn decide(
    required: bool,
    me: Option<Me>,
    banned: Option<String>,
    offline: bool,
    checked: i64,
    at: i64,
) -> Gate {
    let stale = offline && me.is_some() && at - checked > OFFLINE_GRACE_SECONDS;
    let active = me.as_ref().is_some_and(|m| is_active(m, at));
    let blocked = required && me.as_ref().is_some_and(|m| m.device_blocked);
    Gate {
        required,
        locked: banned.is_some() || (required && (!active || stale || blocked)),
        me,
        offline,
        stale,
        banned,
        blocked,
    }
}

/// The signed-in account as the server sees it now. The flag is false when
/// the server could not be reached and the saved copy is returned.
fn check() -> (Option<Stored>, bool) {
    let Some(mut stored) = read() else {
        return (None, true);
    };
    let api = api_url();
    if stored.expires <= now() + 60 {
        match refresh(&api, &stored) {
            Ok(Some(next)) => stored = next,
            Ok(None) => {
                forget();
                return (None, true);
            }
            Err(_) => return (Some(stored), false),
        }
    }
    let fetched = match fetch_me(&api, &stored.access) {
        // A 401 can be an access token that just expired: refresh once.
        Ok(MeReply::SignedOut) => match refresh(&api, &stored) {
            Ok(Some(next)) => {
                stored = next;
                fetch_me(&api, &stored.access)
            }
            Ok(None) => Ok(MeReply::SignedOut),
            Err(e) => Err(e),
        },
        other => other,
    };
    match fetched {
        Ok(MeReply::Me(me)) => {
            stored.me = me;
            stored.banned = None;
            stored.checked = now();
            let _ = write(&stored);
            (Some(stored), true)
        }
        Ok(MeReply::Banned(message)) => {
            stored.banned = Some(message);
            stored.checked = now();
            let _ = write(&stored);
            (Some(stored), true)
        }
        Ok(MeReply::SignedOut) => {
            forget();
            (None, true)
        }
        Err(_) => (Some(stored), false),
    }
}

/// What to show at launch: the tabs, the sign-in screen, the key screen, or
/// the banned or blocked notice.
pub fn gate() -> Gate {
    let (required, reached_config) = required();
    let (stored, reached) = check();
    let checked = stored.as_ref().map(|s| s.checked).unwrap_or(0);
    let banned = stored.as_ref().and_then(|s| s.banned.clone());
    decide(
        required,
        stored.map(|s| s.me),
        banned,
        !(reached && reached_config),
        checked,
        now(),
    )
}

/// Redeem an activation key for the signed-in account.
pub fn activate(key: &str) -> Result<Me> {
    let key = key.trim();
    if key.is_empty() {
        return Err(Error::new(
            Code::InvalidInput,
            "Type the activation key first.",
        ));
    }
    let mut stored = read().ok_or_else(|| {
        let mut error = Error::new(Code::InvalidInput, "You are signed out.");
        error.action = "Sign in with Reka Bytes, then enter the key.".into();
        error
    })?;
    let api = api_url();
    let body = serde_json::json!({ "key": key }).to_string();
    let signed_out = || {
        forget();
        let mut error = Error::new(Code::InvalidInput, "You are signed out.");
        error.action = "Sign in with Reka Bytes again, then enter the key.".into();
        error
    };
    if stored.expires <= now() + 60 {
        stored = refresh(&api, &stored)?.ok_or_else(signed_out)?;
    }
    let mut attempt = call(
        "POST",
        &format!("{api}/v1/activate"),
        Some(&stored.access),
        Some(body.clone()),
    )?;
    if attempt.0 == 401 {
        stored = refresh(&api, &stored)?.ok_or_else(signed_out)?;
        attempt = call(
            "POST",
            &format!("{api}/v1/activate"),
            Some(&stored.access),
            Some(body),
        )?;
    }
    let (status, text) = attempt;
    if status == 401 {
        return Err(signed_out());
    }
    if status != 200 {
        return Err(api_error(status, &text));
    }
    let me: Me = parse(&text)?;
    stored.me = me.clone();
    stored.checked = now();
    write(&stored)?;
    Ok(me)
}

/// Sign out here at once, then tell the server if it can be reached.
pub fn sign_out() -> Result<()> {
    let stored = read();
    forget();
    if let Some(stored) = stored {
        let body = serde_json::json!({ "refresh_token": stored.refresh }).to_string();
        let _ = call(
            "POST",
            &format!("{}/v1/auth/sign-out", api_url()),
            None,
            Some(body),
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkce_matches_the_rfc_7636_example() {
        // RFC 7636 appendix B.
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        assert_eq!(
            challenge(verifier),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    #[test]
    fn random_values_are_43_url_safe_characters() {
        let a = random().unwrap();
        assert_eq!(a.len(), 43);
        assert!(a
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b)));
        assert_ne!(a, random().unwrap());
    }

    #[test]
    fn the_callback_is_read_only_on_its_own_path() {
        let ok = parse_callback("GET /oauth/callback?code=abc&state=xyz HTTP/1.1").unwrap();
        assert_eq!(ok.code.as_deref(), Some("abc"));
        assert_eq!(ok.state.as_deref(), Some("xyz"));
        let denied =
            parse_callback("GET /oauth/callback?error=access_denied&state=s HTTP/1.1").unwrap();
        assert_eq!(denied.error.as_deref(), Some("access_denied"));
        assert!(parse_callback("GET /favicon.ico HTTP/1.1").is_none());
        assert!(parse_callback("POST /oauth/callback?code=a HTTP/1.1").is_none());
    }

    #[test]
    fn the_callback_waits_for_the_right_state() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let browser = std::thread::spawn(move || {
            let send = |path: &str| {
                let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
                write!(s, "GET {path} HTTP/1.1\r\nHost: x\r\n\r\n").unwrap();
                let mut out = String::new();
                let _ = s.read_to_string(&mut out);
                out
            };
            let stale = send("/oauth/callback?code=wrong&state=old");
            let good = send("/oauth/callback?code=right&state=fresh");
            (stale, good)
        });
        CANCEL.store(false, Ordering::SeqCst);
        assert_eq!(wait_for_code(&listener, "fresh").unwrap(), "right");
        let (stale, good) = browser.join().unwrap();
        assert!(stale.starts_with("HTTP/1.1 400"));
        assert!(good.contains("Signed in"));
    }

    #[test]
    fn api_failures_keep_the_server_message_and_next_step() {
        let error = api_error(
            401,
            r#"{"code":"sign_in_failed","message":"Reka Bytes sign-in could not be completed.","action":"Start sign-in again."}"#,
        );
        assert_eq!(error.message, "Reka Bytes sign-in could not be completed.");
        assert_eq!(error.action, "Start sign-in again.");
        let gateway = api_error(502, "<html>bad gateway</html>");
        assert_eq!(gateway.code, Code::Io);
        assert!(!gateway.action.is_empty());
    }

    fn me(expires_at: Option<Option<i64>>) -> Me {
        Me {
            id: "1".into(),
            name: None,
            email: Some("a@example.com".into()),
            email_verified: true,
            picture: None,
            device_name: "Mac".into(),
            first_sign_in: 0,
            last_sign_in: 0,
            device_blocked: false,
            activation: expires_at.map(|end| reka_db::account::Activation {
                label: "Test".into(),
                activated_at: 0,
                expires_at: end,
                max_devices: 3,
            }),
        }
    }

    #[test]
    fn the_gate_stays_open_until_the_server_asks_for_keys() {
        assert!(!decide(false, None, None, false, 0, 100).locked);
        assert!(!decide(false, None, None, true, 0, 100).locked);
    }

    #[test]
    fn the_gate_needs_a_sign_in_and_a_live_activation() {
        let at = 1_000_000;
        assert!(decide(true, None, None, false, at, at).locked);
        assert!(decide(true, Some(me(None)), None, false, at, at).locked);
        assert!(!decide(true, Some(me(Some(None))), None, false, at, at).locked);
        assert!(!decide(true, Some(me(Some(Some(at + 10)))), None, false, at, at).locked);
        // Expired on this clock, even if the server has not said so yet.
        assert!(decide(true, Some(me(Some(Some(at - 10)))), None, true, at, at).locked);
    }

    #[test]
    fn offline_use_lasts_seven_days_after_the_last_check() {
        let at = 10_000_000;
        let active = || Some(me(Some(None)));
        let fresh = decide(
            true,
            active(),
            None,
            true,
            at - OFFLINE_GRACE_SECONDS + 60,
            at,
        );
        assert!(fresh.offline && !fresh.stale && !fresh.locked);
        let stale = decide(
            true,
            active(),
            None,
            true,
            at - OFFLINE_GRACE_SECONDS - 60,
            at,
        );
        assert!(stale.stale && stale.locked);
    }

    #[test]
    fn a_ban_locks_the_app_even_when_keys_are_not_required() {
        let at = 1_000_000;
        let gate = decide(
            false,
            Some(me(Some(None))),
            Some("This account is banned: shared".into()),
            false,
            at,
            at,
        );
        assert!(gate.locked);
        assert_eq!(
            gate.banned.as_deref(),
            Some("This account is banned: shared")
        );
    }

    #[test]
    fn a_pc_the_key_is_not_bound_to_stays_locked() {
        let at = 1_000_000;
        let mut blocked = me(Some(None));
        blocked.device_blocked = true;
        let gate = decide(true, Some(blocked.clone()), None, false, at, at);
        assert!(gate.locked && gate.blocked);
        // Without the activation requirement, the PC lock does not apply.
        assert!(!decide(false, Some(blocked), None, false, at, at).locked);
    }

    #[test]
    fn the_machine_id_is_read_from_the_os_output() {
        let ioreg = r#"+-o J316sAP  <class IOPlatformExpertDevice>
    {
      "IOPlatformSerialNumber" = "ABC123"
      "IOPlatformUUID" = "1C2D3E4F-0000-1111-2222-333344445555"
    }"#;
        assert_eq!(
            parse_ioreg(ioreg).as_deref(),
            Some("1C2D3E4F-0000-1111-2222-333344445555")
        );
        let reg = "\r\nHKEY_LOCAL_MACHINE\\SOFTWARE\\Microsoft\\Cryptography\r\n    MachineGuid    REG_SZ    8f3c2a10-1b2c-4d5e-9f00-aabbccddeeff\r\n";
        assert_eq!(
            parse_reg(reg).as_deref(),
            Some("8f3c2a10-1b2c-4d5e-9f00-aabbccddeeff")
        );
        assert_eq!(parse_ioreg("nothing here"), None);
        assert_eq!(parse_reg("ERROR: not found"), None);
    }

    #[test]
    fn the_server_gets_a_salted_hash_not_the_raw_id() {
        let raw = "1C2D3E4F-0000-1111-2222-333344445555";
        let hashed = hash_machine(raw);
        assert!(reka_db::account::valid_machine_id(&hashed));
        assert!(!hashed.contains("1c2d3e4f"));
        // Case and spaces in the OS output do not change it.
        assert_eq!(hashed, hash_machine(&format!(" {} ", raw.to_lowercase())));
        assert_ne!(hashed, hash_machine("another-pc"));
    }

    #[test]
    fn this_mac_has_a_machine_id() {
        if cfg!(target_os = "macos") {
            assert!(reka_db::account::valid_machine_id(&machine_id().unwrap()));
        }
    }

    #[test]
    fn a_banned_reply_is_recognised() {
        let body =
            r#"{"code":"account_banned","message":"This account is banned: shared","action":"x"}"#;
        assert_eq!(
            banned_message(403, body).as_deref(),
            Some("This account is banned: shared")
        );
        assert_eq!(banned_message(401, body), None);
        assert_eq!(banned_message(403, "{}"), None);
    }

    #[test]
    fn the_api_url_has_no_trailing_slash() {
        assert!(!api_url().ends_with('/'));
    }
}
