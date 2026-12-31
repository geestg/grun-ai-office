//! Render laporan HTML dari keluaran JSON contoh pilot_sheet.
//! Jalankan dari root repositori dengan key OpenAI khusus Rust:
//! cargo run --locked --manifest-path backend/Cargo.toml --example pilot_sheet -- demo |
//!     cargo run --locked --manifest-path backend/Cargo.toml --example pilot_report -- data/grun-pilot.html

use anyhow::{Context, Result, bail, ensure};
use chrono::{DateTime, NaiveDate};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{
    env, fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    time::Duration,
};
use tempfile::NamedTempFile;

const MAX_JSON_BYTES: usize = 64 * 1024;

#[derive(Deserialize, Serialize)]
struct Metrics {
    source: String,
    status: String,
    start: String,
    end: String,
    data_from: String,
    data_through: String,
    retrieved_at_utc: String,
    rows: u64,
    incomplete_rows: u64,
    missing_days: u64,
    bookings: u64,
    room_revenue_idr: u64,
}

impl Metrics {
    fn read(mut input: impl Read) -> Result<Self> {
        let mut bytes = Vec::new();
        input
            .by_ref()
            .take(MAX_JSON_BYTES as u64 + 1)
            .read_to_end(&mut bytes)?;
        ensure!(bytes.len() <= MAX_JSON_BYTES, "JSON pilot terlalu besar.");
        let metrics: Self = serde_json::from_slice(&bytes).map_err(|_| {
            anyhow::anyhow!("Masukan harus berupa JSON pilot_sheet dengan seluruh metrik tersedia.")
        })?;
        ensure!(
            matches!(
                metrics.source.as_str(),
                "synthetic_fixture" | "windsor_googlesheets"
            ),
            "Sumber JSON pilot tidak dikenal."
        );
        ensure!(
            metrics.status == "complete"
                && metrics.incomplete_rows == 0
                && metrics.missing_days == 0,
            "Data pilot belum lengkap. Laporan sebelumnya dipertahankan."
        );
        let start = NaiveDate::parse_from_str(&metrics.start, "%Y-%m-%d")?;
        let end = NaiveDate::parse_from_str(&metrics.end, "%Y-%m-%d")?;
        let days = (end - start).num_days() + 1;
        ensure!(
            days > 0
                && metrics.rows >= days as u64
                && metrics.start == metrics.data_from
                && metrics.end == metrics.data_through,
            "Cakupan tanggal JSON pilot tidak sesuai dengan periode permintaan."
        );
        DateTime::parse_from_rfc3339(&metrics.retrieved_at_utc)
            .context("Waktu pengambilan data pilot tidak valid.")?;
        Ok(metrics)
    }
}

const MODEL: &str = "gpt-6-luna";

async fn summarize(key: &str, metrics: &Metrics) -> Result<String> {
    let mut response = Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(300))
        .build()?
        .post("https://api.openai.com/v1/chat/completions")
        .bearer_auth(key)
        .json(&json!({
            "model": MODEL,
            "stream": false,
            "store": false,
            "reasoning_effort": "none",
            "max_completion_tokens": 180,
            "messages": [
                {"role": "system", "content": "Tulis dua kalimat bahasa Indonesia untuk laporan uji booking. Ringkas hasil hitung dan berikan satu tindak lanjut untuk memvalidasi data. Nyatakan apakah sumbernya sintetis sesuai metadata. Hindari klaim tren, konversi, atau performa bisnis yang tidak dapat disimpulkan dari data pilot. Jawab dalam teks biasa."},
                {"role": "user", "content": serde_json::to_string(metrics)?}
            ]
        }))
        .send()
        .await
        .context("GPT-6 Luna tidak dapat dihubungi.")?;
    ensure!(
        response.status().is_success(),
        "GPT-6 Luna HTTP {}.",
        response.status()
    );

    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        ensure!(
            bytes.len() + chunk.len() <= MAX_JSON_BYTES,
            "Respons GPT-6 Luna terlalu besar."
        );
        bytes.extend_from_slice(&chunk);
    }

    #[derive(Deserialize)]
    struct Reply {
        choices: Vec<Choice>,
    }
    #[derive(Deserialize)]
    struct Choice {
        message: Message,
        finish_reason: String,
    }
    #[derive(Deserialize)]
    struct Message {
        content: String,
    }

    let reply: Reply =
        serde_json::from_slice(&bytes).context("Respons chat GPT-6 Luna tidak valid.")?;
    let choice = reply
        .choices
        .first()
        .context("Respons GPT-6 Luna kosong.")?;
    let summary = choice.message.content.trim();
    ensure!(
        choice.finish_reason == "stop" && !summary.is_empty(),
        "Ringkasan GPT-6 Luna kosong atau belum selesai."
    );
    Ok(summary.to_owned())
}

fn escape_html(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn html(metrics: &Metrics, model: &str, summary: &str) -> String {
    let mut revenue = metrics.room_revenue_idr.to_string();
    let mut position = revenue.len();
    while position > 3 {
        position -= 3;
        revenue.insert(position, '.');
    }
    format!(
        concat!(
            "<!doctype html>\n<html lang=\"id\"><meta charset=\"utf-8\">\n",
            "<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n",
            "<title>GRÜN AI Office · Laporan pilot booking</title>\n",
            "<style>body{{font:1rem/1.6 system-ui,sans-serif;color:#183b31;",
            "max-width:44rem;margin:3rem auto;padding:0 1rem}}",
            "dt{{font-weight:600}}dd{{margin:0 0 .75rem}}p{{white-space:pre-wrap}}</style>\n",
            "<main><h1>Laporan pilot booking</h1><p>GRÜN AI Office · Data sintetis</p>\n",
            "<p>Periode {} hingga {}</p>\n",
            "<section><h2>Angka terverifikasi oleh Rust</h2><dl>",
            "<dt>Baris data</dt><dd>{}</dd><dt>Booking</dt><dd>{}</dd>",
            "<dt>Pendapatan kamar</dt><dd>Rp{revenue}</dd></dl></section>\n",
            "<section><h2>Ringkasan GPT-6 Luna</h2><p>{}</p></section>\n",
            "<footer><p>Sumber data {} · Diambil {} · Model {}</p></footer></main></html>\n"
        ),
        escape_html(&metrics.start),
        escape_html(&metrics.end),
        metrics.rows,
        metrics.bookings,
        escape_html(summary),
        escape_html(&metrics.source),
        escape_html(&metrics.retrieved_at_utc),
        escape_html(model),
        revenue = revenue,
    )
}

fn save_report(path: &Path, document: &str) -> Result<()> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(parent)?;
    let mut temporary = NamedTempFile::new_in(parent)?;
    temporary.write_all(document.as_bytes())?;
    temporary
        .persist(path)
        .context("Gagal menyimpan laporan HTML.")?;
    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let [path] = args.as_slice() else {
        bail!("Berikan satu path keluaran, misalnya data/grun-pilot.html.");
    };
    let path = PathBuf::from(path);
    ensure!(
        path.extension().is_some_and(|ext| ext == "html"),
        "Keluaran harus berakhiran .html."
    );
    let metrics = Metrics::read(io::stdin().lock())?;
    dotenvy::dotenv().ok();
    let key = env::var("GRUN_RUST_OPENAI_API_KEY")
        .ok()
        .filter(|key| !key.trim().is_empty())
        .context("GPT-6 Luna belum dikonfigurasi untuk Rust. Atur GRUN_RUST_OPENAI_API_KEY.")?;
    let summary = summarize(key.trim(), &metrics).await?;
    save_report(&path, &html(&metrics, MODEL, &summary))?;
    println!("Laporan disimpan ke {}", path.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> serde_json::Value {
        json!({
            "source":"synthetic_fixture", "status":"complete",
            "start":"2026-12-01", "end":"2026-12-03",
            "data_from":"2026-12-01", "data_through":"2026-12-03",
            "retrieved_at_utc":"2026-12-07T02:02:03Z", "rows":3,
            "incomplete_rows":0, "missing_days":0, "bookings":6, "room_revenue_idr":3600000
        })
    }

    #[test]
    fn verified_metrics_survive_render_and_summary_is_escaped() {
        let input = fixture().to_string();
        let metrics = Metrics::read(input.as_bytes()).unwrap();
        let document = html(&metrics, MODEL, "<script>alert(1)</script>");
        assert!(document.contains("<dd>6</dd>"));
        assert!(document.contains("Rp3.600.000"));
        assert!(document.contains("&lt;script&gt;"));
        assert!(!document.contains("<script>"));
    }

    #[test]
    fn rejects_incomplete_metrics() {
        let mut input = fixture();
        input["missing_days"] = json!(1);
        assert!(Metrics::read(input.to_string().as_bytes()).is_err());
    }
}
