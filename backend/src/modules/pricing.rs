//! Pricing & Yielding menurut acuan Pricing Cockpit. Okupansi, standard pace, forecast, dan target hanya tampil bila
//! baris sumbernya lengkap menurut `contracts/pricing-yielding-v1.schema.json`. Selama view itu belum diizinkan, produksi
//! menampilkan jumlah kamar dari Daily Forecast VHP dan harga tampil, tanpa persentase.

use crate::{
    briefing::day,
    consent::Source,
    google_hotels::{PriceCheck, PriceNights},
    on_the_books::Forecast,
    reports::{COMPLETE, ChartSpec, Document, Kind, Kpi, Missing, Origin, PARTIAL, Section, Table, Unit, shown},
    sales_scope::{DateRange, MONTHS, Property},
    vhp::Direct,
};
use anyhow::{Context, Result, ensure};
use chrono::{Datelike, Days, Months, NaiveDate};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;

const PROPERTIES: [Property; 3] = [Property::Uluwatu, Property::Canggu, Property::Ubud];
/// Selisih okupansi terhadap standard pace, dalam poin, yang mengubah saran satu malam. Usulan Y9.
const ACT_BEYOND: f64 = 10.0;
/// Rasio pickup yang dibutuhkan terhadap pickup yang berjalan, menurut Brief AI Office.
const AT_RISK: f64 = 1.0;
const OUT_OF_REACH: f64 = 1.3;
/// Kalender tindakan hanya untuk malam yang masih dapat diubah harganya dalam waktu dekat.
const ACTION_NIGHTS: usize = 30;
const ACTIONS: usize = 14;

/// Yang belum bisa dijawab tanpa view on the books dan standard pace.
const NEEDS: [(&str, &str); 5] = [
    ("Okupansi, standard pace, dan saran per malam", "Jumlah kamar jual belum disahkan dan riwayat okupansi per jarak hari sebelum menginap belum boleh dibaca, jadi delta terhadap pace dan saran dorong, tahan, atau naikkan belum dihitung."),
    ("Revenue on the books, ADR, dan RevPAR", "View per tanggal inap beserta revenue belum dibuat. Izin saat ini hanya memuat tanggal booking."),
    ("Posisi harga kompetitor", "Daftar hotel pembanding per properti belum disahkan Revenue."),
    ("Forecast revenue", "Metode, sumber, dan asumsi forecast belum disahkan pemiliknya, jadi tidak ada angka forecast."),
    ("Target revenue", "Belum ada target bulanan yang disahkan."),
];

fn text(value: impl serde::Serialize, unit: Unit) -> String {
    shown(&json!(value), unit).unwrap_or_default()
}

fn short(property: &str) -> &str {
    property.trim_start_matches("GRÜN ")
}

fn month_name(date: NaiveDate) -> String {
    let name = MONTHS[date.month0() as usize];
    format!("{}{} {}", name[..1].to_uppercase(), &name[1..], date.year())
}

struct Night {
    date: NaiveDate,
    rooms: u32,
    otb: u32,
    otb_before: u32,
    /// Kamar dari booking yang dibuat sedikitnya 1 dan 14 hari lalu.
    otb_day: u32,
    otb_fortnight: u32,
    pace: f64,
    pace_before: f64,
    revenue: u64,
    last_rooms: u32,
    last_revenue: u64,
}

impl Night {
    /// Selisih kamar terhadap standard pace.
    fn gap(&self) -> f64 {
        f64::from(self.otb) - self.pace * f64::from(self.rooms) / 100.0
    }

    /// Perubahan selisih itu dalam 7 hari terakhir.
    fn moved(&self) -> f64 {
        self.gap() - (f64::from(self.otb_before) - self.pace_before * f64::from(self.rooms) / 100.0)
    }

    fn occupancy(&self) -> f64 {
        f64::from(self.otb) / f64::from(self.rooms) * 100.0
    }

    /// Saran untuk manager. Aplikasi tidak pernah mengubah tarif.
    fn advice(&self) -> &'static str {
        match self.occupancy() - self.pace {
            _ if self.otb == self.rooms => "Penuh",
            points if points <= -ACT_BEYOND => "Dorong",
            points if points >= ACT_BEYOND => "Naikkan",
            _ => "Tahan",
        }
    }
}

#[derive(Deserialize)]
struct Method {
    method: String,
    source: String,
    assumptions: Vec<String>,
}

#[derive(Deserialize)]
struct Target {
    property: String,
    month_offset: u32,
    revenue_idr: u64,
    /// Revenue malam yang sudah lewat pada bulan itu.
    realized_idr: u64,
    verified: bool,
}

pub(super) struct Cockpit {
    today: NaiveDate,
    source: String,
    pace_method: String,
    forecast: Option<Method>,
    targets: Vec<Target>,
    nights: BTreeMap<String, Vec<Night>>,
}

struct Sum {
    rooms: u64,
    otb: u64,
    gap: f64,
    moved: f64,
    /// Kamar yang bertambah dalam 1, 7, dan 14 hari terakhir.
    pickup: [i64; 3],
    revenue: u64,
    last_rooms: u64,
    last_revenue: u64,
}

fn sum<'a>(nights: impl IntoIterator<Item = &'a Night>) -> Sum {
    nights.into_iter().fold(Sum { rooms: 0, otb: 0, gap: 0.0, moved: 0.0, pickup: [0; 3], revenue: 0, last_rooms: 0, last_revenue: 0 }, |sum, night| Sum {
        rooms: sum.rooms + u64::from(night.rooms), otb: sum.otb + u64::from(night.otb), gap: sum.gap + night.gap(), moved: sum.moved + night.moved(),
        pickup: std::array::from_fn(|at| sum.pickup[at] + i64::from(night.otb) - i64::from([night.otb_day, night.otb_before, night.otb_fortnight][at])),
        revenue: sum.revenue + night.revenue, last_rooms: sum.last_rooms + u64::from(night.last_rooms), last_revenue: sum.last_revenue + night.last_revenue,
    })
}

impl Sum {
    fn occupancy(&self) -> Option<f64> {
        (self.rooms > 0).then(|| self.otb as f64 / self.rooms as f64 * 100.0)
    }

    fn adr(&self) -> Option<f64> {
        (self.otb > 0).then(|| self.revenue as f64 / self.otb as f64)
    }

    /// Revenue per kamar yang dapat dijual, terisi atau tidak.
    fn revpar(&self) -> Option<f64> {
        (self.rooms > 0).then(|| self.revenue as f64 / self.rooms as f64)
    }

    /// Nilai kamar yang kurang atau lebih, memakai ADR yang sudah terjual pada malam yang sama.
    fn gap_revenue(&self) -> Option<f64> {
        self.adr().map(|adr| (self.gap.round() * adr).round())
    }
}

fn weeks(nights: &[Night]) -> impl Iterator<Item = (String, Sum)> {
    nights.chunks(7).map(|week| {
        let (first, last) = (week[0].date, week[week.len() - 1].date);
        (format!("{}–{}", crate::briefing::short_day(first, last), crate::briefing::short_day(last, last)), sum(week))
    })
}

impl Cockpit {
    /// Fixture sintetis yang malam pertamanya digeser ke hari ini.
    pub(super) fn fixture(today: NaiveDate) -> Result<Self> {
        type Row = (String, u64, u32, u32, u32, f64, f64, u64, u32, u64, u32, u32);
        #[derive(Deserialize)]
        struct Fixture {
            source: String,
            pace_method: String,
            forecast: Option<Method>,
            targets: Vec<Target>,
            rows: Vec<Row>,
        }
        let fixture: Fixture = serde_json::from_str(include_str!("../../fixtures/pricing-yielding.json"))?;
        ensure!(fixture.source == "Fixture sintetis", "Fixture Pricing harus berlabel sintetis.");
        let mut nights = BTreeMap::<String, Vec<Night>>::new();
        for (property, at, rooms, otb, otb_before, pace, pace_before, revenue, last_rooms, last_revenue, otb_day, otb_fortnight) in fixture.rows {
            ensure!(rooms > 0 && otb <= rooms && (0.0..=100.0).contains(&pace), "Kamar terjual melebihi kamar jual.");
            nights.entry(property).or_default().push(Night { date: today + Days::new(at), rooms, otb, otb_before, otb_day, otb_fortnight, pace, pace_before, revenue, last_rooms, last_revenue });
        }
        Ok(Self { today, source: fixture.source, pace_method: fixture.pace_method, forecast: fixture.forecast, targets: fixture.targets, nights })
    }

    pub(super) fn document(&self, only: Option<Property>, days: usize) -> Result<Document> {
        let end = self.today + Days::new(days as u64 - 1);
        let label = only.map_or("GRÜN Uluwatu, Canggu, dan Ubud", Property::label);
        let mut out = Document::new(Kind::Pricing, label, "tanggal inap", self.today, end);
        out.synthetic = true;
        out.sources = vec![Source::Vhp];
        match only {
            Some(property) => self.one(&mut out, property, days)?,
            None => self.every(&mut out, days),
        }
        out.origins.push(Origin { name: self.source.clone(), agent: "Revenue & Yield".into(), time: Some(format!("data {}", day(self.today))), status: COMPLETE.into(), scope: "Kamar on the books menurut tanggal inap".into() });
        out.settle();
        Ok(out)
    }

    fn pace_chart(title: &str) -> ChartSpec {
        ChartSpec::line(title, "Di tanggal mana penjualan tertinggal dari biasanya?", &[1, 2])
    }

    fn pace_table(nights: &[Night]) -> Table {
        Table::new(&[("Tanggal inap", Unit::Text), ("On the books", Unit::Percent), ("Standard pace", Unit::Percent), ("Kamar terjual", Unit::Count), ("Kamar tersedia", Unit::Count)],
            nights.iter().map(|night| vec![json!(night.date.to_string()), json!(night.occupancy()), json!(night.pace), json!(night.otb), json!(night.rooms - night.otb)]).collect())
    }

    fn one(&self, out: &mut Document, property: Property, days: usize) -> Result<()> {
        let all = self.nights.get(property.label()).context("Properti tidak ada di sumber pace.")?;
        let nights = &all[..days.min(all.len())];
        let total = sum(nights);
        let below = nights.iter().filter(|night| night.gap() < 0.0).count();
        for (label, unit, value) in [
            ("Okupansi on the books", Unit::Percent, json!(total.occupancy())), ("Gap room nights", Unit::Count, json!(total.gap.round())),
            ("Revenue on the books", Unit::Idr, json!(total.revenue)), ("ADR", Unit::Idr, json!(total.adr())),
        ] {
            out.kpis.push(Kpi { label: label.into(), unit, value });
        }
        out.sections.push(Section::new("On the books dan standard pace", Self::pace_table(nights)).chart(Self::pace_chart("Okupansi on the books dan standard pace"))
            .note(format!("{below} dari {} malam di bawah standard pace. {}", nights.len(), self.pace_method)));
        let rows: Vec<_> = weeks(nights).map(|(week, sum)| vec![json!(week), json!(sum.gap.round()), json!(sum.gap_revenue()), json!(sum.moved.round())]).collect();
        let worst = rows.iter().min_by(|a, b| a[1].as_f64().unwrap_or(0.0).total_cmp(&b[1].as_f64().unwrap_or(0.0))).cloned();
        let columns = |last: &'static str| [("Pekan", Unit::Text), ("Gap room nights", Unit::Count), ("Gap revenue", Unit::Idr), (last, Unit::Count)];
        out.sections.push(Section::new("Gap per pekan", Table::new(&columns("Perubahan 7 hari"), rows.clone()))
            .chart(ChartSpec::diverging("Selisih terhadap standard pace", "Pekan mana yang perlu didorong?", &[1, 2], "Standard pace").ordered())
            .note("Gap room nights menjumlahkan selisih okupansi kali kamar jual setiap malam. Gap revenue mengalikannya dengan ADR yang sudah terjual pada pekan yang sama."));
        if rows.iter().any(|row| row[3].as_f64().is_some_and(|moved| moved != 0.0)) {
            out.sections.push(Section::new("Pace change", Table::new(&[("Pekan", Unit::Text), ("Perubahan gap", Unit::Count)], rows.iter().map(|row| vec![row[0].clone(), row[3].clone()]).collect()))
                .chart(ChartSpec::diverging("Perubahan gap room nights dalam 7 hari terakhir", "Apakah jarak ke pace membaik?", &[1], "7 hari lalu").ordered()));
        }
        self.actions(out, nights);
        let pickup: Vec<_> = weeks(nights).map(|(week, sum)| std::iter::once(json!(week)).chain(sum.pickup.iter().map(|rooms| json!(rooms))).collect::<Vec<_>>()).collect();
        // Pembatalan yang lebih banyak daripada booking baru membuat angkanya negatif, jadi grafiknya berangkat dari nol.
        out.sections.push(Section::new("Pickup", Table::new(&[("Pekan inap", Unit::Text), ("1 hari", Unit::Count), ("7 hari", Unit::Count), ("14 hari", Unit::Count)], pickup))
            .chart(ChartSpec::diverging("Kamar yang bertambah menurut pekan inap", "Pekan mana yang sedang dibooking?", &[2, 1, 3], "Tidak berubah").ordered())
            .note("Kamar on the books hari ini dikurangi 1, 7, dan 14 hari lalu, untuk malam yang sama."));
        let mut months = BTreeMap::<(i32, u32), Vec<&Night>>::new();
        for night in nights {
            months.entry((night.date.year(), night.date.month())).or_default().push(night);
        }
        let rates = months.values().map(|nights| {
            let sum = sum(nights.iter().copied());
            vec![json!(month_name(nights[0].date)), json!(sum.adr().map(f64::round)), json!(sum.revpar().map(f64::round)), json!(sum.occupancy())]
        }).collect();
        out.sections.push(Section::new("ADR dan RevPAR", Table::new(&[("Bulan", Unit::Text), ("ADR", Unit::Idr), ("RevPAR", Unit::Idr), ("Okupansi on the books", Unit::Percent)], rates))
            .chart(ChartSpec::grouped("ADR dan RevPAR per bulan inap", "Apakah kamar yang terjual cukup mengisi pendapatan per kamar?", &[1, 2]).ordered())
            .note("ADR membagi revenue dengan kamar terjual. RevPAR membaginya dengan seluruh kamar yang dapat dijual, jadi kamar kosong ikut menurunkannya."));
        out.sections.push(Section::new("Dibanding tahun lalu", Table::new(
            &[("Bulan", Unit::Text), ("Revenue on the books", Unit::Idr), ("Revenue tahun lalu", Unit::Idr), ("Room nights", Unit::Count), ("Room nights tahun lalu", Unit::Count), ("ADR", Unit::Idr)],
            months.values().map(|nights| {
                let sum = sum(nights.iter().copied());
                vec![json!(month_name(nights[0].date)), json!(sum.revenue), json!(sum.last_revenue), json!(sum.otb), json!(sum.last_rooms), json!(sum.adr())]
            }).collect(),
        )).chart(ChartSpec::grouped("Revenue per bulan inap", "Bulan mana yang sudah melewati tahun lalu?", &[1, 2]).ordered())
            .note("Hanya malam di dalam rentang analisis. Tahun lalu berarti hasil akhir malam yang sama, jadi wajar bila lebih besar daripada booking yang masih berjalan."));
        self.targets(out, property, all);
        self.needed(out, property, all);

        out.findings.push(format!("Okupansi on the books {} untuk {}.", text(total.occupancy(), Unit::Percent), crate::reports::span(nights[0].date, nights[nights.len() - 1].date)));
        out.findings.push(format!("{below} dari {} malam di bawah standard pace. Selisih seluruh rentang {} room nights.", nights.len(), text(total.gap.round(), Unit::Count)));
        if let Some(worst) = worst.filter(|row| row[1].as_f64().is_some_and(|gap| gap < 0.0)) {
            let week = worst[0].as_str().unwrap_or_default();
            out.findings.push(format!("Pekan paling tertinggal {week}: {} room nights.", text(&worst[1], Unit::Count)));
            out.recommendations.push(format!("Periksa harga, batas menginap, dan promosi untuk pekan {week} sebelum pekan lain."));
        }
        out.recommendations.push("Tahan diskon pada malam yang sudah di atas pace, lalu bandingkan lagi setelah pemuatan berikutnya.".into());
        Ok(())
    }

    /// Dorong, tahan, atau naikkan per malam, menurut selisihnya terhadap standard pace.
    fn actions(&self, out: &mut Document, nights: &[Night]) {
        let near = &nights[..ACTION_NIGHTS.min(nights.len())];
        let points = |night: &Night| night.occupancy() - night.pace;
        let named = |advice: &str| {
            let mut found: Vec<_> = near.iter().filter(|night| night.advice() == advice).collect();
            found.sort_by(|a, b| points(b).abs().total_cmp(&points(a).abs()));
            found
        };
        let (push, raise) = (named("Dorong"), named("Naikkan"));
        // Hanya malam yang perlu tindakan, yang selisihnya paling jauh. Bila tidak ada, dua pekan terdekat sebagai gambaran.
        let mut listed: Vec<_> = push.iter().chain(&raise).copied().collect();
        listed.sort_by(|a, b| points(b).abs().total_cmp(&points(a).abs()));
        listed.truncate(ACTIONS);
        let quiet = listed.is_empty();
        if quiet {
            listed.extend(near.iter().take(14));
        }
        listed.sort_by_key(|night| night.date);
        let short = |night: &Night| crate::briefing::short_day(night.date, night.date);
        let rows = listed.iter().map(|night| vec![json!(format!("{}, {}", short(night), night.advice().to_lowercase())), json!(points(night)), json!(night.occupancy()), json!(night.pace), json!(night.rooms - night.otb)]).collect();
        let limit = text(ACT_BEYOND, Unit::Count);
        out.sections.push(Section::new("Kalender tindakan", Table::new(&[
            ("Malam dan saran", Unit::Text), ("Selisih okupansi, poin", Unit::Decimal), ("On the books", Unit::Percent), ("Standard pace", Unit::Percent), ("Kamar tersedia", Unit::Count),
        ], rows)).chart(ChartSpec::diverging("Okupansi dikurangi standard pace, dalam poin", if quiet { "Adakah malam yang perlu tindakan dalam dua pekan ini?" } else { "Malam mana yang perlu didorong, dan mana yang harganya boleh naik?" }, &[1], "Standard pace").neutral(ACT_BEYOND).ordered())
            .note(format!("Dari {} malam terdekat: dorong {}, naikkan {}, sisanya tahan. Batasnya {limit} poin di bawah atau di atas pace. Ini saran; tarif hanya diubah oleh Revenue.", near.len(), push.len(), raise.len())));
        let first = |found: &[&Night]| found.iter().take(3).map(|night| short(night)).collect::<Vec<_>>().join(", ");
        if !push.is_empty() {
            out.recommendations.push(format!("Dorong {} malam, mulai dari {}: periksa harga, minimum menginap, dan promosi.", push.len(), first(&push)));
        }
        if !raise.is_empty() {
            out.recommendations.push(format!("Pertimbangkan harga lebih tinggi pada {} malam yang jauh di atas pace, mulai dari {}.", raise.len(), first(&raise)));
        }
    }

    /// Kamar per hari yang masih dibutuhkan supaya target tercapai, dibanding laju 14 hari terakhir.
    fn needed(&self, out: &mut Document, property: Property, all: &[Night]) {
        let first = self.today.with_day(1).expect("tanggal 1 selalu ada");
        let Some(last) = all.last().map(|night| night.date) else { return };
        let rows: Vec<_> = self.targets.iter().filter(|target| target.verified && target.property == property.label()).filter_map(|target| {
            let start = first + Months::new(target.month_offset);
            let end = start + Months::new(1) - Days::new(1);
            if last < end { return None }
            let sum = sum(all.iter().filter(|night| (start..=end).contains(&night.date)));
            let adr = sum.adr()?;
            let short = target.revenue_idr as f64 - target.realized_idr as f64 - sum.revenue as f64;
            let rooms = (short / adr).ceil().max(0.0);
            let days = (end - self.today).num_days() + 1;
            let (daily, running) = (rooms / days as f64, sum.pickup[2] as f64 / 14.0);
            let ratio = (running > 0.0).then(|| daily / running);
            let state = if rooms == 0.0 { "Sudah tercapai" }
                else if rooms > (sum.rooms - sum.otb) as f64 { "Kamar tidak cukup pada ADR sekarang" }
                else if ratio.is_some_and(|ratio| ratio <= AT_RISK) { "On track" }
                else if ratio.is_some_and(|ratio| ratio <= OUT_OF_REACH) { "Berisiko" }
                else { "Tidak terkejar tanpa tindakan" };
            Some(vec![json!(month_name(start)), json!(running), json!(daily), json!(state), json!(rooms), json!(days), json!(sum.rooms - sum.otb)])
        }).collect();
        if rows.is_empty() {
            return;
        }
        for row in rows.iter().filter(|row| row[4].as_f64().is_some_and(|rooms| rooms > 0.0)) {
            out.findings.push(format!("{} butuh {} kamar per hari untuk mencapai target. Laju 14 hari terakhir {}: {}.", row[0].as_str().unwrap_or_default(), text(&row[2], Unit::Decimal), text(&row[1], Unit::Decimal), row[3].as_str().unwrap_or_default().to_lowercase()));
        }
        out.sections.push(Section::new("Pickup yang dibutuhkan", Table::new(&[
            ("Bulan", Unit::Text), ("Pickup per hari sekarang", Unit::Decimal), ("Dibutuhkan per hari", Unit::Decimal), ("Keadaan", Unit::Text), ("Kamar yang masih dibutuhkan", Unit::Count), ("Hari tersisa", Unit::Count), ("Kamar tersedia", Unit::Count),
        ], rows)).chart(ChartSpec::bullet("Pickup per hari terhadap yang dibutuhkan", "Apakah laju booking cukup untuk mengejar target?", 1, 2))
            .note("Kamar yang dibutuhkan = sisa target dibagi ADR on the books bulan itu. Lajunya rata-rata 14 hari terakhir. Sampai 1,0 kali laju itu dibaca on track, sampai 1,3 kali berisiko, dan di atasnya tidak terkejar tanpa tindakan."));
    }

    /// Target hanya dari yang sudah disahkan, dan forecast hanya bila metode, sumber, dan asumsinya tercatat.
    fn targets(&self, out: &mut Document, property: Property, all: &[Night]) {
        let method = self.forecast.as_ref().filter(|known| !known.method.is_empty() && !known.source.is_empty() && !known.assumptions.is_empty());
        let first = self.today.with_day(1).expect("tanggal 1 selalu ada");
        let last = all.last().map(|night| night.date);
        let rows: Vec<_> = self.targets.iter().filter(|target| target.verified && target.property == property.label()).filter_map(|target| {
            let start = first + Months::new(target.month_offset);
            let end = start + Months::new(1) - Days::new(1);
            // Bulan yang belum seluruhnya terbaca tidak dibandingkan dengan target sebulan penuh.
            if last? < end { return None }
            let nights: Vec<_> = all.iter().filter(|night| (start..=end).contains(&night.date)).collect();
            let booked = target.realized_idr + sum(nights.iter().copied()).revenue;
            let expected = method.map(|_| target.realized_idr as f64 + nights.iter().map(|night| night.revenue as f64 / (night.pace / 100.0)).sum::<f64>().round());
            Some(vec![json!(month_name(start)), json!(booked), json!(target.revenue_idr), json!(expected), json!(booked as f64 / target.revenue_idr as f64 * 100.0)])
        }).collect();
        if rows.is_empty() {
            out.missing.push(Missing { title: "Target revenue".into(), reason: format!("Belum ada target {} yang disahkan.", short(property.label())) });
            return;
        }
        let note = match method {
            Some(known) => format!("Forecast: {} Sumber: {}. Asumsi: {}", known.method, known.source, known.assumptions.join(" ")),
            None => "Forecast belum tersedia karena metode, sumber, atau asumsinya belum tercatat.".into(),
        };
        out.sections.push(Section::new("Target revenue", Table::new(
            &[("Bulan", Unit::Text), ("Revenue on the books", Unit::Idr), ("Target", Unit::Idr), ("Forecast", Unit::Idr), ("Capaian", Unit::Percent)], rows,
        )).chart(ChartSpec::bullet("Revenue on the books terhadap target", "Seberapa dekat setiap bulan dengan targetnya?", 1, 2)).note(note));
    }

    fn every(&self, out: &mut Document, days: usize) {
        let mut cells = Vec::new();
        let mut gaps = Vec::new();
        let mut lines = Vec::new();
        for property in PROPERTIES {
            let Some(nights) = self.nights.get(property.label()).map(|all| &all[..days.min(all.len())]) else { continue };
            let name = short(property.label());
            let total = sum(nights);
            out.kpis.push(Kpi { label: format!("On the books {name}"), unit: Unit::Percent, value: json!(total.occupancy()) });
            gaps.push(vec![json!(name), json!(total.gap.round()), json!(total.gap_revenue()), json!(total.occupancy())]);
            if days <= 30 {
                cells.extend(nights.iter().map(|night| vec![json!(night.date.to_string()), json!(name), json!(night.occupancy().round())]));
            } else {
                cells.extend(weeks(nights).map(|(week, sum)| vec![json!(week), json!(name), json!(sum.occupancy().map(f64::round))]));
            }
            lines.push(Section::new(name, Self::pace_table(nights)).chart(Self::pace_chart("On the books dan standard pace").top(100.0)));
        }
        let when = if days <= 30 { "Tanggal inap" } else { "Pekan inap" };
        out.sections.push(Section::new("Okupansi per properti dan tanggal", Table::new(&[(when, Unit::Text), ("Properti", Unit::Text), ("Okupansi on the books", Unit::Percent)], cells))
            .chart(ChartSpec::heatmap("Okupansi on the books", "Properti mana yang masih kosong pada tanggal mana?", 0, 1, 2)));
        out.sections.push(Section::new("Gap per properti", Table::new(&[("Properti", Unit::Text), ("Gap room nights", Unit::Count), ("Gap revenue", Unit::Idr), ("Okupansi on the books", Unit::Percent)], gaps.clone()))
            .chart(ChartSpec::diverging("Selisih terhadap standard pace", "Properti mana yang paling tertinggal?", &[1, 2], "Standard pace")).note(self.pace_method.clone()));
        out.sections.extend(lines);
        gaps.sort_by(|a, b| a[1].as_f64().unwrap_or(0.0).total_cmp(&b[1].as_f64().unwrap_or(0.0)));
        for row in &gaps {
            out.findings.push(format!("{}: okupansi on the books {}, selisih {} room nights terhadap standard pace.", row[0].as_str().unwrap_or_default(), text(&row[3], Unit::Percent), text(&row[1], Unit::Count)));
        }
        if let Some(worst) = gaps.first() {
            out.recommendations.push(format!("Buka {} lebih dulu dan lihat pekan yang paling tertinggal.", worst[0].as_str().unwrap_or_default()));
        }
    }
}

/// Kamar terisi dan kamar siap jual per malam dari Daily Forecast VHP. Tanpa persentase, karena kapasitasnya belum disahkan.
pub(super) fn forecast(record: &Forecast, property: Property, today: NaiveDate, days: usize) -> Option<(Section, Origin, DateRange)> {
    let found = record.since(property, today);
    let start = found.first()?.stay_date;
    let end = found.last()?.stay_date.min(start + Days::new(days as u64 - 1));
    let range = DateRange { start, end };
    let rows: Vec<_> = range.dates().map(|date| {
        let night = found.iter().find(|night| night.stay_date == date);
        let of = |read: fn(&crate::on_the_books::ForecastNight) -> i64| night.map_or(Value::Null, |night| json!(read(night)));
        vec![json!(date.to_string()), of(|night| night.occupied.into()), of(|night| (i64::from(night.active) - i64::from(night.out_of_order)).max(0)), of(|night| night.available_after_out_of_order), of(|night| night.out_of_order.into())]
    }).collect();
    let several = rows.len() > 1;
    let section = Section::new("On the books per malam", Table::new(&[("Tanggal inap", Unit::Text), ("Kamar terisi", Unit::Count), ("Kamar aktif tanpa OOO", Unit::Count), ("Kamar tersedia", Unit::Count), ("OOO", Unit::Count)], rows));
    let purpose = "Malam mana yang masih punya banyak kamar kosong?";
    let section = section.chart(if several { ChartSpec::line("Kamar terisi dan kamar aktif per malam inap", purpose, &[1, 2]) } else { ChartSpec::ranking("Kamar terisi malam ini", purpose, &[1]) })
        .note(format!("Dicatat dari layar VHP pada {}. Kamar terisi berarti in-house atau dijamin. Persentase okupansi menunggu jumlah kamar jual yang disahkan.", day(record.read_on)));
    let origin = Origin { name: "Daily Forecast VHP".into(), agent: "Revenue & Yield".into(), time: Some(format!("dicatat {}", day(record.read_on))), status: PARTIAL.into(), scope: format!("Kamar per malam inap {}", property.label()) };
    Some((section, origin, range))
}

/// Room nights yang dibooking dalam 1, 7, dan 14 hari lengkap terakhir, per bulan inap. Dari tanggal booking VHP, jadi
/// tidak memerlukan kapasitas maupun view on the books.
pub(super) fn pickup(direct: &Direct, property: Property, today: NaiveDate) -> Option<(Section, Origin)> {
    let windows = [1, 7, 14].map(|days| direct.booked_for(property, DateRange { start: today - Days::new(days), end: today - Days::new(1) }));
    let longest = windows[2].as_ref()?;
    let mut rows: Vec<_> = longest.keys().filter_map(|month| {
        let date: NaiveDate = format!("{month}-01").parse().ok()?;
        (date >= today.with_day(1)?).then(|| std::iter::once(json!(month_name(date))).chain(windows.iter().map(|window| window.as_ref().map_or(Value::Null, |found| json!(found.get(month).copied().unwrap_or_default())))).collect::<Vec<_>>())
    }).collect();
    rows.truncate(12);
    if rows.is_empty() {
        return None;
    }
    let section = Section::new("Booking baru per bulan inap", Table::new(&[("Bulan inap", Unit::Text), ("1 hari", Unit::Count), ("7 hari", Unit::Count), ("14 hari", Unit::Count)], rows))
        .chart(ChartSpec::ranking("Room nights yang baru dibooking, menurut bulan inap", "Bulan mana yang sedang dibooking?", &[2, 1, 3]).ordered())
        .note("Booking yang dibuat dalam 1, 7, dan 14 hari lengkap terakhir, tanpa yang batal dan complimentary. Pembatalan booking yang lebih lama tidak mengurangi angka ini.");
    Some((section, Origin { name: "VHP Direct API".into(), agent: "Revenue & Yield".into(), time: Some(format!("booking sampai {}", day(today - Days::new(1)))), status: COMPLETE.into(), scope: format!("Booking baru {} menurut bulan inap", property.label()) }))
}

/// Harga tampil sesudah grafik utama: kalender 90 malam, lalu harga setiap penjual pada malam yang dipilih.
pub(super) fn shown_prices(out: &mut Document, priced: Option<Document>, nights: Option<&PriceNights>, only: Option<Property>, today: NaiveDate) {
    let place = out.sections.len().min(1);
    if priced.is_some() || nights.is_some() {
        crate::consent::add(&mut out.sources, &[Source::GoogleHotels]);
    }
    if priced.is_none() && (nights.is_some() || !out.synthetic) {
        out.missing.push(Missing { title: "Harga tampil".into(), reason: format!("Belum ada harga Google Hotels tersimpan untuk {} pada malam yang dipilih.", only.map_or("ketiga properti", |property| short(property.label()))) });
    }
    if let Some(priced) = priced {
        out.kpis.extend(priced.kpis);
        out.findings.extend(priced.findings);
        out.recommendations.extend(priced.recommendations);
        let sections = priced.sections.into_iter().map(|section| { let title = format!("Harga tampil {}", section.title); section.titled(&title) });
        out.sections.splice(place..place, sections);
        out.missing.extend(priced.missing);
        out.origins.extend(priced.origins);
    }
    if let Some(nights) = nights {
        nights.extend(out, place, only, today);
    }
}

/// Yang dapat dijawab sumber produksi hari ini: kamar per malam, booking baru per bulan inap, dan harga tampil.
pub(super) fn current(record: Option<&Forecast>, prices: Option<&PriceCheck>, nights: Option<&PriceNights>, pickup: Option<(Section, Origin)>, property: Property, today: NaiveDate, days: usize) -> Result<Document, String> {
    let rooms = record.and_then(|record| forecast(record, property, today, days));
    let priced = prices.and_then(|check| check.document(Some(property), today));
    if rooms.is_none() && priced.is_none() && pickup.is_none() && nights.is_none() {
        return Err(format!("Belum ada catatan kamar per malam inap atau harga tampil untuk {}. {}", property.label(), NEEDS[0].1));
    }
    let shown = nights.map_or(DateRange::day(today), |nights| nights.range());
    let range = rooms.as_ref().map_or(shown, |(_, _, range)| *range);
    let mut out = Document::new(Kind::Pricing, property.label(), "tanggal inap", range.start, range.end);
    out.synthetic = crate::hermes::fixture_enabled();
    if let Some((section, origin, range)) = rooms {
        let nights = record.expect("bagian ini berasal dari catatannya").since(property, range.start);
        let nights: Vec<_> = nights.into_iter().filter(|night| night.stay_date <= range.end).collect();
        let first = nights[0];
        for (label, value) in [("Kamar terisi malam pertama", i64::from(first.occupied)), ("Kamar tersedia malam pertama", first.available_after_out_of_order)] {
            out.kpis.push(Kpi { label: label.into(), unit: Unit::Count, value: json!(value) });
        }
        out.findings.push(format!("{}: {} kamar terisi, {} tersedia setelah OOO.", day(first.stay_date), text(first.occupied, Unit::Count), text(first.available_after_out_of_order, Unit::Count)));
        if let Some(open) = nights.iter().max_by_key(|night| night.available_after_out_of_order).filter(|_| nights.len() > 1) {
            out.findings.push(format!("Kamar kosong terbanyak pada {}: {}.", day(open.stay_date), text(open.available_after_out_of_order, Unit::Count)));
            out.recommendations.push(format!("Periksa harga dan promosi untuk {}, malam dengan kamar kosong terbanyak.", day(open.stay_date)));
        }
        out.sources.push(Source::Vhp);
        out.sections.push(section);
        out.origins.push(origin);
    }
    match pickup {
        Some((section, origin)) => {
            out.sections.push(section);
            out.origins.push(origin);
            if !out.sources.contains(&Source::Vhp) {
                out.sources.push(Source::Vhp);
            }
            if out.findings.is_empty() {
                out.findings.push(format!("Booking baru {} tersedia menurut bulan inapnya.", property.label()));
            }
        }
        None => out.missing.push(Missing { title: "Booking baru per bulan inap".into(), reason: "Simpanan VHP untuk 14 hari terakhir belum lengkap atau belum memuat bulan inapnya. Terisi setelah penarikan VHP terjadwal diizinkan.".into() }),
    }
    shown_prices(&mut out, priced, nights, Some(property), today);
    if out.recommendations.is_empty() {
        out.recommendations.push("Catat ulang Daily Forecast VHP sebelum mengubah harga.".into());
    }
    out.missing.extend(NEEDS.map(|(title, reason)| Missing { title: title.into(), reason: reason.into() }));
    out.settle();
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn today() -> NaiveDate {
        "2026-12-31".parse().unwrap()
    }

    #[test]
    fn every_scope_and_horizon_passes_the_publishing_rules() {
        let cockpit = Cockpit::fixture(today()).unwrap();
        for days in [30, 90, 120] {
            for only in [None, Some(Property::Uluwatu), Some(Property::Canggu), Some(Property::Ubud)] {
                cockpit.document(only, days).unwrap().validate().unwrap_or_else(|error| panic!("{only:?} {days}: {error}"));
            }
        }
        let all = cockpit.document(None, 30).unwrap().public();
        let shared = all["sections"].as_array().unwrap().iter().filter(|section| section["chart"]["shared"] == true).count();
        assert_eq!(shared, 3, "small multiples memakai skala yang sama");
    }

    #[test]
    fn forecast_and_targets_need_their_basis() {
        let titles = |document: &Document| document.public()["sections"].as_array().unwrap().iter().map(|section| section["title"].as_str().unwrap().to_owned()).collect::<Vec<_>>();
        let mut cockpit = Cockpit::fixture(today()).unwrap();
        assert!(titles(&cockpit.document(Some(Property::Uluwatu), 90).unwrap()).contains(&"Target revenue".into()));
        let canggu = cockpit.document(Some(Property::Canggu), 90).unwrap();
        assert!(!titles(&canggu).contains(&"Target revenue".into()), "target yang belum disahkan tidak tampil");
        cockpit.forecast.as_mut().unwrap().assumptions.clear();
        let public = cockpit.document(Some(Property::Uluwatu), 90).unwrap().public();
        let target = public["sections"].as_array().unwrap().iter().find(|section| section["title"] == "Target revenue").unwrap().clone();
        assert!(target["rows"].as_array().unwrap().iter().all(|row| row[3].is_null()), "tanpa asumsi tidak ada forecast");
    }

    #[test]
    fn advice_and_needed_pickup_follow_their_thresholds() {
        let night = |rooms, otb, pace| Night { date: today(), rooms, otb, otb_before: otb, otb_day: otb, otb_fortnight: otb, pace, pace_before: pace, revenue: 1, last_rooms: 0, last_revenue: 0 };
        // 50% terhadap pace 60%: tepat 10 poin di bawah sudah termasuk.
        assert_eq!([night(20, 10, 60.0).advice(), night(20, 10, 59.0).advice(), night(20, 10, 40.0).advice(), night(20, 20, 60.0).advice()], ["Dorong", "Tahan", "Naikkan", "Penuh"]);

        // Januari: 10 kamar setiap malam, 2 terjual. ADR 1 juta, jadi target menentukan kamar yang dibutuhkan.
        let needed = |target: u64, two_weeks_ago: u32| {
            let nights = (0..31).map(|at| Night { date: "2027-01-01".parse::<NaiveDate>().unwrap() + Days::new(at), revenue: 2_000_000, otb_fortnight: two_weeks_ago, ..night(10, 2, 50.0) }).collect();
            let cockpit = Cockpit { today: "2027-01-01".parse().unwrap(), source: "Fixture sintetis".into(), pace_method: "Contoh.".into(), forecast: None,
                targets: vec![Target { property: "GRÜN Uluwatu".into(), month_offset: 0, revenue_idr: target, realized_idr: 0, verified: true }], nights: BTreeMap::from([("GRÜN Uluwatu".into(), nights)]) };
            let document = cockpit.document(Some(Property::Uluwatu), 30).unwrap();
            document.validate().unwrap();
            let public = document.public();
            public["sections"].as_array().unwrap().iter().find(|section| section["title"] == "Pickup yang dibutuhkan").unwrap()["rows"][0].clone()
        };
        // 62 kamar terjual. Laju 14 hari: 31 kamar, atau 2,2 per hari.
        assert_eq!(needed(62_000_000, 1)[3], "Sudah tercapai");
        assert_eq!(needed(124_000_000, 1)[4], "62");
        assert_eq!(needed(124_000_000, 1)[3], "On track");
        assert_eq!(needed(142_000_000, 1)[3], "Berisiko");
        assert_eq!(needed(200_000_000, 1)[3], "Tidak terkejar tanpa tindakan");
        assert_eq!(needed(124_000_000, 2)[3], "Tidak terkejar tanpa tindakan", "tanpa pickup tidak ada laju untuk dibandingkan");
        assert_eq!(needed(400_000_000, 1)[3], "Kamar tidak cukup pada ADR sekarang");
    }

    #[test]
    fn the_action_calendar_lists_only_nights_that_need_one() {
        let cockpit = Cockpit::fixture(today()).unwrap();
        let calendar = |property| {
            let public = cockpit.document(Some(property), 30).unwrap().public();
            public["sections"].as_array().unwrap().iter().find(|section| section["title"] == "Kalender tindakan").unwrap().clone()
        };
        let labels = |section: &Value| section["rows"].as_array().unwrap().iter().map(|row| row[0].as_str().unwrap().to_owned()).collect::<Vec<_>>();
        let quiet = calendar(Property::Uluwatu);
        assert!(labels(&quiet).len() == 14 && labels(&quiet).iter().all(|label| label.ends_with("tahan") || label.ends_with("penuh")));
        let busy = calendar(Property::Ubud);
        assert!(!labels(&busy).is_empty() && labels(&busy).iter().all(|label| label.ends_with("dorong") || label.ends_with("naikkan")), "{:?}", labels(&busy));
    }

    #[test]
    fn new_bookings_are_read_by_stay_month() {
        let folder = tempfile::tempdir().unwrap();
        for back in 1..=14 {
            let date = (today() - Days::new(back)).to_string();
            let figures = json!({"pick-up": {"totals": [1, 3, 3], "channels": {}, "statuses": {"1": [1, 3, 3]}, "room_nights_by_type": {}, "complimentary_lines": 0, "duplicates": 0, "last_modified": null,
                "stay_months": {"2026-11": 1, "2026-12": 1, "2027-02": back}}});
            crate::vhp::samples::store(folder.path(), "uluwatu", &date, &[("GRÜN Uluwatu", [1, 3, 3])], true, json!({"figures": figures, "properties": {"GRÜN Uluwatu": figures}}));
        }
        let direct = crate::vhp::samples::direct(folder.path());
        let found = current(None, None, None, pickup(&direct, Property::Uluwatu, today()), Property::Uluwatu, today(), 30).unwrap();
        found.validate().unwrap();
        // Bulan inap yang sudah lewat tidak tampil; 1+2+…+7 dan 1+2+…+14.
        assert_eq!(found.public()["sections"][0]["rows"], json!([["Desember 2026", "1", "7", "14"], ["Februari 2027", "1", "28", "105"]]));
        assert!(pickup(&direct, Property::Uluwatu, today() + Days::new(1)).is_none(), "hari terakhir belum ditarik");
    }

    #[test]
    fn production_shows_rooms_without_a_percentage() {
        let night = |date: &str, occupied: i64| json!({"stay_date": date, "active": 50, "occupied": occupied, "out_of_order": 6, "available": 50 - occupied, "available_after_out_of_order": 44 - occupied});
        let record: Forecast = serde_json::from_value(json!({"property": "GRÜN Uluwatu", "read_on": "2026-12-30", "filters": {"simulate_guaranteed_as_in_house": true, "exclude_in_house": false, "show_occupied_include_tentative": false, "show_available_less_out_of_order": true},
            "nights": [night("2026-12-30", 41), night("2026-12-31", 40), night("2027-01-02", 20)]})).unwrap();
        let found = current(Some(&record), None, None, None, Property::Uluwatu, today(), 30).unwrap();
        found.validate().unwrap();
        let public = found.public();
        assert_eq!(public["sections"][0]["chart"]["measures"][0]["series"][0]["values"], json!([40.0, null, 20.0]), "malam tanpa catatan tetap kosong");
        assert!(!public["sections"].to_string().contains('%'));
        assert!(current(Some(&record), None, None, None, Property::Canggu, today(), 30).is_err(), "catatan Uluwatu tidak dipakai untuk Canggu");
        assert!(found.missing.iter().any(|gap| gap.title == "Booking baru per bulan inap"));
    }
}
