use chrono::{DateTime, Days, FixedOffset, NaiveDate};
use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
};

const FIXTURE: &str = include_str!("../fixtures/sales-production.json");
pub(crate) const WITA: FixedOffset = FixedOffset::east_opt(8 * 3600).unwrap();
const OTB_NIGHTS: u64 = 30;
const SALES_CHANNELS: [&str; 5] = ["Agents & wholesale", "Direct", "Event", "OTA", "Other"];

#[derive(Deserialize)]
struct Snapshot {
    snapshot_at: DateTime<FixedOffset>,
    prior_snapshot_at: DateTime<FixedOffset>,
    stay_date: NaiveDate,
    properties: Vec<Property>,
    bookings: Vec<Booking>,
    yesterday_production: Option<ProductionSnapshot>,
    last_year_production: Option<ProductionSnapshot>,
}

#[derive(Deserialize)]
struct ProductionSnapshot {
    snapshot_at: DateTime<FixedOffset>,
    coverage: BTreeMap<String, Coverage>,
    bookings: Vec<Booking>,
}

impl ProductionSnapshot {
    fn comparable_total(
        &self,
        property: &Property,
        cutoff: DateTime<FixedOffset>,
    ) -> Option<Production> {
        if self.snapshot_at != cutoff
            || property.coverage == Coverage::Kosong
            || self.coverage.get(&property.name) != Some(&property.coverage)
        {
            return None;
        }
        let mut total = Production::default();
        for booking in eligible_bookings(&self.bookings, &property.name, cutoff) {
            total.add(booking);
        }
        Some(total)
    }
}

#[derive(Deserialize)]
struct Property {
    name: String,
    sellable_rooms: u64,
    coverage: Coverage,
    prior_otb: Option<i64>,
    #[serde(default)]
    stays: BTreeMap<NaiveDate, Stay>,
    // Fixture lama menyimpan angka OTB untuk satu tanggal pada snapshot.
    otb: Option<i64>,
    stay_capacity: Option<StayCapacity>,
}

impl Property {
    fn stay(&self, date: NaiveDate, pickup_date: NaiveDate) -> Stay {
        if let Some(stay) = self.stays.get(&date) {
            return *stay;
        }
        if date != pickup_date {
            return Stay::default();
        }
        Stay {
            otb: self.otb,
            sellable_rooms: self
                .stay_capacity
                .as_ref()
                .filter(|capacity| capacity.stay_date == Some(date))
                .and_then(|capacity| capacity.sellable_rooms),
        }
    }
}

#[derive(Clone, Copy, Default, Deserialize)]
struct Stay {
    otb: Option<i64>,
    sellable_rooms: Option<u64>,
}

impl Stay {
    fn occupancy(&self) -> Option<String> {
        let otb = self.otb.filter(|&rooms| rooms >= 0)?;
        let sellable = self.sellable_rooms.filter(|&rooms| rooms > 0)?;
        let percent = format!("{:.2}", otb as f64 * 100.0 / sellable as f64);
        let percent = percent.trim_end_matches('0').trim_end_matches('.');
        Some(format!("{percent}%"))
    }
}

#[derive(Deserialize)]
struct StayCapacity {
    stay_date: Option<NaiveDate>,
    sellable_rooms: Option<u64>,
}

#[derive(Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Coverage {
    Lengkap,
    Parsial,
    Kosong,
}

// Setiap baris fixture mewakili satu reservasi unik dengan status pada waktu snapshot.
#[derive(Deserialize)]
struct Booking {
    property: String,
    created_at: DateTime<FixedOffset>,
    channel: Option<String>,
    status: String,
    complimentary: bool,
    nights: Option<u64>,
    rooms: Option<u64>,
    revenue_idr: Option<u64>,
}

struct Production {
    bookings: u64,
    room_nights: Option<u64>,
    revenue_idr: Option<u64>,
}

impl Default for Production {
    fn default() -> Self {
        Self {
            bookings: 0,
            room_nights: Some(0),
            revenue_idr: Some(0),
        }
    }
}

impl Production {
    fn add(&mut self, booking: &Booking) {
        self.bookings += 1;
        let room_nights = booking
            .nights
            .zip(booking.rooms)
            .map(|(nights, rooms)| nights * rooms);
        self.room_nights = self
            .room_nights
            .zip(room_nights)
            .map(|(total, value)| total + value);
        self.revenue_idr = self
            .revenue_idr
            .zip(booking.revenue_idr)
            .map(|(total, value)| total + value);
    }

    fn adr(&self) -> Option<String> {
        adr(self.revenue_idr, self.room_nights)
    }

    fn line(&self) -> String {
        let adr = self.adr().map(|value| format!("IDR {value}"));
        let room_nights = self.room_nights.map(|value| value.to_string());
        let revenue = self.revenue_idr.map(|value| format!("IDR {value}"));
        format!(
            "{} booking | {} room nights | revenue booked {} | ADR {}",
            self.bookings,
            room_nights.as_deref().unwrap_or("tidak tersedia"),
            revenue.as_deref().unwrap_or("tidak tersedia"),
            adr.as_deref().unwrap_or("—"),
        )
    }
}

pub(crate) fn adr(revenue_idr: Option<u64>, room_nights: Option<u64>) -> Option<String> {
    let room_nights = room_nights.filter(|&nights| nights > 0)?;
    Some(format!("{:.2}", revenue_idr? as f64 / room_nights as f64))
}

pub(crate) fn fixture_report() -> Result<(DateTime<FixedOffset>, String), serde_json::Error> {
    let snapshot: Snapshot = serde_json::from_str(FIXTURE)?;
    Ok((snapshot.snapshot_at.with_timezone(&WITA), render(&snapshot)))
}

fn eligible_bookings<'a>(
    bookings: &'a [Booking],
    property: &'a str,
    until: DateTime<FixedOffset>,
) -> impl Iterator<Item = &'a Booking> {
    let date = until.date_naive();
    bookings.iter().filter(move |booking| {
        booking.property == property
            && booking.created_at <= until
            && booking
                .created_at
                .with_timezone(until.offset())
                .date_naive()
                == date
            && booking.status != "CANCEL RESERVATION"
            && !booking.complimentary
    })
}

#[derive(Default)]
struct DailyProduction<'a> {
    total: Production,
    channels: BTreeMap<&'a str, Production>,
}

fn daily_production<'a>(
    bookings: &'a [Booking],
    property: &'a Property,
    at: DateTime<FixedOffset>,
) -> DailyProduction<'a> {
    let mut daily = DailyProduction::default();
    if property.coverage != Coverage::Kosong {
        for booking in eligible_bookings(bookings, &property.name, at) {
            daily.total.add(booking);
            daily
                .channels
                .entry(booking.channel.as_deref().unwrap_or("Other"))
                .or_default()
                .add(booking);
        }
    }
    daily
}

fn write_adr_matrix(
    report: &mut String,
    properties: &[Property],
    production: &[DailyProduction<'_>],
) {
    let mut channels = BTreeSet::from(SALES_CHANNELS);
    channels.extend(
        production
            .iter()
            .flat_map(|daily| daily.channels.keys().copied()),
    );
    report.push_str("#### ADR per properti dan kanal (IDR)\n\n| Properti |");
    for channel in &channels {
        write!(report, " {} |", channel.replace('|', "\\|")).unwrap();
    }
    writeln!(report, "\n| --- |{}", " --- |".repeat(channels.len())).unwrap();
    for (property, daily) in properties.iter().zip(production) {
        write!(report, "| {} |", property.name.replace('|', "\\|")).unwrap();
        for channel in &channels {
            let adr = daily.channels.get(channel).and_then(Production::adr);
            write!(report, " {} |", adr.as_deref().unwrap_or("tidak tersedia")).unwrap();
        }
        report.push('\n');
    }
    report.push('\n');
}

fn render(snapshot: &Snapshot) -> String {
    let at = snapshot.snapshot_at.with_timezone(&WITA);
    let date = at.date_naive();
    let last_stay = date + Days::new(OTB_NIGHTS - 1);
    let yesterday_at = at - Days::new(1);
    let last_year_at = at - Days::new(364);
    let prior = snapshot.prior_snapshot_at.with_timezone(&WITA);
    let hours = (at - prior).num_seconds() as f64 / 3600.0;
    let pickup_window = if hours > 0.0 && hours % 24.0 == 0.0 {
        Some(format!("{:.0} hari", hours / 24.0))
    } else if hours > 0.0 {
        Some(format!("{hours:.2} jam"))
    } else {
        None
    };
    let mut report = format!(
        "## Agent 6 · Sales Production & Booking Pace (sintetis)\n\n\
         Tanggal pembuatan booking {date} WITA · snapshot {} WITA.\n\n\
         Periode OTB {OTB_NIGHTS} malam {date}–{last_stay} WITA, dimulai pada tanggal snapshot.\n\n\
         Pembanding produksi kemarin memakai tanggal pembuatan booking {} WITA.\n\n\
         Pembanding produksi tahun lalu (−364 hari) memakai tanggal pembuatan booking {} WITA.\n\n\
         Revenue booked adalah nilai kamar yang dipesan berdasarkan tanggal pembuatan booking. \
         Room Revenue Finance berdasarkan tanggal posting tidak tersedia dalam laporan ini. \
         Pembatalan dan complimentary dikecualikan dari produksi dan ADR. ADR = revenue booked ÷ room nights.\n\n",
        at.format("%Y-%m-%d %H:%M"),
        yesterday_at.format("%Y-%m-%d hingga %H:%M"),
        last_year_at.format("%Y-%m-%d hingga %H:%M")
    );

    let production: Vec<_> = snapshot
        .properties
        .iter()
        .map(|property| daily_production(&snapshot.bookings, property, at))
        .collect();
    write_adr_matrix(&mut report, &snapshot.properties, &production);

    for (property, daily) in snapshot.properties.iter().zip(&production) {
        let target = property.sellable_rooms as f64 * 0.8;
        let target_display = if target >= 10.0 {
            format!("{:.0}", target.round())
        } else {
            format!("{target:.1}")
        };
        let coverage = match property.coverage {
            Coverage::Lengkap => "lengkap untuk snapshot",
            Coverage::Parsial => "parsial; hari berjalan",
            Coverage::Kosong => "kosong; data belum tersedia",
        };
        writeln!(report, "### {} — {}", property.name, coverage).unwrap();
        writeln!(
            report,
            "Target sintetis 80%: {target_display} room nights/hari ({} kamar dapat dijual).",
            property.sellable_rooms
        )
        .unwrap();

        if property.coverage != Coverage::Kosong {
            writeln!(report, "Produksi: {}.", daily.total.line()).unwrap();
            for (channel, metrics) in &daily.channels {
                writeln!(report, "- {channel}: {}", metrics.line()).unwrap();
            }
        } else {
            writeln!(report, "Produksi dan kanal: —").unwrap();
        }

        let yesterday = snapshot
            .yesterday_production
            .as_ref()
            .and_then(|historical| historical.comparable_total(property, yesterday_at));
        match yesterday {
            Some(total) => writeln!(report, "Produksi kemarin: {}.", total.line()),
            None => writeln!(report, "Produksi kemarin: tidak tersedia."),
        }
        .unwrap();

        let last_year = snapshot
            .last_year_production
            .as_ref()
            .and_then(|historical| historical.comparable_total(property, last_year_at));
        if let Some(total) = last_year {
            writeln!(report, "Produksi tahun lalu: {}.", total.line()).unwrap();
        } else {
            writeln!(
                report,
                "Produksi tahun lalu: — (data pembanding tidak tersedia atau tidak sebanding)."
            )
            .unwrap();
        }

        let pickup_stay = property.stay(snapshot.stay_date, snapshot.stay_date);
        match (pickup_stay.otb, property.prior_otb, &pickup_window) {
            (Some(current), Some(previous), Some(window)) => {
                writeln!(report, "OTB tanggal menginap {}: {current} kamar | pickup {window} {:+} kamar (snapshot pembanding {} WITA).", snapshot.stay_date, current - previous, prior.format("%Y-%m-%d %H:%M")).unwrap();
            }
            (Some(current), _, _) => {
                writeln!(report, "OTB tanggal menginap {}: {current} kamar | pickup: — (snapshot pembanding tidak tersedia atau tidak sebanding).", snapshot.stay_date).unwrap();
            }
            (None, _, _) => writeln!(
                report,
                "OTB tanggal menginap {} dan pickup: —",
                snapshot.stay_date
            )
            .unwrap(),
        }
        writeln!(report, "\n#### OTB {OTB_NIGHTS} malam").unwrap();
        for offset in 0..OTB_NIGHTS {
            let stay_date = date + Days::new(offset);
            let stay = property.stay(stay_date, snapshot.stay_date);
            let otb = stay
                .otb
                .filter(|&rooms| rooms >= 0)
                .map(|rooms| rooms.to_string());
            let capacity = stay.sellable_rooms.map(|rooms| rooms.to_string());
            let occupancy = stay.occupancy();
            writeln!(
                report,
                "- {stay_date} · Kamar OTB {} | kapasitas jual {} | tingkat isi {}",
                otb.as_deref().unwrap_or("tidak tersedia"),
                capacity.as_deref().unwrap_or("tidak tersedia"),
                occupancy.as_deref().unwrap_or("tidak tersedia"),
            )
            .unwrap();
        }
        report.push('\n');
    }
    report.push_str("Pace OTB vs STLY, pickup 7/14 hari, dan forecast menunggu snapshot historis. VHP, Analytics, Ads, WhatsApp, dan Finance belum diintegrasikan untuk laporan ini.");
    report
}

#[cfg(test)]
mod tests {
    use super::*;

    const LAST_YEAR_PRODUCTION: &str = "Produksi tahun lalu: 2 booking | 4 room nights | revenue booked IDR 3600000 | ADR IDR 900000.00";
    const LAST_YEAR_UNAVAILABLE: &str =
        "Produksi tahun lalu: — (data pembanding tidak tersedia atau tidak sebanding)";
    const YESTERDAY_UNAVAILABLE: &str = "Produksi kemarin: tidak tersedia.";
    const PICKUP_NIGHT: &str = "- 2026-12-24 · Kamar OTB";

    #[test]
    fn production_uses_creation_day_wita_snapshot_and_eligible_rows() {
        let (_, report) = fixture_report().unwrap();
        assert!(report.contains(
            "2 booking | 5 room nights | revenue booked IDR 5700000 | ADR IDR 1140000.00"
        ));
        assert!(report.contains(
            "Direct: 1 booking | 4 room nights | revenue booked IDR 4800000 | ADR IDR 1200000.00"
        ));
        assert!(report.contains("OTA: 1 booking | 1 room nights | revenue booked IDR 900000"));
        assert!(report.contains("Target sintetis 80%: 16 room nights/hari"));
        assert!(report.contains("pickup 1 hari +3 kamar"));
        assert!(report.contains("Agents & wholesale: 1 booking | 2 room nights | revenue booked IDR 1500000 | ADR IDR 750000.00"));
        assert!(report.contains("pickup 1 hari +0 kamar"));
        assert!(report.contains("Uluwatu — parsial; hari berjalan"));
        assert!(report.contains("Canggu — lengkap untuk snapshot"));
        assert!(report.contains("Ubud — kosong; data belum tersedia"));
        assert!(report.contains("Produksi dan kanal: —"));
        assert!(report.contains("Room Revenue Finance berdasarkan tanggal posting"));
    }

    #[test]
    fn adr_matrix_uses_weighted_daily_channel_totals_for_each_property() {
        use serde_json::json;

        let mut fixture: serde_json::Value = serde_json::from_str(FIXTURE).unwrap();
        let bookings = fixture["bookings"].as_array_mut().unwrap();
        for (property, channel, nights, rooms, revenue) in [
            ("Uluwatu", Some("Direct"), Some(1), Some(1), Some(700_000)),
            ("Canggu", Some("Direct"), Some(2), Some(1), Some(1_200_000)),
            ("Canggu", Some("Event"), Some(0), Some(1), Some(100_000)),
            ("Canggu", None, Some(1), Some(1), Some(0)),
            ("Canggu", Some("OTA"), Some(1), Some(1), Some(800_000)),
            ("Canggu", Some("OTA"), Some(1), Some(1), None),
            ("Uluwatu", Some("Other"), Some(1), None, Some(500_000)),
            ("Ubud", Some("Direct"), Some(1), Some(1), Some(1_000_000)),
        ] {
            bookings.push(json!({
                "property": property,
                "created_at": "2026-12-17T02:00:00Z",
                "channel": channel,
                "status": "CONFIRMED",
                "complimentary": false,
                "nights": nights,
                "rooms": rooms,
                "revenue_idr": revenue,
            }));
        }
        let report = render(&serde_json::from_value(fixture).unwrap());
        assert_eq!(
            report
                .matches("#### ADR per properti dan kanal (IDR)")
                .count(),
            1
        );
        assert!(report.contains(concat!(
            "| Properti | Agents & wholesale | Direct | Event | OTA | Other |\n",
            "| --- | --- | --- | --- | --- | --- |\n",
            "| Uluwatu | tidak tersedia | 1100000.00 | tidak tersedia | 900000.00 | tidak tersedia |\n",
            "| Canggu | 750000.00 | 600000.00 | tidak tersedia | tidak tersedia | 0.00 |\n",
            "| Ubud | tidak tersedia | tidak tersedia | tidak tersedia | tidak tersedia | tidak tersedia |\n",
        )));
        assert!(report.contains(
            "Direct: 2 booking | 5 room nights | revenue booked IDR 5500000 | ADR IDR 1100000.00"
        ));
    }

    #[test]
    fn observed_zero_has_no_adr_and_missing_comparison_has_no_pickup() {
        let mut fixture: Snapshot = serde_json::from_str(FIXTURE).unwrap();
        fixture.bookings.clear();
        fixture.properties[0].prior_otb = None;
        let report = render(&fixture);
        assert!(report.contains("0 booking | 0 room nights | revenue booked IDR 0 | ADR —"));
        for property in &fixture.properties {
            assert!(report.contains(&format!(
                "| {} |{}\n",
                property.name,
                " tidak tersedia |".repeat(SALES_CHANNELS.len()),
            )));
        }
        assert!(report.contains(
            "12 kamar | pickup: — (snapshot pembanding tidak tersedia atau tidak sebanding)"
        ));
    }

    #[test]
    fn otb_occupancy_uses_sellable_capacity_for_each_property_and_stay_date() {
        let (_, report) = fixture_report().unwrap();
        let sections = report.split("\n### ").skip(1);
        for (section, (name, result)) in sections.zip([
            ("Uluwatu", "12 | kapasitas jual 20 | tingkat isi 60%"),
            ("Canggu", "6 | kapasitas jual 8 | tingkat isi 75%"),
            (
                "Ubud",
                "tidak tersedia | kapasitas jual 15 | tingkat isi tidak tersedia",
            ),
        ]) {
            assert!(section.starts_with(name));
            assert!(section.contains(&format!("{PICKUP_NIGHT} {result}\n")));
        }
        assert_eq!(report.matches(PICKUP_NIGHT).count(), 3);
    }

    #[test]
    fn otb_schedule_lists_thirty_consecutive_nights_from_the_wita_snapshot_date() {
        let mut fixture: Snapshot = serde_json::from_str(FIXTURE).unwrap();
        fixture.snapshot_at = "2026-12-16T16:30:00Z".parse().unwrap();
        let report = render(&fixture);
        assert!(report.contains("Periode OTB 30 malam 2026-12-17–2027-01-15 WITA"));
        for section in report.split("\n### ").skip(1) {
            let dates: Vec<NaiveDate> = section
                .lines()
                .filter_map(|line| line.strip_prefix("- ")?.split_once(" · Kamar OTB "))
                .map(|(date, _)| date.parse().unwrap())
                .collect();
            assert_eq!(dates.len(), 30);
            assert_eq!(dates[0].to_string(), "2026-12-17");
            assert_eq!(dates[14].to_string(), "2026-12-31");
            assert_eq!(dates[15].to_string(), "2027-01-01");
            assert_eq!(dates[29].to_string(), "2027-01-15");
            assert!(
                dates
                    .windows(2)
                    .all(|pair| pair[0].succ_opt() == Some(pair[1]))
            );
        }
    }

    #[test]
    fn otb_schedule_distinguishes_zero_from_missing_data_per_property() {
        let (_, report) = fixture_report().unwrap();
        let (uluwatu, others) = report.split_once("### Canggu").unwrap();
        let (canggu, ubud) = others.split_once("### Ubud").unwrap();
        assert!(
            uluwatu.contains("- 2026-12-18 · Kamar OTB 0 | kapasitas jual 20 | tingkat isi 0%\n")
        );
        assert!(
            canggu.contains("- 2026-12-18 · Kamar OTB 2 | kapasitas jual 8 | tingkat isi 25%\n")
        );
        assert!(uluwatu.contains("- 2026-12-19 · Kamar OTB tidak tersedia | kapasitas jual tidak tersedia | tingkat isi tidak tersedia\n"));
        assert!(
            canggu.contains("- 2026-12-19 · Kamar OTB 1 | kapasitas jual 8 | tingkat isi 12.5%\n")
        );
        assert!(uluwatu.contains("- 2026-12-23 · Kamar OTB tidak tersedia | kapasitas jual 20 | tingkat isi tidak tersedia\n"));
        assert!(canggu.contains("- 2027-01-10 · Kamar OTB 1 | kapasitas jual tidak tersedia | tingkat isi tidak tersedia\n"));
        assert!(canggu.contains(
            "- 2027-01-15 · Kamar OTB 0 | kapasitas jual 0 | tingkat isi tidak tersedia\n"
        ));
        assert!(ubud.contains("- 2027-01-01 · Kamar OTB 0 | kapasitas jual 3 | tingkat isi 0%\n"));
    }

    #[test]
    fn legacy_otb_uses_capacity_only_when_the_stay_date_matches() {
        use serde_json::json;

        for (capacity, expected) in [
            (
                None,
                "kapasitas jual tidak tersedia | tingkat isi tidak tersedia",
            ),
            (
                Some(json!({"stay_date": "2026-12-24", "sellable_rooms": null})),
                "kapasitas jual tidak tersedia | tingkat isi tidak tersedia",
            ),
            (
                Some(json!({"stay_date": "2026-12-24", "sellable_rooms": 0})),
                "kapasitas jual 0 | tingkat isi tidak tersedia",
            ),
            (
                Some(json!({"sellable_rooms": 20})),
                "kapasitas jual tidak tersedia | tingkat isi tidak tersedia",
            ),
            (
                Some(json!({"stay_date": "2026-12-25", "sellable_rooms": 20})),
                "kapasitas jual tidak tersedia | tingkat isi tidak tersedia",
            ),
            (
                Some(json!({"stay_date": "2026-12-24", "sellable_rooms": 20})),
                "kapasitas jual 20 | tingkat isi 60%",
            ),
        ] {
            let mut fixture: serde_json::Value = serde_json::from_str(FIXTURE).unwrap();
            let uluwatu = fixture["properties"][0].as_object_mut().unwrap();
            uluwatu.remove("stays");
            uluwatu.insert("otb".into(), json!(12));
            if let Some(capacity) = capacity {
                uluwatu.insert("stay_capacity".into(), capacity);
            }

            let fixture = serde_json::from_value(fixture).unwrap();
            let report = render(&fixture);
            let (uluwatu, canggu_onward) = report.split_once("### Canggu").unwrap();
            assert!(uluwatu.contains(&format!("{PICKUP_NIGHT} 12 | {expected}\n")));
            assert!(uluwatu.contains("pickup 1 hari +3 kamar"));
            assert!(canggu_onward.contains(&format!(
                "{PICKUP_NIGHT} 6 | kapasitas jual 8 | tingkat isi 75%\n"
            )));
        }
    }

    #[test]
    fn yesterday_uses_its_own_snapshot_and_matching_wita_cutoff() {
        let mut fixture: Snapshot = serde_json::from_str(FIXTURE).unwrap();
        fixture.prior_snapshot_at = "2026-12-16T10:30:00+08:00".parse().unwrap();
        let report = render(&fixture);
        assert!(report.contains("tanggal pembuatan booking 2026-12-16 hingga 10:00 WITA"));
        let (_, by_property) = report.split_once("### Uluwatu").unwrap();
        let (uluwatu, rest) = by_property.split_once("### Canggu").unwrap();
        let (canggu, ubud) = rest.split_once("### Ubud").unwrap();
        assert!(uluwatu.contains(
            "Produksi kemarin: 2 booking | 3 room nights | revenue booked IDR 2550000 | ADR IDR 850000.00."
        ));
        assert!(uluwatu.contains("pickup 23.50 jam +3 kamar"));
        assert!(
            canggu.contains("Produksi kemarin: 0 booking | 0 room nights | revenue booked IDR 0")
        );
        assert!(ubud.contains(YESTERDAY_UNAVAILABLE));
    }

    #[test]
    fn yesterday_rejects_a_missing_snapshot_or_different_cutoff() {
        let mut fixture: Snapshot = serde_json::from_str(FIXTURE).unwrap();
        for wrong_snapshot in ["2026-12-15T10:00:00+08:00", "2026-12-16T09:59:59+08:00"] {
            let yesterday = fixture.yesterday_production.as_mut().unwrap();
            yesterday.snapshot_at = wrong_snapshot.parse().unwrap();
            let report = render(&fixture);
            assert_eq!(report.matches(YESTERDAY_UNAVAILABLE).count(), 3);
            assert!(report.contains(LAST_YEAR_PRODUCTION));
        }

        let mut old_fixture: serde_json::Value = serde_json::from_str(FIXTURE).unwrap();
        old_fixture
            .as_object_mut()
            .unwrap()
            .remove("yesterday_production");
        let fixture = serde_json::from_value(old_fixture).unwrap();
        let report = render(&fixture);
        assert_eq!(report.matches(YESTERDAY_UNAVAILABLE).count(), 3);
        assert!(report.contains("pickup 1 hari +3 kamar"));
    }

    #[test]
    fn last_year_matches_weekday_and_wita_cutoff_for_production() {
        let (_, report) = fixture_report().unwrap();
        assert!(report.contains("tanggal pembuatan booking 2025-12-18 hingga 10:00 WITA"));
        let (uluwatu, canggu_onward) = report.split_once("### Canggu").unwrap();
        assert!(uluwatu.contains(LAST_YEAR_PRODUCTION));
        assert!(uluwatu.contains("pickup 1 hari +3 kamar"));
        assert!(canggu_onward.contains(LAST_YEAR_UNAVAILABLE));
        assert!(canggu_onward.contains("pickup 1 hari +0 kamar"));
    }

    #[test]
    fn last_year_rejects_a_different_day_cutoff_or_coverage() {
        let mut fixture: Snapshot = serde_json::from_str(FIXTURE).unwrap();
        for wrong_snapshot in ["2025-12-17T10:00:00+08:00", "2025-12-18T11:00:00+08:00"] {
            fixture.last_year_production.as_mut().unwrap().snapshot_at =
                wrong_snapshot.parse().unwrap();
            assert_eq!(render(&fixture).matches(LAST_YEAR_UNAVAILABLE).count(), 3);
        }
        let historical = fixture.last_year_production.as_mut().unwrap();
        historical.snapshot_at = "2025-12-18T10:00:00+08:00".parse().unwrap();
        historical
            .coverage
            .insert("Uluwatu".into(), Coverage::Lengkap);
        assert_eq!(render(&fixture).matches(LAST_YEAR_UNAVAILABLE).count(), 3);
    }

    #[test]
    fn last_year_distinguishes_observed_zero_from_missing_snapshot() {
        let mut fixture: Snapshot = serde_json::from_str(FIXTURE).unwrap();
        fixture
            .last_year_production
            .as_mut()
            .unwrap()
            .bookings
            .clear();
        let report = render(&fixture);
        assert!(report.contains(
            "Produksi tahun lalu: 0 booking | 0 room nights | revenue booked IDR 0 | ADR —"
        ));
        assert_eq!(report.matches(LAST_YEAR_UNAVAILABLE).count(), 2);

        let mut old_fixture: serde_json::Value = serde_json::from_str(FIXTURE).unwrap();
        old_fixture
            .as_object_mut()
            .unwrap()
            .remove("last_year_production");
        let fixture = serde_json::from_value(old_fixture).unwrap();
        assert_eq!(render(&fixture).matches(LAST_YEAR_UNAVAILABLE).count(), 3);
    }

    #[test]
    fn pace_uses_actual_snapshot_window_and_html_target_precision() {
        let mut fixture: Snapshot = serde_json::from_str(FIXTURE).unwrap();
        fixture.prior_snapshot_at = "2026-12-15T10:00:00+08:00".parse().unwrap();
        fixture.properties[0].sellable_rooms = 11;
        fixture.properties[1].sellable_rooms = 16;
        let report = render(&fixture);
        assert!(report.contains("pickup 2 hari +3 kamar"));
        assert!(!report.contains("pickup 1 hari"));
        assert!(report.contains("8.8 room nights/hari (11 kamar"));
        assert!(report.contains("13 room nights/hari (16 kamar"));
        fixture.prior_snapshot_at = "2026-12-16T10:30:00+08:00".parse().unwrap();
        assert!(render(&fixture).contains("pickup 23.50 jam +3 kamar"));
        fixture.prior_snapshot_at = fixture.snapshot_at;
        assert!(render(&fixture).contains("12 kamar | pickup: —"));
    }
}
