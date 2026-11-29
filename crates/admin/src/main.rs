//! `reka-admin`. Env: BACKEND_URL (required), ADMIN_TOKEN_SECRET and
//! ADMIN_URL_KEY (same as reka-api), SELLER_URL_KEY (the seller link; empty
//! turns the seller page off), ENV, BIND_ADDR (default 0.0.0.0:50105),
//! STATIC_DIR (the built pages). `reka-admin healthcheck` checks `/health`.

use reka_admin::config::Config;
use reka_admin::{router, AppState};

fn fail(message: impl std::fmt::Display) -> ! {
    eprintln!("{message}");
    std::process::exit(1);
}

fn healthcheck() -> ! {
    use std::io::{Read, Write};
    let bind = std::env::var("BIND_ADDR").unwrap_or_else(|_| "0.0.0.0:50105".into());
    let port = bind.rsplit(':').next().unwrap_or("50105");
    let answer = (|| -> std::io::Result<String> {
        let timeout = std::time::Duration::from_secs(3);
        let addr = format!("127.0.0.1:{port}")
            .parse()
            .map_err(|_| std::io::Error::other("bad address"))?;
        let mut stream = std::net::TcpStream::connect_timeout(&addr, timeout)?;
        stream.set_read_timeout(Some(timeout))?;
        write!(
            stream,
            "GET /health HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n"
        )?;
        let mut text = String::new();
        stream.read_to_string(&mut text)?;
        Ok(text)
    })();
    match answer {
        Ok(text) if text.starts_with("HTTP/1.1 200") => std::process::exit(0),
        Ok(text) => fail(format!("unhealthy: {}", text.lines().next().unwrap_or(""))),
        Err(e) => fail(format!("unhealthy: {e}")),
    }
}

#[tokio::main]
async fn main() {
    if std::env::args().nth(1).as_deref() == Some("healthcheck") {
        healthcheck();
    }
    let config = Config::from_env().unwrap_or_else(|e| fail(e));
    if !config.configured() {
        eprintln!("ADMIN_TOKEN_SECRET and ADMIN_URL_KEY are not set: the console answers 404.");
    }
    if !config.static_dir.join("index.html").is_file() {
        eprintln!(
            "No admin pages in {}. Build them with `npm run build` in crates/admin/frontend, or set STATIC_DIR.",
            config.static_dir.display()
        );
    }
    let bind = config.bind_addr.clone();
    let state = AppState::new(config).unwrap_or_else(|e| fail(e));
    let listener = tokio::net::TcpListener::bind(&bind)
        .await
        .unwrap_or_else(|e| fail(format!("Could not listen on {bind}: {e}")));
    println!("reka-admin listening on {bind}");
    axum::serve(listener, router(state))
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await
        .unwrap_or_else(|e| fail(format!("The server stopped: {e}")));
}
