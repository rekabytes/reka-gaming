//! The loopback half of sign-in: a listener on 127.0.0.1 waits for the browser
//! to return with the code, then answers the page the user sees.

use super::{CANCEL, PORTS, SIGN_IN_LIMIT};
use crate::{Code, Error, Result};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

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

pub(super) fn bind() -> Result<(TcpListener, String)> {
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
pub(super) fn wait_for_code(listener: &TcpListener, state: &str) -> Result<String> {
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
pub(super) fn open_browser(url: &str) -> Result<()> {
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

pub(super) fn device_name() -> String {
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

#[cfg(test)]
mod tests {
    use super::*;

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
        // Send both requests before the wait starts. A separate thread that
        // stalls between connect and write lets the listener's 5-second read
        // timeout fire, and the connection then answers 404 instead of 400.
        // That flaked the macOS CI runner on 2026-11-30. A real stale tab
        // behaves like this: the request is already in the socket.
        let send = |path: &str| -> TcpStream {
            let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
            write!(s, "GET {path} HTTP/1.1\r\nHost: x\r\n\r\n").unwrap();
            s
        };
        let mut stale_conn = send("/oauth/callback?code=wrong&state=old");
        let mut good_conn = send("/oauth/callback?code=right&state=fresh");
        CANCEL.store(false, Ordering::SeqCst);
        assert_eq!(wait_for_code(&listener, "fresh").unwrap(), "right");
        // The listener closed both sockets; replies written before the close
        // stay readable.
        let mut stale = String::new();
        let _ = stale_conn.read_to_string(&mut stale);
        let mut good = String::new();
        let _ = good_conn.read_to_string(&mut good);
        assert!(stale.starts_with("HTTP/1.1 400"), "{stale}");
        assert!(good.contains("Signed in"), "{good}");
    }
}
