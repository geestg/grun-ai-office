use crate::{
    linkedin::{METRIC, ROW_LIMIT, date, summarize},
    linkedin_report::{PAGES, render_reports},
};
use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
struct Export {
    metric: String,
    start: String,
    end: String,
    rows: Vec<Row>,
}

#[derive(Deserialize)]
struct Row {
    account_id: String,
    date: String,
    organic_impressions: Value,
}

pub fn demo() -> Result<Value> {
    let mut report = snapshot(include_bytes!("../fixtures/linkedin-organic.json"))?;
    report["source"] = json!("synthetic_linkedin_export");
    Ok(report)
}

pub fn snapshot(input: &[u8]) -> Result<Value> {
    ensure!(input.len() <= 262_144, "Berkas ekspor melebihi 256 KB.");
    let export: Export =
        serde_json::from_slice(input).context("Format JSON ekspor LinkedIn tidak valid.")?;
    ensure!(
        export.metric == "organic_impressions",
        "Pilih kolom tayangan organik LinkedIn."
    );
    let start = date(&export.start)?;
    let end = date(&export.end)?;
    ensure!(start <= end, "Periode ekspor tidak valid.");
    let days = usize::try_from((end - start).num_days() + 1)?;
    ensure!(
        days <= ROW_LIMIT / PAGES.len(),
        "Periode ekspor melebihi batas pilot."
    );
    let rows: Vec<_> = export.rows.into_iter().map(|row| {
        json!({"account_id": row.account_id, "date": row.date, (METRIC): row.organic_impressions})
    }).collect();
    let mut report = summarize(
        &json!(rows),
        &PAGES.iter().map(|page| page.0).collect(),
        start,
        end,
        days,
    )?;
    report["source"] = json!("linkedin_official_export");
    Ok(report)
}

pub fn compare(official: &Value, windsor: &Value) -> Result<Value> {
    ensure!(
        official["source"] == "linkedin_official_export"
            && windsor["source"] == "windsor_linkedin_organic"
            && official["metric"] == "organic_impressions"
            && windsor["metric"] == official["metric"]
            && official["start"] == windsor["start"]
            && official["end"] == windsor["end"]
            && official["status"] == "complete"
            && windsor["status"] == "complete",
        "Rekonsiliasi membutuhkan kedua sumber lengkap pada periode yang sama."
    );
    for snapshot in [official, windsor] {
        render_reports(&serde_json::from_value(snapshot.clone())?)?;
    }
    let mut brands = Vec::new();
    for (id, name, _) in PAGES {
        let account = |snapshot: &Value| {
            snapshot["accounts"].as_array().and_then(|accounts| {
                accounts
                    .iter()
                    .position(|account| account["account_id"] == id)
            })
        };
        let left =
            &official["accounts"][account(official).context("Akun ekspor tidak tersedia.")?];
        let right =
            &windsor["accounts"][account(windsor).context("Akun Windsor tidak tersedia.")?];
        let mut differences = Vec::new();
        for day in left["daily"]
            .as_array()
            .context("Data harian ekspor tidak tersedia.")?
        {
            let other = right["daily"]
                .as_array()
                .and_then(|days| days.iter().find(|other| day["date"] == other["date"]))
                .context("Tanggal pembanding tidak tersedia.")?;
            if day["impressions"] != other["impressions"] {
                differences.push(json!({"date": day["date"], "official": day["impressions"], "windsor": other["impressions"]}));
            }
        }
        brands.push(json!({
            "brand": name, "account_id": id, "official_total": left["total_impressions"],
            "windsor_total": right["total_impressions"], "match": differences.is_empty(),
            "daily_differences": differences,
        }));
    }
    Ok(json!({
        "metric": "organic_impressions", "start": official["start"], "end": official["end"],
        "sources": [official["source"], windsor["source"]], "status": "complete", "brands": brands,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Value {
        serde_json::from_slice(include_bytes!("../fixtures/linkedin-organic.json")).unwrap()
    }

    #[test]
    fn missing_date_is_distinct_from_zero_and_suppresses_total() {
        let mut input = fixture();
        input["rows"].as_array_mut().unwrap().pop();
        let report = snapshot(&serde_json::to_vec(&input).unwrap()).unwrap();
        assert_eq!(report["status"], "incomplete");
        let reports = render_reports(&serde_json::from_value(report).unwrap()).unwrap();
        assert!(reports[0].1.contains("Belum lengkap"));
        assert!(reports[0].1.contains("<td>0</td>"));
        assert!(reports[0].1.contains("Total tayangan</th><td>—</td>"));
        assert!(reports[1].1.contains("Total tayangan</th><td>300</td>"));
    }

    #[test]
    fn reconciliation_detects_daily_differences_even_when_totals_match() {
        let official = snapshot(&serde_json::to_vec(&fixture()).unwrap()).unwrap();
        let mut input = fixture();
        input["rows"][0]["organic_impressions"] = json!(101);
        input["rows"][1]["organic_impressions"] = json!(119);
        let mut windsor = snapshot(&serde_json::to_vec(&input).unwrap()).unwrap();
        windsor["source"] = json!("windsor_linkedin_organic");
        let result = compare(&official, &windsor).unwrap();
        assert_eq!(result["brands"][0]["match"], true);
        assert_eq!(result["brands"][1]["match"], false);
        assert_eq!(
            result["brands"][1]["official_total"],
            result["brands"][1]["windsor_total"]
        );
        assert_eq!(
            result["brands"][1]["daily_differences"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
        windsor["metric"] = json!("total_impressions");
        assert!(compare(&official, &windsor).is_err());
    }
}
