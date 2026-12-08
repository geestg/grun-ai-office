use anyhow::{Context, Result, ensure};
use chrono::{DateTime, FixedOffset, NaiveDate};
use serde::Deserialize;
use std::collections::BTreeSet;

pub const PAGES: [(&str, &str, &str); 2] = [
    ("14539215", "Stilt Studios", "stilt-studios"),
    ("89683553", "GRÜN Resorts", "grun-resorts"),
];

#[derive(Deserialize)]
pub struct Snapshot {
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

impl Snapshot {
    pub fn coverage(&self, id: &str) -> Result<(u64, Vec<&str>)> {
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

pub fn render_period(snapshot: &Snapshot, start: &str, end: &str) -> Result<Vec<(String, String)>> {
    ensure!(
        snapshot.start == start && snapshot.end == end,
        "Periode snapshot berbeda dari periode yang diminta."
    );
    ensure!(
        snapshot.source == "windsor_linkedin_organic" && snapshot.status == "complete",
        "Data Windsor belum lengkap atau sumber tidak valid (status: {}).",
        snapshot.status
    );
    render_reports(snapshot)
}

pub fn render_reports(snapshot: &Snapshot) -> Result<Vec<(String, String)>> {
    let source = match snapshot.source.as_str() {
        "windsor_linkedin_organic" => "Windsor.ai · LinkedIn Organic",
        "linkedin_official_export" => "Ekspor resmi LinkedIn · JSON ternormalisasi",
        "synthetic_linkedin_export" => "Fixture sintetis · format ekspor LinkedIn",
        _ => anyhow::bail!("Sumber laporan LinkedIn tidak dikenal."),
    };
    let timestamp_label = if snapshot.source == "windsor_linkedin_organic" {
        "Data diambil"
    } else {
        "Snapshot dibuat"
    };
    let start = NaiveDate::parse_from_str(&snapshot.start, "%Y-%m-%d")?;
    let end = NaiveDate::parse_from_str(&snapshot.end, "%Y-%m-%d")?;
    ensure!(start <= end, "Periode laporan tidak valid.");
    let days = usize::try_from((end - start).num_days() + 1)?;
    ensure!(
        days <= crate::linkedin::ROW_LIMIT / PAGES.len()
            && snapshot.accounts.len() == PAGES.len()
            && snapshot.rows
                == snapshot
                    .accounts
                    .iter()
                    .map(|account| account.daily.len())
                    .sum::<usize>(),
        "Jumlah akun atau baris berbeda dari cakupan laporan."
    );
    let complete = snapshot
        .accounts
        .iter()
        .all(|account| account.missing_days == 0 && account.null_days == 0);
    ensure!(
        snapshot.status == if complete { "complete" } else { "incomplete" },
        "Status kelengkapan tidak konsisten."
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
            let mut dates = BTreeSet::new();
            let mut daily = Vec::with_capacity(account.daily.len());
            let mut null_days = 0;
            for row in &account.daily {
                let date = NaiveDate::parse_from_str(&row.date, "%Y-%m-%d")?;
                ensure!((start..=end).contains(&date) && dates.insert(date), "Tanggal {name} di luar periode atau ganda.");
                null_days += usize::from(row.impressions.is_none());
                daily.push((date, row.impressions));
            }
            let missing_days = days - daily.len();
            ensure!(account.missing_days == missing_days && account.null_days == null_days, "Kelengkapan data {name} tidak konsisten.");
            let total = if missing_days == 0 && null_days == 0 {
                Some(daily.iter().filter_map(|(_, count)| *count).try_fold(0_u64, |total, count| {
                    total.checked_add(count).context("Total tayangan melampaui batas.")
                })?)
            } else {
                None
            };
            ensure!(account.total_impressions == total, "Total tayangan {name} tidak cocok dengan data harian.");
            let status = if total.is_some() { "Lengkap" } else { "Belum lengkap" };
            let total = total.map_or_else(|| "—".to_owned(), |count| count.to_string());
            daily.sort_unstable();
            let mut body = String::new();
            for (date, count) in daily {
                let value = count.map_or_else(|| "—".to_owned(), |count| count.to_string());
                body.push_str(&format!("<tr><th scope=\"row\">{date}</th><td>{value}</td></tr>\n"));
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
<p>Kelengkapan {status} · {missing_days} tanggal tanpa baris · {null_days} baris tanpa nilai</p>
<table>
<thead><tr><th scope="col">Tanggal</th><th scope="col">Tayangan</th></tr></thead>
<tbody>{body}</tbody>
<tfoot><tr><th scope="row">Total tayangan</th><td>{total}</td></tr></tfoot>
</table>
<footer><p>Sumber data {source} · Akun {id}<br>{timestamp_label} {retrieved}</p></footer>
</main>
</body>
</html>
"#
            );
            Ok((format!("linkedin-{slug}-{start}_{end}.html"), html))
        })
        .collect()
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
    fn incomplete_windsor_is_for_local_preview_only() {
        for missing_day in [true, false] {
            let mut snapshot = snapshot();
            snapshot.status = "incomplete".into();
            let account = &mut snapshot.accounts[0];
            account.total_impressions = None;
            if missing_day {
                account.daily.clear();
                account.missing_days = 1;
                snapshot.rows -= 1;
            } else {
                account.daily[0].impressions = None;
                account.null_days = 1;
            }
            assert!(render_period(&snapshot, "2026-12-03", "2026-12-03").is_err());
            let reports = render_reports(&snapshot).unwrap();
            assert!(reports[0].1.contains("Kelengkapan Belum lengkap"));
            assert!(reports[0].1.contains("Total tayangan</th><td>—</td>"));
        }
    }
}
