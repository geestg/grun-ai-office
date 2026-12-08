//! Render dua laporan HTML dari keluaran JSON pilot_linkedin.
//! cargo run --locked --manifest-path backend/Cargo.toml --example pilot_linkedin_report -- data < data/pilot-linkedin.json

use anyhow::{Context, Result, ensure};
use chrono::{DateTime, FixedOffset, NaiveDate};
use serde::Deserialize;
use std::{
    collections::BTreeSet,
    env, fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;

pub(crate) const PAGES: [(&str, &str, &str); 2] = [
    ("14539215", "Stilt Studios", "stilt-studios"),
    ("89683553", "Grün Resorts", "grun-resorts"),
];

#[derive(Deserialize)]
pub(crate) struct Snapshot {
    source: String,
    status: String,
    start: String,
    end: String,
    retrieved_at_utc: String,
    rows: usize,
    accounts: Vec<Account>,
}

#[derive(Deserialize)]
struct Account {
    account_id: String,
    daily: Vec<Day>,
    missing_days: usize,
    null_days: usize,
    total_impressions: Option<u64>,
}

#[derive(Deserialize)]
struct Day {
    date: String,
    impressions: Option<u64>,
}

#[allow(dead_code)]
fn main() -> Result<()> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let [folder] = args.as_slice() else {
        anyhow::bail!(
            "Berikan satu folder keluaran dan masukkan JSON pilot_linkedin melalui stdin."
        );
    };
    let folder = PathBuf::from(folder);
    let mut input = Vec::new();
    io::stdin().lock().take(262_145).read_to_end(&mut input)?;
    ensure!(
        input.len() <= 262_144,
        "JSON melebihi batas ukuran laporan."
    );
    let snapshot: Snapshot =
        serde_json::from_slice(&input).context("JSON pilot LinkedIn tidak valid.")?;
    let reports = render_reports(&snapshot)?;
    fs::create_dir_all(&folder)?;
    for (filename, html) in reports {
        let path = folder.join(filename);
        save(&path, &html)?;
        println!("{}", path.display());
    }
    Ok(())
}

impl Snapshot {
    pub(crate) fn coverage(&self, id: &str) -> Result<(u64, Vec<&str>)> {
        let account = self
            .accounts
            .iter()
            .find(|account| account.account_id == id)
            .context("Akun laporan tidak tersedia.")?;
        let mut dates = account
            .daily
            .iter()
            .map(|row| row.date.as_str())
            .collect::<Vec<_>>();
        dates.sort_unstable();
        Ok((
            account
                .total_impressions
                .context("Total tayangan tidak tersedia.")?,
            dates,
        ))
    }
}

pub(crate) fn render_period(
    snapshot: &Snapshot,
    start: &str,
    end: &str,
) -> Result<Vec<(String, String)>> {
    ensure!(
        snapshot.start == start && snapshot.end == end,
        "Periode snapshot berbeda dari periode yang diminta."
    );
    render_reports(snapshot)
}

pub(crate) fn render_reports(snapshot: &Snapshot) -> Result<Vec<(String, String)>> {
    ensure!(
        snapshot.source == "windsor_linkedin_organic" && snapshot.status == "complete",
        "Data Windsor belum lengkap atau sumber tidak valid (status: {}).",
        snapshot.status
    );
    let start = NaiveDate::parse_from_str(&snapshot.start, "%Y-%m-%d")?;
    let end = NaiveDate::parse_from_str(&snapshot.end, "%Y-%m-%d")?;
    ensure!(start <= end, "Periode laporan tidak valid.");
    let days = usize::try_from((end - start).num_days() + 1)?;
    ensure!(
        snapshot.accounts.len() == PAGES.len() && snapshot.rows == days * PAGES.len(),
        "Jumlah akun atau baris berbeda dari cakupan laporan."
    );
    let retrieved = DateTime::parse_from_rfc3339(&snapshot.retrieved_at_utc)?
        .with_timezone(&FixedOffset::east_opt(8 * 3600).context("Zona WITA tidak valid.")?)
        .format("%Y-%m-%d %H:%M:%S WITA")
        .to_string();

    PAGES
        .into_iter()
        .map(|(id, name, slug)| {
            let account = snapshot.accounts.iter().find(|account| account.account_id == id)
                .with_context(|| format!("Akun {name} belum tersedia."))?;
            ensure!(
                account.daily.len() == days && account.missing_days == 0 && account.null_days == 0,
                "Data {name} belum lengkap."
            );
            let mut dates = BTreeSet::new();
            let mut daily = Vec::with_capacity(days);
            let mut total = 0_u64;
            for row in &account.daily {
                let date = NaiveDate::parse_from_str(&row.date, "%Y-%m-%d")?;
                ensure!((start..=end).contains(&date) && dates.insert(date), "Tanggal {name} di luar periode atau ganda.");
                let count = row.impressions.context("Nilai tayangan belum tersedia.")?;
                total = total.checked_add(count).context("Total tayangan melampaui batas.")?;
                daily.push((date, count));
            }
            ensure!(account.total_impressions == Some(total), "Total tayangan {name} tidak cocok dengan data harian.");
            daily.sort_unstable();
            let mut body = String::new();
            for (date, count) in daily {
                body.push_str(&format!("<tr><th scope=\"row\">{date}</th><td>{count}</td></tr>\n"));
            }
            let html = format!(
                r#"<!doctype html>
<html lang="id">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{name} · LinkedIn Organic</title>
<style>
body {{font:1rem/1.55 system-ui,sans-serif;color:#183b31;max-width:42rem;margin:3rem auto;padding:0 1rem}}
table {{border-collapse:collapse;width:100%}}
th,td {{padding:.6rem .75rem;border-bottom:1px solid #d5ded9;text-align:left}}
td {{text-align:right;font-variant-numeric:tabular-nums}}
footer {{margin-top:1.5rem}}
</style>
</head>
<body>
<main>
<p>GRÜN AI Office · Sales &amp; Marketing</p>
<h1>{name}</h1>
<p>Tayangan organik LinkedIn · {start} sampai {end} (inklusif, UTC)</p>
<table>
<thead><tr><th scope="col">Tanggal</th><th scope="col">Tayangan</th></tr></thead>
<tbody>{body}</tbody>
<tfoot><tr><th scope="row">Total tayangan</th><td>{total}</td></tr></tfoot>
</table>
<footer><p>Sumber data Windsor.ai · LinkedIn Organic · Akun {id}<br>Data diambil {retrieved}</p></footer>
</main>
</body>
</html>
"#
            );
            Ok((format!("linkedin-{slug}-{start}_{end}.html"), html))
        })
        .collect()
}

fn save(path: &Path, html: &str) -> Result<()> {
    let mut temp = NamedTempFile::new_in(path.parent().context("Folder keluaran tidak valid.")?)?;
    temp.write_all(html.as_bytes())?;
    temp.persist(path)
        .context("Gagal menyimpan laporan HTML.")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn snapshot() -> Snapshot {
        serde_json::from_value(json!({
            "source": "windsor_linkedin_organic", "status": "complete",
            "start": "2026-12-03", "end": "2026-12-03",
            "retrieved_at_utc": "2026-12-08T06:12:14Z", "rows": 2,
            "accounts": PAGES.map(|(id, _, _)| json!({
                "account_id": id, "daily": [{"date": "2026-12-03", "impressions": 0}],
                "missing_days": 0, "null_days": 0, "total_impressions": 0
            }))
        }))
        .unwrap()
    }

    #[test]
    fn renders_inclusive_utc_period_and_keeps_windsor_provenance() {
        let reports = render_period(&snapshot(), "2026-12-03", "2026-12-03").unwrap();
        for (_, html) in reports {
            assert!(html.contains("2026-12-03 sampai 2026-12-03 (inklusif, UTC)"));
            assert!(html.contains("Sumber data Windsor.ai"));
            assert!(html.contains("Data diambil 2026-12-08 14:12:14 WITA"));
            assert!(html.contains("Total tayangan</th><td>0</td>"));
        }
        assert!(render_period(&snapshot(), "2026-12-02", "2026-12-03").is_err());
    }

    #[test]
    fn rejects_missing_or_null_days_instead_of_rendering_zero() {
        let mut missing = snapshot();
        missing.accounts[0].daily.clear();
        missing.accounts[0].missing_days = 1;
        assert!(render_reports(&missing).is_err());

        let mut null = snapshot();
        null.accounts[0].daily[0].impressions = None;
        null.accounts[0].null_days = 1;
        assert!(render_reports(&null).is_err());
    }
}
