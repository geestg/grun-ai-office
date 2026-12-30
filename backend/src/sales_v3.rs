use crate::{
    sales_production::{WITA, adr},
    supabase_sales::{DailySales, PILOT_DATE, whole_idr},
};
use chrono::{DateTime, Datelike, FixedOffset, Months, NaiveDate};
use serde::Deserialize;
use std::{collections::BTreeSet, fmt::Write};

pub(crate) const COLUMNS: &str = "property,business_date,hourly,hourly_comparisons,google_ads,meta_ads,web,whatsapp,direct_bookings,meta_objectives,pick_up_report,sales_by_channels";
pub(crate) const PICK_UP_COLUMNS: &str = "property,business_date,pick_up_pilot";
const UNAVAILABLE: &str = "data belum tersedia";
const CHANNELS: [(&str, &[&str]); 3] = [
    ("Direct", &["Whatsapp", "Website", "Walk-in", "Event"]),
    ("B2B", &["Travel Agent", "Wholesaler", "Affiliate"]),
    ("OTA", &["Booking.com", "Agoda", "Other"]),
];
const OBJECTIVES: [(&str, &str); 5] = [
    ("whatsapp_conversations", "Percakapan WhatsApp dimulai"),
    ("website_forms", "Formulir web dikirim"),
    ("reservation_submits", "Formulir reservasi dikirim"),
    ("landing_page_views", "Tayangan halaman tujuan"),
    ("instagram_profile_visits", "Kunjungan profil Instagram"),
];

#[derive(Deserialize)]
pub(crate) struct Brief {
    hourly: Option<Section<Vec<Hourly>>>,
    #[serde(default)]
    hourly_comparisons: Vec<Section<Vec<Hourly>>>,
    google_ads: Option<Section<Ads>>,
    meta_ads: Option<Section<Ads>>,
    web: Option<Section<Web>>,
    whatsapp: Option<Section<WhatsApp>>,
    direct_bookings: Option<Section<Bookings>>,
    meta_objectives: Option<Section<Vec<MetaObjective>>>,
    pick_up_report: Option<Section<Vec<Channel>>>,
    pick_up_pilot: Option<Section<Vec<PickUpChannel>>>,
    #[serde(default)]
    sales_by_channels: Vec<Section<Vec<Channel>>>,
}

#[derive(Deserialize)]
struct Section<T> {
    source: String,
    period_start: NaiveDate,
    period_end: NaiveDate,
    updated_at: DateTime<FixedOffset>,
    is_complete: bool,
    data: T,
}

impl<T> Section<T> {
    fn valid(&self, now: DateTime<FixedOffset>) -> bool {
        !self.source.trim().is_empty()
            && self.period_start <= self.period_end
            && self.period_end <= PILOT_DATE
            && self.updated_at <= now
            && self.updated_at.with_timezone(&WITA).date_naive() >= self.period_end
    }

    fn daily(&self, now: DateTime<FixedOffset>) -> bool {
        self.valid(now) && self.period_start == PILOT_DATE && self.period_end == PILOT_DATE
    }

    fn evidence(&self) -> String {
        let source = self.source.replace(['\n', '\r', '|'], " ");
        let updated = self
            .updated_at
            .with_timezone(&WITA)
            .format("%Y-%m-%d %H:%M:%S WITA");
        let partial = if self.is_complete { "" } else { " · parsial" };
        format!(
            "{source} · {}–{} WITA · pembaruan {updated}{partial}",
            self.period_start, self.period_end
        )
    }
}

#[derive(Deserialize)]
struct Hourly {
    hour: u8,
    bookings: Option<u64>,
    room_nights: Option<u64>,
    revenue_booked_idr: Option<u64>,
}

#[derive(Deserialize)]
struct Ads {
    impressions: Option<u64>,
    clicks: Option<u64>,
    spend_idr: Option<u64>,
}

#[derive(Deserialize)]
struct Web {
    sessions: Option<u64>,
}

#[derive(Deserialize)]
struct WhatsApp {
    new_guest_chats: Option<u64>,
    room_enquiries: Option<u64>,
}

#[derive(Deserialize)]
struct Bookings {
    direct_bookings: Option<u64>,
}

#[derive(Deserialize)]
struct MetaObjective {
    objective: String,
    results: Option<u64>,
    spend_idr: Option<u64>,
}

#[derive(Deserialize)]
struct Channel {
    channel: String,
    room_nights: Option<u64>,
    revenue_usd: Option<f64>,
    breakfast_room_nights: Option<u64>,
}

#[derive(Deserialize)]
pub(crate) struct PickUpChannel {
    pub(crate) source_of_business: Option<String>,
    bookings: u64,
    room_nights: u64,
    #[serde(deserialize_with = "whole_idr")]
    revenue_booked_idr: Option<u64>,
}

fn value<T: ToString>(value: Option<T>) -> String {
    value.map_or_else(|| UNAVAILABLE.to_owned(), |v| v.to_string())
}

fn decimal(value: Option<f64>) -> String {
    value.map_or_else(|| UNAVAILABLE.to_owned(), |v| format!("{v:.2}"))
}

fn group(channel: &str, legacy: bool) -> Option<&'static str> {
    CHANNELS.iter().find_map(|(group, members)| {
        (members
            .iter()
            .any(|name| name.eq_ignore_ascii_case(channel))
            || (legacy && *group != "B2B" && group.eq_ignore_ascii_case(channel)))
        .then_some(*group)
    })
}

fn topic<T>(
    out: &mut String,
    heading: &str,
    section: Option<&Section<T>>,
    fields: impl FnOnce(&T) -> String,
) {
    if let Some(section) = section {
        writeln!(
            out,
            "- {heading} · {} · {}",
            fields(&section.data),
            section.evidence()
        )
        .unwrap();
    } else {
        writeln!(out, "- {heading} · {UNAVAILABLE}").unwrap();
    }
}

fn channels(out: &mut String, section: &Section<Vec<Channel>>, legacy: bool) {
    writeln!(out, "{}\n", section.evidence()).unwrap();
    if legacy {
        out.push_str(
            "| Kanal | Grup v3 | Room nights | Revenue USD |\n| --- | --- | --- | --- |\n",
        );
    } else {
        out.push_str("| Kanal | Grup v3 | Room nights | Revenue USD | ADR USD | Room nights sarapan |\n| --- | --- | --- | --- | --- | --- |\n");
    }
    for row in &section.data {
        let name = row.channel.replace(['|', '\r', '\n'], " ");
        let group = group(&name, legacy).unwrap_or("Belum dipetakan");
        let nights = value(row.room_nights);
        let revenue = decimal(row.revenue_usd);
        if legacy {
            writeln!(out, "| {name} | {group} | {nights} | {revenue} |").unwrap();
        } else {
            let adr = row
                .revenue_usd
                .zip(row.room_nights.filter(|&n| n > 0))
                .map(|(rev, n)| rev / n as f64);
            writeln!(
                out,
                "| {name} | {group} | {nights} | {revenue} | {} | {} |",
                decimal(adr),
                value(row.breakfast_room_nights)
            )
            .unwrap();
        }
    }
    out.push('\n');
}

fn show_pilot_pick_up(
    out: &mut String,
    section: &Section<Vec<PickUpChannel>>,
    daily: Option<&DailySales>,
) {
    let Some((channels, totals)) = matching(section, daily) else {
        writeln!(
            out,
            "{UNAVAILABLE} · total atau pemuatan belum cocok dengan view harian."
        )
        .unwrap();
        return;
    };

    writeln!(out, "{}\n", section.evidence()).unwrap();
    write_pickup_table(
        out,
        totals,
        channels
            .iter()
            .filter_map(|row| Some((row.source_of_business.as_deref(), row.metrics()?))),
    );
    out.push_str("Total cocok dengan view harian pada pemuatan yang sama.\n");
}

impl PickUpChannel {
    pub(crate) fn metrics(&self) -> Option<[u64; 3]> {
        Some([self.bookings, self.room_nights, self.revenue_booked_idr?])
    }
}

pub(crate) fn add_metrics(left: [u64; 3], right: [u64; 3]) -> Option<[u64; 3]> {
    Some([
        left[0].checked_add(right[0])?,
        left[1].checked_add(right[1])?,
        left[2].checked_add(right[2])?,
    ])
}

pub(crate) fn pickup_totals(rows: &[PickUpChannel]) -> Option<[u64; 3]> {
    let mut labels = BTreeSet::new();
    rows.iter().try_fold([0; 3], |totals, row| {
        if !labels.insert(row.source_of_business.as_deref()) {
            return None;
        }
        add_metrics(totals, row.metrics()?)
    })
}

/// Grup kontrak v3 untuk label kanal VHP.
pub(crate) fn vhp_group(source: Option<&str>) -> &'static str {
    let channel = source.unwrap_or("").trim();
    if channel.eq_ignore_ascii_case("RSV BY WHATSAPP") {
        "Direct"
    } else if channel.eq_ignore_ascii_case("OTA") {
        "OTA"
    } else {
        group(channel, false).unwrap_or("Belum terpetakan")
    }
}

/// Grup blok Channels di acuan: Event berdiri sendiri, dan "Other" ikut agen. Pick Up Report dan Sales
/// by Channels memakai `vhp_group`, yang memasukkan Event ke Direct dan "Other" ke OTA.
pub(crate) fn mix_group(source: Option<&str>) -> &'static str {
    const OTAS: [&str; 6] = ["Traveloka", "Trip.com", "Expedia", "Airbnb", "Tiket.com", "Other OTA"];
    let channel = source.unwrap_or("").trim();
    let is = |name: &str| channel.eq_ignore_ascii_case(name);
    if is("Event") {
        "Event"
    } else if is("Other") {
        "Agen & wholesale"
    } else if OTAS.into_iter().any(is) {
        "OTA"
    } else {
        match vhp_group(source) {
            "B2B" => "Agen & wholesale",
            group => group,
        }
    }
}

pub(crate) fn channel_label(source: Option<&str>) -> String {
    match source.filter(|source| !source.trim().is_empty()) {
        Some(source) => source.replace(['\r', '\n'], " "),
        None => "Belum tercatat".to_owned(),
    }
}

/// Kanal pilot yang total dan pemuatannya sama dengan view harian.
fn matching<'a>(
    section: &'a Section<Vec<PickUpChannel>>,
    daily: Option<&DailySales>,
) -> Option<(&'a [PickUpChannel], [u64; 3])> {
    let totals = pickup_totals(&section.data)?;
    let day = daily?;
    (day.last_loaded_at == Some(section.updated_at)
        && [day.bookings, day.room_nights, day.revenue_booked_idr] == totals.map(Some))
    .then_some((&section.data, totals))
}

impl Brief {
    pub(crate) fn pilot_channels(
        &self,
        now: DateTime<FixedOffset>,
        daily: &DailySales,
    ) -> Option<&[PickUpChannel]> {
        let section = self.pick_up_pilot.as_ref().filter(|section| section.daily(now))?;
        matching(section, Some(daily)).map(|(channels, _)| channels)
    }
}

pub(crate) fn write_pickup_table<'a>(
    out: &mut String,
    [bookings, room_nights, revenue]: [u64; 3],
    rows: impl IntoIterator<Item = (Option<&'a str>, [u64; 3])>,
) {
    out.push_str("| Kanal VHP | Grup v3 | Booking | Room nights | Revenue booked IDR |\n| --- | --- | --- | --- | --- |\n");
    for (source, [bookings, nights, idr]) in rows {
        let category = vhp_group(source);
        let label = channel_label(source).replace('|', "\\|");
        writeln!(
            out,
            "| {label} | {category} | {bookings} | {nights} | {idr} |"
        )
        .unwrap();
    }
    writeln!(
        out,
        "| Total | | {bookings} | {room_nights} | {revenue} |\n"
    )
    .unwrap();
}

fn show_hours(out: &mut String, section: &Section<Vec<Hourly>>) {
    writeln!(out, "{}\n", section.evidence()).unwrap();
    out.push_str("| Jam WITA | Booking | Room nights | Revenue booked IDR | ADR IDR |\n| --- | --- | --- | --- | --- |\n");
    let mut hours: Vec<_> = section.data.iter().filter(|row| row.hour < 24).collect();
    hours.sort_by_key(|row| row.hour);
    for row in hours {
        writeln!(
            out,
            "| {:02}:00 | {} | {} | {} | {} |",
            row.hour,
            value(row.bookings),
            value(row.room_nights),
            value(row.revenue_booked_idr),
            value(adr(row.revenue_booked_idr, row.room_nights))
        )
        .unwrap();
    }
    out.push('\n');
}

fn channel_totals(section: &Section<Vec<Channel>>, name: &str) -> (Option<u64>, Option<f64>) {
    let mut rows = section
        .data
        .iter()
        .filter(|row| {
            row.channel.eq_ignore_ascii_case(name) || group(&row.channel, true) == Some(name)
        })
        .peekable();
    if rows.peek().is_none() {
        return (None, None);
    }
    rows.fold((Some(0u64), Some(0.0)), |(nights, revenue), row| {
        (
            nights
                .zip(row.room_nights)
                .and_then(|(a, b)| a.checked_add(b)),
            revenue.zip(row.revenue_usd).map(|(a, b)| a + b),
        )
    })
}

fn channel_change(
    out: &mut String,
    sections: &[Section<Vec<Channel>>],
    now: DateTime<FixedOffset>,
) {
    let find = |end: NaiveDate| {
        sections.iter().find(|s| {
            s.valid(now) && s.period_end == end && s.period_start == end.with_day(1).unwrap()
        })
    };
    let Some(current) = find(PILOT_DATE) else {
        return;
    };
    let previous = PILOT_DATE.checked_sub_months(Months::new(1)).and_then(find);
    let last_year = PILOT_DATE
        .checked_sub_months(Months::new(12))
        .and_then(find);
    if previous.is_none() && last_year.is_none() {
        return;
    }
    out.push_str("| Grup v3 | Room nights MoM | Revenue MoM | Room nights YoY | Revenue YoY |\n| --- | --- | --- | --- | --- |\n");
    let change = |current: Option<f64>, base: Option<f64>| {
        current.zip(base.filter(|n| *n > 0.0)).map_or_else(
            || UNAVAILABLE.to_owned(),
            |(a, b)| format!("{:+.2}%", (a / b - 1.0) * 100.0),
        )
    };
    for (name, _) in CHANNELS {
        let (nights, revenue) = channel_totals(current, name);
        let differences = [previous, last_year].map(|period| {
            let (base_nights, base_revenue) =
                period.map_or((None, None), |p| channel_totals(p, name));
            (
                change(nights.map(|n| n as f64), base_nights.map(|n| n as f64)),
                change(revenue, base_revenue),
            )
        });
        writeln!(
            out,
            "| {name} | {} | {} | {} | {} |",
            differences[0].0, differences[0].1, differences[1].0, differences[1].1
        )
        .unwrap();
    }
}

pub(crate) fn pick_up_section(
    out: &mut String,
    data: Option<&Brief>,
    now: DateTime<FixedOffset>,
    daily: Option<&DailySales>,
) {
    out.push_str("\n### Pick Up Report\n\n");
    if let Some(section) = data.and_then(|brief| brief.pick_up_pilot.as_ref()) {
        if section.daily(now) {
            show_pilot_pick_up(out, section, daily);
        } else {
            writeln!(out, "{UNAVAILABLE}").unwrap();
        }
    } else if let Some(section) = data
        .and_then(|b| b.pick_up_report.as_ref())
        .filter(|s| s.valid(now) && s.period_end == PILOT_DATE && !s.data.is_empty())
    {
        channels(out, section, false);
    } else {
        writeln!(out, "{UNAVAILABLE}").unwrap();
    }
}

pub(crate) fn render(
    out: &mut String,
    data: Option<&Brief>,
    now: DateTime<FixedOffset>,
    daily: Option<&DailySales>,
) {
    out.push_str("\n\n### Produksi per jam\n\n");
    if let Some(section) = data
        .and_then(|b| b.hourly.as_ref())
        .filter(|s| s.daily(now) && !s.data.is_empty())
    {
        show_hours(out, section);
    } else {
        writeln!(out, "{UNAVAILABLE}").unwrap();
    }

    if let Some(data) = data {
        for section in data
            .hourly_comparisons
            .iter()
            .filter(|s| s.valid(now) && s.period_end < PILOT_DATE && !s.data.is_empty())
        {
            show_hours(out, section);
        }
    }

    out.push_str("\n### Funnel Ads → web/WhatsApp → booking\n\n");
    let ads = |ads: &Ads| {
        format!(
            "{} impresi, {} klik, belanja IDR {}",
            value(ads.impressions),
            value(ads.clicks),
            value(ads.spend_idr)
        )
    };
    topic(
        out,
        "Google Ads",
        data.and_then(|b| b.google_ads.as_ref())
            .filter(|s| s.daily(now)),
        ads,
    );
    topic(
        out,
        "Meta Ads",
        data.and_then(|b| b.meta_ads.as_ref())
            .filter(|s| s.daily(now)),
        ads,
    );
    topic(
        out,
        "Sesi web",
        data.and_then(|b| b.web.as_ref()).filter(|s| s.daily(now)),
        |web| value(web.sessions),
    );
    topic(
        out,
        "WhatsApp",
        data.and_then(|b| b.whatsapp.as_ref())
            .filter(|s| s.daily(now)),
        |wa| {
            format!(
                "{} chat tamu baru, {} pertanyaan kamar",
                value(wa.new_guest_chats),
                value(wa.room_enquiries)
            )
        },
    );
    topic(
        out,
        "Booking direct",
        data.and_then(|b| b.direct_bookings.as_ref())
            .filter(|s| s.daily(now)),
        |bookings| value(bookings.direct_bookings),
    );
    out.push_str("\nAngka funnel menggambarkan volume tiap tahap. Atribusi lintas sumber memerlukan pengenal yang dapat dicocokkan.\n");

    out.push_str("\n### Meta Ads per tujuan kampanye\n\n");
    if let Some(section) = data
        .and_then(|b| b.meta_objectives.as_ref())
        .filter(|s| s.daily(now) && !s.data.is_empty())
    {
        writeln!(out, "{}\n", section.evidence()).unwrap();
        let total_spend = data
            .and_then(|b| b.meta_ads.as_ref())
            .filter(|s| s.daily(now) && s.updated_at == section.updated_at)
            .and_then(|s| s.data.spend_idr)
            .filter(|&n| n > 0);
        out.push_str(
            "| Tujuan | Hasil | Belanja IDR | Biaya per hasil IDR | Porsi belanja Meta |\n| --- | --- | --- | --- | --- |\n",
        );
        for (key, label) in OBJECTIVES {
            let mut matches = section.data.iter().filter(|row| row.objective == key);
            let row = matches.next().filter(|_| matches.next().is_none());
            let results = row.and_then(|r| r.results);
            let spend = row.and_then(|r| r.spend_idr);
            let cost = spend
                .zip(results.filter(|&n| n > 0))
                .map(|(spend, n)| spend as f64 / n as f64);
            let share = spend.zip(total_spend).map_or_else(
                || UNAVAILABLE.to_owned(),
                |(spent, total)| format!("{:.2}%", spent as f64 * 100.0 / total as f64),
            );
            writeln!(
                out,
                "| {label} | {} | {} | {} | {share} |",
                value(results),
                value(spend),
                decimal(cost)
            )
            .unwrap();
        }
    } else {
        writeln!(out, "{UNAVAILABLE}").unwrap();
    }

    pick_up_section(out, data, now, daily);

    out.push_str("\n### Sales by Channels\n\n");
    let mut periods = BTreeSet::new();
    if let Some(data) = data {
        for section in data
            .sales_by_channels
            .iter()
            .filter(|s| s.valid(now) && !s.data.is_empty())
        {
            if periods.insert((section.period_start, section.period_end)) {
                channels(out, section, true);
            }
        }
    }
    if periods.is_empty() {
        writeln!(out, "{UNAVAILABLE}").unwrap();
    } else if let Some(data) = data {
        channel_change(out, &data.sales_by_channels, now);
    }
}
