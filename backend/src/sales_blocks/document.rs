//! Laporan Sales Production, Pick Up, dan Channels dari blok yang sama dengan panel dan chat.

use super::{Metrics, OTHERS, PICK_UP_GROUPS, SalesReport, charts, length};
use crate::{
    consent::Source,
    reports::{COMPLETE, ChartSpec, Document, Kind, Kpi, Missing, Origin, PARTIAL, Section, Table, Unit, outliers, shown},
    sales_scope::DateRange,
};
use serde_json::{Value, json};

fn adr(metrics: &Metrics) -> Value {
    json!(metrics.adr_idr.as_deref().and_then(|adr| adr.parse::<f64>().ok()))
}

fn text(value: impl serde::Serialize, unit: Unit) -> String {
    shown(&json!(value), unit).unwrap_or_default()
}

impl SalesReport {
    /// `Err` berisi alasan bila tidak ada angka untuk periode ini. Dokumen kosong tidak pernah dibuat.
    pub(crate) fn document(&self, kind: Kind) -> Result<Document, String> {
        let Some(totals) = &self.totals else {
            if matches!(kind, Kind::PickUp | Kind::SalesProduction) && let Some(out) = self.known_days(kind) {
                return Ok(out);
            }
            return Err(match (self.status, &self.coverage) {
                ("gagal dibaca", _) => "VHP di Supabase gagal dibaca. Coba lagi sebentar.".into(),
                (_, Some(coverage)) => format!("Produksi {} untuk periode itu belum boleh dibaca. {coverage}", self.property),
                _ => format!("Produksi {} belum lengkap untuk seluruh periode itu, jadi totalnya tidak dihitung. Tanpa data: {}.", self.property, self.absent()),
            });
        };
        let range = DateRange { start: self.period_start, end: self.period_end };
        let mut out = Document::new(kind, self.property, "tanggal booking WITA", range.start, range.end);
        out.synthetic = self.synthetic;
        out.sources = vec![Source::Vhp];
        let all = kind == Kind::SalesProduction;
        let (pick_up, mix) = (all || kind == Kind::PickUp, all || kind == Kind::Channels);
        for (label, unit, value) in [
            ("Booking", Unit::Count, json!(totals.bookings)),
            ("Room nights", Unit::Count, json!(totals.room_nights)),
            ("Revenue booked", Unit::Idr, json!(totals.revenue_idr)),
            ("ADR", Unit::Idr, adr(totals)),
        ] {
            out.kpis.push(Kpi { label: label.into(), unit, value });
        }
        let mut gap = |title: &str, reason: &str| out.missing.push(Missing { title: title.into(), reason: reason.into() });

        // Kekosongan yang mengenai jenis laporan ini saja, supaya statusnya berarti.
        if self.status != COMPLETE {
            gap("Pemuatan VHP", "Sumber belum menyatakan seluruh tanggal periode ini lengkap, jadi angkanya masih bisa berubah.");
        }
        if self.direct {
            gap("Penerimaan rekonsiliasi VHP", super::DIRECT_NOTE);
        }
        if self.channels.is_none() {
            gap("Rincian kanal", if self.channels_failed { "Rincian kanal gagal dibaca dari Supabase." } else { "Total kanal belum cocok dengan angka harian pada pemuatan yang sama, jadi rinciannya ditahan." });
        }
        let absent = self.days.iter().filter(|day| day.room_nights.is_none()).count();
        if pick_up && absent > 0 {
            gap("Day by Day", &format!("{absent} dari {} tanggal belum tersedia.", self.days.len()));
        }
        if mix {
            let outside: Vec<_> = self.matrix.iter().filter(|column| column.cells.is_none()).map(|column| column.property).collect();
            if !outside.is_empty() {
                gap("Property × Channel", &format!("{} belum boleh dibaca.", outside.join(" dan ")));
            }
        }
        for item in &self.gaps {
            let other = OTHERS.iter().any(|known| known.block == item.block);
            let wanted = match kind {
                Kind::PickUp => item.block == super::COMPARISONS.block,
                Kind::Channels => item.block == super::BY_CHANNEL.block,
                _ => true,
            };
            if wanted && (all || !other) {
                gap(item.block, item.needs);
            }
        }
        if all && self.fill.iter().any(|row| row.need.is_none()) {
            gap("Fill-up Target", "Jumlah kamar jual resmi beserta tanggal berlakunya belum dikonfirmasi.");
        }

        self.findings(&mut out, totals, kind);
        let sales = json!(self);
        if pick_up {
            out.sections.extend([charts::days(&sales), charts::groups(&sales), charts::comparisons(&sales)].into_iter().flatten());
        }
        out.sections.extend(charts::channels(&sales));
        if mix {
            out.sections.extend(charts::matrix(&sales));
            out.sections.extend(charts::by_channel(&sales));
        }
        if all {
            out.sections.extend(charts::fill(&sales));
        }
        if out.sections.iter().all(|section| !section.charted()) {
            // Tanpa rincian kanal, laporan satu hari masih punya empat angka utamanya.
            out.sections.insert(0, Section::new("Produksi", Table::new(
                &[("Ukuran", Unit::Text), ("Jumlah", Unit::Count)],
                vec![vec![json!("Booking"), json!(totals.bookings)], vec![json!("Room nights"), json!(totals.room_nights)]],
            )).chart(ChartSpec::ranking("Booking dan room nights", "Berapa produksi periode ini?", &[1])));
        }
        out.origins.push(Origin {
            name: self.source.into(),
            agent: "Revenue & Yield".into(),
            time: self.loaded_at.as_ref().map(|at| format!("dimuat {at}")),
            status: if self.status == COMPLETE { COMPLETE } else { PARTIAL }.into(),
            scope: format!("Produksi {} menurut tanggal booking. Booking batal dan complimentary tidak dihitung", self.property),
        });
        out.settle();
        Ok(out)
    }

    /// Tanggal periode ini yang tanpa data, sebagai rentang.
    fn absent(&self) -> String {
        let mut spans: Vec<DateRange> = Vec::new();
        for day in self.days.iter().filter(|day| day.date >= self.period_start && day.room_nights.is_none()) {
            match spans.last_mut().filter(|span| span.end.succ_opt() == Some(day.date)) {
                Some(span) => span.end = day.date,
                None => spans.push(DateRange::day(day.date)),
            }
        }
        spans.iter().map(|span| crate::reports::span(span.start, span.end)).collect::<Vec<_>>().join(", ")
    }

    /// Periode yang belum utuh: laju hariannya tetap tampil dengan celahnya, tanpa total, kanal, atau pembanding.
    fn known_days(&self, kind: Kind) -> Option<Document> {
        let days: Vec<_> = self.days.iter().filter(|day| (self.period_start..=self.period_end).contains(&day.date)).collect();
        let known: Vec<_> = days.iter().filter_map(|day| Some((day.date, day.room_nights?))).collect();
        if known.len() < 2 || self.status == "gagal dibaca" || self.coverage.is_some() {
            return None;
        }
        let mut out = Document::new(kind, self.property, "tanggal booking WITA", self.period_start, self.period_end);
        out.synthetic = self.synthetic;
        out.sources = vec![Source::Vhp];
        out.missing.push(Missing { title: "Total booking, room nights, revenue, dan ADR".into(), reason: format!("{} dari {} tanggal terbaca. Tanpa data: {}. Totalnya dihitung setelah semua tanggal ada.", known.len(), days.len(), self.absent()) });
        out.missing.push(Missing { title: "Kanal dan pembanding".into(), reason: "Keduanya membutuhkan seluruh tanggal periode ini.".into() });
        if self.direct {
            out.missing.push(Missing { title: "Penerimaan rekonsiliasi VHP".into(), reason: super::DIRECT_NOTE.into() });
        }
        out.sections.push(charts::days(&json!({"days": days}))?);
        out.findings.push(format!("{} dari {} tanggal sudah terbaca, jadi total periode ini belum dihitung.", known.len(), days.len()));
        let (date, top) = known.iter().rev().max_by_key(|(_, nights)| *nights)?;
        out.findings.push(format!("Tertinggi sejauh ini {}: {} room nights.", crate::briefing::day(*date), text(top, Unit::Count)));
        // Hari sebelum periode ikut menilai, karena aturannya butuh sedikitnya delapan nilai.
        let nights: Vec<_> = self.days.iter().map(|day| day.room_nights.map(|nights| nights as f64)).collect();
        if outliers(&nights).iter().any(|at| self.days[*at].date == *date) {
            out.recommendations.push(format!("Room nights {} jauh di atas hari lain. Pastikan booking terbesarnya dengan tim Sales sebelum membacanya sebagai tren.", crate::briefing::day(*date)));
        }
        out.recommendations.push("Tunggu tanggal yang belum ada sebelum membandingkan periode ini dengan periode lain.".into());
        out.origins.push(Origin {
            name: self.source.into(),
            agent: "Revenue & Yield".into(),
            time: None,
            status: PARTIAL.into(),
            scope: format!("Produksi {} menurut tanggal booking. Booking batal dan complimentary tidak dihitung", self.property),
        });
        out.settle();
        Some(out)
    }

    /// Room Production dari malam inap yang sudah ditarik. `None` bila belum ada satu pun.
    pub(crate) fn room_production(&self) -> Option<Document> {
        let (first, last) = (self.nights.first()?, self.nights.last()?);
        let mut out = Document::new(Kind::RoomProduction, self.property, "tanggal inap", self.period_start, self.period_end);
        out.synthetic = self.synthetic;
        out.sources = vec![Source::Vhp];
        let sum = |of: fn(&super::StayNight) -> u64| self.nights.iter().map(of).sum::<u64>();
        let (rooms, free) = (sum(|night| night.rooms), sum(|night| night.complimentary));
        for (label, value) in [("Room nights in-house", rooms), ("Complimentary", free)] {
            out.kpis.push(Kpi { label: label.into(), unit: Unit::Count, value: json!(value) });
        }
        let asked = length(DateRange { start: self.period_start, end: self.period_end });
        let absent = asked - self.nights.len() as u64;
        if absent > 0 {
            out.missing.push(Missing { title: "Malam tanpa data".into(), reason: format!("{absent} dari {asked} malam belum ditarik dari VHP.") });
        }
        out.missing.push(Missing { title: "Room revenue".into(), reason: "VHP mengirim lodging nett. Basis revenue untuk laporan ini menunggu keputusan definisi V11.".into() });
        out.findings.push(format!("{} room nights in-house, {} di antaranya complimentary.", text(rooms, Unit::Count), text(free, Unit::Count)));
        out.recommendations.push("Cocokkan satu malam dengan laporan Room Production di VHP sebelum dipakai untuk keputusan.".into());
        out.sections.extend(charts::nights(&json!(self)));
        out.origins.push(Origin {
            name: super::DIRECT.into(),
            agent: "Revenue & Yield".into(),
            time: self.nights.iter().map(|night| night.checked_at).min().map(|at| format!("dibaca {}", at.format("%Y-%m-%d %H:%M WITA"))),
            status: PARTIAL.into(),
            scope: format!("Kamar in-house {} untuk malam {} sampai {}", self.property, first.date, last.date),
        });
        out.settle();
        Some(out)
    }

    fn findings(&self, out: &mut Document, totals: &Metrics, kind: Kind) {
        let mut found = vec![format!(
            "{} room nights dari {} booking, revenue booked {}.",
            text(totals.room_nights, Unit::Count), text(totals.bookings, Unit::Count), text(totals.revenue_idr, Unit::Idr)
        )];
        let mut advice = Vec::new();
        if totals.bookings == 0 {
            found.push("Sumber mengonfirmasi tidak ada booking pada periode ini.".into());
        }
        if let Some(top) = self.channels.as_ref().and_then(|rows| rows.first()).filter(|row| row.metrics.revenue_idr > 0) {
            found.push(format!("Kanal terbesar {}: revenue {}, {} dari total.", top.label, text(top.metrics.revenue_idr, Unit::Idr), text(top.share, Unit::Percent)));
        }
        let group = |name: &str| self.groups.iter().flatten().find(|group| group.label == name);
        if kind != Kind::Channels
            && let (Some(direct), Some(ota)) = (group(PICK_UP_GROUPS[0]), group(PICK_UP_GROUPS[2]))
            && let (Some(direct), Some(ota)) = (direct.nights_share, ota.nights_share)
        {
            found.push(format!("Porsi room nights: Direct {}, OTA {}.", text(direct, Unit::Percent), text(ota, Unit::Percent)));
            if ota > direct {
                advice.push("OTA membawa lebih banyak room nights daripada Direct. Cocokkan harga dan benefit di situs resmi dengan OTA untuk tanggal yang sama.".into());
            }
        }
        if kind != Kind::Channels {
            let mut lower = Vec::new();
            for row in &self.comparisons {
                if let Some(change) = row.revenue {
                    found.push(format!("{}: revenue {}, room nights {}.", row.label, text(change, Unit::Change), row.room_nights.map_or_else(|| "tanpa pembanding".into(), |nights| text(nights, Unit::Change))));
                    if change < 0 {
                        lower.push(row.label.to_lowercase());
                    }
                }
            }
            if !lower.is_empty() {
                advice.push(format!("Revenue turun dibanding {}. Periksa kanal yang turun paling besar sebelum mengubah harga.", lower.join(" dan ")));
            }
        }
        if let Some(total) = self.by_channel.as_ref().filter(|_| kind != Kind::PickUp).and_then(|report| report.rows.last()) {
            if let Some(change) = total.mom_revenue {
                found.push(format!("Bulan berjalan: revenue {} MoM{}.", text(change, Unit::Change), total.yoy_revenue.map_or_else(String::new, |change| format!(" dan {} YoY", text(change, Unit::Change)))));
            }
        }
        // Hari yang jauh di atas hari lain tidak diubah, tetapi manager diminta memastikan bookingnya.
        let nights: Vec<_> = self.days.iter().map(|day| day.room_nights.map(|nights| nights as f64)).collect();
        if outliers(&nights).contains(&nights.len().wrapping_sub(1)) {
            advice.push("Room nights hari terakhir jauh di atas hari lain. Pastikan booking terbesarnya dengan tim Sales sebelum membacanya sebagai tren.".into());
        }
        if group(PICK_UP_GROUPS[3]).is_some() {
            advice.push("Petakan kanal yang belum dikenal supaya porsi grupnya akurat.".into());
        }
        if self.status != COMPLETE {
            advice.push("Buat ulang laporan ini setelah pemuatan VHP berikutnya sebelum mengambil keputusan harga.".into());
        }
        if kind == Kind::SalesProduction && self.target().is_none() {
            advice.push("Konfirmasi jumlah kamar jual resmi supaya capaian target dapat dihitung.".into());
        }
        if advice.is_empty() {
            advice.push("Pertahankan rencana berjalan. Tidak ada aturan peringatan yang terpenuhi pada periode ini.".into());
        }
        (out.findings, out.recommendations) = (found, advice);
    }
}
