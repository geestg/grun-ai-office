//! Pilot LinkedIn Organic melalui Windsor. Jalankan dari root repositori.
//! cargo run --locked --manifest-path backend/Cargo.toml --example pilot_linkedin -- live 2026-12-01 2026-12-03 14539215,89683553

use anyhow::{Context, Result, bail, ensure};
use chrono::{NaiveDate, Utc};
use reqwest::Url;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    env,
    io::Write,
    process::{Command, Stdio},
};

const METRIC: &str = "account_analytics_impression_count";
const FIELDS: &str = "date,account_id,account_analytics_impression_count";
const ROW_LIMIT: usize = 1000;

#[allow(dead_code)]
fn main() -> Result<()> {
    let args: Vec<_> = env::args().skip(1).collect();
    let [mode, start, end, ids] = args.as_slice() else {
        bail!("Gunakan live TANGGAL_AWAL TANGGAL_AKHIR ID1,ID2.");
    };
    ensure!(mode == "live", "Gunakan mode live.");
    println!("{}", serde_json::to_string_pretty(&run(start, end, ids)?)?);
    Ok(())
}

pub(crate) fn run(start: &str, end: &str, ids: &str) -> Result<Value> {
    let start = date(start)?;
    let end = date(end)?;
    ensure!(
        start <= end,
        "Tanggal akhir harus sama dengan atau setelah tanggal awal."
    );
    let accounts: BTreeSet<_> = ids.split(',').map(str::trim).collect();
    ensure!(
        accounts.len() == ids.split(',').count()
            && accounts
                .iter()
                .all(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit())),
        "Masukkan Account ID numerik yang unik, dipisahkan koma."
    );
    let days = usize::try_from((end - start).num_days() + 1)?;
    ensure!(
        days <= ROW_LIMIT / accounts.len(),
        "Rentang dan jumlah akun melebihi batas 1000 baris."
    );

    dotenvy::dotenv().ok();
    let key = env::var("WINDSOR_API_KEY")
        .ok()
        .filter(|key| !key.trim().is_empty())
        .context("Isi WINDSOR_API_KEY di lingkungan atau .env lokal.")?;
    let selected = accounts.iter().copied().collect::<Vec<_>>().join(",");
    let payload = fetch(key.trim(), &selected, start, end)?;
    summarize(&payload, &accounts, start, end, days)
}

fn date(text: &str) -> Result<NaiveDate> {
    let date = NaiveDate::parse_from_str(text, "%Y-%m-%d")
        .map_err(|_| anyhow::anyhow!("Gunakan tanggal yang valid dalam format YYYY-MM-DD."))?;
    ensure!(date.to_string() == text, "Gunakan format YYYY-MM-DD.");
    Ok(date)
}

fn fetch(key: &str, accounts: &str, start: NaiveDate, end: NaiveDate) -> Result<Value> {
    let mut url = Url::parse("https://connectors.windsor.ai/linkedin_organic")?;
    url.query_pairs_mut().extend_pairs([
        ("api_key", key),
        ("select_accounts", accounts),
        ("date_from", &start.to_string()),
        ("date_to", &end.to_string()),
        ("fields", FIELDS),
        ("_max_rows", &(ROW_LIMIT + 1).to_string()),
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
        .env_remove("GRUN_DRIVE_ACCESS_TOKEN")
        .env_remove("WINDSOR_API_KEY")
        .env_remove("GRUN_GOOGLE_CLIENT_ID")
        .env_remove("GRUN_GOOGLE_CLIENT_SECRET")
        .env_remove("GRUN_GOOGLE_REFRESH_TOKEN")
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
        "401" | "403" => {
            bail!("Windsor menolak akses. Periksa API key dan izin kedua halaman LinkedIn.")
        }
        "429" => bail!("Windsor membatasi permintaan. Periksa kuota dan coba kembali."),
        _ => bail!("Windsor mengembalikan HTTP {code}."),
    }
}

fn impressions(value: &Value) -> Result<Option<u64>> {
    if value.is_null() {
        return Ok(None);
    }
    if let Some(count) = value.as_u64().or_else(|| value.as_str()?.parse().ok()) {
        return Ok(Some(count));
    }
    // Windsor juga mengirim hitungan utuh sebagai angka desimal seperti 5.0.
    let count = value
        .as_f64()
        .or_else(|| value.as_str()?.parse().ok())
        .context("Tayangan Windsor bukan angka.")?;
    ensure!(
        count >= 0.0 && count.fract() == 0.0 && count < (1_u64 << 53) as f64,
        "Tayangan Windsor harus bilangan bulat nonnegatif dalam rentang presisi JSON."
    );
    Ok(Some(count as u64))
}

fn summarize(
    payload: &Value,
    accounts: &BTreeSet<&str>,
    start: NaiveDate,
    end: NaiveDate,
    days: usize,
) -> Result<Value> {
    let rows = payload
        .get("data")
        .unwrap_or(payload)
        .as_array()
        .context("Respons Windsor tidak memuat daftar baris data.")?;
    ensure!(
        rows.len() <= ROW_LIMIT,
        "Respons melebihi batas baris pilot."
    );
    let mut by_account: BTreeMap<_, BTreeMap<_, _>> =
        accounts.iter().map(|&id| (id, BTreeMap::new())).collect();
    for row in rows {
        let raw_id = row
            .get("account_id")
            .context("Account ID tidak tersedia.")?;
        let numeric_id = raw_id.as_u64().map(|id| id.to_string());
        let id = raw_id
            .as_str()
            .or(numeric_id.as_deref())
            .context("Account ID tidak valid.")?;
        let daily = by_account
            .get_mut(id)
            .context("Windsor mengembalikan akun di luar cakupan.")?;
        let day = date(
            row["date"]
                .as_str()
                .context("Tanggal Windsor tidak tersedia.")?,
        )?;
        ensure!(
            (start..=end).contains(&day),
            "Tanggal Windsor berada di luar periode uji."
        );
        let value = impressions(row.get(METRIC).context("Kolom tayangan tidak tersedia.")?)?;
        ensure!(
            daily.insert(day, value).is_none(),
            "Windsor mengembalikan baris akun dan tanggal ganda."
        );
    }

    let mut complete = true;
    let mut results = Vec::new();
    for (id, daily) in by_account {
        let missing_days = days - daily.len();
        let null_days = daily.values().filter(|count| count.is_none()).count();
        let account_complete = missing_days == 0 && null_days == 0;
        complete &= account_complete;
        let total = if account_complete {
            Some(daily.values().flatten().try_fold(0_u64, |total, count| {
                total
                    .checked_add(*count)
                    .context("Total tayangan melampaui batas.")
            })?)
        } else {
            None
        };
        let daily: Vec<_> = daily
            .into_iter()
            .map(|(day, count)| json!({"date": day.to_string(), "impressions": count}))
            .collect();
        results.push(json!({
            "account_id": id,
            "total_impressions": total,
            "missing_days": missing_days,
            "null_days": null_days,
            "daily": daily,
        }));
    }
    Ok(json!({
        "source": "windsor_linkedin_organic",
        "status": if complete { "complete" } else { "incomplete" },
        "start": start.to_string(),
        "end": end.to_string(),
        "retrieved_at_utc": Utc::now().to_rfc3339(),
        "rows": rows.len(),
        "accounts": results,
    }))
}
