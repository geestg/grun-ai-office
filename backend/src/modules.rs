//! Analisis per fungsi bisnis untuk panel di halaman Koordinator. Setiap analisis adalah satu `Document` yang lolos
//! aturan terbit yang sama dengan laporan, jadi grafik, tabel, PDF, dan HTML-nya tidak bisa berbeda. Filter dan
//! pilihannya ditentukan di sini; browser hanya menampilkannya.

use crate::{
    google_hotels::{PriceCheck, PriceNights},
    reports::{self, Document, Kind, Missing},
    sales_production::WITA,
    sales_scope::{DateRange, Property},
    sources::{self, Sources},
};
use anyhow::{Result, bail};
use chrono::{DateTime, Days, FixedOffset, NaiveDate};
use grun_ai_office::ads;
use serde_json::{Value, json};
use std::{collections::HashMap, time::{Duration, Instant}};

mod audience;
mod creative;
mod guests;
mod happiness;
mod hours;
mod keywords;
mod mail;
mod market;
mod operations;
mod paid;
mod patterns;
mod pricing;
mod sales;
mod social;

pub(crate) type Query = HashMap<String, String>;

/// Satu pilihan di atas analisis: nama, label, nilai terpilih, dan pilihannya.
struct Filter {
    name: &'static str,
    label: &'static str,
    value: String,
    options: Vec<(String, String)>,
}

pub(crate) struct Module {
    filters: Vec<Filter>,
    /// `Err` berisi alasan yang dibaca manajer.
    result: Result<Document, String>,
    version: Option<String>,
}

/// Alasan fungsi tanpa agen terjadwal belum punya hasil tersimpan.
pub(crate) fn reasons() -> Value {
    json!([
        {"id": "repeat-guest", "reason": guests::UNAVAILABLE},
        {"id": "operations", "reason": crate::hermes::OPERATIONS_UNAVAILABLE},
        {"id": "b2b-mail", "reason": "Belum ada laporan tersimpan. Buka fungsi ini untuk membaca prioritas B2B saat ini."},
    ])
}

fn choose(query: &Query, name: &'static str, label: &'static str, options: &[(&str, &str)], default: &str) -> Filter {
    let asked = query.get(name).map(String::as_str).filter(|asked| options.iter().any(|(id, _)| id == asked));
    Filter { name, label, value: asked.unwrap_or(default).into(), options: options.iter().map(|(id, name)| ((*id).into(), (*name).into())).collect() }
}

const PROPERTIES: [(&str, &str); 3] = [("uluwatu", "GRÜN Uluwatu"), ("canggu", "GRÜN Canggu"), ("ubud", "GRÜN Ubud")];

fn property(value: &str) -> Option<Property> {
    Property::mentioned(&[value]).next()
}

fn synthetic() -> bool {
    crate::hermes::fixture_enabled()
}

/// Membaca satu fungsi. `Ok(None)` berarti fungsinya tidak dikenal. Panggil dari thread blocking.
pub(crate) fn read(sources: &Sources, id: &str, query: &Query, now: DateTime<FixedOffset>) -> Result<Option<Module>> {
    let now = now.with_timezone(&WITA);
    let mut found = match id {
        "sales-pick-up" => sales_pick_up(sources, query, now)?,
        "pricing-yielding" => pricing_yielding(sources, query, now)?,
        "social-media" => social_media(query, now)?,
        "paid-media" => paid_media(query, now.date_naive())?,
        "repeat-guest" => guest_analytics(query)?,
        "operations" => operations(sources, query, now.date_naive())?,
        "b2b-mail" => b2b(sources, query, now.date_naive())?,
        _ => return Ok(None),
    };
    found.checked(id, now);
    Ok(Some(found))
}

pub(crate) const OPERATIONS: &str = "operations";
/// Tujuh hari sampai tanggal lengkap terakhir. Hanya ditawarkan selama kemarin belum ditarik.
pub(crate) const WHOLE_WEEK: &str = "7-hari-lengkap";

/// Operations tidak punya laporan terjadwal, tetapi simpanannya ada di laptop ini, jadi dapat dibaca tanpa jaringan. Identitas
/// dan waktunya milik simpanan itu: isi yang sama tidak terbaca sebagai hasil baru.
pub(crate) fn local(sources: &Sources, now: DateTime<FixedOffset>) -> Option<(Document, DateTime<FixedOffset>)> {
    let found = read(sources, OPERATIONS, &Query::new(), now).inspect_err(|error| eprintln!("Ringkasan {OPERATIONS}: {error:#}")).ok()??.result.ok()?;
    let stored = sources.sales.as_deref().and_then(|sales| sales.direct()).and_then(|direct| direct.closed(true, now.with_timezone(&WITA).date_naive()).iter().map(|night| night.checked_at).min());
    let at = stored.filter(|_| !found.synthetic).or_else(|| found.start.and_hms_opt(0, 0, 0)?.and_local_timezone(WITA).single())?;
    let synthetic = found.synthetic;
    Some((found.scheduled(OPERATIONS.into(), at, synthetic), at))
}

/// Versi yang tersimpan bersama satu briefing, dibuka dari temuan Morning Board.
pub(crate) fn stored(briefing: &crate::briefing::Stored, now: DateTime<FixedOffset>) -> Module {
    let mut found = Module { filters: Vec::new(), result: sales::stored(briefing), version: Some(briefing.briefing.id.clone()) };
    if let Ok(document) = &mut found.result {
        document.synthetic = briefing.briefing.synthetic;
    }
    found.checked("sales-pick-up", now);
    found
}

/// Laporan yang diminta lewat Koordinator, dari pembaca yang sama dengan analisisnya.
pub(crate) fn draft(sources: &Sources, kind: Kind, property: Option<Property>, range: DateRange, now: DateTime<FixedOffset>) -> Result<Result<Document, String>> {
    let today = now.with_timezone(&WITA).date_naive();
    Ok(match kind {
        Kind::SocialMedia => social_document(None, None, social::METRICS[0].0, range)?,
        Kind::Pricing => pricing_document(sources, property, today, 30, price_nights(sources, today).as_ref(), today)?,
        Kind::RepeatGuest if synthetic() => Ok(guests::Guests::fixture()?.document()),
        Kind::RepeatGuest => Err(guests::UNAVAILABLE.into()),
        _ => bail!("Jenis laporan ini bukan analisis fungsi."),
    })
}

impl Module {
    /// Aturan terbit yang sama dengan laporan. Analisis yang tidak lolos ditahan, bukan ditampilkan sebagian.
    fn checked(&mut self, id: &str, now: DateTime<FixedOffset>) {
        self.result = std::mem::replace(&mut self.result, Err(String::new())).and_then(|document| {
            // Tanpa sumber yang tercatat, gerbang persetujuan Luna tidak tahu apa yang harus ditahan.
            if document.sources.is_empty() {
                eprintln!("Analisis {id}: sumbernya tidak tercatat.");
                return Err("Analisis ditahan karena sumbernya tidak tercatat.".into());
            }
            let synthetic = document.synthetic;
            let document = document.scheduled(uuid::Uuid::new_v4().to_string(), now, synthetic);
            match document.validate() {
                Ok(_) => Ok(document),
                Err(error) => {
                    eprintln!("Analisis {id}: {error:#}");
                    Err("Analisis ditahan karena tidak lolos pemeriksaan angka.".into())
                }
            }
        });
    }

    /// Alasan analisisnya belum punya angka.
    pub(crate) fn reason(&self) -> Option<&str> {
        self.result.as_ref().err().map(String::as_str)
    }

    pub(crate) fn document(&self) -> Option<&Document> {
        self.result.as_ref().ok()
    }

    pub(crate) fn public(&self, id: &str) -> Value {
        json!({
            "id": id, "version": self.version, "reason": self.result.as_ref().err(), "document": self.document().map(Document::analysis),
            "filters": self.filters.iter().map(|filter| json!({"name": filter.name, "label": filter.label, "value": filter.value, "options": filter.options})).collect::<Vec<_>>(),
        })
    }
}

fn sales_pick_up(sources: &Sources, query: &Query, now: DateTime<FixedOffset>) -> Result<Module> {
    let today = now.date_naive();
    let kinds = [("sales-production", "Sales Production"), ("pick-up", "Pick Up"), ("channels", "Channels"), ("room-production", "Room Production"), ("per-jam", "Hour by Hour")];
    let kind = choose(query, "laporan", "Laporan", &kinds, "sales-production");
    let place = choose(query, "properti", "Properti", &PROPERTIES, "uluwatu");
    if kind.value == "per-jam" {
        let site = property(&place.value).expect("pilihan properti tetap");
        let result = if synthetic() { hours::Hours::fixture(today)?.document(site, today) } else { Err(crate::sales_blocks::HOURS.needs.into()) };
        return Ok(Module { result, filters: vec![kind, place], version: None });
    }
    let site = property(&place.value).expect("pilihan properti tetap");
    // Hari yang dibaca sebelum selesai belum bisa dibandingkan, jadi bawaannya tanggal penuh terakhir yang punya data.
    let stored = sources.sales.as_deref().and_then(|sales| sales.direct()).and_then(|direct| direct.newest_complete(site));
    let latest = sources.sales.as_deref().map_or(today, |_| stored.unwrap_or(crate::supabase_sales::PILOT_DATE)).min(today - Days::new(1));
    let known = format!("Terakhir tersedia, {}", crate::briefing::short_day(latest, today));
    // Selama kemarin belum ditarik, tujuh hari terakhir tidak punya total. Tujuh hari yang utuh tetap dapat dibuka.
    let whole = format!("7 hari sampai {}", crate::briefing::short_day(latest, today));
    let mut periods = vec![("terakhir", known.as_str()), ("hari-ini", "Hari ini"), ("7-hari", "7 hari"), ("minggu-lalu", "Minggu lalu"), ("30-hari", "30 hari"), ("bulan-lalu", "Bulan lalu")];
    if stored.is_some_and(|last| last < today - Days::new(1)) {
        periods.insert(1, (WHOLE_WEEK, &whole));
    }
    let period = choose(query, "periode", "Periode", &periods, "terakhir");
    let range = if period.value == "terakhir" { DateRange::day(latest) } else if period.value == WHOLE_WEEK { DateRange { start: latest - Days::new(6), end: latest } } else {
        crate::sales_blocks::panel_selection(&place.value, &period.value).ok().and_then(|selection| selection.range(now)).unwrap_or(DateRange::day(latest))
    };
    let kind_of = match kind.value.as_str() { "pick-up" => Kind::PickUp, "channels" => Kind::Channels, "room-production" => Kind::RoomProduction, _ => Kind::SalesProduction };
    Ok(Module { result: sales::read(sources, kind_of, site, range, now), filters: vec![kind, place, period], version: None })
}

fn price_nights(sources: &Sources, today: NaiveDate) -> Option<PriceNights> {
    PriceNights::read(sources.hotels.as_deref()?, today)
}

/// `night` adalah malam inap yang harga penjualnya ditampilkan.
fn pricing_document(sources: &Sources, only: Option<Property>, today: NaiveDate, days: usize, nights: Option<&PriceNights>, night: NaiveDate) -> Result<Result<Document, String>> {
    let prices = sources.hotels.as_deref().and_then(|directory| PriceCheck::read(directory, night));
    if synthetic() {
        let mut out = pricing::Cockpit::fixture(today)?.document(only, days)?;
        pricing::shown_prices(&mut out, prices.and_then(|check| check.document(only, today)), nights, only, today);
        out.settle();
        return Ok(Ok(out));
    }
    let record = sources.forecast.as_deref().and_then(|path| crate::on_the_books::Forecast::load(path).inspect_err(|error| eprintln!("Forecast VHP: {error:#}")).ok());
    let property = only.unwrap_or(Property::Uluwatu);
    let pickup = sources.sales.as_deref().and_then(|sales| sales.direct()).and_then(|direct| pricing::pickup(direct, property, today));
    Ok(pricing::current(record.as_ref(), prices.as_ref(), nights, pickup, property, today, days))
}

/// Harga hotel pembanding dan peringkat OTA. Tanpa sumber yang disetujui, hanya alasannya yang tampil.
fn market_signal(kind: Filter, query: &Query, today: NaiveDate) -> Result<Module> {
    let place = choose(query, "properti", "Properti", &PROPERTIES, "uluwatu");
    let site = property(&place.value).expect("pilihan properti tetap");
    let compared = kind.value == "pembanding";
    let result = match (synthetic(), compared) {
        (true, true) => Ok(market::Compset::fixture(today)?.document(site, today)),
        (true, false) => Ok(market::Ranks::fixture(today)?.document(site)),
        (false, _) => Err((if compared { sources::COMPSET_UNCONNECTED } else { sources::OTA_RANK_UNCONNECTED }).into()),
    };
    Ok(Module { filters: vec![kind, place], result, version: None })
}

fn pricing_yielding(sources: &Sources, query: &Query, now: DateTime<FixedOffset>) -> Result<Module> {
    let kind = choose(query, "laporan", "Laporan", &[("yielding", "Pricing & Yielding"), ("pembanding", "Hotel pembanding"), ("peringkat-ota", "Peringkat OTA")], "yielding");
    if kind.value != "yielding" {
        return market_signal(kind, query, now.date_naive());
    }
    // Perbandingan antarproperti memerlukan okupansi ketiganya, jadi baru ditawarkan bila sumbernya ada.
    let mut options = PROPERTIES.to_vec();
    if synthetic() {
        options.insert(0, ("semua", "Semua properti"));
    }
    let place = choose(query, "properti", "Properti", &options, "uluwatu");
    let horizon = choose(query, "rentang", "Rentang", &[("30", "30 hari"), ("90", "90 hari"), ("120", "120 hari")], "30");
    let today = now.date_naive();
    let nights = price_nights(sources, today);
    let mut filters = vec![kind, place, horizon];
    // Malam yang dipilih di kalender harga. Tanpa harga tersimpan, tidak ada yang dapat dipilih.
    let open: Vec<_> = nights.iter().flat_map(|nights| &nights.open).map(|night| (night.to_string(), crate::briefing::day(*night))).collect();
    if let Some((first, _)) = open.first() {
        let options: Vec<_> = open.iter().map(|(id, name)| (id.as_str(), name.as_str())).collect();
        filters.push(choose(query, "malam", "Malam inap", &options, first));
    }
    let night = filters.get(3).map_or(Ok(today), |chosen| chosen.value.parse())?;
    let result = pricing_document(sources, property(&filters[1].value), today, filters[2].value.parse()?, nights.as_ref(), night)?;
    Ok(Module { filters, result, version: None })
}

fn social_document(platform: Option<&str>, brand: Option<&str>, metric: &str, range: DateRange) -> Result<Result<Document, String>> {
    if synthetic() {
        return Ok(social::Feed::fixture(range.end)?.document(platform, brand, metric, range));
    }
    if grun_ai_office::linkedin::api_key().is_none() {
        return Ok(Err(social::PLATFORMS[0].2.into()));
    }
    if let Some((_, _, reason)) = social::PLATFORMS.iter().skip(1).find(|known| platform == Some(known.0)) {
        return Ok(Err((*reason).into()));
    }
    Ok(match social::Feed::windsor(range) {
        Ok(feed) => feed.document(platform, brand, metric, range),
        Err(error) => {
            eprintln!("LinkedIn: {error:#}");
            Err("Data LinkedIn belum dapat dibaca dari Windsor.ai. Coba lagi sebentar.".into())
        }
    })
}

fn social_media(query: &Query, now: DateTime<FixedOffset>) -> Result<Module> {
    let mut platforms = vec![("semua", "Semua kanal")];
    platforms.extend(social::PLATFORMS.iter().map(|known| (known.0, known.1)));
    let platform = choose(query, "platform", "Platform", &platforms, "semua");
    let mut brands = vec![("semua", "Semua brand")];
    brands.extend(social::BRANDS);
    let brand = choose(query, "brand", "Brand", &brands, "semua");
    let mut metrics = social::METRICS.to_vec();
    metrics.push(patterns::CHOICE);
    let metric = choose(query, "metrik", "Metrik", &metrics, metrics[0].0);
    let one = |filter: &Filter| Some(filter.value.clone()).filter(|value| value != "semua");
    // Pola dihitung dari 90 hari, jadi tidak punya pilihan periode.
    if metric.value == patterns::CHOICE.0 {
        let end = now.to_utc().date_naive() - Days::new(1);
        let result = if synthetic() { patterns::Patterns::fixture(end)?.document(one(&platform).as_deref(), one(&brand).as_deref(), end) } else { Err(patterns::UNTAGGED.into()) };
        return Ok(Module { filters: vec![platform, brand, metric], result, version: None });
    }
    let period = choose(query, "periode", "Periode", &[("7", "7 hari"), ("30", "30 hari")], "7");
    let end = now.to_utc().date_naive() - Days::new(1);
    let range = DateRange { start: end - Days::new(period.value.parse::<u64>()? - 1), end };
    let result = social_document(one(&platform).as_deref(), one(&brand).as_deref(), &metric.value, range)?;
    Ok(Module { filters: vec![platform, brand, metric, period], result, version: None })
}

fn paid_media(query: &Query, today: NaiveDate) -> Result<Module> {
    let platform = choose(query, "platform", "Sumber", &[("google-ads", "Google Ads"), ("meta-ads", "Meta Ads"), ("website", "Website dan funnel"), ("whatsapp", "WhatsApp enquiries")], "google-ads");
    let missing = Err(match platform.value.as_str() {
        "website" => audience::WEB_UNAVAILABLE.into(),
        "whatsapp" => audience::WHATSAPP_UNAVAILABLE.into(),
        ads => format!("{} Iklan berbayar dihitung terpisah dari performa organik di Social Media.", reports::unavailable(ads).unwrap_or_default()),
    });
    if !synthetic() {
        return Ok(Module { result: missing, filters: vec![platform], version: None });
    }
    let end = today - Days::new(1);
    // Search term, headline, dan materi dinilai dari 30 hari, jadi tidak punya pilihan periode.
    let kinds: &[(&str, &str)] = match platform.value.as_str() {
        "google-ads" => &[("belanja", "Belanja dan klik"), ("hasil", "Hasil menurut platform"), ("kata-kunci", "Search term dan headline")],
        _ => &[("belanja", "Belanja dan klik"), ("hasil", "Hasil menurut platform"), ("materi", "Materi iklan")],
    };
    let kind = choose(query, "laporan", "Laporan", kinds, "belanja");
    let detail = match (platform.value.as_str(), kind.value.as_str()) {
        ("google-ads", "kata-kunci") => Some(keywords::Keywords::fixture()?.document(end)),
        ("meta-ads", "materi") => Some(creative::Creative::fixture()?.document(end)),
        _ => None,
    };
    if let Some(document) = detail {
        return Ok(Module { filters: vec![platform, kind], result: Ok(document), version: None });
    }
    let period = choose(query, "periode", "Periode", &[("7", "7 hari"), ("30", "30 hari")], "7");
    let range = DateRange { start: end - Days::new(period.value.parse::<u64>()? - 1), end };
    let of = match platform.value.as_str() {
        "website" => return Ok(Module { result: Ok(audience::Web::fixture(end)?.document(range)), filters: vec![platform, period], version: None }),
        "whatsapp" => return Ok(Module { result: Ok(audience::WhatsApp::fixture(end)?.document(range)), filters: vec![platform, period], version: None }),
        "meta-ads" => ads::Platform::Meta,
        _ => ads::Platform::Google,
    };
    // Belanja dan klik dipisah dari hasil, karena hasilnya mengikuti aturan atribusi platform itu.
    let result = paid::Feed::fixture(of, end)?.map_or(missing, |feed| Ok(if kind.value == "hasil" { feed.results(range) } else { feed.document(range) }));
    Ok(Module { filters: vec![platform, kind, period], result, version: None })
}

/// Repeat Guest dan Guest Happiness. Keduanya hanya agregat, dan izinnya terpisah.
fn guest_analytics(query: &Query) -> Result<Module> {
    let kind = choose(query, "laporan", "Laporan", &[("repeat-guest", "Repeat Guest"), ("guest-happiness", "Guest Happiness")], "repeat-guest");
    let happiness = kind.value == "guest-happiness";
    let result = match (synthetic(), happiness) {
        (true, true) => Ok(happiness::Happiness::fixture()?.document()),
        (true, false) => Ok(guests::Guests::fixture()?.document()),
        (false, _) => Err((if happiness { happiness::UNAVAILABLE } else { guests::UNAVAILABLE }).into()),
    };
    Ok(Module { filters: vec![kind], result, version: None })
}

fn operations(sources: &Sources, query: &Query, today: NaiveDate) -> Result<Module> {
    if synthetic() {
        return Ok(Module { filters: Vec::new(), result: Ok(operations::fixture()?), version: None });
    }
    let place = choose(query, "properti", "Properti", &[("uluwatu", "GRÜN Uluwatu"), ("collective", "GRÜN Canggu dan Ubud")], "uluwatu");
    let direct = sources.sales.as_deref().and_then(|sales| sales.direct());
    let forecast = sources.forecast.as_deref().and_then(|path| crate::on_the_books::Forecast::load(path).inspect_err(|error| eprintln!("Forecast VHP: {error:#}")).ok());
    Ok(Module { result: operations::current(direct, forecast.as_ref(), place.value == "uluwatu", today), filters: vec![place], version: None })
}

fn b2b(sources: &Sources, query: &Query, today: NaiveDate) -> Result<Module> {
    let kind = choose(query, "laporan", "Laporan", &[("prioritas", "Prioritas B2B"), ("kotak-masuk", "Kotak masuk")], "prioritas");
    if kind.value == "kotak-masuk" {
        let result = if synthetic() { Ok(mail::Mail::fixture(today)?.document(today)) } else { Err(sources::MAIL_UNCONNECTED.into()) };
        return Ok(Module { filters: vec![kind], result, version: None });
    }
    let result = match sources.pipeline(today) {
        None => Err(crate::b2b::UNAVAILABLE.into()),
        Some(Err(error)) => {
            eprintln!("Sales CRM: {error:#}");
            Err("Sales CRM gagal dibaca. Coba lagi sebentar.".into())
        }
        Some(Ok(pipeline)) => {
            let mut out = reports::b2b_document(&pipeline, today);
            out.missing.push(Missing { title: "Kotak masuk GRÜN Mail".into(), reason: sources::MAIL_UNCONNECTED.into() });
            out.settle();
            Ok(out)
        }
    };
    Ok(Module { filters: vec![kind], result, version: None })
}

/// Hasil terakhir setiap pilihan filter. Unduhan memakai dokumen yang sama dengan yang sedang dibaca, dan pergantian
/// filter bolak-balik tidak membaca sumbernya lagi.
#[derive(Default)]
pub(crate) struct Shelf(Vec<(String, Instant, std::sync::Arc<Module>)>);

const FRESH: Duration = Duration::from_secs(60);
const KEPT: Duration = Duration::from_secs(600);

impl Shelf {
    pub(crate) fn key(id: &str, query: &Query) -> String {
        let sorted: std::collections::BTreeMap<_, _> = query.iter().collect();
        format!("{id} {sorted:?}")
    }

    /// `download` menerima hasil yang lebih lama, supaya berkasnya sama dengan layar.
    pub(crate) fn get(&mut self, key: &str, download: bool) -> Option<std::sync::Arc<Module>> {
        self.0.retain(|(_, at, _)| at.elapsed() < KEPT);
        self.0.iter().find(|(known, at, _)| known == key && (download || at.elapsed() < FRESH)).map(|(_, _, module)| module.clone())
    }

    pub(crate) fn put(&mut self, key: String, module: std::sync::Arc<Module>) {
        self.0.retain(|(known, _, _)| *known != key);
        self.0.push((key, Instant::now(), module));
        let extra = self.0.len().saturating_sub(40);
        self.0.drain(..extra);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_analysis_without_a_recorded_source_is_withheld() {
        let now = DateTime::parse_from_rfc3339("2027-01-02T08:00:00+08:00").unwrap();
        let read = |sources: Option<Vec<crate::consent::Source>>| {
            let mut document = happiness::Happiness::fixture().unwrap().document();
            if let Some(sources) = sources {
                document.sources = sources;
            }
            let mut module = Module { filters: Vec::new(), result: Ok(document), version: None };
            module.checked("repeat-guest", now);
            module
        };
        // Guest Happiness tercatat sebagai data Operations, yang tertutup untuk Luna sampai Issue #10 dijawab.
        assert_eq!(read(None).document().unwrap().sources, [crate::consent::Source::Operations]);
        assert!(read(Some(Vec::new())).reason().unwrap().contains("sumbernya tidak tercatat"));
    }
}
