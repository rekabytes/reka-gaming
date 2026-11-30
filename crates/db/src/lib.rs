//! Types shared between the API server and the desktop app. `account` holds the
//! shapes the API sends and the app reads, `admin_token` the console tokens both
//! server and admin sign and check, `time` the clock they all stamp with. The SQL
//! for them lives in `migrations/`.
//!
//! This crate holds no driver on purpose, so the desktop app never ships one.

pub mod account;
pub mod admin_token;
pub mod time;
