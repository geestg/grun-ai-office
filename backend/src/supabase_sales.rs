use crate::sales_production::{WITA, adr};
use anyhow::{Context, Result, bail, ensure};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use chrono::{DateTime, FixedOffset, NaiveDate};
use reqwest::Url;
use serde::Deserialize;
use std::{
    env,
    fmt::Write as _,
    io::Write as _,
    process::{Command, Stdio},
};

pub(crate) const PILOT_DATE: NaiveDate = NaiveDate::from_ymd_opt(2026, 12, 22).unwrap();
const PROPERTY: &str = "GRÜN Uluwatu";
const KEY_ENV: &str = "GRUN_SUPABASE_RO_PUBLISHABLE_KEY";
const TOKEN_ENV: &str = "GRUN_SUPABASE_RO_ACCESS_TOKEN";
const UNAVAILABLE: &str = "data belum tersedia";
const COLUMNS: &str =
    "property,business_date,bookings,room_nights,revenue_booked_idr,last_loaded_at,is_complete";

pub(crate) struct SalesSource {
    endpoint: Url,
    credentials: Option<(String, String)>,
}

#[derive(Deserialize)]
struct DailySales {
    property: String,
    business_date: NaiveDate,
    bookings: Option<u64>,
    room_nights: Option<u64>,
    revenue_booked_idr: Option<u64>,
    last_loaded_at: Option<DateTime<FixedOffset>>,
    is_complete: bool,
}

fn setting(name: &str) -> Option<String> {
    env::var(name).ok().filter(|value| !value.is_empty())
}

fn safe_header(value: &str) -> bool {
    !value.is_empty()
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
}

fn user_access_token(value: &str) -> bool {
    safe_header(value)
        && value
            .split('.')
            .nth(1)
            .and_then(|payload| URL_SAFE_NO_PAD.decode(payload).ok())
            .and_then(|payload| serde_json::from_slice::<serde_json::Value>(&payload).ok())
            .is_some_and(|claims| {
                claims["role"] == "authenticated"
                    && claims["sub"].as_str().is_some_and(|sub| !sub.is_empty())
            })
}

impl SalesSource {
    pub(crate) fn from_env() -> Result<Option<Self>> {
        let mock = setting("GRUN_SUPABASE_RO_MOCK_URL");
        let base = setting("GRUN_SUPABASE_RO_URL");
        let view = setting("GRUN_SUPABASE_RO_VIEW");
        let key = setting(KEY_ENV);
        let token = setting(TOKEN_ENV);
        match (mock, base, view, key, token) {
            (None, None, None, None, None) => Ok(None),
            (Some(base), None, Some(view), None, None) => {
                ensure!(
                    crate::hermes::fixture_enabled(),
                    "Mock Supabase RO memerlukan mode fixture."
                );
                Ok(Some(Self::new(&base, &view, None)?))
            }
            (None, Some(base), Some(view), Some(key), Some(token)) => {
                ensure!(
                    key.starts_with("sb_publishable_")
                        && safe_header(&key)
                        && user_access_token(&token),
                    "Profil Supabase RO memerlukan publishable key dan access token pengguna baca."
                );
                ensure!(
                    !crate::hermes::fixture_enabled(),
                    "Pilih mode fixture atau Supabase RO."
                );
                Ok(Some(Self::new(&base, &view, Some((key, token)))?))
            }
            _ => {
                bail!("Konfigurasi Supabase RO belum lengkap atau mencampur mock dan akses aktual.")
            }
        }
    }

    fn new(base: &str, view: &str, credentials: Option<(String, String)>) -> Result<Self> {
        ensure!(
            view.starts_with(|c: char| c.is_ascii_lowercase())
                && view
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
                && !matches!(view, "all_reservation_list" | "_dlt_loads"),
            "Nama view agregat Supabase RO tidak valid."
        );
        let mut endpoint = Url::parse(base).context("URL Supabase RO tidak valid.")?;
        let allowed_host = match (
            credentials.is_some(),
            endpoint.scheme(),
            endpoint.host_str(),
        ) {
            (true, "https", Some(host)) => host
                .strip_suffix(".supabase.co")
                .is_some_and(|project| !project.is_empty() && !project.contains('.')),
            (false, "http", Some("127.0.0.1" | "[::1]")) => true,
            _ => false,
        };
        ensure!(
            allowed_host
                && endpoint.path() == "/"
                && endpoint.query().is_none()
                && endpoint.fragment().is_none()
                && endpoint.username().is_empty()
                && endpoint.password().is_none(),
            "Gunakan URL dasar HTTPS proyek Supabase atau URL mock HTTP loopback."
        );
        endpoint.set_path(&format!("/rest/v1/{view}"));
        endpoint
            .query_pairs_mut()
            .append_pair("select", COLUMNS)
            .append_pair("property", &format!("eq.{PROPERTY}"))
            .append_pair("business_date", &format!("eq.{PILOT_DATE}"))
            .append_pair("limit", "2");
        Ok(Self {
            endpoint,
            credentials,
        })
    }

    fn read(&self) -> Result<Option<DailySales>> {
        let mut child = Command::new("curl")
            .args([
                "--disable",
                "--silent",
                "--fail",
                "--connect-timeout",
                "3",
                "--max-time",
                "8",
                "--max-filesize",
                "8192",
                "--proto",
                if self.credentials.is_some() {
                    "=https"
                } else {
                    "=http"
                },
                "--request",
                "GET",
                "--config",
                "-",
            ])
            .env_remove(KEY_ENV)
            .env_remove(TOKEN_ENV)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .context("curl tidak tersedia untuk Supabase RO.")?;
        let sent = (|| -> std::io::Result<()> {
            let mut stdin = child.stdin.take().expect("stdin curl dibuat dengan pipe");
            writeln!(stdin, "url = \"{}\"", self.endpoint)?;
            if let Some((key, token)) = &self.credentials {
                writeln!(stdin, "header = \"apikey: {key}\"")?;
                writeln!(stdin, "header = \"Authorization: Bearer {token}\"")?;
            }
            Ok(())
        })();
        let received = child
            .wait_with_output()
            .context("Respons Supabase RO gagal dibaca.")?;
        sent.context("Permintaan Supabase RO gagal dikirim.")?;
        ensure!(
            received.status.success(),
            "Permintaan Supabase RO gagal (curl {}).",
            received.status.code().unwrap_or(-1)
        );
        let mut rows: Vec<DailySales> = serde_json::from_slice(&received.stdout).map_err(|_| {
            anyhow::anyhow!("Respons view Supabase RO tidak sesuai kontrak agregat.")
        })?;
        match rows.len() {
            0 => Ok(None),
            1 => {
                let row = rows.pop().unwrap();
                ensure!(
                    row.property == PROPERTY && row.business_date == PILOT_DATE,
                    "Respons view Supabase RO di luar cakupan pilot."
                );
                Ok(Some(row))
            }
            _ => {
                bail!("View Supabase RO menghasilkan lebih dari satu agregat untuk cakupan pilot.")
            }
        }
    }
}

fn count(value: Option<u64>) -> String {
    value.map_or_else(|| UNAVAILABLE.to_owned(), |n| n.to_string())
}

pub(crate) fn answer(out: &mut String, source: Option<&SalesSource>, now: DateTime<FixedOffset>) {
    let synthetic = if source.is_some_and(|s| s.credentials.is_none()) {
        " (sintetis)"
    } else {
        ""
    };
    writeln!(
        out,
        "## Sales Production · {PROPERTY}{synthetic}\n\nTanggal bisnis {PILOT_DATE} WITA.\n"
    )
    .unwrap();
    let row = match source.map(SalesSource::read).transpose() {
        Ok(row) => row.flatten(),
        Err(error) => {
            eprintln!("{error}");
            None
        }
    };
    let Some(row) = row else {
        writeln!(
            out,
            "Sales Production: {UNAVAILABLE}.\nWaktu pemuatan terakhir: {UNAVAILABLE}."
        )
        .unwrap();
        return;
    };
    let loaded = row.last_loaded_at.filter(|&loaded| loaded <= now);
    if !row.is_complete
        || now.date_naive() <= PILOT_DATE
        || loaded.is_none_or(|at| at.with_timezone(&WITA).date_naive() < PILOT_DATE)
        || row.bookings.is_none()
        || row.room_nights.is_none()
        || row.revenue_booked_idr.is_none()
    {
        out.push_str("Status: parsial.\n\n");
    }
    let revenue = row.revenue_booked_idr.map(|n| format!("IDR {n}"));
    let adr = adr(row.revenue_booked_idr, row.room_nights).map(|value| format!("IDR {value}"));
    let loaded = loaded.map(|at| {
        at.with_timezone(&WITA)
            .format("%Y-%m-%d %H:%M:%S WITA")
            .to_string()
    });
    writeln!(out, "- Booking: {}\n- Room nights: {}\n- Revenue booked: {}\n- ADR: {}\n- Waktu pemuatan terakhir: {}",
        count(row.bookings), count(row.room_nights), revenue.as_deref().unwrap_or(UNAVAILABLE),
        adr.as_deref().unwrap_or(UNAVAILABLE), loaded.as_deref().unwrap_or(UNAVAILABLE)).unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn endpoint_restricts_live_and_fixture_transports() {
        let create_live =
            |base, view| SalesSource::new(base, view, Some((String::new(), String::new())));
        assert!(create_live("https://example.supabase.co", "sales_production_daily_ro").is_ok());
        assert!(create_live("https://example.supabase.co", "all_reservation_list").is_err());
        assert!(create_live("http://127.0.0.1:5432", "sales_production_daily_ro").is_err());
        assert!(
            create_live(
                "https://example.supabase.co.example.org",
                "sales_production_daily_ro"
            )
            .is_err()
        );
        assert!(
            SalesSource::new("http://127.0.0.1:5432", "sales_production_daily_ro", None).is_ok()
        );
        assert!(
            SalesSource::new("http://example.test", "sales_production_daily_ro", None).is_err()
        );
    }

    #[test]
    fn rejects_elevated_api_role_in_place_of_user_token() {
        let token = |role| {
            format!(
                "header.{}.signature",
                URL_SAFE_NO_PAD.encode(format!(r#"{{"role":"{role}","sub":"user"}}"#))
            )
        };
        assert!(user_access_token(&token("authenticated")));
        assert!(!user_access_token(&token("service_role")));
        assert!(!user_access_token("sb_secret_example"));
    }
}
