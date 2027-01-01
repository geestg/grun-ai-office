use crate::{
    consent::Source,
    hermes::{Room, SalesFixture},
    sales_blocks::{self, Blocks},
    sales_production::WITA,
    sales_scope::{DateRange, Property, Selection},
    supabase_sales::{self, PILOT_DATE, SalesSource},
};
use chrono::{DateTime, FixedOffset};
use serde_json::Value;
use std::fmt::Write;

mod operations;

pub(crate) struct ReportQuestion {
    sales: bool,
    operations: bool,
    adr: bool,
    pickup: bool,
    /// Pick Up satu properti per kanal, tanpa bagian funnel v3.
    channels: bool,
    otb: bool,
    today: bool,
    selection: Option<Result<Selection, &'static str>>,
    v3: bool,
    /// Bagian funnel v3 selain Pick Up Report, yang tidak ada di laporan produksi.
    funnel: bool,
    /// Blok acuan Sales Production yang diminta untuk satu properti.
    blocks: Option<Blocks>,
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
        let production_report = ["sales production", "produksi sales", "produksi penjualan"]
            .iter()
            .any(|name| question.contains(name));
        let compares_history = mentions(&["bandingkan", "dibanding", "pembanding", "perbandingan"])
            || question.contains("tahun lalu");
        let channels = pickup && mentions(&["uluwatu", "canggu", "ubud"]);
        let property = Property::mentioned(&words).next();
        let blocks = Blocks::asked(&question)
            .filter(|blocks| property.is_some() || blocks.room_production() || question.contains("sales production"))
            // "OTB" di samping metrik produksi tetap dijawab jalur produksi.
            .filter(|blocks| blocks.answers() || blocks.room_production() || !(production || adr || pickup));
        let selection = if let Some(property) = property.filter(|_| blocks.is_some_and(|b| !b.reads())) {
            // Room Production memakai malam yang disebut, atau malam terakhir yang sudah lewat. Blok lain tidak punya sumber.
            if blocks.is_some_and(Blocks::room_production) {
                Selection::parse(&words, false).or(Some(Ok(Selection::yesterday(property))))
            } else {
                Some(Ok(Selection::today(property)))
            }
        } else if blocks.is_some() {
            Selection::parse(&words, true)
        } else if production || adr || pick_up_report || channels {
            Selection::parse(
                &words,
                (production_report && !compares_history) || pick_up_report || channels,
            )
        } else {
            None
        };
        let funnel = mentions(&["v3", "funnel"])
            || ["per jam", "meta ads"]
                .iter()
                .any(|phrase| question.contains(phrase));
        let v3 = funnel || pick_up_report;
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
            || selection.is_some()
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
            channels,
            otb,
            today,
            selection,
            v3,
            funnel,
            blocks,
            yesterday,
            last_year,
        })
    }

    pub(crate) fn sources(&self) -> Vec<Source> {
        [(self.sales, Source::Vhp), (self.operations, Source::Operations)]
            .into_iter()
            .filter_map(|(asked, source)| asked.then_some(source))
            .collect()
    }

    /// Cakupan bila yang diminta laporan produksi atau Pick Up saja, tanpa pembanding, OTB, atau funnel.
    pub(crate) fn whole_report(&self) -> Option<Selection> {
        let other = self.operations || self.adr || self.otb || self.funnel || self.yesterday || self.last_year;
        self.selection
            .and_then(Result::ok)
            .filter(|_| !other && self.blocks.is_none_or(|blocks| blocks == Blocks::ALL))
    }

    /// Permintaan produksi dengan properti dan periode yang bisa dicocokkan ke view VHP.
    pub(crate) fn scoped(&self) -> bool {
        self.selection.is_some() && self.blocks.is_none_or(Blocks::answers)
    }

    pub(crate) fn answer(self, source: Option<&SalesSource>) -> String {
        let now = crate::clock::now().with_timezone(&WITA);
        let fixture_on = crate::hermes::fixture_enabled();
        let mut answer = String::new();
        if self.sales {
            match self.selection {
                Some(Ok(selection)) => {
                    if let Some(range) = selection.range(now) {
                        if let Some(blocks) = self.blocks {
                            answer = sales_blocks::read(source, selection.property, range, now, blocks)
                                .markdown(blocks);
                        } else if selection.property == Property::Uluwatu
                            && range == DateRange::day(PILOT_DATE)
                            && !source.is_some_and(SalesSource::has_period_fixture)
                        {
                            self.pilot(&mut answer, source, now);
                        } else if let Some(text) = sales_blocks::from_direct(source, selection.property, range, now) {
                            answer = text;
                        } else {
                            supabase_sales::answer_period(
                                &mut answer,
                                source,
                                now,
                                selection.property,
                                range,
                                self.v3 || self.channels,
                            );
                        }
                    } else {
                        answer.push_str("Periode Sales Production tidak valid.\n");
                    }
                }
                Some(Err(message)) => writeln!(answer, "{message}").unwrap(),
                None if source.is_some() && self.today && now.date_naive() == PILOT_DATE => {
                    self.pilot(&mut answer, source, now);
                }
                None if !fixture_on => {
                    answer.push_str(
                        "## Sales & Marketing\n\nLaporan ruang: data belum tersedia. Sebut satu properti dan satu tanggal untuk membaca produksi VHP.\n",
                    );
                    supabase_sales::pilot_coverage(&mut answer);
                }
                None => {
                    answer.push_str("## Sales & Marketing (sintetis)\n\n");
                    let report = fixture_on.then(|| Room::sales_fixture().ok()).flatten();
                    self.sales(&mut answer, report.as_ref(), now);
                }
            }
        }
        if self.operations {
            if self.sales {
                answer.push('\n');
            }
            if fixture_on {
                answer.push_str("## Operations & Performance (sintetis)\n\n");
                match Room::Operations.chat_fixture() {
                    Ok(report) => operations::briefing(&mut answer, &report),
                    _ => answer.push_str("Laporan Operations & Performance tidak tersedia.\n"),
                }
            } else {
                writeln!(
                    answer,
                    "## Operations & Performance\n\n{}",
                    crate::hermes::OPERATIONS_UNAVAILABLE
                )
                .unwrap();
            }
        }
        answer
    }

    fn pilot(&self, out: &mut String, source: Option<&SalesSource>, now: DateTime<FixedOffset>) {
        let daily = supabase_sales::answer(out, source, now);
        if self.v3 {
            supabase_sales::append_v3(out, source, now, daily.as_ref(), false);
        } else if self.channels {
            supabase_sales::append_v3(out, source, now, daily.as_ref(), true);
        }
        for (requested, section) in [
            (self.pickup && !self.channels, "Pickup OTB"),
            (self.otb, "OTB 30 malam"),
            (self.adr, "Matriks ADR properti dan kanal"),
            (self.last_year, "Pembanding historis produksi"),
        ] {
            if requested {
                writeln!(
                    out,
                    "{section} · data belum tersedia dari view produksi harian."
                )
                .unwrap();
            }
        }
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
