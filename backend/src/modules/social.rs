//! Analitik organik Social Media. LinkedIn, Instagram, dan kanal lain adalah kanal di dalam satu fungsi. Metrik dua
//! platform tidak pernah dijumlahkan, karena tiap platform mendefinisikan tayangan dan interaksinya sendiri.

use crate::{
    briefing::day,
    consent::Source,
    reports::{COMPLETE, ChartSpec, Document, Kind, Kpi, Missing, Origin, PARTIAL, Section, Table, Unit, shown},
    sales_scope::DateRange,
};
use anyhow::{Context, Result, ensure};
use chrono::{DateTime, Days, NaiveDate, Utc};
use grun_ai_office::{linkedin, linkedin_report::PAGES};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// Kanal organik beserta alasan bila akunnya belum dapat dibaca, menurut pemeriksaan Windsor 31 Desember 2026.
pub(super) const PLATFORMS: [(&str, &str, &str); 5] = [
    ("linkedin", "LinkedIn", "Sumber LinkedIn belum terhubung."),
    ("instagram", "Instagram", "Akun Instagram yang terhubung di Windsor.ai bukan akun merek GRÜN Resorts atau Stilt Studios, jadi tidak dipakai."),
    ("facebook", "Facebook", "Halaman Facebook merek belum dipilih di Windsor.ai."),
    ("pinterest", "Pinterest", "Akun Pinterest merek belum dipilih di Windsor.ai."),
    ("tiktok", "TikTok", "Akun TikTok merek belum dipilih di Windsor.ai."),
];
/// Tujuh brand di Brief AI Office, sesudah halaman LinkedIn GRÜN Resorts yang mewakili ketiga properti. Brand tanpa akun
/// terhubung tetap dapat dipilih, supaya kekosongannya terlihat dan tidak diisi angka brand lain.
pub(super) const BRANDS: [(&str, &str); 8] = [
    ("grun-resorts", "GRÜN Resorts"), ("grun-uluwatu", "GRÜN Uluwatu"), ("grun-canggu", "GRÜN Canggu"), ("grun-ubud", "GRÜN Ubud"),
    ("grun-retreat", "GRÜN Retreat"), ("bukit-restaurant", "Bukit Restaurant"), ("stilt-studios", "Stilt Studios"), ("family-village", "Family Village"),
];
const POSTS: usize = 10;
/// Skor konten menurut Brief AI Office (M5): interaksi berbobot dibagi median 90 hari untuk akun dan format yang sama.
const SCORE_DAYS: u64 = 90;
/// Konten dinilai setelah tujuh hari. Sebelum itu angkanya masih bergerak.
const MATURE: u64 = 7;
/// Median dari sedikit konten berubah oleh satu konten saja.
const PEERS: usize = 5;

fn grade(score: f64) -> &'static str {
    match score {
        score if score >= 2.0 => "Strong",
        score if score >= 1.3 => "Good",
        score if score >= 1.0 => "OK",
        score if score >= 0.8 => "Below",
        _ => "Weak",
    }
}

fn median(mut values: Vec<u64>) -> Option<f64> {
    values.sort_unstable();
    let half = values.len() / 2;
    let upper = *values.get(half)?;
    Some(if values.len().is_multiple_of(2) { (values[half - 1] + upper) as f64 / 2.0 } else { upper as f64 })
}

/// Metrik yang dapat memimpin analisis. Yang dipilih menjadi angka utama dan grafik utamanya.
pub(super) const METRICS: [(&str, &str); 5] = [("tayangan", "Tayangan"), ("reach", "Reach"), ("interaksi", "Interaksi"), ("engagement-rate", "Engagement rate"), ("followers", "Followers baru")];

pub(super) fn brand(slug: &str) -> &'static str {
    BRANDS.iter().find(|known| known.0 == slug).map_or("", |known| known.1)
}

pub(super) fn platform(slug: &str) -> &'static str {
    PLATFORMS.iter().find(|known| known.0 == slug).map_or("", |known| known.1)
}

/// Satu tanggal. `None` berarti sumber tidak memberi nilai.
#[derive(Clone, Copy, Default)]
struct Daily {
    impressions: Option<u64>,
    reach: Option<u64>,
    engagements: Option<u64>,
    follows: Option<u64>,
}

impl Daily {
    /// Interaksi dibagi tayangan pada tanggal yang sama. Tanpa tayangan tidak ada rasio, dan itu bukan nol.
    fn rate(&self) -> Option<f64> {
        percent(self.engagements, self.impressions)
    }
}

struct Post {
    date: NaiveDate,
    kind: String,
    impressions: Option<u64>,
    reach: Option<u64>,
    engagements: Option<u64>,
    clicks: Option<u64>,
    likes: Option<u64>,
    comments: Option<u64>,
    shares: Option<u64>,
    saves: Option<u64>,
    /// Klik menuju situs. Hanya Pinterest.
    outbound: Option<u64>,
}

impl Post {
    /// Bobot setiap platform berbeda, jadi hasilnya hanya dibandingkan di dalam satu akun. `None` bila salah satu sinyalnya
    /// tidak dikirim: bobot yang hilang akan terbaca sebagai konten yang buruk.
    fn weighted(&self, platform: &str) -> Option<u64> {
        // Di Pinterest klik menuju situs paling dekat dengan booking, dan suka serta komentar jarang dipakai.
        if platform == "pinterest" {
            return Some(self.clicks? + 3 * self.saves? + 4 * self.outbound?);
        }
        let base = self.likes? + 2 * self.comments? + 3 * self.shares?;
        match platform {
            "linkedin" => Some(base + 2 * self.clicks?),
            "instagram" | "facebook" | "tiktok" => Some(base + 3 * self.saves?),
            _ => None,
        }
    }
}

/// Satu akun merek di satu platform.
struct Channel {
    platform: &'static str,
    brand: &'static str,
    days: BTreeMap<NaiveDate, Daily>,
    followers: Option<u64>,
    posts: Vec<Post>,
}

pub(super) struct Feed {
    channels: Vec<Channel>,
    synthetic: bool,
    source: String,
    retrieved: Option<DateTime<Utc>>,
}

fn percent(part: Option<u64>, whole: Option<u64>) -> Option<f64> {
    part.zip(whole.filter(|whole| *whole > 0)).map(|(part, whole)| part as f64 / whole as f64 * 100.0)
}

fn before(range: DateRange) -> DateRange {
    let length = Days::new(range.dates().count() as u64);
    DateRange { start: range.start - length, end: range.end - length }
}

impl Channel {
    fn name(&self) -> String {
        format!("{} · {}", platform(self.platform), brand(self.brand))
    }

    /// Jumlah periode, hanya bila setiap tanggalnya punya nilai.
    fn total(&self, range: DateRange, of: fn(&Daily) -> Option<u64>) -> Option<u64> {
        range.dates().map(|date| self.days.get(&date).and_then(of)).sum()
    }

    fn on(&self, date: NaiveDate, of: fn(&Daily) -> Option<u64>) -> Option<u64> {
        self.days.get(&date).and_then(of)
    }

    /// Konten yang sudah matang dalam 90 hari sampai `end`, beserta interaksi berbobotnya.
    fn judged(&self, end: NaiveDate) -> Vec<(&Post, u64)> {
        let first = end - Days::new(SCORE_DAYS - 1);
        self.posts.iter().filter(|post| (first..=end - Days::new(MATURE)).contains(&post.date)).filter_map(|post| Some((post, post.weighted(self.platform)?))).collect()
    }

    /// Median interaksi berbobot dan jumlah konten per format, hanya format yang cukup sering terbit.
    fn formats(&self, end: NaiveDate) -> BTreeMap<String, (f64, usize)> {
        let mut found = BTreeMap::<String, Vec<u64>>::new();
        for (post, weight) in self.judged(end) {
            found.entry(post.kind.clone()).or_default().push(weight);
        }
        found.into_iter().filter(|(_, values)| values.len() >= PEERS).filter_map(|(kind, values)| {
            let count = values.len();
            Some((kind, (median(values)?, count)))
        }).collect()
    }
}

impl Feed {
    /// Fixture sintetis multi-platform. Tanggal terakhirnya mengikuti akhir periode yang diminta.
    pub(super) fn fixture(end: NaiveDate) -> Result<Self> {
        #[derive(Deserialize)]
        struct Fixture {
            source: String,
            channels: Vec<Series>,
        }
        #[derive(Deserialize)]
        struct Series {
            platform: String,
            brand: String,
            impressions: Vec<Option<u64>>,
            reach: Vec<Option<u64>>,
            engagements: Vec<Option<u64>>,
            follows: Vec<Option<u64>>,
            followers: u64,
            posts: Vec<Sample>,
        }
        #[derive(Deserialize)]
        struct Sample {
            days_ago: u64,
            kind: String,
            impressions: u64,
            reach: u64,
            engagements: u64,
            clicks: u64,
            likes: u64,
            comments: u64,
            shares: u64,
            saves: Option<u64>,
            #[serde(default)]
            outbound: Option<u64>,
        }
        let fixture: Fixture = serde_json::from_str(include_str!("../../fixtures/social-media.json"))?;
        ensure!(fixture.source == "Fixture sintetis", "Fixture Social Media harus berlabel sintetis.");
        let channels = fixture.channels.into_iter().map(|series| {
            let first = end - Days::new(series.impressions.len() as u64 - 1);
            Ok(Channel {
                platform: PLATFORMS.iter().find(|known| known.0 == series.platform).context("Platform fixture tidak dikenal.")?.0,
                brand: BRANDS.iter().find(|known| known.0 == series.brand).context("Merek fixture tidak dikenal.")?.0,
                days: series.impressions.iter().enumerate().map(|(at, impressions)| (first + Days::new(at as u64), Daily {
                    impressions: *impressions, reach: series.reach[at], engagements: series.engagements[at], follows: series.follows[at],
                })).collect(),
                followers: Some(series.followers),
                posts: series.posts.into_iter().map(|post| Post {
                    date: end - Days::new(post.days_ago), kind: post.kind, impressions: Some(post.impressions), reach: Some(post.reach),
                    engagements: Some(post.engagements), clicks: Some(post.clicks), likes: Some(post.likes), comments: Some(post.comments), shares: Some(post.shares), saves: post.saves, outbound: post.outbound,
                }).collect(),
            })
        }).collect::<Result<_>>()?;
        Ok(Self { channels, synthetic: true, source: fixture.source, retrieved: None })
    }

    /// LinkedIn Organic kedua merek untuk periode ini dan periode sebelumnya. Pertumbuhan followers terbit sehari
    /// lebih lambat, jadi diminta terpisah supaya hari terakhir metrik lain tidak ikut hilang.
    pub(super) fn windsor(range: DateRange) -> Result<Self> {
        let ids = PAGES.map(|page| page.0).join(",");
        let start = before(range).start;
        let read = |start, fields| linkedin::rows(&ids, start, range.end, fields);
        let (daily, follows, followers, posts) = std::thread::scope(|scope| {
            let daily = scope.spawn(|| read(start, "date,account_id,account_name,account_analytics_impression_count,account_analytics_unique_impressions_count,account_analytics_total_engagements"));
            let follows = scope.spawn(|| read(start, "date,account_id,followers_gain_organic"));
            let followers = scope.spawn(|| read(range.end, "account_id,organization_follower_count"));
            // Konten 90 hari sekaligus: pembanding skornya median konten lama, bukan hanya konten periode ini.
            let posts = scope.spawn(|| read(range.end - Days::new(SCORE_DAYS - 1), "account_id,share_id,share_created_time,share_post_type,share_impression_count,share_unique_impressions_count,share_total_engagements,share_clicks_count,share_like_count,share_comment_count,share_count"));
            (daily.join(), follows.join(), followers.join(), posts.join())
        });
        let gone = |_| anyhow::anyhow!("Pembacaan LinkedIn terhenti.");
        let daily = daily.map_err(gone)??;
        // Bagian tambahan yang gagal dibaca menjadi kosong; angka utamanya tetap tampil.
        let extra = |found: std::thread::Result<Result<Vec<Value>>>, name: &str| {
            found.map_err(gone).and_then(|found| found).unwrap_or_else(|error| {
                eprintln!("LinkedIn {name}: {error}");
                Vec::new()
            })
        };
        let (follows, followers, posts) = (extra(follows, "followers baru"), extra(followers, "followers"), extra(posts, "konten"));
        let id = |row: &Value| row["account_id"].as_str().map_or_else(|| row["account_id"].to_string(), str::to_owned);
        let date = |value: &Value| value.as_str().and_then(|text| text.get(..10)?.parse::<NaiveDate>().ok());
        let channels = PAGES.iter().map(|(account, name, slug)| {
            let mine = |rows: &[Value]| rows.iter().filter(|row| id(row) == *account).cloned().collect::<Vec<_>>();
            let mut days = BTreeMap::<NaiveDate, Daily>::new();
            for row in mine(&daily) {
                let plain = |text: &str| text.trim().to_lowercase().replace('ü', "u");
                ensure!(row["account_name"].as_str().is_some_and(|found| plain(found) == plain(name)), "Nama akun LinkedIn tidak cocok dengan {name}.");
                let day = days.entry(date(&row["date"]).context("Tanggal LinkedIn tidak terbaca.")?).or_default();
                ensure!(day.impressions.is_none(), "Tanggal LinkedIn {name} ganda.");
                day.impressions = linkedin::count(&row["account_analytics_impression_count"])?;
                day.reach = linkedin::count(&row["account_analytics_unique_impressions_count"])?;
                day.engagements = linkedin::count(&row["account_analytics_total_engagements"])?;
            }
            for row in mine(&follows) {
                let Some(date) = date(&row["date"]) else { continue };
                // Hanya yang organik (M4). Koreksi negatif dari LinkedIn bukan followers baru, jadi tanggalnya dibiarkan kosong.
                days.entry(date).or_default().follows = linkedin::count(&row["followers_gain_organic"]).ok().flatten();
            }
            let mut seen = std::collections::BTreeSet::new();
            let posts = mine(&posts).into_iter().filter(|row| row["share_id"].as_str().is_some_and(|id| seen.insert(id.to_owned()))).filter_map(|row| {
                let count = |key: &str| linkedin::count(&row[key]).ok().flatten();
                Some(Post {
                    date: date(&row["share_created_time"]).filter(|date| *date <= range.end)?,
                    kind: row["share_post_type"].as_str().unwrap_or("post").replace('_', " ").to_lowercase(),
                    impressions: count("share_impression_count"), reach: count("share_unique_impressions_count"),
                    engagements: count("share_total_engagements"), clicks: count("share_clicks_count"),
                    // LinkedIn dapat mengirim jumlah suka negatif setelah suka dari iklan ditarik. Nilai itu dianggap kosong.
                    likes: count("share_like_count"), comments: count("share_comment_count"), shares: count("share_count"), saves: None, outbound: None,
                })
            }).collect();
            let followers = mine(&followers).iter().filter_map(|row| linkedin::count(&row["organization_follower_count"]).ok().flatten()).max();
            Ok(Channel { platform: "linkedin", brand: slug, days, followers, posts })
        }).collect::<Result<Vec<_>>>()?;
        ensure!(channels.iter().any(|channel| !channel.days.is_empty()), "Windsor tidak mengembalikan baris LinkedIn untuk periode ini.");
        Ok(Self { channels, synthetic: false, source: "LinkedIn Organic via Windsor.ai".into(), retrieved: Some(Utc::now()) })
    }

    /// `Err` berisi alasan bila kanal yang dipilih belum punya data.
    pub(super) fn document(&self, on: Option<&str>, of: Option<&str>, metric: &str, range: DateRange) -> Result<Document, String> {
        let mut chosen: Vec<_> = self.channels.iter().filter(|channel| on.is_none_or(|slug| channel.platform == slug) && of.is_none_or(|slug| channel.brand == slug)).collect();
        if chosen.is_empty() {
            let reason = on.and_then(|slug| PLATFORMS.iter().find(|known| known.0 == slug)).filter(|known| !self.channels.iter().any(|channel| channel.platform == known.0)).map(|known| known.2);
            let read = self.channels.iter().filter(|channel| on.is_none_or(|slug| channel.platform == slug)).map(|channel| channel.name()).collect::<Vec<_>>().join(", ");
            return Err(reason.map_or_else(|| format!("Akun {} belum terhubung{}. Yang terbaca: {read}.", of.map_or("brand ini", brand), on.map_or_else(String::new, |slug| format!(" di {}", platform(slug)))), str::to_owned));
        }
        // Urutan tetap: kanal menurut daftarnya, lalu GRÜN Resorts sebelum Stilt Studios seperti di Morning Board.
        chosen.sort_by_key(|channel| (PLATFORMS.iter().position(|known| known.0 == channel.platform), channel.brand));
        let mut platforms: Vec<&str> = Vec::new();
        let mut brands: Vec<&str> = Vec::new();
        for channel in &chosen {
            if !platforms.contains(&channel.platform) { platforms.push(channel.platform); }
            if !brands.contains(&brand(channel.brand)) { brands.push(brand(channel.brand)); }
        }
        let mut out = Document::new(Kind::SocialMedia, brands.join(" dan "), "tanggal UTC", range.start, range.end);
        out.synthetic = self.synthetic;
        out.sources = vec![Source::Linkedin];
        let last = before(range);
        let change = |now: Option<u64>, base: Option<u64>| now.zip(base.filter(|base| *base > 0)).map(|(now, base)| (now as f64 / base as f64 - 1.0) * 100.0);
        let say = |value: Value, unit: Unit| shown(&value, unit).unwrap_or_default();
        let length = range.dates().count();

        let mut changes = Vec::new();
        let mut rates = Vec::new();
        let rows: Vec<_> = chosen.iter().map(|channel| {
            let totals = |of: fn(&Daily) -> Option<u64>| (channel.total(range, of), channel.total(last, of));
            let ((views, views_before), (acts, acts_before)) = (totals(|day| day.impressions), totals(|day| day.engagements));
            let reach = channel.total(range, |day| day.reach).map(|total| total as f64 / length as f64);
            // Total dibagi total (M2). Rata-rata rasio harian memberi hari yang sepi bobot yang sama dengan hari yang ramai.
            let (moved, share, share_before) = (change(views, views_before), percent(acts, views), percent(acts_before, views_before));
            let known = range.dates().filter(|date| channel.on(*date, |day| day.impressions).is_some()).count();
            if known < length {
                out.missing.push(Missing { title: format!("Tayangan {}", channel.name()), reason: format!("{} dari {length} hari tidak punya nilai di sumber.", length - known) });
            }
            if let (Some(views), None) = (views, moved) {
                out.findings.push(format!("{}: {} tayangan, tanpa pembanding.", channel.name(), say(json!(views), Unit::Count)));
            }
            rates.extend(share.map(|share| (share, share_before, channel.name())));
            changes.extend(moved.map(|moved| (moved, channel.name())));
            let label = if platforms.len() > 1 { channel.name() } else { brand(channel.brand).to_owned() };
            let (name, unit, value) = match metric {
                "reach" => ("Reach per hari", Unit::Decimal, json!(reach)),
                "interaksi" => ("Interaksi", Unit::Count, json!(acts)),
                "engagement-rate" => ("Engagement rate", Unit::Percent, json!(share)),
                "followers" => ("Followers", Unit::Count, json!(channel.followers)),
                _ => ("Tayangan", Unit::Count, json!(views)),
            };
            out.kpis.push(Kpi { label: format!("{name} {label}"), unit, value });
            if platforms.len() == 1 {
                out.kpis.push(if metric == "engagement-rate" {
                    Kpi { label: format!("Interaksi {label}"), unit: Unit::Count, value: json!(acts) }
                } else {
                    Kpi { label: format!("Engagement rate {label}"), unit: Unit::Percent, value: json!(share) }
                });
            }
            vec![json!(channel.name()), json!(views), json!(views_before), json!(moved), json!(reach), json!(acts), json!(change(acts, acts_before)), json!(share), json!(share_before), json!(channel.followers)]
        }).collect();
        let measures: Vec<_> = [3, 6].into_iter().filter(|at| rows.iter().any(|row| row[*at].is_number())).collect();
        let summary = Section::new("Ringkasan per kanal", Table::new(&[
            ("Kanal dan brand", Unit::Text), ("Tayangan", Unit::Count), ("Periode sebelumnya", Unit::Count), ("Perubahan tayangan", Unit::Change), ("Reach per hari", Unit::Decimal),
            ("Interaksi", Unit::Count), ("Perubahan interaksi", Unit::Change), ("Engagement rate", Unit::Percent), ("Engagement rate sebelumnya", Unit::Percent), ("Followers", Unit::Count),
        ], rows)).note("Interaksi berarti klik, reaksi, komentar, dan pembagian ulang. Engagement rate membagi seluruh interaksi periode ini dengan seluruh tayangannya. Angka antarplatform tidak dijumlahkan karena definisinya berbeda.");
        let summary = if measures.is_empty() { summary } else {
            summary.chart(ChartSpec::diverging("Perubahan terhadap periode sebelumnya", "Kanal mana yang naik atau turun?", &measures, "Periode sebelumnya"))
        };

        // Rincian per hari dan per konten tampil begitu satu platform menjadi pokok bahasannya.
        for slug in &platforms {
            let mine: Vec<_> = chosen.iter().filter(|channel| channel.platform == *slug).collect();
            let daily = |title: &str, chart: &str, purpose: &str, note: Option<&str>, unit: Unit, of: fn(&Daily) -> Value| {
                let on = |channel: &Channel, date: NaiveDate| channel.days.get(&date).map_or(Value::Null, of);
                let known = range.dates().filter(|date| mine.iter().any(|channel| !on(channel, *date).is_null())).count();
                let mut columns = vec![("Tanggal UTC", Unit::Text)];
                columns.extend(mine.iter().map(|channel| (brand(channel.brand), unit)));
                let rows = range.dates().map(|date| std::iter::once(json!(date.to_string())).chain(mine.iter().map(|channel| on(channel, date))).collect()).collect();
                let title = if platforms.len() > 1 { format!("{title}, {}", platform(slug)) } else { title.into() };
                let section = Section::new(&title, Table::new(&columns, rows)).chart(ChartSpec::line(chart, purpose, &(1..=mine.len()).collect::<Vec<_>>()));
                (known > 1).then(|| match note { Some(note) => section.note(note), None => section })
            };
            // Beberapa platform hanya memuat metrik yang dipilih; satu platform memuat semuanya.
            let alone = platforms.len() == 1;
            let first = out.sections.len();
            if alone || metric == "tayangan" { out.sections.extend(daily("Tren tayangan", "Tayangan organik per hari", "Hari mana yang tayangannya naik atau turun?", None, Unit::Count, |day| json!(day.impressions))); }
            if alone || metric == "reach" { out.sections.extend(daily("Reach", "Akun unik yang dijangkau per hari", "Berapa orang berbeda yang melihat setiap hari?", Some("Reach dihitung unik per hari. Satu orang bisa muncul di beberapa hari, jadi angkanya tidak dijumlahkan."), Unit::Count, |day| json!(day.reach))); }
            if alone || metric == "interaksi" { out.sections.extend(daily("Engagement", "Interaksi per hari", "Hari mana yang paling banyak ditanggapi?", None, Unit::Count, |day| json!(day.engagements))); }
            if alone || metric == "engagement-rate" { out.sections.extend(daily("Engagement rate", "Engagement rate per hari", "Hari mana yang paling ditanggapi dibanding jumlah tayangannya?", Some("Interaksi dibagi tayangan pada tanggal yang sama. Pada hari dengan sedikit tayangan, satu interaksi sudah menggeser rasionya jauh."), Unit::Percent, |day| json!(day.rate()))); }
            if alone || metric == "followers" { out.sections.extend(daily("Pertumbuhan followers", "Followers baru per hari", "Apakah pengikut bertambah merata?", None, Unit::Count, |day| json!(day.follows))); }
            if !alone { continue }
            let title = match metric { "reach" => "Reach", "interaksi" => "Engagement", "engagement-rate" => "Engagement rate", "followers" => "Pertumbuhan followers", _ => "Tren tayangan" };
            out.sections[first..].sort_by_key(|section| section.title != title);
            if range.dates().any(|date| mine.iter().any(|channel| channel.on(date, |day| day.follows).is_none())) {
                out.missing.push(Missing { title: "Followers baru".into(), reason: "Sumber menerbitkan followers baru lebih lambat daripada tayangan, jadi tanggal terakhir bisa kosong.".into() });
            }
            let mut posts: Vec<_> = mine.iter().flat_map(|channel| channel.posts.iter().map(|post| (channel.brand, post))).filter(|(_, post)| (range.start..=range.end).contains(&post.date)).collect();
            posts.sort_by_key(|(_, post)| std::cmp::Reverse(post.impressions));
            let mut names = BTreeMap::<String, usize>::new();
            let rows: Vec<_> = posts.iter().take(POSTS).map(|(slug, post)| {
                let mut name = format!("{}, {}", crate::briefing::short_day(post.date, range.end), post.kind);
                if mine.len() > 1 { name += &format!(", {}", brand(slug)); }
                let times = names.entry(name.clone()).or_default();
                *times += 1;
                if *times > 1 { name += &format!(" ({times})"); }
                vec![json!(name), json!(post.impressions), json!(post.reach), json!(post.engagements), json!(percent(post.engagements, post.impressions)), json!(post.clicks)]
            }).collect();
            if let Some(best) = rows.first().filter(|row| row[1].is_number()) {
                out.findings.push(format!("Konten dengan tayangan tertinggi: {}, {} tayangan.", best[0].as_str().unwrap_or_default(), say(best[1].clone(), Unit::Count)));
                let section = Section::new("Performa konten", Table::new(&[("Konten", Unit::Text), ("Tayangan", Unit::Count), ("Reach", Unit::Count), ("Interaksi", Unit::Count), ("Engagement rate", Unit::Percent), ("Klik", Unit::Count)], rows))
                    .chart(ChartSpec::ranking("Konten yang terbit pada periode ini", "Konten mana yang paling banyak dilihat dan ditanggapi?", &[1, 3]));
                out.sections.push(section.note(format!("{} dari {} konten yang terbit pada periode ini, menurut tayangan sejak terbit.", posts.len().min(POSTS), posts.len())));
            } else {
                out.missing.push(Missing { title: "Performa konten".into(), reason: "Tidak ada konten yang tercatat terbit pada periode ini.".into() });
            }
        }
        if let [only] = platforms[..] {
            score(&mut out, &chosen, only, range.end);
        }
        // Satu platform dibuka oleh trennya; beberapa platform oleh perbandingannya.
        let at = if platforms.len() == 1 || metric != "tayangan" { out.sections.len().min(1) } else { 0 };
        out.sections.insert(at, summary);
        if on.is_none() {
            let absent: Vec<_> = PLATFORMS.iter().filter(|known| !self.channels.iter().any(|channel| channel.platform == known.0)).collect();
            out.missing.extend(absent.iter().map(|(_, name, reason)| Missing { title: (*name).into(), reason: (*reason).into() }));
            out.sections.push(Section::new("Status setiap kanal", Table::new(&[("Kanal", Unit::Text), ("Status", Unit::Text), ("Keterangan", Unit::Text)],
                PLATFORMS.iter().map(|(slug, name, reason)| {
                    let read: Vec<_> = self.channels.iter().filter(|channel| channel.platform == *slug).map(|channel| brand(channel.brand)).collect();
                    if read.is_empty() { vec![json!(name), json!("belum tersedia"), json!(reason)] } else { vec![json!(name), json!("terbaca"), json!(read.join(" dan "))] }
                }).collect())));
        }

        // Temuan menyebut perbandingan yang tidak terbaca dari angka utamanya.
        rates.sort_by(|a, b| b.0.total_cmp(&a.0));
        // Interaksi tiap platform didefinisikan berbeda, jadi rasionya hanya dibandingkan di dalam satu platform.
        if let ([(share, earlier, name), rest @ ..], 1) = (rates.as_slice(), platforms.len()) {
            let lead = if rest.is_empty() { "Engagement rate" } else { "Engagement rate tertinggi," };
            let earlier = earlier.map_or_else(String::new, |earlier| format!(", periode sebelumnya {}", say(json!(earlier), Unit::Percent)));
            out.findings.insert(0, format!("{lead} {name}: {}{earlier}.", say(json!(share), Unit::Percent)));
        }
        if let Some((moved, name)) = changes.iter().max_by(|a, b| a.0.abs().total_cmp(&b.0.abs())) {
            out.findings.insert(0, format!("Perubahan tayangan terbesar: {name}, {} terhadap periode sebelumnya.", say(json!(moved), Unit::Change)));
        }
        changes.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, name) in changes.iter().filter(|(moved, _)| moved.round() < 0.0) {
            out.recommendations.push(format!("Tayangan {name} turun. Bandingkan jumlah dan jenis konten yang terbit pada kedua periode sebelum mengubah jadwal."));
        }
        // Skor per format sudah menyebut formatnya, jadi saran umumnya tidak perlu diulang.
        if !out.recommendations.iter().any(|text| text.starts_with("Coba lebih banyak")) {
            out.recommendations.push("Ulangi format konten yang paling banyak ditanggapi, lalu bandingkan hasilnya pada periode berikutnya. Sumber tidak mencatat penyebab naik turunnya tayangan.".into());
        }
        if out.findings.is_empty() {
            out.findings.push("Tayangan periode ini belum lengkap, jadi totalnya tidak dihitung.".into());
        }
        out.origins.push(Origin {
            name: self.source.clone(),
            agent: "Social Media".into(),
            time: self.retrieved.map(|at| { let at = at.with_timezone(&crate::sales_production::WITA); format!("diambil {} {} WITA", day(at.date_naive()), at.format("%H:%M")) }),
            status: if chosen.iter().all(|channel| channel.total(range, |day| day.impressions).is_some()) { COMPLETE } else { PARTIAL }.into(),
            scope: format!("Performa organik {}", platforms.iter().map(|slug| platform(slug)).collect::<Vec<_>>().join(" dan ")),
        });
        out.settle();
        Ok(out)
    }
}

/// Skor dan format konten satu platform. Skor membandingkan konten dengan kebiasaan akunnya sendiri, jadi dua brand boleh
/// berada di satu grafik walau jumlah pengikutnya berbeda.
fn score(out: &mut Document, chosen: &[&Channel], platform: &str, end: NaiveDate) {
    let several = chosen.iter().filter(|channel| channel.platform == platform).count() > 1;
    let mut posts = Vec::new();
    let mut formats = Vec::new();
    for channel in chosen.iter().filter(|channel| channel.platform == platform) {
        let usual = channel.formats(end);
        for (kind, (usual, count)) in &usual {
            formats.push((if several { format!("{kind}, {}", brand(channel.brand)) } else { kind.clone() }, *usual, *count));
        }
        posts.extend(channel.judged(end).into_iter().filter_map(|(post, weight)| {
            let (usual, _) = usual.get(&post.kind).filter(|(usual, _)| *usual > 0.0)?;
            // Dibulatkan lebih dulu, supaya grade selalu cocok dengan skor yang tertulis.
            Some(((weight as f64 / usual * 10.0).round() / 10.0, weight, channel.brand, post))
        }));
    }
    if posts.is_empty() {
        out.missing.push(Missing { title: "Skor konten".into(), reason: format!("Skor memerlukan sedikitnya {PEERS} konten berformat sama yang sudah berumur {MATURE} hari, beserta suka, komentar, dan pembagian ulangnya.") });
        return;
    }
    posts.sort_by(|a, b| b.0.total_cmp(&a.0).then(b.3.date.cmp(&a.3.date)));
    let total = posts.len();
    let good = posts.iter().filter(|post| matches!(grade(post.0), "Strong" | "Good")).count();
    let mut names = BTreeMap::<String, usize>::new();
    let rows: Vec<_> = posts.iter().take(POSTS).map(|(score, weight, slug, post)| {
        let mut name = format!("{}, {}", crate::briefing::short_day(post.date, end), post.kind);
        if several { name += &format!(", {}", brand(slug)); }
        let times = names.entry(name.clone()).or_default();
        *times += 1;
        if *times > 1 { name += &format!(" ({times})"); }
        vec![json!(name), json!((score - 1.0) * 100.0), json!(score), json!(grade(*score)), json!(weight), json!(post.impressions)]
    }).collect();
    let best = (rows[0][0].as_str().unwrap_or_default().to_owned(), posts[0].0);
    out.sections.push(Section::new("Skor konten", Table::new(&[("Konten", Unit::Text), ("Terhadap biasanya", Unit::Change), ("Skor", Unit::Decimal), ("Grade", Unit::Text), ("Interaksi berbobot", Unit::Count), ("Tayangan", Unit::Count)], rows))
        .chart(ChartSpec::diverging("Interaksi berbobot terhadap kebiasaan akunnya, 90 hari", "Konten mana yang jauh lebih baik dari biasanya?", &[1], "Biasanya").ordered())
        .note(format!("{good} dari {total} konten dalam {SCORE_DAYS} hari terakhir bernilai Good atau Strong. Skor = interaksi berbobot dibagi median konten berformat sama di akun yang sama. Konten di bawah {MATURE} hari belum dinilai.")));
    out.findings.push(format!("Konten terbaik dalam {SCORE_DAYS} hari: {}, {} kali biasanya. {good} dari {total} konten bernilai Good atau Strong.", best.0, shown(&json!(best.1), Unit::Decimal).unwrap_or_default()));
    if formats.len() > 1 {
        formats.sort_by(|a, b| b.1.total_cmp(&a.1));
        let rows = formats.iter().map(|(name, usual, count)| vec![json!(name), json!(usual), json!(count)]).collect();
        out.sections.push(Section::new("Format konten", Table::new(&[("Format", Unit::Text), ("Median interaksi berbobot", Unit::Decimal), ("Konten", Unit::Count)], rows))
            .chart(ChartSpec::ranking("Median interaksi berbobot per format", "Format apa yang biasanya paling ditanggapi?", &[1]))
            .note(format!("Hanya format dengan sedikitnya {PEERS} konten dalam {SCORE_DAYS} hari. Bobotnya: suka 1, komentar 2, pembagian ulang 3, {}.", if platform == "linkedin" { "klik 2" } else { "simpan 3" })));
        if !several {
            out.recommendations.push( format!("Coba lebih banyak konten berformat {}, yang mediannya tertinggi dalam {SCORE_DAYS} hari, lalu bandingkan skornya. Sumber tidak mencatat penyebab naik turunnya tayangan.", formats[0].0));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn range(days: u64) -> DateRange {
        let end: NaiveDate = "2026-12-30".parse().unwrap();
        DateRange { start: end - Days::new(days - 1), end }
    }

    #[test]
    fn platforms_stay_apart_and_brands_stay_distinguishable() {
        let feed = Feed::fixture(range(7).end).unwrap();
        let all = feed.document(None, None, "tayangan", range(30)).unwrap();
        all.validate().unwrap();
        let public = all.public();
        let names: Vec<_> = public["sections"][0]["rows"].as_array().unwrap().iter().map(|row| row[0].as_str().unwrap().to_owned()).collect();
        assert_eq!(names, ["LinkedIn · GRÜN Resorts", "LinkedIn · Stilt Studios", "Instagram · GRÜN Resorts"]);
        assert!(public["sections"][0]["total"].is_null(), "metrik lintas platform tidak dijumlahkan");
        assert!(all.missing.iter().any(|gap| gap.title == "Pinterest"));
        let one = feed.document(Some("linkedin"), Some("stilt-studios"), "tayangan", range(30)).unwrap();
        one.validate().unwrap();
        assert_eq!(one.property, "Stilt Studios");
        let titles: Vec<_> = one.public()["sections"].as_array().unwrap().iter().map(|section| section["title"].as_str().unwrap().to_owned()).collect();
        assert_eq!(titles, ["Tren tayangan", "Ringkasan per kanal", "Reach", "Engagement", "Engagement rate", "Pertumbuhan followers", "Performa konten", "Skor konten", "Format konten"]);
        assert!(!one.missing.iter().any(|gap| gap.title == "Pinterest"), "kanal lain tidak membuat LinkedIn parsial");
    }

    #[test]
    fn a_post_is_scored_against_its_own_account_and_format() {
        let end = range(7).end;
        let post = |days_ago: u64, kind: &str, likes, clicks| Post { date: end - Days::new(days_ago), kind: kind.into(), impressions: Some(100), reach: Some(50), engagements: Some(10), clicks, likes, comments: Some(1), shares: Some(1), saves: None, outbound: None };
        // Bobot = suka + 2 + 3 + 2×klik. Lima gambar: 10, 10, 10, 20, 7 dengan median 10.
        let mut posts: Vec<_> = [5, 5, 5, 15, 2].into_iter().enumerate().map(|(at, likes)| post(10 + at as u64, "gambar", Some(likes), Some(0))).collect();
        posts.extend([post(3, "gambar", Some(500), Some(0)), post(120, "gambar", Some(500), Some(0)), post(20, "gambar", Some(500), None), post(20, "video", Some(500), Some(0))]);
        let channel = Channel { platform: "linkedin", brand: "grun-resorts", days: BTreeMap::new(), followers: None, posts };
        assert_eq!(channel.formats(end), BTreeMap::from([("gambar".into(), (10.0, 5))]), "yang muda, lama, tanpa klik, dan jarang tidak ikut median");
        let mut out = Document::new(Kind::SocialMedia, "GRÜN Resorts", "tanggal UTC", end, end);
        score(&mut out, &[&channel], "linkedin", end);
        let rows = out.public()["sections"][0]["rows"].clone();
        assert_eq!(rows.as_array().unwrap().len(), 5);
        assert_eq!((rows[0][1].as_str(), rows[0][2].as_str(), rows[0][3].as_str()), (Some("+100%"), Some("2"), Some("Strong")));
        assert_eq!((rows[4][1].as_str(), rows[4][2].as_str(), rows[4][3].as_str()), (Some("−30%"), Some("0,7"), Some("Weak")));
        assert_eq!([2.0, 1.3, 1.0, 0.8, 0.79].map(grade), ["Strong", "Good", "OK", "Below", "Weak"]);
        let few = Channel { platform: "linkedin", brand: "grun-resorts", days: BTreeMap::new(), followers: None, posts: channel.posts.into_iter().take(4).collect() };
        let mut out = Document::new(Kind::SocialMedia, "GRÜN Resorts", "tanggal UTC", end, end);
        score(&mut out, &[&few], "linkedin", end);
        assert!(out.sections.is_empty() && out.missing[0].title == "Skor konten");
    }

    #[test]
    fn pinterest_weighs_visits_to_the_site_and_needs_every_signal() {
        let pin = |outbound| Post { date: range(7).end, kind: "pin".into(), impressions: None, reach: None, engagements: None, clicks: Some(10), likes: None, comments: None, shares: None, saves: Some(4), outbound };
        assert_eq!([pin(Some(3)).weighted("pinterest"), pin(None).weighted("pinterest"), pin(Some(3)).weighted("instagram")], [Some(34), None, None]);
    }

    #[test]
    fn a_missing_day_withholds_the_total() {
        let mut feed = Feed::fixture(range(7).end).unwrap();
        feed.channels.truncate(1);
        feed.channels[0].days.remove(&range(7).start);
        let found = feed.document(None, None, "tayangan", range(7)).unwrap();
        found.validate().unwrap();
        assert!(found.kpis[0].value.is_null());
        assert_eq!(found.status, PARTIAL);
    }

    #[test]
    fn the_engagement_rate_leads_when_chosen_and_stays_empty_without_impressions() {
        let mut feed = Feed::fixture(range(7).end).unwrap();
        let (first, second) = (range(7).start, range(7).start + Days::new(1));
        let days = &mut feed.channels[0].days;
        days.insert(first, Daily { impressions: Some(0), engagements: Some(0), ..days[&first] });
        days.insert(second, Daily { impressions: Some(200), engagements: Some(5), ..days[&second] });
        let found = feed.document(Some("linkedin"), Some("grun-resorts"), "engagement-rate", range(7)).unwrap();
        found.validate().unwrap();
        assert_eq!(found.sections[0].title, "Engagement rate");
        let series = &found.public()["sections"][0]["chart"]["measures"][0]["series"][0];
        assert_eq!((&series["values"][0], &series["values"][1]), (&Value::Null, &json!(2.5)), "tanpa tayangan tidak ada rasio: {series}");
        assert_eq!(found.kpis.iter().map(|kpi| kpi.label.as_str()).collect::<Vec<_>>(), ["Engagement rate GRÜN Resorts", "Interaksi GRÜN Resorts"]);
        // Beberapa platform: hanya metrik yang dipilih, satu grafik per platform.
        let both = feed.document(None, None, "engagement-rate", range(7)).unwrap();
        both.validate().unwrap();
        let charts: Vec<_> = both.sections.iter().map(|section| section.title.as_str()).filter(|title| title.starts_with("Engagement rate")).collect();
        assert_eq!(charts, ["Engagement rate, LinkedIn", "Engagement rate, Instagram"]);
    }

    #[test]
    fn the_period_rate_divides_totals_instead_of_averaging_days() {
        let mut feed = Feed::fixture(range(7).end).unwrap();
        feed.channels.truncate(2);
        let set = |channel: &mut Channel, range: DateRange, first: (u64, u64), rest: (u64, u64)| for date in range.dates() {
            let (views, acts) = if date == range.start { first } else { rest };
            channel.days.insert(date, Daily { impressions: Some(views), engagements: Some(acts), ..Daily::default() });
        };
        // Satu hari sepi dengan 50%, enam hari ramai dengan 1%. Rata-rata hariannya 8%, yang benar 110 ÷ 6.100.
        set(&mut feed.channels[0], range(7), (100, 50), (1000, 10));
        set(&mut feed.channels[0], before(range(7)), (1000, 20), (1000, 20));
        set(&mut feed.channels[1], range(7), (100, 1), (100, 1));
        set(&mut feed.channels[1], before(range(7)), (0, 0), (0, 0));
        let found = feed.document(Some("linkedin"), None, "engagement-rate", range(7)).unwrap();
        found.validate().unwrap();
        let rate = found.kpis[0].value.as_f64().unwrap();
        assert!((rate - 110.0 / 6100.0 * 100.0).abs() < 1e-9, "{rate}");
        let public = found.public();
        let summary = public["sections"].as_array().unwrap().iter().find(|section| section["title"] == "Ringkasan per kanal").unwrap();
        let before: Vec<_> = summary["rows"].as_array().unwrap().iter().map(|row| row[8].clone()).collect();
        assert_eq!(before, [json!("2%"), Value::Null], "periode tanpa tayangan tidak punya pembanding");
        assert!(found.findings.iter().any(|line| line == "Engagement rate tertinggi, LinkedIn · GRÜN Resorts: 1,8%, periode sebelumnya 2%."), "{:?}", found.findings);
    }

    #[test]
    fn an_unconnected_channel_explains_itself() {
        let feed = Feed::fixture(range(7).end).unwrap();
        assert!(feed.document(Some("pinterest"), None, "tayangan", range(7)).err().unwrap().contains("Pinterest"));
        assert!(feed.document(Some("instagram"), Some("stilt-studios"), "tayangan", range(7)).is_err());
        // Ketujuh brand di Brief dapat dipilih. Yang belum punya akun menyebut dirinya, bukan angka brand lain.
        for (slug, name) in BRANDS.into_iter().filter(|known| !feed.channels.iter().any(|channel| channel.brand == known.0)) {
            let reason = feed.document(Some("linkedin"), Some(slug), "tayangan", range(7)).err().unwrap();
            assert_eq!(reason, format!("Akun {name} belum terhubung di LinkedIn. Yang terbaca: LinkedIn · GRÜN Resorts, LinkedIn · Stilt Studios."));
        }
        assert!(PAGES.iter().all(|page| brand(page.2) == page.1), "nama brand sama dengan halaman LinkedIn-nya");
    }
}
