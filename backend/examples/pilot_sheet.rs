//! Uji pertama pilot lokal. Jalankan dari root repositori.
//! cargo run --locked --manifest-path backend/Cargo.toml --example pilot_sheet -- demo
//! cargo run --locked --manifest-path backend/Cargo.toml --example pilot_sheet -- live 2026-12-01 2026-12-03
//!
//! Mode live membaca WINDSOR_API_KEY dan WINDSOR_SHEET_ACCOUNT_ID dari lingkungan
//! atau .env lokal. Siapkan kolom stay_date, brand_id, bookings, room_revenue_idr
//! di Sheet uji. Mode live membutuhkan curl dengan dukungan HTTPS.

use anyhow::{Context, Result, bail, ensure};
use chrono::{NaiveDate, Utc};
use reqwest::Url;
use serde::Serialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    env,
    io::Write,
    process::{Command, Stdio},
};

const FIELDS: &str = "account_id,stay_date,brand_id,bookings,room_revenue_idr";
const ROW_LIMIT: usize = 1000;

#[derive(Debug, PartialEq, Eq)]
struct Metrics {
    bookings: Option<u64>,
    room_revenue_idr: Option<u64>,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum DataStatus {
    Complete,
    Incomplete,
    NoData,
}

#[derive(Debug, Serialize)]
struct Report {
    source: &'static str,
    status: DataStatus,
    start: String,
    end: String,
    data_from: Option<String>,
    data_through: Option<String>,
    retrieved_at_utc: String,
    rows: usize,
    incomplete_rows: usize,
    missing_days: u64,
    bookings: Option<u64>,
    room_revenue_idr: Option<u64>,
}

fn main() -> Result<()> {
    let args: Vec<_> = env::args().skip(1).collect();
    let (source, account, start, end, response) = match args.as_slice() {
        [mode] if mode == "demo" => (
            "synthetic_fixture",
            "demo".into(),
            date("2026-12-01")?,
            date("2026-12-03")?,
            fixture(),
        ),
        [mode, start, end] if mode == "live" => {
            let (start, end) = (date(start)?, date(end)?);
            ensure!(
                start <= end,
                "Tanggal awal harus mendahului atau sama dengan tanggal akhir."
            );
            dotenvy::dotenv().ok();
            let key = required_env("WINDSOR_API_KEY")?;
            let account = required_env("WINDSOR_SHEET_ACCOUNT_ID")?;
            let response = fetch_sheet(&key, &account)?;
            ("windsor_googlesheets", account, start, end, response)
        }
        _ => bail!("Gunakan argumen demo atau live TANGGAL_AWAL TANGGAL_AKHIR (YYYY-MM-DD)."),
    };
    let report = summarize(&response, source, &account, start, end)?;
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(())
}

fn required_env(name: &str) -> Result<String> {
    env::var(name)
        .ok()
        .filter(|value| !value.trim().is_empty())
        .with_context(|| format!("Isi {name} di lingkungan atau .env lokal."))
}

fn date(text: &str) -> Result<NaiveDate> {
    let parsed = NaiveDate::parse_from_str(text, "%Y-%m-%d")
        .map_err(|_| anyhow::anyhow!("Tanggal harus valid dan memakai format YYYY-MM-DD."))?;
    ensure!(
        parsed.format("%Y-%m-%d").to_string() == text,
        "Gunakan format tanggal YYYY-MM-DD."
    );
    Ok(parsed)
}

fn fetch_sheet(key: &str, account: &str) -> Result<Value> {
    let mut url = Url::parse("https://connectors.windsor.ai/googlesheets")?;
    let capped_rows = (ROW_LIMIT + 1).to_string();
    url.query_pairs_mut().extend_pairs([
        ("api_key", key),
        ("select_accounts", account),
        ("fields", FIELDS),
        ("_max_rows", &capped_rows),
        ("_renderer", "json"),
    ]);

    // URL berisi API key. Kirim melalui stdin curl agar tidak muncul di argumen proses.
    let mut child = Command::new("curl")
        .args([
            "--disable",
            "--silent",
            "--max-time",
            "45",
            "--max-filesize",
            "2097152",
            "--proto",
            "=https",
            "--write-out",
            "\n%{http_code}",
            "--config",
            "-",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .context("curl diperlukan untuk uji Windsor di laptop lokal.")?;
    let sent = writeln!(
        child.stdin.take().context("Stdin curl tidak tersedia.")?,
        "url = \"{url}\""
    );
    let output = child
        .wait_with_output()
        .context("Gagal menunggu respons Windsor.")?;
    sent.context("Gagal mengirim konfigurasi permintaan Windsor.")?;
    ensure!(
        output.status.success(),
        "Permintaan Windsor gagal di jaringan atau melebihi batas uji."
    );
    let response = std::str::from_utf8(&output.stdout)
        .map_err(|_| anyhow::anyhow!("Windsor tidak mengembalikan UTF-8."))?;
    let (body, code) = response
        .rsplit_once('\n')
        .context("Kode HTTP Windsor tidak tersedia.")?;
    match code {
        "200" => serde_json::from_str(body)
            .map_err(|_| anyhow::anyhow!("Respons Windsor bukan JSON yang valid.")),
        "401" | "403" => bail!("Windsor menolak akses. Periksa API key dan izin Sheet uji."),
        "429" => bail!("Windsor membatasi permintaan. Periksa kuota dan coba kembali."),
        _ => bail!("Windsor mengembalikan HTTP {code}."),
    }
}

fn metric(row: &Value, field: &str) -> Result<Option<u64>> {
    match row.get(field) {
        None => bail!("Kolom {field} tidak tersedia pada respons."),
        Some(Value::Null) => Ok(None),
        Some(Value::String(text)) if text.trim().is_empty() => Ok(None),
        Some(value) => value
            .as_u64()
            .or_else(|| value.as_str()?.trim().parse().ok())
            .map(Some)
            .with_context(|| format!("Kolom {field} harus bilangan bulat nonnegatif.")),
    }
}

fn sum(values: impl Iterator<Item = Option<u64>>) -> Result<Option<u64>> {
    let mut total = 0_u64;
    for value in values {
        let Some(value) = value else {
            return Ok(None);
        };
        total = total
            .checked_add(value)
            .context("Total metrik melebihi kapasitas.")?;
    }
    Ok(Some(total))
}

fn summarize(
    response: &Value,
    source: &'static str,
    account: &str,
    start: NaiveDate,
    end: NaiveDate,
) -> Result<Report> {
    ensure!(
        response.get("error").is_none_or(Value::is_null),
        "Windsor menolak permintaan. Periksa akun dan ID kolom di preview."
    );
    ensure!(start <= end, "Rentang tanggal terbalik.");
    let rows = response
        .get("data")
        .unwrap_or(response)
        .as_array()
        .context("Windsor tidak mengembalikan daftar data.")?;
    ensure!(rows.len() <= ROW_LIMIT, "Sheet melebihi batas baris pilot.");
    let mut unique = BTreeMap::new();
    for row in rows {
        ensure!(
            row["account_id"].as_str() == Some(account),
            "Respons tidak cocok dengan akun Sheet uji."
        );
        let day = date(
            row["stay_date"]
                .as_str()
                .context("Kolom stay_date wajib diisi.")?,
        )?;
        if day < start || day > end {
            continue;
        }
        let brand = row["brand_id"]
            .as_str()
            .map(str::trim)
            .filter(|brand| !brand.is_empty())
            .context("Kolom brand_id wajib diisi.")?;
        let values = Metrics {
            bookings: metric(row, "bookings")?,
            room_revenue_idr: metric(row, "room_revenue_idr")?,
        };
        if let Some(previous) = unique.insert((day, brand), values) {
            ensure!(
                unique[&(day, brand)] == previous,
                "Terdapat baris berbeda untuk merek dan tanggal yang sama."
            );
        }
    }

    let incomplete_rows = unique
        .values()
        .filter(|row| row.bookings.is_none() || row.room_revenue_idr.is_none())
        .count();
    let observed_days: BTreeSet<_> = unique.keys().map(|(day, _)| day).collect();
    let period_days = end.signed_duration_since(start).num_days() + 1;
    let missing_days = u64::try_from(period_days)? - u64::try_from(observed_days.len())?;
    let status = match (unique.len(), incomplete_rows, missing_days) {
        (0, _, _) => DataStatus::NoData,
        (_, 0, 0) => DataStatus::Complete,
        _ => DataStatus::Incomplete,
    };
    Ok(Report {
        source,
        status,
        start: start.to_string(),
        end: end.to_string(),
        data_from: unique.keys().next().map(|(day, _)| day.to_string()),
        data_through: unique.keys().next_back().map(|(day, _)| day.to_string()),
        retrieved_at_utc: Utc::now().to_rfc3339(),
        rows: unique.len(),
        incomplete_rows,
        missing_days,
        bookings: if unique.is_empty() {
            None
        } else {
            sum(unique.values().map(|row| row.bookings))?
        },
        room_revenue_idr: if unique.is_empty() {
            None
        } else {
            sum(unique.values().map(|row| row.room_revenue_idr))?
        },
    })
}

fn fixture() -> Value {
    let rows: Vec<_> = [
        ("01", 2, 1_200_000),
        ("02", 3, 1_800_000),
        ("03", 1, 600_000),
        ("04", 7, 4_200_000),
    ]
    .into_iter()
    .map(|(day, bookings, revenue)| {
        json!({
            "account_id": "demo", "stay_date": format!("2026-12-{day}"),
            "brand_id": "resort-demo", "bookings": bookings, "room_revenue_idr": revenue
        })
    })
    .collect();
    json!({"data": rows})
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(rows: &Value) -> Result<Report> {
        summarize(
            rows,
            "test",
            "demo",
            date("2026-12-01")?,
            date("2026-12-03")?,
        )
    }

    #[test]
    fn filters_period_and_counts_duplicate_once() {
        let mut rows = fixture();
        let duplicate = rows["data"][1].clone();
        rows["data"].as_array_mut().unwrap().push(duplicate);
        let result = report(&rows).unwrap();
        assert_eq!(result.status, DataStatus::Complete);
        assert_eq!(result.rows, 3);
        assert_eq!(result.bookings, Some(6));
        assert_eq!(result.room_revenue_idr, Some(3_600_000));
    }

    #[test]
    fn missing_value_and_empty_source_are_distinct_from_zero() {
        let mut rows = fixture();
        rows["data"][0]["room_revenue_idr"] = Value::Null;
        let result = report(&rows).unwrap();
        assert_eq!(result.status, DataStatus::Incomplete);
        assert_eq!(result.incomplete_rows, 1);
        assert_eq!(result.bookings, Some(6));
        assert_eq!(result.room_revenue_idr, None);
        let empty = report(&json!({"data": []})).unwrap();
        assert_eq!(empty.status, DataStatus::NoData);
        assert_eq!(empty.bookings, None);
        assert_eq!(empty.missing_days, 3);
    }

    #[test]
    fn rejects_other_accounts_conflicts_and_bad_schema() {
        let mut rows = fixture();
        rows["data"][0]["account_id"] = json!("foreign");
        assert!(report(&rows).is_err());

        let mut rows = fixture();
        let mut conflicting = rows["data"][0].clone();
        conflicting["bookings"] = json!("9");
        rows["data"].as_array_mut().unwrap().push(conflicting);
        assert!(report(&rows).is_err());
        assert!(report(&json!({"error": "Not authorized"})).is_err());
    }
}
