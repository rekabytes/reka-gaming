//! `reka-api`. Env: DATABASE_URL (required), BIND_ADDR (default
//! 0.0.0.0:50100), REKA_AUTH_ISSUER and REKA_AUTH_CLIENT_ID (sign-in),
//! ADMIN_BIND_ADDR (the internal admin listener; required in production when
//! the admin is on).
//!
//! `reka-api keys ...` creates and lists activation keys; run it with no
//! further arguments for the usage. `reka-api healthcheck` asks the running server for `/health` and exits 0
//! when it answers. The Docker image uses it, since it has no curl.

use reka_api::config::Config;
use reka_api::{router, AppState, MIGRATOR};
use sqlx::postgres::PgPoolOptions;

fn fail(message: impl std::fmt::Display) -> ! {
    eprintln!("{message}");
    std::process::exit(1);
}

/// GET /health on this machine's port. Plain std, so it needs no runtime.
fn healthcheck() -> ! {
    use std::io::{Read, Write};
    let bind = std::env::var("BIND_ADDR").unwrap_or_else(|_| "0.0.0.0:50100".into());
    let port = bind.rsplit(':').next().unwrap_or("50100");
    let answer = (|| -> std::io::Result<String> {
        let address = format!("127.0.0.1:{port}");
        let timeout = std::time::Duration::from_secs(3);
        let addr = address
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
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("healthcheck") {
        healthcheck();
    }
    let config = Config::from_env().unwrap_or_else(|e| fail(e));
    let pool = PgPoolOptions::new()
        .max_connections(10)
        .connect(&config.database_url)
        .await
        .unwrap_or_else(|e| {
            fail(format!(
                "Could not connect to Postgres: {e}\nCheck DATABASE_URL and that the database is running."
            ))
        });
    MIGRATOR
        .run(&pool)
        .await
        .unwrap_or_else(|e| fail(format!("Could not apply the migrations: {e}")));
    match args.first().map(String::as_str) {
        None => {}
        Some("keys") => match reka_api::cli::keys(&pool, &args[1..]).await {
            Ok(text) => {
                println!("{text}");
                return;
            }
            Err(text) => fail(text),
        },
        Some(_) => fail(format!(
            "Run `reka-api` to start the server.\n\n{}",
            reka_api::cli::USAGE
        )),
    }
    if config.login.is_none() {
        eprintln!("REKA_AUTH_ISSUER and REKA_AUTH_CLIENT_ID are not set: sign-in is off.");
    }
    let bind = config.bind_addr.clone();
    let admin_bind = config.admin_bind_addr.clone();
    let listener = tokio::net::TcpListener::bind(&bind)
        .await
        .unwrap_or_else(|e| fail(format!("Could not listen on {bind}: {e}")));
    println!("reka-api listening on {bind}");
    let state = AppState::new(pool, config);
    if let Some(admin_bind) = admin_bind {
        let admin_listener = tokio::net::TcpListener::bind(&admin_bind)
            .await
            .unwrap_or_else(|e| fail(format!("Could not listen on {admin_bind}: {e}")));
        println!("reka-api admin API on {admin_bind} only");
        let admin_app = reka_api::admin_router(state.clone());
        tokio::spawn(async move {
            if let Err(e) = axum::serve(admin_listener, admin_app).await {
                fail(format!("The admin listener stopped: {e}"));
            }
        });
    }
    axum::serve(listener, router(state))
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await
        .unwrap_or_else(|e| fail(format!("The server stopped: {e}")));
}
