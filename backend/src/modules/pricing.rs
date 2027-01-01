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
};
use anyhow::{Context, Result, ensure};
use chrono::{Datelike, Days, Months, NaiveDate};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;

const PROPERTIES: [Property; 3] = [Property::Uluwatu, Property::Canggu, Property::Ubud];
/// Yang belum bisa dijawab tanpa view on the books dan standard pace.
const NEEDS: [(&str, &str); 4] = [
    ("Okupansi dan standard pace", "Jumlah kamar jual belum disahkan dan riwayat okupansi per jarak hari sebelum menginap belum boleh dibaca, jadi delta terhadap pace belum dihitung."),
    ("Revenue on the books dan ADR", "View per tanggal inap beserta revenue belum dibuat. Izin saat ini hanya memuat tanggal booking."),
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
    revenue: u64,
    last_rooms: u64,
    last_revenue: u64,
}

fn sum<'a>(nights: impl IntoIterator<Item = &'a Night>) -> Sum {
    nights.into_iter().fold(Sum { rooms: 0, otb: 0, gap: 0.0, moved: 0.0, revenue: 0, last_rooms: 0, last_revenue: 0 }, |sum, night| Sum {
        rooms: sum.rooms + u64::from(night.rooms), otb: sum.otb + u64::from(night.otb), gap: sum.gap + night.gap(), moved: sum.moved + night.moved(),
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
        type Row = (String, u64, u32, u32, u32, f64, f64, u64, u32, u64);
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
        for (property, at, rooms, otb, otb_before, pace, pace_before, revenue, last_rooms, last_revenue) in fixture.rows {
            ensure!(rooms > 0 && otb <= rooms && (0.0..=100.0).contains(&pace), "Kamar terjual melebihi kamar jual.");
            nights.entry(property).or_default().push(Night { date: today + Days::new(at), rooms, otb, otb_before, pace, pace_before, revenue, last_rooms, last_revenue });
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
            nights.iter().map(|night| vec![json!(night.date.to_string()), json!(f64::from(night.otb) / f64::from(night.rooms) * 100.0), json!(night.pace), json!(night.otb), json!(night.rooms - night.otb)]).collect())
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
        let mut months = BTreeMap::<(i32, u32), Vec<&Night>>::new();
        for night in nights {
            months.entry((night.date.year(), night.date.month())).or_default().push(night);
        }
        out.sections.push(Section::new("Dibanding tahun lalu", Table::new(
            &[("Bulan", Unit::Text), ("Revenue on the books", Unit::Idr), ("Revenue tahun lalu", Unit::Idr), ("Room nights", Unit::Count), ("Room nights tahun lalu", Unit::Count), ("ADR", Unit::Idr)],
            months.values().map(|nights| {
                let sum = sum(nights.iter().copied());
                vec![json!(month_name(nights[0].date)), json!(sum.revenue), json!(sum.last_revenue), json!(sum.otb), json!(sum.last_rooms), json!(sum.adr())]
            }).collect(),
        )).chart(ChartSpec::grouped("Revenue per bulan inap", "Bulan mana yang sudah melewati tahun lalu?", &[1, 2]).ordered())
            .note("Hanya malam di dalam rentang analisis. Tahun lalu berarti hasil akhir malam yang sama, jadi wajar bila lebih besar daripada booking yang masih berjalan."));
        self.targets(out, property, all);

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
                cells.extend(nights.iter().map(|night| vec![json!(night.date.to_string()), json!(name), json!((f64::from(night.otb) / f64::from(night.rooms) * 100.0).round())]));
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

/// Yang dapat dijawab sumber produksi hari ini: kamar per malam dan harga tampil.
pub(super) fn current(record: Option<&Forecast>, prices: Option<&PriceCheck>, nights: Option<&PriceNights>, property: Property, today: NaiveDate, days: usize) -> Result<Document, String> {
    let rooms = record.and_then(|record| forecast(record, property, today, days));
    let priced = prices.and_then(|check| check.document(Some(property), today));
    if rooms.is_none() && priced.is_none() {
        return Err(format!("Belum ada catatan kamar per malam inap atau harga tampil untuk {}. {}", property.label(), NEEDS[0].1));
    }
    let range = rooms.as_ref().map_or(DateRange::day(today), |(_, _, range)| *range);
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
    match priced {
        Some(priced) => {
            out.kpis.extend(priced.kpis);
            out.findings.extend(priced.findings);
            out.recommendations.extend(priced.recommendations);
            out.sections.extend(priced.sections.into_iter().map(|section| section.titled(&format!("Harga tampil {}", short(property.label())))));
            out.missing.extend(priced.missing);
            out.origins.extend(priced.origins);
            out.sources.push(Source::GoogleHotels);
        }
        None => out.missing.push(Missing { title: "Harga tampil".into(), reason: "Belum ada harga Google Hotels tersimpan untuk malam ini.".into() }),
    }
    if let Some(nights) = nights.filter(|_| out.sources.contains(&Source::GoogleHotels)) {
        nights.extend(&mut out, Some(property), today);
    }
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
    fn production_shows_rooms_without_a_percentage() {
        let night = |date: &str, occupied: i64| json!({"stay_date": date, "active": 50, "occupied": occupied, "out_of_order": 6, "available": 50 - occupied, "available_after_out_of_order": 44 - occupied});
        let record: Forecast = serde_json::from_value(json!({"property": "GRÜN Uluwatu", "read_on": "2026-12-30", "filters": {"simulate_guaranteed_as_in_house": true, "exclude_in_house": false, "show_occupied_include_tentative": false, "show_available_less_out_of_order": true},
            "nights": [night("2026-12-30", 41), night("2026-12-31", 40), night("2027-01-02", 20)]})).unwrap();
        let found = current(Some(&record), None, None, Property::Uluwatu, today(), 30).unwrap();
        found.validate().unwrap();
        let public = found.public();
        assert_eq!(public["sections"][0]["chart"]["measures"][0]["series"][0]["values"], json!([40.0, null, 20.0]), "malam tanpa catatan tetap kosong");
        assert!(!public["sections"].to_string().contains('%'));
        assert!(current(Some(&record), None, None, Property::Canggu, today(), 30).is_err(), "catatan Uluwatu tidak dipakai untuk Canggu");
    }
}
