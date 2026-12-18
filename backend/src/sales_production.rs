use chrono::{DateTime, FixedOffset, NaiveDate};
use serde::Deserialize;
use std::{collections::BTreeMap, fmt::Write};

const FIXTURE: &str = include_str!("../fixtures/sales-production.json");

#[derive(Deserialize)]
struct Snapshot {
    snapshot_at: DateTime<FixedOffset>,
    prior_snapshot_at: DateTime<FixedOffset>,
    stay_date: NaiveDate,
    properties: Vec<Property>,
    bookings: Vec<Booking>,
}

#[derive(Deserialize)]
struct Property {
    name: String,
    sellable_rooms: u64,
    coverage: Coverage,
    otb: Option<i64>,
    prior_otb: Option<i64>,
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
    nights: u64,
    rooms: u64,
    revenue_idr: u64,
}

#[derive(Default)]
struct Production {
    bookings: u64,
    room_nights: u64,
    revenue_idr: u64,
}

impl Production {
    fn add(&mut self, booking: &Booking) {
        self.bookings += 1;
        self.room_nights += booking.nights * booking.rooms;
        self.revenue_idr += booking.revenue_idr;
    }

    fn line(&self) -> String {
        let adr = if self.room_nights > 0 {
            format!(
                "IDR {:.2}",
                self.revenue_idr as f64 / self.room_nights as f64
            )
        } else {
            "—".into()
        };
        format!(
            "{} booking | {} room nights | revenue booked IDR {} | ADR {}",
            self.bookings, self.room_nights, self.revenue_idr, adr
        )
    }
}

pub fn fixture_report() -> Result<String, serde_json::Error> {
    let snapshot: Snapshot = serde_json::from_str(FIXTURE)?;
    Ok(render(&snapshot))
}

fn render(snapshot: &Snapshot) -> String {
    let wita = FixedOffset::east_opt(8 * 3600).unwrap();
    let at = snapshot.snapshot_at.with_timezone(&wita);
    let date = at.date_naive();
    let prior = snapshot.prior_snapshot_at.with_timezone(&wita);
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
         Revenue booked adalah nilai kamar yang dipesan berdasarkan tanggal pembuatan booking. \
         Room Revenue Finance berdasarkan tanggal posting tidak tersedia dalam laporan ini. \
         Pembatalan dan complimentary dikecualikan dari produksi dan ADR. ADR = revenue booked ÷ room nights.\n\n",
        at.format("%Y-%m-%d %H:%M")
    );

    for property in &snapshot.properties {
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
            let mut total = Production::default();
            let mut channels = BTreeMap::<&str, Production>::new();
            for booking in snapshot.bookings.iter().filter(|booking| {
                booking.property == property.name
                    && booking.created_at <= at
                    && booking.created_at.with_timezone(&wita).date_naive() == date
                    && booking.status != "CANCEL RESERVATION"
                    && !booking.complimentary
            }) {
                total.add(booking);
                channels
                    .entry(booking.channel.as_deref().unwrap_or("Other"))
                    .or_default()
                    .add(booking);
            }
            writeln!(report, "Produksi: {}.", total.line()).unwrap();
            for (channel, metrics) in channels {
                writeln!(report, "- {channel}: {}", metrics.line()).unwrap();
            }
        } else {
            writeln!(report, "Produksi dan kanal: —").unwrap();
        }

        match (property.otb, property.prior_otb, &pickup_window) {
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
        report.push('\n');
    }
    report.push_str("STLY, pickup 7/14 hari, dan forecast menunggu snapshot historis. VHP, Analytics, Ads, WhatsApp, dan Finance belum diintegrasikan untuk laporan ini.");
    report
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn production_uses_creation_day_wita_snapshot_and_eligible_rows() {
        let report = fixture_report().unwrap();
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
    fn observed_zero_has_no_adr_and_missing_comparison_has_no_pickup() {
        let mut fixture: Snapshot = serde_json::from_str(FIXTURE).unwrap();
        fixture.bookings.clear();
        fixture.properties[0].prior_otb = None;
        let report = render(&fixture);
        assert!(report.contains("0 booking | 0 room nights | revenue booked IDR 0 | ADR —"));
        assert!(report.contains(
            "12 kamar | pickup: — (snapshot pembanding tidak tersedia atau tidak sebanding)"
        ));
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
