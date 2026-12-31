//! Laporan Sales Production, Pick Up, dan Channels dari blok yang sama dengan panel dan chat.

use super::{Metrics, OTHERS, PICK_UP_GROUPS, SalesReport, length};
use crate::{
    consent::Source,
    reports::{COMPLETE, Document, Kind, Kpi, Missing, Origin, PARTIAL, Section, Table, Unit, shown},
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
            return Err(match (self.status, &self.coverage) {
                ("gagal dibaca", _) => "VHP di Supabase gagal dibaca. Coba lagi sebentar.".into(),
                (_, Some(coverage)) => format!("Produksi {} untuk periode itu belum boleh dibaca. {coverage}", self.property),
                _ => {
                    let absent: Vec<_> = self.days.iter().filter(|day| day.date >= self.period_start && day.room_nights.is_none()).map(|day| crate::briefing::day(day.date)).collect();
                    format!("Produksi {} belum lengkap untuk seluruh periode itu, jadi totalnya tidak dihitung. Tanpa data: {}.", self.property, absent.join(", "))
                }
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
        if pick_up {
            self.pick_up_sections(&mut out);
        }
        if let Some(rows) = &self.channels {
            out.sections.push(
                Section::new("Channels", Table::new(
                    &[("Kanal VHP", Unit::Text), ("Grup", Unit::Text), ("Booking", Unit::Count), ("Room nights", Unit::Count), ("Revenue booked", Unit::Idr), ("ADR", Unit::Idr), ("Porsi revenue", Unit::Percent)],
                    rows.iter().map(|row| vec![json!(row.label), json!(row.group), json!(row.metrics.bookings), json!(row.metrics.room_nights), json!(row.metrics.revenue_idr), adr(&row.metrics), json!(row.share)]).collect(),
                ).with_total(Some(vec![json!("Total"), json!(""), json!(totals.bookings), json!(totals.room_nights), json!(totals.revenue_idr), adr(totals), json!("")])))
                .bars("Revenue booked per kanal", 4),
            );
        }
        if mix {
            self.mix_sections(&mut out);
        }
        if all {
            out.sections.push(Section::new("Fill-up Target", Table::new(
                &[("Properti", Unit::Text), ("Room nights per hari", Unit::Decimal), ("Target per hari", Unit::Decimal), ("Capaian", Unit::Percent)],
                self.fill.iter().map(|row| vec![json!(row.property), json!(row.sold), json!(row.need), json!(row.percent)]).collect(),
            )).note(self.capacity_note.clone()));
        }
        if out.sections.iter().all(|section| !section.charted()) {
            // Tanpa rincian kanal, laporan satu hari masih punya empat angka utamanya.
            out.sections.insert(0, Section::new("Produksi", Table::new(
                &[("Ukuran", Unit::Text), ("Jumlah", Unit::Count)],
                vec![vec![json!("Booking"), json!(totals.bookings)], vec![json!("Room nights"), json!(totals.room_nights)]],
            )).bars("Booking dan room nights", 1));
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
        out.findings.push(format!("{} room nights in-house pada {} malam inap, {} di antaranya complimentary.",
            text(rooms, Unit::Count), text(self.nights.len(), Unit::Count), text(free, Unit::Count)));
        out.recommendations.push("Cocokkan satu malam dengan laporan Room Production di VHP sebelum dipakai untuk keputusan.".into());
        out.sections.push(Section::new("Kamar in-house per malam", Table::new(
            &[("Tanggal inap", Unit::Text), ("Kamar in-house", Unit::Count), ("Complimentary", Unit::Count)],
            self.nights.iter().map(|night| vec![json!(night.date.to_string()), json!(night.rooms), json!(night.complimentary)]).collect(),
        ).with_total(Some(vec![json!("Total"), json!(rooms), json!(free)]))).days("Kamar in-house per tanggal inap", 1).note(super::NIGHTS_NOTE));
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

    fn pick_up_sections(&self, out: &mut Document) {
        if let Some(groups) = self.groups.as_ref().filter(|groups| groups.iter().any(|group| group.metrics.room_nights > 0)) {
            out.sections.push(
                Section::new("Pick Up Report", Table::new(
                    &[("Grup", Unit::Text), ("Booking", Unit::Count), ("Room nights", Unit::Count), ("Porsi room nights", Unit::Percent), ("Revenue booked", Unit::Idr), ("ADR", Unit::Idr)],
                    groups.iter().map(|row| vec![json!(row.label), json!(row.metrics.bookings), json!(row.metrics.room_nights), json!(row.nights_share), json!(row.metrics.revenue_idr), adr(&row.metrics)]).collect(),
                ))
                .bars("Room nights per grup", 2),
            );
        }
        if !self.comparisons.is_empty() {
            out.sections.push(Section::new("Pembanding", Table::new(
                &[("Pembanding", Unit::Text), ("Tanggal booking", Unit::Text), ("Room nights", Unit::Count), ("Revenue booked", Unit::Idr), ("Perubahan room nights", Unit::Change), ("Perubahan revenue", Unit::Change), ("Perubahan ADR", Unit::Change)],
                self.comparisons.iter().map(|row| vec![json!(row.label), json!(format!("{} sampai {}", row.start, row.end)), json!(row.totals.room_nights), json!(row.totals.revenue_idr), json!(row.room_nights), json!(row.revenue), json!(row.adr)]).collect(),
            )).note("Perubahan membandingkan periode laporan terhadap baris ini. Tahun lalu berarti hari yang sama 52 minggu sebelumnya."));
        }
        let known = self.days.iter().filter(|day| day.room_nights.is_some()).count();
        if known > 0 {
            let average = self.day_average.map(|average| format!("Rata-rata {} room nights per hari.", text(average, Unit::Decimal)));
            let section = Section::new("Day by Day", Table::new(
                &[("Tanggal booking", Unit::Text), ("Room nights", Unit::Count)],
                self.days.iter().map(|day| vec![json!(day.date.to_string()), json!(day.room_nights)]).collect(),
            )).days("Room nights per tanggal booking", 1);
            out.sections.push(match average {
                Some(average) => section.note(average),
                None => section,
            });
        }
    }

    fn mix_sections(&self, out: &mut Document) {
        let rows: Vec<_> = self.matrix.iter().flat_map(|column| {
            column.cells.iter().flatten().map(|cell| {
                vec![json!(column.property), json!(cell.label), json!(cell.adr_idr.as_deref().and_then(|adr| adr.parse::<f64>().ok())), json!(cell.per_day)]
            })
        }).collect();
        if !rows.is_empty() {
            let days = length(DateRange { start: self.period_start, end: self.period_end });
            let section = Section::new("Property × Channel", Table::new(
                &[("Properti", Unit::Text), ("Kanal VHP", Unit::Text), ("ADR", Unit::Idr), ("Room nights per hari", Unit::Decimal)], rows,
            ));
            out.sections.push(if days > 1 { section.note("ADR dengan kurang dari satu room night per hari belum cukup kuat untuk dibandingkan.") } else { section });
        }
        if let Some(report) = &self.by_channel {
            let [last_year, last_month, month] = report.periods.map(|(start, end)| format!("{start} sampai {end}"));
            out.sections.push(Section::new("Sales by Channels, MoM dan YoY", Table::new(
                &[("Kanal", Unit::Text), ("Room nights", Unit::Count), ("Revenue booked", Unit::Idr), ("MoM room nights", Unit::Change), ("MoM revenue", Unit::Change), ("YoY room nights", Unit::Change), ("YoY revenue", Unit::Change)],
                report.rows.iter().map(|row| vec![json!(row.label), json!(row.room_nights[2]), json!(row.revenue_idr[2]), json!(row.mom_nights), json!(row.mom_revenue), json!(row.yoy_nights), json!(row.yoy_revenue)]).collect(),
            )).note(format!("Tanggal booking {month}, dibanding {last_month} (MoM) dan {last_year} (YoY).")));
        }
    }
}
