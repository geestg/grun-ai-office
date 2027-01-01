//! Materi iklan Meta menurut Brief AI Office: iklan mana yang menang, format mana yang bekerja, dan tiga lapis ROAS. ROAS
//! menurut Meta hanya membandingkan iklan; ROAS riil dari booking chat yang menyebut penawarannya; ROAS blended dari semua
//! booking direct dibagi semua belanja. Ketiganya tidak pernah dijumlahkan. Kontraknya `contracts/meta-creative-v1.schema.json`.

use super::{market::median, patterns::SUBJECTS};
use crate::{
    consent::Source,
    reports::{COMPLETE, ChartSpec, Document, Kind, Kpi, Missing, Origin, PARTIAL, Section, Table, Unit, shown},
    sales_scope::DateRange,
};
use anyhow::{Result, ensure};
use chrono::{Days, NaiveDate};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

pub(super) const DAYS: u64 = 30;
/// Iklan dinilai setelah belanjanya dua kali sasaran biaya per booking, atau setelah lima ribu tayangan.
const SPENT: u64 = 2;
const SEEN: u64 = 5000;
/// Iklan ditinjau bila biaya per chat-nya sedikitnya dua kali median iklan yang dinilai.
const DEAR: f64 = 2.0;
/// Pola disebut bila sedikitnya tiga iklannya sudah dinilai.
const PATTERN: usize = 3;
const LISTED: usize = 10;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Ad {
    ad: String,
    format: String,
    /// Tujuan campaign dan audiensnya.
    setup: String,
    /// Dari daftar tanda yang sama dengan konten organik. Kosong selama visualnya belum diberi tanda.
    subject: Option<String>,
    spend_idr: u64,
    impressions: u64,
    link_clicks: u64,
    chats: u64,
    /// Kosong selama booking belum dikirim ke Meta.
    conversion_value_idr: Option<u64>,
    /// Hanya iklan video.
    video_views_3s: Option<u64>,
    video_thruplays: Option<u64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Offer {
    offer: String,
    spend_idr: u64,
    /// Chat yang pesan pertamanya menyebut penawaran ini, dan booking dari chat itu.
    chats: u64,
    bookings: u64,
    booking_revenue_idr: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Blended {
    /// Semua booking direct, dari booking engine dan WhatsApp, tanpa booking ganda.
    direct_revenue_idr: u64,
    /// Semua belanja iklan berbayar di kedua platform.
    paid_spend_idr: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Feed {
    target_cost_per_booking_idr: Option<u64>,
    ads: Vec<Ad>,
    offers: Vec<Offer>,
    blended: Option<Blended>,
}

pub(super) struct Creative {
    source: String,
    feed: Feed,
}

fn ratio(part: u64, whole: u64) -> Option<f64> {
    (whole > 0).then(|| part as f64 / whole as f64)
}

fn percent(part: u64, whole: u64) -> Option<f64> {
    ratio(part, whole).map(|share| share * 100.0)
}

impl Ad {
    fn roas(&self) -> Option<f64> {
        self.conversion_value_idr.and_then(|value| ratio(value, self.spend_idr))
    }

    fn per_chat(&self) -> Option<f64> {
        ratio(self.spend_idr, self.chats).map(f64::round)
    }

    fn judged(&self, target: Option<u64>) -> bool {
        self.impressions >= SEEN || target.is_some_and(|target| self.spend_idr >= SPENT * target)
    }
}

fn parse(text: &str) -> Result<Feed> {
    let feed: Feed = serde_json::from_str(text)?;
    let (mut ads, mut offers) = (BTreeSet::new(), BTreeSet::new());
    for row in &feed.ads {
        ensure!(!row.ad.trim().is_empty() && !row.format.trim().is_empty() && ads.insert(&row.ad), "Nama iklan kosong atau ganda.");
        ensure!(row.subject.as_ref().is_none_or(|subject| SUBJECTS.contains(&subject.as_str())), "Subjek iklan di luar daftar.");
        ensure!(row.link_clicks <= row.impressions && row.video_views_3s.is_none_or(|views| views <= row.impressions), "Angka iklan tidak wajar.");
        ensure!(row.video_views_3s.is_some() == row.video_thruplays.is_some() && row.video_thruplays <= row.video_views_3s, "Angka video iklan tidak lengkap atau tidak wajar.");
    }
    for row in &feed.offers {
        ensure!(offers.insert(&row.offer) && row.bookings <= row.chats, "Penawaran ganda, atau bookingnya melebihi chat.");
    }
    ensure!(feed.target_cost_per_booking_idr != Some(0), "Sasaran biaya per booking tidak wajar.");
    if let Some(blended) = &feed.blended {
        // Belanja per iklan adalah bagian dari semua belanja, jadi tidak mungkin lebih besar.
        ensure!(feed.ads.iter().map(|ad| ad.spend_idr).sum::<u64>() <= blended.paid_spend_idr, "Semua belanja lebih kecil daripada belanja Meta.");
    }
    Ok(feed)
}

impl Creative {
    pub(super) fn fixture() -> Result<Self> {
        #[derive(Deserialize)]
        struct Fixture {
            source: String,
            feed: Value,
        }
        let found: Fixture = serde_json::from_str(include_str!("../../fixtures/meta-creative.json"))?;
        ensure!(found.source == "Fixture sintetis", "Fixture materi iklan harus berlabel sintetis.");
        Ok(Self { source: found.source, feed: parse(&found.feed.to_string())? })
    }

    pub(super) fn document(&self, end: NaiveDate) -> Document {
        let range = DateRange { start: end - Days::new(DAYS - 1), end };
        let feed = &self.feed;
        let mut out = Document::new(Kind::Ads, "GRÜN Resorts", "tanggal akun iklan", range.start, range.end);
        out.title = "Materi iklan Meta · GRÜN Resorts".into();
        out.synthetic = self.source == "Fixture sintetis";
        out.sources = vec![Source::Ads];
        // ROAS riil dan blended memakai booking, jadi sumber booking dan chatnya ikut tercatat.
        if !feed.offers.is_empty() {
            crate::consent::add(&mut out.sources, &[Source::Whatsapp, Source::Vhp]);
        }
        if feed.blended.is_some() {
            crate::consent::add(&mut out.sources, &[Source::Vhp]);
        }
        let say = |value: Value, unit: Unit| shown(&value, unit).unwrap_or_default();
        let (mut judged, waiting): (Vec<_>, Vec<_>) = feed.ads.iter().partition(|ad| ad.judged(feed.target_cost_per_booking_idr));
        // Nilai konversi hanya dipakai mengurutkan bila semua iklan yang dinilai memilikinya. Tanpa itu, biaya per chat.
        let valued = !judged.is_empty() && judged.iter().all(|ad| ad.roas().is_some());
        judged.sort_by(|a, b| match valued {
            true => b.roas().unwrap_or(0.0).total_cmp(&a.roas().unwrap_or(0.0)),
            false => a.per_chat().unwrap_or(f64::MAX).total_cmp(&b.per_chat().unwrap_or(f64::MAX)),
        });
        let sum = |of: fn(&Ad) -> u64| feed.ads.iter().map(of).sum::<u64>();
        let value = feed.ads.iter().map(|ad| ad.conversion_value_idr).sum::<Option<u64>>().filter(|_| !feed.ads.is_empty());
        let blended = feed.blended.as_ref().and_then(|all| ratio(all.direct_revenue_idr, all.paid_spend_idr));
        for (label, unit, value) in [
            ("ROAS blended", Unit::Decimal, json!(blended)), ("ROAS menurut Meta", Unit::Decimal, json!(value.and_then(|value| ratio(value, sum(|ad| ad.spend_idr))))),
            ("Biaya per chat", Unit::Idr, json!(ratio(sum(|ad| ad.spend_idr), sum(|ad| ad.chats)).map(f64::round))),
            ("Iklan yang dinilai", Unit::Count, json!(judged.len())), ("Belum cukup data", Unit::Count, json!(waiting.len())),
        ] {
            out.kpis.push(Kpi { label: label.into(), unit, value });
        }
        if let Some(best) = judged.first() {
            let rows = judged.iter().take(LISTED).map(|ad| vec![
                json!(ad.ad), json!(ad.roas()), json!(percent(ad.link_clicks, ad.impressions)), json!(ad.per_chat()),
                json!(ad.format), json!(ad.setup), json!(ad.video_views_3s.and_then(|views| percent(views, ad.impressions))), json!(ad.video_thruplays.zip(ad.video_views_3s).and_then(|(done, views)| percent(done, views))), json!(ad.spend_idr),
            ]).collect();
            out.sections.push(Section::new("Iklan yang dinilai", Table::new(&[("Iklan", Unit::Text), ("ROAS menurut Meta", Unit::Decimal), ("CTR link", Unit::Percent), ("Biaya per chat", Unit::Idr), ("Format", Unit::Text), ("Setup", Unit::Text), ("Hook rate", Unit::Percent), ("Hold rate", Unit::Percent), ("Belanja", Unit::Idr)], rows))
                .chart(match valued {
                    true => ChartSpec::ranking("ROAS menurut Meta, CTR link, dan biaya per chat", "Iklan mana yang paling layak diteruskan?", &[1, 2, 3]),
                    false => ChartSpec::ranking("Biaya per chat dan CTR link", "Iklan mana yang paling mahal per chat?", &[3, 2]),
                })
                .note(format!("Iklan dinilai setelah belanjanya {SPENT} kali sasaran biaya per booking, atau setelah {} tayangan. Iklan dengan biaya per chat sedikitnya {} kali median disarankan untuk diganti. ROAS menurut Meta hanya membandingkan iklan satu sama lain.", say(json!(SEEN), Unit::Count), say(json!(DEAR), Unit::Count))));
            let proof = match best.roas().filter(|_| valued) {
                Some(roas) => Some(format!("ROAS menurut Meta {}", say(json!(roas), Unit::Decimal))),
                None => best.per_chat().map(|cost| format!("biaya per chat {}", say(json!(cost), Unit::Idr))),
            };
            if let Some(proof) = proof {
                out.findings.push(format!("“{}” unggul di antara iklan yang dinilai, dengan {proof}.", best.ad));
            }
            let middle = median(judged.iter().filter_map(|ad| ad.per_chat()).collect());
            let dear = judged.iter().filter_map(|ad| Some((ad, ad.per_chat()?))).filter(|(_, cost)| middle.is_some_and(|middle| *cost >= DEAR * middle)).max_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((ad, cost)) = dear {
                out.findings.push(format!("“{}” paling mahal, {} per chat, sedikitnya {} kali median.", ad.ad, say(json!(cost), Unit::Idr), say(json!(DEAR), Unit::Count)));
                out.recommendations.push(format!("Siapkan ide pengganti untuk “{}”. Biarkan iklan itu berjalan sampai penggantinya siap dinilai.", ad.ad));
            }
        } else {
            out.missing.push(Missing { title: "Iklan yang dinilai".into(), reason: "Belum ada iklan dengan belanja atau tayangan yang cukup.".into() });
        }
        if let Some(best) = feed.offers.iter().filter(|offer| offer.spend_idr > 0).max_by(|a, b| ratio(a.booking_revenue_idr, a.spend_idr).unwrap_or(0.0).total_cmp(&ratio(b.booking_revenue_idr, b.spend_idr).unwrap_or(0.0))) {
            out.sections.push(Section::new("ROAS riil per penawaran", Table::new(&[("Penawaran", Unit::Text), ("ROAS riil", Unit::Decimal), ("Booking dari chat", Unit::Percent), ("Booking", Unit::Count), ("Chat", Unit::Count), ("Belanja", Unit::Idr), ("Revenue booking", Unit::Idr)],
                feed.offers.iter().map(|offer| vec![json!(offer.offer), json!(ratio(offer.booking_revenue_idr, offer.spend_idr)), json!(percent(offer.bookings, offer.chats)), json!(offer.bookings), json!(offer.chats), json!(offer.spend_idr), json!(offer.booking_revenue_idr)]).collect()))
                .chart(ChartSpec::ranking("ROAS riil dan bagian chat yang menjadi booking", "Penawaran mana yang layak dilanjutkan?", &[1, 2]))
                .note("Booking dari chat WhatsApp yang pesan pertamanya menyebut penawaran itu, dibagi belanja iklan penawaran yang sama. Chat tanpa nama penawaran tidak ikut."));
            out.findings.push(format!("Penawaran “{}” punya ROAS riil tertinggi, {}.", best.offer, say(json!(ratio(best.booking_revenue_idr, best.spend_idr)), Unit::Decimal)));
            out.recommendations.push(format!("Utamakan “{}” saat membagi anggaran berikutnya, selama kamarnya masih tersedia.", best.offer));
        } else {
            out.missing.push(Missing { title: "ROAS riil per penawaran".into(), reason: "Chat belum dapat dihubungkan dengan penawaran di iklannya.".into() });
        }
        let groups: [(&str, &str, &str, fn(&Ad) -> Option<&str>); 3] = [
            ("format", "Format", "Format mana yang paling menarik klik?", |ad| Some(&ad.format)), ("setup", "Setup", "Setup mana yang paling menarik klik?", |ad| Some(&ad.setup)),
            ("subjek", "Subjek", "Gambar tentang apa yang paling menarik klik?", |ad| ad.subject.as_deref()),
        ];
        for (name, column, purpose, of) in groups {
            let mut found = BTreeMap::<&str, Vec<&Ad>>::new();
            for ad in &judged {
                if let Some(group) = of(ad) {
                    found.entry(group).or_default().push(ad);
                }
            }
            let mut rows: Vec<_> = found.into_iter().filter(|(_, ads)| ads.len() >= PATTERN).map(|(group, ads)| {
                let sum = |of: fn(&Ad) -> u64| ads.iter().map(|ad| of(ad)).sum::<u64>();
                (group, percent(sum(|ad| ad.link_clicks), sum(|ad| ad.impressions)), ratio(sum(|ad| ad.spend_idr), sum(|ad| ad.chats)).map(f64::round), ads.len())
            }).collect();
            rows.sort_by(|a, b| b.1.unwrap_or(0.0).total_cmp(&a.1.unwrap_or(0.0)));
            if !rows.is_empty() {
                out.sections.push(Section::new(&format!("Pola per {name}"), Table::new(&[(column, Unit::Text), ("CTR link", Unit::Percent), ("Biaya per chat", Unit::Idr), ("Iklan dinilai", Unit::Count)],
                    rows.iter().map(|(group, ctr, chat, count)| vec![json!(group), json!(ctr), json!(chat), json!(count)]).collect()))
                    .chart(ChartSpec::ranking(&format!("CTR link dan biaya per chat menurut {name}"), purpose, &[1, 2]))
                    .note(format!("Hanya {name} dengan sedikitnya {PATTERN} iklan yang sudah dinilai. Angkanya dari total {name} itu, bukan rata-rata iklan.")));
            }
        }
        if !waiting.is_empty() {
            out.recommendations.push("Biarkan iklan yang datanya belum cukup berjalan dulu sebelum dinilai atau dihentikan.".into());
        }
        if blended.is_none() {
            out.missing.push(Missing { title: "ROAS blended".into(), reason: "Perlu revenue semua booking direct dan semua belanja iklan pada periode yang sama.".into() });
        }
        if out.findings.is_empty() {
            out.findings.push("Belum ada iklan atau penawaran yang cukup datanya untuk dinilai.".into());
        }
        if out.recommendations.is_empty() {
            out.recommendations.push("Pertahankan pembagian anggaran sampai hasilnya cukup jelas.".into());
        }
        if value.is_none() {
            out.missing.push(Missing { title: "ROAS menurut Meta".into(), reason: "Belum semua iklan punya nilai konversi di Meta, jadi iklan dibandingkan dengan biaya per chat.".into() });
        }
        if judged.iter().any(|ad| ad.subject.is_none()) {
            out.missing.push(Missing { title: "Pola visual".into(), reason: "Belum semua gambar dan video iklan diberi tanda subjeknya, jadi polanya belum lengkap.".into() });
        }
        out.origins.push(Origin { name: self.source.clone(), agent: "Meta Ads".into(), time: None, status: if judged.is_empty() || blended.is_none() { PARTIAL } else { COMPLETE }.into(), scope: "Angka per iklan dan per penawaran, tanpa nama atau nomor pengirim chat".into() });
        out.settle();
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ad(name: &str, spend: u64, seen: u64, value: u64) -> Value {
        json!({"ad": name, "format": "Reel", "setup": "Chat · luas", "subject": null, "spend_idr": spend, "impressions": seen, "link_clicks": 10, "chats": 2, "conversion_value_idr": value, "video_views_3s": 100, "video_thruplays": 40})
    }

    fn creative(feed: Value) -> Result<Creative> {
        Ok(Creative { source: "uji".into(), feed: parse(&feed.to_string())? })
    }

    #[test]
    fn a_new_ad_is_not_judged_by_its_early_luck() {
        let feed = json!({"target_cost_per_booking_idr": 500, "ads": [ad("Baru", 100, 4999, 9000), ad("Tayang", 100, 5000, 300), ad("Belanja", 1000, 1000, 2000)], "offers": [], "blended": null});
        let out = creative(feed).unwrap().document("2027-01-01".parse().unwrap());
        out.validate().unwrap();
        let value = |label: &str| out.kpis.iter().find(|kpi| kpi.label == label).unwrap().value.clone();
        assert_eq!([value("Iklan yang dinilai"), value("Belum cukup data"), value("ROAS blended")], [json!(2), json!(1), Value::Null]);
        assert!(out.findings[0].starts_with("“Tayang”"), "ROAS 3 mengalahkan 2, dan “Baru” belum dinilai: {:?}", out.findings);
        assert_eq!(out.sources, [Source::Ads], "tanpa penawaran dan blended, hanya data iklan yang dipakai");
        assert!(out.sections.iter().all(|section| section.title != "Pola per format"), "dua iklan belum menjadi pola");
    }

    #[test]
    fn without_reported_bookings_ads_are_compared_by_cost_per_chat() {
        let one = |name: &str, spend: u64| { let mut row = ad(name, spend, 9000, 0); row["conversion_value_idr"] = Value::Null; row };
        let feed = json!({"target_cost_per_booking_idr": null, "ads": [one("Mahal", 800), one("Sedang", 300), one("Murah", 200)], "offers": [], "blended": null});
        let out = creative(feed).unwrap().document("2027-01-01".parse().unwrap());
        out.validate().unwrap();
        assert!(out.findings[0].starts_with("“Murah” unggul") && out.findings[0].contains("biaya per chat"), "{:?}", out.findings);
        assert!(out.recommendations[0].contains("“Mahal”"), "{:?}", out.recommendations);
        assert!(out.missing.iter().any(|gap| gap.title == "ROAS menurut Meta"));
    }

    #[test]
    fn the_three_return_figures_stay_apart_and_record_their_sources() {
        let out = Creative::fixture().unwrap().document("2027-01-01".parse().unwrap());
        out.validate().unwrap();
        assert_eq!(out.sources, [Source::Ads, Source::Whatsapp, Source::Vhp]);
        let labels: Vec<_> = out.kpis[..2].iter().map(|kpi| kpi.label.as_str()).collect();
        assert_eq!(labels, ["ROAS blended", "ROAS menurut Meta"]);
        let less = json!({"target_cost_per_booking_idr": null, "ads": [ad("A", 100, 5000, 1)], "offers": [], "blended": {"direct_revenue_idr": 10, "paid_spend_idr": 99}});
        assert!(creative(less).is_err(), "semua belanja tidak boleh lebih kecil daripada belanja Meta");
        let offer = json!({"target_cost_per_booking_idr": null, "ads": [], "offers": [{"offer": "X", "spend_idr": 1, "chats": 2, "bookings": 3, "booking_revenue_idr": 1}], "blended": null});
        assert!(creative(offer).is_err());
    }
}
