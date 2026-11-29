//! `reka-api keys ...`: create activation keys and see who uses them. Talks to
//! Postgres directly with DATABASE_URL, so it needs no admin login. Run it on
//! the server: `docker compose exec api reka-api keys list`.

use crate::keys::{self, date, KeyRow};
use sqlx::PgPool;

pub const USAGE: &str = "\
Usage:
  reka-api keys create --label TEXT [--count N] [--days N] [--devices N]
      Make N keys (default 1). --days: how long an activation lasts after
      the user redeems it (default: no end). --devices: PCs the key may be
      used on (default 1). Each key is printed once. Save it.
  reka-api keys list [FILTER]
      Every key, newest first. FILTER is a status (unused, active, expired,
      revoked) or part of a label or an email.
  reka-api keys show ID
      One key, with the account that redeemed it and the PCs it is bound to.
  reka-api keys revoke ID
      Stop a key. The account stays signed in but is no longer activated.";

fn flag(args: &[String], name: &str) -> Result<Option<String>, String> {
    match args.iter().position(|a| a == name) {
        None => Ok(None),
        Some(i) => args
            .get(i + 1)
            .filter(|v| !v.starts_with("--"))
            .cloned()
            .map(Some)
            .ok_or_else(|| format!("{name} needs a value.")),
    }
}

fn number<T>(args: &[String], name: &str, min: T, max: T) -> Result<Option<T>, String>
where
    T: std::str::FromStr + PartialOrd + std::fmt::Display + Copy,
{
    match flag(args, name)? {
        None => Ok(None),
        Some(text) => match text.parse::<T>() {
            Ok(n) if n >= min && n <= max => Ok(Some(n)),
            _ => Err(format!("{name} must be a number from {min} to {max}.")),
        },
    }
}

fn id(args: &[String]) -> Result<i64, String> {
    args.first()
        .and_then(|a| a.trim_start_matches('#').parse().ok())
        .ok_or_else(|| "Give the key's ID, as shown by `reka-api keys list`.".to_string())
}

fn who(row: &KeyRow) -> String {
    match (&row.email, &row.name) {
        (Some(email), Some(name)) => format!("{name} <{email}>"),
        (Some(email), None) => email.clone(),
        (None, Some(name)) => name.clone(),
        (None, None) if row.redeemed_at.is_some() => "(deleted account)".into(),
        (None, None) => "-".into(),
    }
}

fn opt_date(secs: Option<i64>) -> String {
    secs.map(date).unwrap_or_else(|| "-".into())
}

fn expiry(row: &KeyRow) -> String {
    match (row.expires_at, row.valid_days) {
        (Some(at), _) => date(at),
        (None, Some(days)) if row.redeemed_at.is_none() => format!("{days}d after use"),
        _ => "never".into(),
    }
}

pub fn table(rows: &[KeyRow]) -> String {
    let header = [
        "ID",
        "STATUS",
        "LABEL",
        "USED BY",
        "ACTIVATED",
        "EXPIRES",
        "PCS",
    ];
    let cells: Vec<[String; 7]> = rows
        .iter()
        .map(|r| {
            [
                r.id.to_string(),
                r.status.to_string(),
                r.label.clone(),
                who(r),
                opt_date(r.redeemed_at),
                expiry(r),
                if r.redeemed_at.is_some() {
                    format!("{}/{}", r.devices, r.max_devices)
                } else {
                    format!("-/{}", r.max_devices)
                },
            ]
        })
        .collect();
    let mut widths = header.map(str::len);
    for row in &cells {
        for (w, cell) in widths.iter_mut().zip(row) {
            *w = (*w).max(cell.chars().count());
        }
    }
    let line = |cols: Vec<&str>| {
        cols.iter()
            .zip(widths)
            .map(|(c, w)| format!("{c:<w$}"))
            .collect::<Vec<_>>()
            .join("  ")
            .trim_end()
            .to_string()
    };
    let mut out = vec![line(header.to_vec())];
    out.extend(
        cells
            .iter()
            .map(|r| line(r.iter().map(String::as_str).collect())),
    );
    out.join("\n")
}

/// Run `keys <args>`. Returns what to print, or an error message.
pub async fn keys(pool: &PgPool, args: &[String]) -> Result<String, String> {
    let db = |e: sqlx::Error| format!("The database refused the request: {e}");
    match args.first().map(String::as_str) {
        Some("create") => {
            let rest = &args[1..];
            let label = flag(rest, "--label")?
                .map(|l| l.trim().to_owned())
                .filter(|l| !l.is_empty() && l.chars().count() <= 100)
                .ok_or("Give the keys a --label of up to 100 characters, such as \"Discord giveaway\".")?;
            let count = number(rest, "--count", 1u32, 500)?.unwrap_or(1);
            let days = number(rest, "--days", 1i32, 36500)?;
            let devices = number(rest, "--devices", 1i32, 50)?.unwrap_or(1);
            let made = keys::create(pool, count, &label, days, devices)
                .await
                .map_err(db)?;
            let mut out = vec![format!(
                "Made {} key{} labelled \"{label}\". {}, up to {devices} PC{} each. They are not shown again.",
                made.len(),
                if made.len() == 1 { "" } else { "s" },
                match days {
                    Some(d) => format!("Each lasts {d} days after it is redeemed"),
                    None => "They never expire".into(),
                },
                if devices == 1 { "" } else { "s" },
            )];
            out.extend(made.iter().map(|k| format!("#{:<6} {}", k.id, k.key)));
            Ok(out.join("\n"))
        }
        Some("list") => {
            let rows = keys::list(pool, args.get(1).map(String::as_str))
                .await
                .map_err(db)?;
            if rows.is_empty() {
                return Ok(
                    "No keys match. Make one with `reka-api keys create --label TEXT`.".into(),
                );
            }
            let used = rows.iter().filter(|r| r.redeemed_at.is_some()).count();
            Ok(format!(
                "{}\n\n{} keys, {used} redeemed.",
                table(&rows),
                rows.len()
            ))
        }
        Some("show") => {
            let id = id(&args[1..])?;
            let row = keys::list(pool, None)
                .await
                .map_err(db)?
                .into_iter()
                .find(|r| r.id == id)
                .ok_or(format!("There is no key #{id}."))?;
            let mut out = vec![
                format!("Key #{}  {}", row.id, row.status),
                format!("Label      {}", row.label),
                format!("Created    {}", date(row.created_at)),
                format!("Used by    {}", who(&row)),
                format!("Activated  {}", opt_date(row.redeemed_at)),
                format!("Expires    {}", expiry(&row)),
                format!("PCs        {} of {}", row.devices, row.max_devices),
            ];
            for (name, machine, last) in keys::devices(pool, id).await.map_err(db)? {
                out.push(format!(
                    "           {name} ({machine}), last seen {}",
                    date(last)
                ));
            }
            Ok(out.join("\n"))
        }
        Some("revoke") => {
            let id = id(&args[1..])?;
            if keys::revoke(pool, id).await.map_err(db)? {
                Ok(format!(
                    "Revoked key #{id}. Its account is no longer activated."
                ))
            } else {
                Err(format!("There is no key #{id}."))
            }
        }
        _ => Err(USAGE.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn flags_read_their_value_and_check_the_range() {
        let a = args(&["--label", "Discord", "--count", "5", "--days"]);
        assert_eq!(flag(&a, "--label").unwrap().as_deref(), Some("Discord"));
        assert_eq!(number(&a, "--count", 1u32, 500).unwrap(), Some(5));
        assert!(flag(&a, "--days").is_err());
        assert!(number(&args(&["--count", "0"]), "--count", 1u32, 500).is_err());
        assert_eq!(number(&args(&[]), "--count", 1u32, 500).unwrap(), None);
    }

    #[test]
    fn the_table_lines_up_and_shows_who_used_a_key() {
        let row = KeyRow {
            id: 12,
            label: "Discord".into(),
            status: "active",
            max_devices: 3,
            valid_days: Some(365),
            created_at: 0,
            email: Some("player@example.com".into()),
            name: Some("Player".into()),
            redeemed_at: Some(1_795_996_800),
            expires_at: Some(1_795_996_800 + 365 * 86400),
            devices: 2,
            last_active: None,
            seller: None,
        };
        let unused = KeyRow {
            id: 13,
            status: "unused",
            email: None,
            name: None,
            redeemed_at: None,
            expires_at: None,
            devices: 0,
            ..row.clone()
        };
        let text = table(&[row, unused]);
        let lines: Vec<&str> = text.lines().collect();
        assert!(lines[0].starts_with("ID  STATUS"));
        assert!(lines[1].contains("Player <player@example.com>"));
        assert!(lines[1].contains("2026-11-30"));
        assert!(lines[1].contains("2/3"));
        assert!(lines[2].contains("365d after use"));
        assert_eq!(lines[1].find("Discord"), lines[2].find("Discord"));
    }
}
