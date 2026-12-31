use crate::company_drive::{CompanyDrive, Document};
use anyhow::{Context, Result, ensure};
use chrono::NaiveDate;
use grun_ai_office::linkedin_export;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{env, fs, path::PathBuf};

pub const DESK: &str = "reporting-desk";
pub const COMMAND: &str = "/laporan-perusahaan";

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Period {
    start: NaiveDate,
    end: NaiveDate,
}

impl Period {
    fn parse(input: &str) -> Option<Self> {
        let dates = input
            .split(|c: char| !c.is_ascii_digit() && c != '-')
            .filter(|word| word.len() == 10)
            .filter_map(|word| NaiveDate::parse_from_str(word, "%Y-%m-%d").ok())
            .collect::<Vec<_>>();
        match dates.as_slice() {
            [start, end] if start <= end => Some(Self {
                start: *start,
                end: *end,
            }),
            _ => None,
        }
    }

    pub fn label(&self) -> String {
        format!("{} sampai {} (inklusif)", self.start, self.end)
    }

    pub fn key(&self) -> String {
        format!("grun-sales-marketing-v1-{}-{}", self.start, self.end)
    }

    fn overlaps(&self, other: &Self) -> bool {
        self.start <= other.end && other.start <= self.end
    }
}

pub fn requested_by(agent: &str, request: &str) -> Option<Option<Period>> {
    let request = request.to_lowercase();
    let command = request.split_whitespace().next().filter(|word| word.starts_with('/'));
    // "/handoff reporting-desk ..." dan "/tim ..." adalah pembagian tugas, bukan laporan perusahaan.
    let reporting = match command {
        Some(command) => command == COMMAND,
        None => request.contains("reporting desk") || request.contains(DESK),
    };
    (agent == DESK || (agent == "coordinator" && reporting)).then(|| Period::parse(&request))
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceEvidence {
    document_id: String,
    name: String,
    period: Option<Period>,
    date_zone: Option<String>,
    scope: Option<String>,
    opened_at_utc: String,
    #[serde(default)]
    excerpts: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Evidence {
    pub period: Period,
    pub sources: Vec<SourceEvidence>,
    pub issues: Vec<String>,
    pub content_reconciled: bool,
    pub content: Vec<String>,
    #[serde(default)]
    pub followers: Vec<String>,
}

impl Evidence {
    pub fn publishable(&self) -> bool {
        self.content_reconciled
            && self.sources.iter().any(|source| {
                source
                    .period
                    .as_ref()
                    .is_some_and(|period| period.overlaps(&self.period))
                    && source.scope.is_some()
                    && !source.excerpts.is_empty()
            })
    }

    fn relevant(&self) -> impl Iterator<Item = &SourceEvidence> {
        self.sources.iter().filter(|source| {
            source
                .period
                .as_ref()
                .is_some_and(|period| period.overlaps(&self.period))
        })
    }

    pub fn candidates(&self) -> Vec<&str> {
        self.relevant()
            .flat_map(|source| source.excerpts.iter().map(String::as_str))
            .collect()
    }

    pub fn render(&self, chosen: &[usize]) -> String {
        let mut sections = vec![
            format!(
                "## Sales & Marketing dan LinkedIn\nPeriode permintaan {}.",
                self.period.label()
            ),
            format!(
                "### Drive · {}",
                if self.relevant().any(|source| source.scope.is_some()
                    && source.date_zone.is_some()
                    && !source.excerpts.is_empty())
                    && self.issues.is_empty()
                {
                    "Dokumen sumber dibaca"
                } else {
                    "Parsial"
                }
            ),
        ];
        if self.sources.is_empty() {
            sections.push("Belum ada dokumen Drive yang berhasil dibuka.".into());
        }
        let mut excerpt_index = 0;
        for source in &self.sources {
            let period = source
                .period
                .as_ref()
                .map(Period::label)
                .unwrap_or_else(|| "belum terverifikasi".into());
            sections.push(format!(
                "- {} · ID {} · periode {} · zona {} · cakupan {} · dibuka {}",
                plain(&source.name),
                source.document_id,
                period,
                plain(source.date_zone.as_deref().unwrap_or("belum terverifikasi")),
                plain(source.scope.as_deref().unwrap_or("belum terverifikasi")),
                source.opened_at_utc,
            ));
            if source
                .period
                .as_ref()
                .is_some_and(|period| period.overlaps(&self.period))
            {
                for excerpt in &source.excerpts {
                    if chosen.contains(&excerpt_index) {
                        sections.push(format!("  Kutipan sumber: «{}»", plain(excerpt)));
                    }
                    excerpt_index += 1;
                }
            }
        }
        sections.extend(
            self.issues
                .iter()
                .map(|issue| format!("- {}", plain(issue))),
        );
        sections.push(format!(
            "### LinkedIn Content · {}\n{}",
            if self.content_reconciled {
                "Terverifikasi terhadap ekspor resmi"
            } else {
                "Parsial"
            },
            self.content.join("\n")
        ));
        sections.push(format!(
            "### LinkedIn Followers · Parsial\nPeriode label tanggal {}. Cakupan: pertumbuhan harian GRÜN Resorts dan Stilt Studios. Zona tanggal dan kecocokan dengan ekspor resmi Followers belum diverifikasi.\n{}",
            self.period.label(), self.followers.join("\n")
        ));
        sections.join("\n\n")
    }
}

fn plain(text: &str) -> String {
    text.replace(['\n', '\r', '`', '*', '[', ']'], " ")
}

fn collect(
    period: Period,
    documents: Result<Vec<Document>>,
    mut open: impl FnMut(&Document) -> Result<String>,
) -> Evidence {
    let mut result = Evidence {
        period,
        sources: vec![],
        issues: vec![],
        content_reconciled: false,
        content: vec![],
        followers: vec![],
    };
    let documents = match documents {
        Ok(documents) => documents,
        Err(error) => {
            result.issues.push(error.to_string());
            return result;
        }
    };
    if documents.is_empty() {
        result.issues.push(
            "Pencarian judul Sales/Marketing pada Shared Drive tidak menemukan dokumen.".into(),
        );
    }
    if documents.len() > 20 {
        result.issues.push("Pencarian menemukan lebih dari 20 dokumen. Cakupan pembacaan dibatasi pada 20 kandidat.".into());
    }
    for doc in documents.into_iter().take(20) {
        let text = match open(&doc) {
            Ok(text) => text,
            Err(error) => {
                result.issues.push(format!(
                    "{} (ID {}) belum dibaca. {error}",
                    doc.name, doc.id
                ));
                continue;
            }
        };
        let metadata = |labels: &[&str]| {
            text.lines().find_map(|line| {
                let (label, value) = line.split_once(':')?;
                let label = label.trim().to_lowercase();
                let value = value.trim();
                (labels.contains(&label.as_str()) && !value.is_empty()).then_some(value)
            })
        };
        let revenue_pdf = doc.mime_type == "application/pdf"
            && text
                .lines()
                .any(|line| line.trim().starts_with("Daily Revenue Report"));
        let report_date = revenue_pdf.then(|| revenue_report_date(&text)).flatten();
        let period = metadata(&["periode", "period"])
            .and_then(Period::parse)
            .or_else(|| {
                report_date.map(|date| Period {
                    start: date,
                    end: date,
                })
            });
        let zone = metadata(&["zona tanggal", "zona waktu", "time zone", "timezone"]);
        let scope = metadata(&["cakupan", "scope"]).or_else(|| revenue_pdf.then_some(
            "Daily Revenue Report (USD): pendapatan kamar, kanal OTA/direct, restoran dan okupansi. Kutipan terbatas pada bagian yang tertera."
        ));
        if period.is_none() || zone.is_none() || scope.is_none() {
            result.issues.push(format!("{} (ID {}) dibaca, tetapi periode, zona tanggal, atau cakupan belum dapat ditetapkan dari isi dokumen.", doc.name, doc.id));
        }
        let pdf = doc.mime_type == "application/pdf";
        let mut excerpts = text
            .split('\x0c')
            .enumerate()
            .flat_map(|(page, content)| content.lines().map(move |line| (page, line.trim())))
            .filter(|(_, line)| !line.is_empty())
            .filter(|(_, line)| {
                !line.split_once(':').is_some_and(|(label, _)| {
                    [
                        "periode",
                        "period",
                        "zona tanggal",
                        "zona waktu",
                        "time zone",
                        "timezone",
                        "cakupan",
                        "scope",
                    ]
                    .contains(&label.trim().to_lowercase().as_str())
                })
            })
            .filter(|(_, line)| line.chars().count() <= 260)
            .take(4)
            .map(|(page, line)| {
                if pdf {
                    format!("Halaman {} · {line}", page + 1)
                } else {
                    line.to_owned()
                }
            })
            .collect::<Vec<_>>();
        if revenue_pdf {
            if let Some(section) = text
                .lines()
                .skip_while(|line| line.trim() != "Uluwatu")
                .find(|line| line.trim_start().starts_with("Room Revenue"))
            {
                if let Some(daily) = section
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .windows(2)
                    .find(|columns| {
                        columns[0] == "$"
                            && columns[1].chars().all(|c| c.is_ascii_digit() || c == ',')
                    })
                {
                    excerpts.insert(
                        0,
                        format!(
                            "Halaman 1 · Uluwatu · Room Revenue · Daily USD {}",
                            daily[1]
                        ),
                    );
                }
            }
        }
        if excerpts.is_empty() {
            result.issues.push(format!(
                "{} (ID {}) tidak memuat kutipan isi yang dapat digunakan.",
                doc.name, doc.id
            ));
        }
        result.sources.push(SourceEvidence {
            document_id: doc.id,
            name: doc.name,
            period,
            date_zone: zone.map(str::to_owned),
            scope: scope.map(str::to_owned),
            opened_at_utc: crate::store::timestamp(),
            excerpts,
        });
    }
    if result.relevant().next().is_none() && result.issues.is_empty() {
        result
            .issues
            .push("Dokumen yang bisa dibuka berada di luar periode permintaan.".into());
    }
    result
}

fn revenue_report_date(text: &str) -> Option<NaiveDate> {
    let mut dates = text.lines().filter_map(|line| {
        let value = line.trim().strip_prefix("Activity Report")?.trim();
        let words = value
            .split_whitespace()
            .take(4)
            .collect::<Vec<_>>()
            .join(" ");
        NaiveDate::parse_from_str(&words, "%a, %e %b %Y").ok()
    });
    let date = dates.next()?;
    dates.all(|other| other == date).then_some(date)
}

pub fn credential_path() -> Result<PathBuf> {
    if let Some(path) = env::var_os("GRUN_COMPANY_DRIVE_CREDENTIALS") {
        return Ok(path.into());
    }
    Ok(PathBuf::from(
        env::var_os("HOME").context("Lokasi konfigurasi Drive perusahaan belum disetel.")?,
    )
    .join(".config/grun-ai-office/company-drive.json"))
}

pub fn gather(period: Period) -> Evidence {
    let mut evidence = match credential_path().and_then(|path| CompanyDrive::connect(&path)) {
        Ok(drive) => collect(period, drive.sources(), |doc| drive.open(doc)),
        Err(error) => collect(period, Err(error), |_| unreachable!()),
    };
    match linkedin_content(&evidence.period) {
        Ok(rows) => {
            evidence.content = rows;
            evidence.content_reconciled = true;
        }
        Err(error) => evidence.content = vec![error.to_string()],
    }
    match linkedin_followers(&evidence.period) {
        Ok(rows) => evidence.followers = rows,
        Err(error) => evidence.followers = vec![error.to_string()],
    }
    evidence
}

fn linkedin_content(period: &Period) -> Result<Vec<String>> {
    let load = |key| -> Result<_> {
        let path =
            env::var_os(key).context("Bukti rekonsiliasi Content lokal belum dikonfigurasi.")?;
        let data =
            fs::read(&path).context("Bukti rekonsiliasi Content lokal tidak dapat dibuka.")?;
        ensure!(
            data.len() <= 262_144,
            "Bukti Content lokal melebihi batas ukuran."
        );
        Ok((PathBuf::from(path), data))
    };
    let (official_path, official) = load("GRUN_COMPANY_LINKEDIN_EXPORT")?;
    let (_, windsor) = load("GRUN_COMPANY_LINKEDIN_WINDSOR")?;
    let wins: Value =
        serde_json::from_slice(&windsor).context("Snapshot Windsor Content tidak valid.")?;
    let comparison = linkedin_export::compare(&linkedin_export::snapshot(&official)?, &wins)?;
    ensure!(
        comparison["start"] == period.start.to_string()
            && comparison["end"] == period.end.to_string(),
        "Periode Content yang direkonsiliasi berbeda dari periode permintaan."
    );
    let brands = comparison["brands"]
        .as_array()
        .context("Hasil rekonsiliasi Content kosong.")?;
    ensure!(
        brands.iter().all(|brand| brand["match"] == true),
        "Data Content Windsor berbeda dari ekspor resmi."
    );
    let source = official_path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("ekspor lokal");
    let mut rows = vec![format!(
        "Periode {} UTC sesuai ekspor LinkedIn Page Analytics Content ({}). Cakupan: tayangan organik harian untuk dua halaman, dibandingkan dengan Windsor.",
        period.label(),
        plain(source),
    )];
    for brand in brands {
        let account = wins["accounts"]
            .as_array()
            .and_then(|accounts| {
                accounts
                    .iter()
                    .find(|account| account["account_id"] == brand["account_id"])
            })
            .context("Rincian harian Content tidak tersedia.")?;
        let days = account["daily"]
            .as_array()
            .context("Rincian harian Content tidak tersedia.")?;
        let best = days
            .iter()
            .max_by_key(|day| day["impressions"].as_u64())
            .context("Rincian harian Content kosong.")?;
        rows.push(format!(
            "- {} · {} tayangan organik. Hari tertinggi dalam periode {} dengan {} tayangan. Semua tanggal cocok.",
            brand["brand"].as_str().unwrap_or_default(), brand["official_total"],
            best["date"].as_str().unwrap_or_default(), best["impressions"],
        ));
    }
    Ok(rows)
}

#[derive(Deserialize)]
struct FollowerSnapshot {
    period: Period,
    accounts: Vec<FollowerAccount>,
}

#[derive(Deserialize)]
struct FollowerAccount {
    account_id: String,
    days: Vec<FollowerDay>,
}

#[derive(Deserialize)]
struct FollowerDay {
    date: NaiveDate,
    organic: i64,
    paid: i64,
}

fn linkedin_followers(period: &Period) -> Result<Vec<String>> {
    let path = env::var_os("GRUN_COMPANY_LINKEDIN_FOLLOWERS")
        .context("Snapshot Windsor Followers lokal belum dikonfigurasi.")?;
    let data = fs::read(path).context("Snapshot Windsor Followers tidak dapat dibuka.")?;
    ensure!(
        data.len() <= 262_144,
        "Snapshot Followers melebihi batas ukuran."
    );
    let snapshot: FollowerSnapshot =
        serde_json::from_slice(&data).context("Format snapshot Windsor Followers tidak valid.")?;
    ensure!(
        &snapshot.period == period,
        "Snapshot Windsor Followers berbeda periode."
    );
    let mut rows = vec![
        "Sumber Windsor LinkedIn Organic, metrik followers_gain_organic dan followers_gain_paid."
            .into(),
    ];
    for (id, name, _) in grun_ai_office::linkedin_report::PAGES {
        let Some(account) = snapshot
            .accounts
            .iter()
            .find(|account| account.account_id == id)
        else {
            rows.push(format!("- {name} · akun belum tercakup."));
            continue;
        };
        let mut dates = std::collections::BTreeSet::new();
        let (mut organic, mut paid) = (0_i64, 0_i64);
        for day in &account.days {
            ensure!(
                day.date >= period.start && day.date <= period.end && dates.insert(day.date),
                "Snapshot Followers memiliki tanggal duplikat atau di luar periode."
            );
            organic = organic
                .checked_add(day.organic)
                .context("Jumlah pengikut organik di luar batas.")?;
            paid = paid
                .checked_add(day.paid)
                .context("Jumlah pengikut berbayar di luar batas.")?;
        }
        let expected = (period.end - period.start).num_days() + 1;
        rows.push(format!(
            "- {name} · {}/{} hari. Pertumbuhan organik {organic:+} dan berbayar {paid:+}.",
            dates.len(),
            expected
        ));
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc() -> Document {
        Document {
            id: "example-test-id".into(),
            name: "Sales & Marketing".into(),
            mime_type: "text/plain".into(),
        }
    }

    #[test]
    fn revenue_pdf_uses_embedded_activity_date_and_leaves_day_zone_unknown() {
        let period = Period::parse("2026-12-01 2026-12-03").unwrap();
        let mut source = doc();
        source.mime_type = "application/pdf".into();
        let mut result = collect(period, Ok(vec![source]), |_| {
            Ok(
            "Daily Revenue Report — Example (USD)\nDate ▸ 2\nUluwatu\nRoom Revenue     $ 2,995  $ 6,913\nActivity Report Wed, 2 Dec 2026 2\nSynchronization at 10:47 WITA".into()
        )
        });
        result.content_reconciled = true;
        assert_eq!(
            result.sources[0].period,
            Period::parse("2026-12-02 2026-12-02")
        );
        assert_eq!(result.sources[0].date_zone, None);
        assert!(result.publishable());
        assert!(result.render(&[0]).contains("Daily USD 2,995"));
        assert!(result.render(&[0]).contains("Drive · Parsial"));
    }

    #[test]
    fn records_read_evidence_and_renders_only_retrieved_quotes() {
        let period = requested_by("coordinator", "/laporan-perusahaan 2026-12-01 2026-12-03")
            .unwrap()
            .unwrap();
        let mut evidence = collect(period, Ok(vec![doc()]), |_| {
            Ok(
            "Periode: 2026-12-01 sampai 2026-12-03\nZona tanggal: UTC\nCakupan: properti contoh\nRekap: satu permintaan masuk".into()
        )
        });
        evidence.content_reconciled = true;
        assert!(evidence.publishable());
        assert_eq!(evidence.sources[0].document_id, "example-test-id");
        assert_eq!(evidence.sources[0].period, Some(evidence.period.clone()));
        assert_eq!(
            evidence.sources[0].scope.as_deref(),
            Some("properti contoh")
        );
        assert!(
            evidence
                .render(&[0])
                .contains("Rekap: satu permintaan masuk")
        );
        assert!(
            !evidence
                .render(&[1])
                .contains("Rekap: satu permintaan masuk")
        );
    }

    #[test]
    fn failed_open_is_not_a_source_and_cannot_publish() {
        let period = Period::parse("2026-12-01 2026-12-03").unwrap();
        let mut evidence = collect(period, Ok(vec![doc()]), |_| anyhow::bail!("Drive HTTP 403"));
        evidence.content_reconciled = true;
        assert!(evidence.sources.is_empty());
        assert!(!evidence.publishable());
        let report = evidence.render(&[]);
        assert!(report.contains("Drive · Parsial"));
        assert!(report.contains("example-test-id) belum dibaca. Drive HTTP 403"));
        assert!(report.contains("Followers · Parsial"));
    }
}
