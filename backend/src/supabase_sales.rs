use crate::{sales_production::{WITA, adr}, vhp::Direct};
use anyhow::{Context, Result, bail, ensure};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use chrono::{DateTime, FixedOffset, NaiveDate};
use reqwest::Url;
use serde::{Deserialize, Deserializer, de::DeserializeOwned};
use std::{
    env,
    fmt::Write as _,
    io::Write as _,
    process::{Command, Stdio},
};

mod period;
mod session;
pub(crate) use period::{Produced, answer_period, coverage, pilot_coverage};
use session::Profile;

pub(crate) const PILOT_DATE: NaiveDate = NaiveDate::from_ymd_opt(2026, 12, 22).unwrap();
const PROPERTY: &str = "GRÜN Uluwatu";
const PILOT_VIEW: &str = "ai_office_sales_uluwatu_pilot";
const PICK_UP_VIEW: &str = "ai_office_sales_uluwatu_pickup_pilot";
const PILOT_READER_ROLE: &str = "ai_office_uluwatu_reader";
const KEY_ENV: &str = "GRUN_SUPABASE_RO_PUBLISHABLE_KEY";
const TOKEN_ENV: &str = "GRUN_SUPABASE_RO_ACCESS_TOKEN";
const UNAVAILABLE: &str = "data belum tersedia";
const COLUMNS: &str =
    "property,business_date,bookings,room_nights,revenue_booked_idr,last_loaded_at,is_complete";
const PILOT_COLUMNS: &str = "property,business_date:booking_date,bookings:booking,room_nights,revenue_booked_idr:revenue_booked::text,last_loaded_at";

pub(crate) struct SalesSource {
    endpoint: Url,
    v3_endpoint: Option<Url>,
    credentials: Option<Credentials>,
    /// Simpanan VHP langsung, untuk tanggal dan properti di luar cakupan view.
    direct: Option<Direct>,
}

enum Credentials {
    Static { key: String, token: String },
    Managed(Profile),
}

#[derive(Deserialize)]
struct Scope<T> {
    property: String,
    business_date: NaiveDate,
    #[serde(flatten)]
    data: T,
}

#[derive(Deserialize)]
pub(crate) struct DailySales {
    pub(crate) bookings: Option<u64>,
    pub(crate) room_nights: Option<u64>,
    #[serde(default, deserialize_with = "whole_idr")]
    pub(crate) revenue_booked_idr: Option<u64>,
    pub(crate) last_loaded_at: Option<DateTime<FixedOffset>>,
    is_complete: Option<bool>,
}

pub(crate) fn whole_idr<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Option<u64>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Amount {
        Integer(u64),
        Text(String),
    }

    match Option::<Amount>::deserialize(deserializer)? {
        None => Ok(None),
        Some(Amount::Integer(amount)) => Ok(Some(amount)),
        Some(Amount::Text(amount)) => {
            let whole = match amount.split_once('.') {
                Some((whole, fraction))
                    if !fraction.is_empty() && fraction.bytes().all(|digit| digit == b'0') =>
                {
                    whole
                }
                Some(_) => return Err(serde::de::Error::custom("IDR must be a whole amount")),
                None => &amount,
            };
            whole.parse().map(Some).map_err(serde::de::Error::custom)
        }
    }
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

fn token_claims(value: &str) -> Option<serde_json::Value> {
    if !safe_header(value) {
        return None;
    }
    value
        .split('.')
        .nth(1)
        .and_then(|payload| URL_SAFE_NO_PAD.decode(payload).ok())
        .and_then(|payload| serde_json::from_slice::<serde_json::Value>(&payload).ok())
}

fn user_access_token(value: &str, view: &str) -> bool {
    token_claims(value).is_some_and(|claims| {
        (claims["role"] == "authenticated"
            || (view == PILOT_VIEW && claims["role"] == PILOT_READER_ROLE))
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
        let v3 = setting("GRUN_SUPABASE_RO_V3_VIEW");
        let mut source = if let Some(path) = setting("GRUN_SUPABASE_RO_PROFILE") {
            ensure!(
                [mock, base, view, key, token].iter().all(Option::is_none),
                "Pisahkan profil kelola sesi dari konfigurasi Supabase RO lama atau mock."
            );
            let profile = Profile::open(path.into())?;
            let base = profile.base.clone();
            Some(Self::new(
                &base,
                PILOT_VIEW,
                Some(Credentials::Managed(profile)),
            )?)
        } else {
            Self::from_settings(mock, base, view, key, token)?
        };
        if let Some(view) = v3 {
            let source = source
                .as_mut()
                .context("View v3 memerlukan profil Supabase RO.")?;
            source.configure_v3(&view)?;
        }
        if let Some(source) = source.as_mut() {
            source.direct = Direct::from_env()?;
        }
        Ok(source)
    }

    fn from_settings(
        mock: Option<String>,
        base: Option<String>,
        view: Option<String>,
        key: Option<String>,
        token: Option<String>,
    ) -> Result<Option<Self>> {
        Ok(match (mock, base, view, key, token) {
            (None, None, None, None, None) => None,
            (Some(base), None, Some(view), None, None) => {
                ensure!(
                    crate::hermes::fixture_enabled(),
                    "Mock Supabase RO memerlukan mode fixture."
                );
                Some(Self::new(&base, &view, None)?)
            }
            (None, Some(base), Some(view), Some(key), Some(token)) => {
                ensure!(
                    key.starts_with("sb_publishable_")
                        && safe_header(&key)
                        && user_access_token(&token, &view),
                    "Profil Supabase RO memerlukan publishable key dan access token pengguna baca."
                );
                ensure!(
                    !crate::hermes::fixture_enabled(),
                    "Pilih mode fixture atau Supabase RO."
                );
                Some(Self::new(
                    &base,
                    &view,
                    Some(Credentials::Static { key, token }),
                )?)
            }
            _ => {
                bail!("Konfigurasi Supabase RO belum lengkap atau mencampur mock dan akses aktual.")
            }
        })
    }

    fn configure_v3(&mut self, view: &str) -> Result<()> {
        let pilot_pick_up = view == PICK_UP_VIEW;
        ensure!(
            match &self.credentials {
                None => true,
                Some(Credentials::Static { token, .. }) => {
                    !pilot_pick_up && view != period::VIEW && user_access_token(token, view)
                }
                Some(Credentials::Managed(_)) => pilot_pick_up,
            },
            "Access token pengguna baca tidak sesuai dengan view Supabase RO v3."
        );
        let columns = if pilot_pick_up {
            crate::sales_v3::PICK_UP_COLUMNS
        } else {
            crate::sales_v3::COLUMNS
        };
        let mut endpoint = self.endpoint.clone();
        configure_view(&mut endpoint, view, columns, "business_date")?;
        self.v3_endpoint = Some(endpoint);
        Ok(())
    }

    fn new(base: &str, view: &str, credentials: Option<Credentials>) -> Result<Self> {
        ensure!(
            credentials.is_none() || view != period::VIEW,
            "View Sales Production periode hanya tersedia untuk fixture."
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
        let (columns, date_column) = if view == PILOT_VIEW {
            (PILOT_COLUMNS, "booking_date")
        } else {
            (COLUMNS, "business_date")
        };
        configure_view(&mut endpoint, view, columns, date_column)?;
        Ok(Self {
            endpoint,
            v3_endpoint: None,
            credentials,
            direct: None,
        })
    }

    /// Sumber tanpa server, untuk memeriksa simpanan VHP langsung.
    #[cfg(test)]
    pub(crate) fn only_direct(direct: Direct) -> Self {
        Self { direct: Some(direct), ..Self::new("http://127.0.0.1:9", PILOT_VIEW, None).unwrap() }
    }

    pub(crate) fn direct(&self) -> Option<&Direct> {
        self.direct.as_ref()
    }

    /// Kode penolakan bila Supabase sudah menolak sesi yang sedang dipakai.
    pub(crate) fn refused(&self) -> Option<String> {
        match &self.credentials {
            Some(Credentials::Managed(profile)) => profile.refused(),
            _ => None,
        }
    }

    pub(crate) fn refresh_session(&self) -> Result<()> {
        let Some(Credentials::Managed(profile)) = &self.credentials else {
            bail!("Refresh memerlukan profil kelola sesi Supabase RO.");
        };
        profile.access_token(true)?;
        Ok(())
    }

    fn read_rows<T: DeserializeOwned>(
        &self,
        endpoint: &Url,
        max_size: &str,
    ) -> Result<Vec<Scope<T>>> {
        let credentials = match &self.credentials {
            Some(Credentials::Static { key, token }) => Some((key.as_str(), token.clone())),
            Some(Credentials::Managed(profile)) => {
                Some((profile.key.as_str(), profile.access_token(false)?))
            }
            None => None,
        };
        let received = supabase_request(
            endpoint,
            credentials
                .as_ref()
                .map(|(key, token)| (*key, Some(token.as_str()))),
            None,
            max_size,
        )?;
        serde_json::from_slice(&received)
            .map_err(|_| anyhow::anyhow!("Respons view Supabase RO tidak sesuai kontrak agregat."))
    }

    fn read<T: DeserializeOwned>(&self, endpoint: &Url) -> Result<Option<T>> {
        let mut rows = self.read_rows::<T>(endpoint, "8192")?;
        match rows.len() {
            0 => Ok(None),
            1 => {
                let row = rows.pop().unwrap();
                ensure!(
                    row.property == PROPERTY && row.business_date == PILOT_DATE,
                    "Respons view Supabase RO di luar cakupan pilot."
                );
                Ok(Some(row.data))
            }
            _ => {
                bail!("View Supabase RO menghasilkan lebih dari satu agregat untuk cakupan pilot.")
            }
        }
    }
}

fn supabase_request(
    endpoint: &Url,
    credentials: Option<(&str, Option<&str>)>,
    body: Option<&str>,
    max_size: &str,
) -> Result<Vec<u8>> {
    let mut child = Command::new("curl")
        .args([
            "--disable",
            "--silent",
            // Refresh sesi membaca sendiri statusnya, supaya penolakan terbedakan dari gangguan jaringan.
            if body.is_some() { "--no-fail" } else { "--fail" },
            "--write-out",
            if body.is_some() { "\n%{http_code}" } else { "" },
            "--connect-timeout",
            "3",
            "--max-time",
            "8",
            "--max-filesize",
            max_size,
            "--proto",
            if credentials.is_some() {
                "=https"
            } else {
                "=http"
            },
            "--request",
            if body.is_some() { "POST" } else { "GET" },
            // Handshake TLS kadang macet. Hanya GET yang diulang: refresh token berganti setiap dipakai.
            "--retry",
            if body.is_some() { "0" } else { "4" },
            "--retry-delay",
            "1",
            "--retry-max-time",
            "20",
            "--config",
            "-",
        ])
        .env_remove(KEY_ENV)
        .env_remove(TOKEN_ENV)
        .env_remove("GRUN_SUPABASE_RO_REFRESH_TOKEN")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .context("curl tidak tersedia untuk Supabase RO.")?;
    let sent = (|| -> std::io::Result<()> {
        let mut stdin = child.stdin.take().expect("stdin curl dibuat dengan pipe");
        writeln!(stdin, "url = \"{endpoint}\"")?;
        if let Some((key, token)) = credentials {
            writeln!(stdin, "header = \"apikey: {key}\"")?;
            if let Some(token) = token {
                writeln!(stdin, "header = \"Authorization: Bearer {token}\"")?;
            }
        }
        if let Some(body) = body {
            writeln!(stdin, "header = \"Content-Type: application/json\"")?;
            writeln!(
                stdin,
                "data-binary = {}",
                serde_json::Value::String(body.into())
            )?;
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
    if body.is_none() {
        return Ok(received.stdout);
    }
    let at = received.stdout.iter().rposition(|byte| *byte == b'\n').context("Respons Supabase Auth tidak lengkap.")?;
    let status = std::str::from_utf8(&received.stdout[at + 1..]).ok().and_then(|text| text.trim().parse().ok()).unwrap_or(0);
    session::outcome(status, &received.stdout[..at])?;
    Ok(received.stdout[..at].to_vec())
}

fn configure_view(endpoint: &mut Url, view: &str, columns: &str, date_column: &str) -> Result<()> {
    ensure!(
        view.starts_with(|c: char| c.is_ascii_lowercase())
            && view
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
            && !matches!(view, "all_reservation_list" | "_dlt_loads"),
        "Nama view agregat Supabase RO tidak valid."
    );
    endpoint.set_query(None);
    endpoint.set_path(&format!("/rest/v1/{view}"));
    endpoint
        .query_pairs_mut()
        .append_pair("select", columns)
        .append_pair("property", &format!("eq.{PROPERTY}"))
        .append_pair(date_column, &format!("eq.{PILOT_DATE}"))
        .append_pair("limit", "2");
    Ok(())
}

pub(crate) fn append_v3(
    out: &mut String,
    source: Option<&SalesSource>,
    now: DateTime<FixedOffset>,
    daily: Option<&DailySales>,
    channels_only: bool,
) {
    let data = source
        .and_then(|source| {
            source
                .v3_endpoint
                .as_ref()
                .map(|endpoint| (source, endpoint))
        })
        .and_then(|(source, endpoint)| match source.read(endpoint) {
            Ok(data) => data,
            Err(error) => {
                eprintln!("{error}");
                None
            }
        });
    if channels_only {
        crate::sales_v3::pick_up_section(out, data.as_ref(), now, daily);
    } else {
        crate::sales_v3::render(out, data.as_ref(), now, daily);
    }
}

fn count(value: Option<u64>) -> String {
    value.map_or_else(|| UNAVAILABLE.to_owned(), |n| n.to_string())
}

pub(crate) fn answer(
    out: &mut String,
    source: Option<&SalesSource>,
    now: DateTime<FixedOffset>,
) -> Option<DailySales> {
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
    let row = match source
        .map(|source| source.read::<DailySales>(&source.endpoint))
        .transpose()
    {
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
        if synthetic.is_empty() {
            pilot_coverage(out);
        }
        return None;
    };
    if !synthetic.is_empty() {
        out.push_str("Sumber fixture sintetis.\n\n");
    } else {
        out.push_str("Sumber agregat VHP via Supabase grun-resorts.\n\n");
    }
    let loaded = row.last_loaded_at.filter(|&loaded| loaded <= now);
    if synthetic.is_empty() && loaded.is_none() {
        out.push_str("Metrik produksi dan waktu pemuatan terakhir: data belum tersedia.\n");
        return None;
    }
    if row.is_complete != Some(true)
        || now.date_naive() <= PILOT_DATE
        || loaded.is_none_or(|at| at.with_timezone(&WITA).date_naive() < PILOT_DATE)
        || row.bookings.is_none()
        || row.room_nights.is_none()
        || row.revenue_booked_idr.is_none()
    {
        out.push_str("Status: parsial (kelengkapan belum terverifikasi).\n\n");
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
    Some(row)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn endpoint_restricts_live_and_fixture_transports() {
        let create_live = |base, view| {
            SalesSource::new(
                base,
                view,
                Some(Credentials::Static {
                    key: String::new(),
                    token: String::new(),
                }),
            )
        };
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
    fn a_refresh_reads_its_own_status_through_curl() {
        use std::io::Read;
        let ask = |status: &'static str, body: &'static str| {
            let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let endpoint = Url::parse(&format!("http://{}/auth/v1/token", server.local_addr().unwrap())).unwrap();
            let served = std::thread::spawn(move || {
                let (mut stream, _) = server.accept().unwrap();
                let _ = stream.read(&mut [0; 4096]).unwrap();
                write!(stream, "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
            });
            let found = supabase_request(&endpoint, None, Some("{}"), "8192");
            served.join().unwrap();
            found
        };
        assert_eq!(ask("200 OK", "{\"a\":\n1}").unwrap(), b"{\"a\":\n1}");
        let refused = ask("400 Bad Request", r#"{"error_code":"session_expired"}"#).unwrap_err();
        assert_eq!(refused.downcast_ref::<session::Refused>().unwrap().0, "session_expired");
        let busy = ask("503 Service Unavailable", "sibuk").unwrap_err();
        assert!(busy.downcast_ref::<session::Refused>().is_none() && busy.to_string().contains("503"), "{busy:#}");
    }

    #[test]
    fn rejects_elevated_api_role_in_place_of_user_token() {
        let token = |role| {
            format!(
                "header.{}.signature",
                URL_SAFE_NO_PAD.encode(format!(r#"{{"role":"{role}","sub":"user"}}"#))
            )
        };
        assert!(user_access_token(&token("authenticated"), PILOT_VIEW));
        assert!(user_access_token(&token(PILOT_READER_ROLE), PILOT_VIEW));
        assert!(!user_access_token(
            &token(PILOT_READER_ROLE),
            "sales_production_v3_ro"
        ));
        assert!(!user_access_token(&token("service_role"), PILOT_VIEW));
        assert!(!user_access_token("sb_secret_example", PILOT_VIEW));
    }

    #[test]
    fn pilot_uses_booking_date_and_reads_exact_idr_without_completion_flag() {
        let source = SalesSource::new("http://127.0.0.1:5432", PILOT_VIEW, None).unwrap();
        let query: std::collections::HashMap<_, _> = source.endpoint.query_pairs().collect();
        assert_eq!(
            source.endpoint.path(),
            "/rest/v1/ai_office_sales_uluwatu_pilot"
        );
        assert_eq!(query["booking_date"], "eq.2026-12-22");
        assert_eq!(query["property"], "eq.GRÜN Uluwatu");
        assert_eq!(query["select"], PILOT_COLUMNS);
        assert!(!query.contains_key("business_date"));

        let row: DailySales =
            serde_json::from_str(r#"{"revenue_booked_idr":"5700000.00"}"#).unwrap();
        assert_eq!(row.revenue_booked_idr, Some(5700000));
        assert_eq!(row.is_complete, None);
        assert!(serde_json::from_str::<DailySales>(r#"{"revenue_booked_idr":"3.01"}"#).is_err());
    }
}
