use crate::{
    hermes::{Room, SalesFixture},
    sales_production::WITA,
    supabase_sales::{self, PILOT_DATE, SalesSource},
};
use chrono::{DateTime, FixedOffset, Utc};
use serde_json::Value;
use std::fmt::Write;

pub(crate) struct ReportQuestion {
    sales: bool,
    operations: bool,
    adr: bool,
    pickup: bool,
    otb: bool,
    today: bool,
    pilot_day: bool,
    v3: bool,
    other_property: bool,
    yesterday: bool,
    last_year: bool,
}

impl ReportQuestion {
    pub(crate) fn parse(question: &str) -> Option<Self> {
        if question.trim_start().starts_with('/') {
            return None;
        }
        let question = question.to_lowercase();
        let words: Vec<_> = question
            .split(|c: char| !c.is_alphanumeric())
            .filter(|word| !word.is_empty())
            .collect();
        let mentions = |terms: &[&str]| terms.iter().any(|term| words.contains(term));
        if words
            .first()
            .is_some_and(|word| ["delegasikan", "tugaskan", "kirim", "terbitkan"].contains(word))
        {
            return None;
        }
        let adr = mentions(&["adr"]);
        let pick_up_report = question.contains("pick up report");
        let pickup = mentions(&["pickup"]) || (question.contains("pick up") && !pick_up_report);
        let otb = mentions(&["otb"])
            || question.contains("30 malam")
            || question.contains("on the books");
        let named_sales = mentions(&["sales", "marketing", "pemasaran", "penjualan"]);
        let named_ops = mentions(&["operations", "operasional", "operasi", "ops"]);
        let production = named_sales || mentions(&["produksi", "revenue"]);
        let today = words.windows(2).any(|words| words == ["hari", "ini"]);
        let pilot_day = (production || adr || mentions(&["uluwatu"]))
            && words
                .windows(3)
                .any(|words| words == ["2026", "12", "22"] || words == ["22", "desember", "2026"]);
        let v3 = mentions(&["v3", "funnel"])
            || pick_up_report
            || ["per jam", "meta ads", "sales by channels"]
                .iter()
                .any(|phrase| question.contains(phrase));
        let other_property = mentions(&["canggu", "ubud"]);
        let yesterday = (mentions(&["kemarin"])
            && (production
                || (!named_ops
                    && mentions(&["bandingkan", "dibanding", "pembanding", "perbandingan"]))))
            || (named_sales && mentions(&["harian"]) && mentions(&["laporan", "produksi"]));
        let last_year = question.contains("tahun lalu") && (production || yesterday);
        let read = mentions(&[
            "laporan",
            "ringkas",
            "ringkaskan",
            "ringkasan",
            "rangkum",
            "data",
            "tampilkan",
            "lihat",
            "bagaimana",
            "apa",
            "berapa",
            "status",
            "briefing",
            "detail",
            "kinerja",
            "info",
            "update",
        ]);
        let both = (read && mentions(&["gabungan", "keduanya"]))
            || ["kedua ruang", "dua ruang", "laporan kantor"]
                .iter()
                .any(|phrase| question.contains(phrase));
        let room_request = read || question.trim_end().ends_with('?') || words.len() == 1;
        let sales = adr
            || pickup
            || pick_up_report
            || otb
            || yesterday
            || last_year
            || pilot_day
            || (today && production)
            || mentions(&["revenue", "okupansi", "reservasi"])
            || question.contains("booking pace")
            || question.contains("room nights")
            || (named_sales && (room_request || named_ops || mentions(&["hari", "prioritas"])))
            || both;
        let operations = mentions(&["insiden", "kesiapan", "ulasan", "checkout"])
            || ["check-out", "check out", "morning board", "guest happiness"]
                .iter()
                .any(|phrase| question.contains(phrase))
            || (named_ops && (room_request || named_sales || mentions(&["hari", "prioritas"])))
            || (!sales && read && mentions(&["prioritas"]))
            || both;
        (sales || operations).then_some(Self {
            sales,
            operations,
            adr,
            pickup,
            otb,
            today,
            pilot_day,
            v3,
            other_property,
            yesterday,
            last_year,
        })
    }

    pub(crate) fn answer(self, source: Option<&SalesSource>) -> String {
        let now = Utc::now().with_timezone(&WITA);
        let fixture_on = crate::hermes::fixture_enabled();
        let mut answer = String::new();
        if self.sales {
            let use_pilot = self.pilot_day
                || (source.is_some() && self.today && now.date_naive() == PILOT_DATE);
            if use_pilot && !self.other_property {
                let daily = supabase_sales::answer(&mut answer, source, now);
                if self.v3 {
                    supabase_sales::append_v3(&mut answer, source, now, daily.as_ref());
                }
                for (requested, section) in [
                    (self.pickup, "Pickup OTB"),
                    (self.otb, "OTB 30 malam"),
                    (self.adr, "Matriks ADR properti dan kanal"),
                    (
                        self.yesterday || self.last_year,
                        "Pembanding historis produksi",
                    ),
                ] {
                    if requested {
                        writeln!(
                            answer,
                            "{section} · data belum tersedia dari view produksi harian."
                        )
                        .unwrap();
                    }
                }
            } else if self.pilot_day {
                answer.push_str(
                    "Data Sales Production belum tersedia untuk properti yang diminta.\n",
                );
            } else {
                answer.push_str("## Sales & Marketing (sintetis)\n\n");
                let report = fixture_on.then(|| Room::sales_fixture().ok()).flatten();
                self.sales(&mut answer, report.as_ref(), now);
            }
        }
        if self.operations {
            if self.sales {
                answer.push('\n');
            }
            answer.push_str("## Operations & Performance (sintetis)\n\n");
            match fixture_on.then(|| Room::Operations.chat_fixture()) {
                Some(Ok(report)) => operations(&mut answer, &report),
                _ => answer.push_str("Laporan Operations & Performance tidak tersedia.\n"),
            }
        }
        answer
    }

    fn sales(&self, out: &mut String, report: Option<&SalesFixture>, now: DateTime<FixedOffset>) {
        if self.today {
            let snapshot_at = report.map(|fixture| fixture.snapshot_at);
            let today = now.date_naive();
            if !snapshot_at.is_some_and(|at| at.date_naive() == today && at <= now) {
                writeln!(
                    out,
                    "Data Sales & Marketing hari ini tidak tersedia untuk {today} WITA."
                )
                .unwrap();
                if let Some(at) = snapshot_at {
                    writeln!(
                        out,
                        "Snapshot produksi sintetis bertanggal {} WITA.",
                        at.date_naive()
                    )
                    .unwrap();
                }
                return;
            }
            out.push_str("Data Marketing hari ini tidak tersedia.\n\n");
        }
        let Some(report) = report else {
            out.push_str("Laporan Sales & Marketing tidak tersedia.\n");
            return;
        };
        let report = text(&report.report["report"]);
        // The fixture joins Sales Marketing and the existing Sales Production report.
        let (marketing, production) = report.split_once("\n## ").unwrap_or((report, ""));
        let summary = self.operations
            || !(self.adr || self.pickup || self.otb || self.yesterday || self.last_year);
        if summary && !self.today {
            writeln!(out, "{}\n", marketing.trim()).unwrap();
        }
        if let Some(cutoff) = production
            .lines()
            .find(|line| line.starts_with("Tanggal pembuatan booking "))
        {
            writeln!(out, "{cutoff}\n").unwrap();
        }
        for (requested, prefix) in [
            (self.yesterday, "Pembanding produksi kemarin "),
            (self.last_year, "Pembanding produksi tahun lalu "),
        ] {
            if requested
                && let Some(cutoff) = production.lines().find(|line| line.starts_with(prefix))
            {
                writeln!(out, "{cutoff}\n").unwrap();
            }
        }
        if self.adr {
            let matrix = production
                .split("\n\n")
                .find(|block| block.starts_with("| Properti |"));
            writeln!(
                out,
                "### ADR per properti dan kanal (IDR)\n\n{}\n",
                matrix.unwrap_or("tidak tersedia")
            )
            .unwrap();
        }
        if self.otb {
            let period = production
                .lines()
                .find(|line| line.starts_with("Periode OTB "));
            writeln!(out, "{}\n", period.unwrap_or("Periode OTB tidak tersedia.")).unwrap();
        }
        let show_production = summary || self.yesterday || self.last_year;
        if !(show_production || self.pickup || self.otb) {
            return;
        }
        for property in production.split("\n### ").skip(1) {
            let Some((name, body)) = property.split_once('\n') else {
                continue;
            };
            writeln!(out, "### {name}\n").unwrap();
            if show_production {
                let total = body.lines().find(|line| line.starts_with("Produksi: "));
                writeln!(out, "{}", total.unwrap_or("Produksi: tidak tersedia.")).unwrap();
            }
            if self.yesterday {
                let prior = body
                    .lines()
                    .find(|line| line.starts_with("Produksi kemarin: "));
                writeln!(
                    out,
                    "{}",
                    prior.unwrap_or("Produksi kemarin: tidak tersedia.")
                )
                .unwrap();
            }
            if (summary || self.last_year)
                && let Some(prior) = body
                    .lines()
                    .find(|line| line.starts_with("Produksi tahun lalu: "))
            {
                writeln!(out, "{prior}").unwrap();
            }
            if self.pickup {
                let pickup = body
                    .lines()
                    .find(|line| line.starts_with("OTB tanggal menginap "));
                let pickup = pickup.map(|line| line.replace("pickup: —", "pickup: tidak tersedia"));
                writeln!(
                    out,
                    "{}",
                    pickup.as_deref().unwrap_or("Pickup: tidak tersedia.")
                )
                .unwrap();
            }
            if self.otb {
                writeln!(out, "\n#### OTB 30 malam\n").unwrap();
                for night in body
                    .lines()
                    .filter(|line| line.starts_with("- ") && line.contains(" · Kamar OTB "))
                {
                    writeln!(out, "{night}").unwrap();
                }
            }
            out.push('\n');
        }
        if self.pickup
            && let Some(note) = production
                .lines()
                .find(|line| line.starts_with("Pace OTB vs STLY"))
            && let Some((history, _)) = note.split_once(". ")
        {
            writeln!(out, "{history}.").unwrap();
        }
    }
}

fn text(value: &Value) -> &str {
    value
        .as_str()
        .filter(|s| !s.is_empty())
        .unwrap_or("tidak tersedia")
}

fn operations(out: &mut String, report: &Value) {
    let data = &report["derived"];
    writeln!(
        out,
        "Tanggal bisnis {} · Sumber: {}.\n",
        text(&report["business_date"]),
        text(&report["source"])
    )
    .unwrap();
    if let Some(note) = data["cases_confirmed_note"].as_str() {
        writeln!(out, "{note}").unwrap();
    }
    writeln!(out, "**Prioritas Operations**").unwrap();
    if let Some(ids) = data["priority"].as_array().filter(|ids| !ids.is_empty()) {
        for id in ids.iter().take(3) {
            let item = ["cases", "checkouts"]
                .into_iter()
                .flat_map(|key| report[key].as_array().into_iter().flatten())
                .find(|item| &item["id"] == id);
            if let Some(item) = item {
                let label = item["category"]
                    .as_str()
                    .unwrap_or("Tindak lanjut check-out");
                let details = &item["derived"];
                let status = details["status"]
                    .as_str()
                    .unwrap_or_else(|| text(&details["followup_status"]));
                writeln!(out, "- {} · {label} · {status}", text(id)).unwrap();
            } else {
                writeln!(out, "- {} · rincian tidak tersedia", text(id)).unwrap();
            }
        }
    } else {
        writeln!(
            out,
            "- {}",
            if data["priority"].is_array() {
                "Tidak ada prioritas tercatat."
            } else {
                "tidak tersedia"
            }
        )
        .unwrap();
    }
    let readiness = &data["readiness"];
    writeln!(out, "\n**Kesiapan**").unwrap();
    for (key, label) in [
        ("in_house", "Tamu menginap"),
        ("arrivals", "Kedatangan"),
        ("departures", "Keberangkatan"),
    ] {
        let value = &readiness[key];
        let shown = if value.is_number() {
            value.to_string()
        } else {
            text(value).to_owned()
        };
        writeln!(out, "- {label}: {shown}").unwrap();
    }
    let reviews = &data["indicators"]["review_rate"];
    if reviews["value"].is_number() {
        writeln!(
            out,
            "- Tingkat ulasan: {}% ({})",
            reviews["value"],
            text(&reviews["status"])
        )
        .unwrap();
    } else {
        writeln!(
            out,
            "- Tingkat ulasan: tidak tersedia ({})",
            text(&reviews["reason"])
        )
        .unwrap();
    }
    if let Some(sources) = report["sources"].as_object() {
        for source in sources.values() {
            let status = text(&source["derived"]["freshness"]);
            if status != "terkini" {
                writeln!(out, "- {} · {status}", text(&source["title"])).unwrap();
            }
        }
    }
    if let Some(status) = data["rules_status"].as_str() {
        writeln!(out, "\n{status}").unwrap();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn today_only_uses_a_snapshot_from_the_current_wita_day_at_or_before_now() {
        let question =
            ReportQuestion::parse("Rangkum prioritas Sales & Marketing hari ini").unwrap();
        let report = Room::sales_fixture().unwrap();
        for (now, date) in [
            ("2026-12-17T01:59:59Z", "2026-12-17"),
            ("2026-12-17T16:00:00Z", "2026-12-18"),
        ] {
            let now = DateTime::parse_from_rfc3339(now)
                .unwrap()
                .with_timezone(&WITA);
            let mut answer = String::new();
            question.sales(&mut answer, Some(&report), now);
            assert!(answer.contains(&format!(
                "Data Sales & Marketing hari ini tidak tersedia untuk {date} WITA."
            )));
            assert!(answer.contains("Snapshot produksi sintetis bertanggal 2026-12-17 WITA."));
            assert!(!answer.contains("2 booking"));
            assert!(!answer.contains("Tayangan organik"));
        }

        let now = DateTime::parse_from_rfc3339("2026-12-17T02:00:00Z")
            .unwrap()
            .with_timezone(&WITA);
        let mut answer = String::new();
        question.sales(&mut answer, Some(&report), now);
        assert!(answer.contains("Produksi: 2 booking"));
        assert!(answer.contains("Data Marketing hari ini tidak tersedia."));
        assert!(!answer.contains("Tayangan organik"));
    }
}
