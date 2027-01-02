//! Kode masuk per orang. Opsional: tanpa `GRUN_PEOPLE` kantor memakai satu PIN bersama seperti sebelumnya. Setelah ada
//! daftar orang, PIN bersama hanya dapat membaca, keputusan rekomendasi memerlukan kode manager atau administrator, dan
//! setiap pembukaan laporan dicatat beserta namanya. Jejak itu hanya dapat dibaca administrator. Berkasnya dibuat `scripts/orang.py` dan hanya boleh dibaca pemiliknya.

use crate::sales_production::WITA;
use anyhow::{Context, Result, ensure};
use chrono::{DateTime, FixedOffset, SecondsFormat};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::HashSet,
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    sync::Mutex,
};
use subtle::{Choice, ConstantTimeEq};

const CODE: usize = 8;
const NAME: usize = 40;
/// Baris jejak akses terbaru yang ditampilkan di percakapan. Selengkapnya ada di berkasnya.
const TRAIL: usize = 20;

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Role {
    Administrator,
    Manager,
    Pembaca,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Person {
    #[serde(rename = "nama")]
    pub(crate) name: String,
    #[serde(rename = "peran")]
    pub(crate) role: Role,
    #[serde(rename = "kode")]
    code: String,
}

/// Yang membawa kode yang benar.
pub(crate) enum Visitor<'a> {
    Shared,
    Known(&'a Person),
}

impl Visitor<'_> {
    fn name(&self) -> &str {
        match self {
            Self::Shared => "PIN kantor",
            Self::Known(person) => &person.name,
        }
    }

    fn role(&self) -> Role {
        match self {
            Self::Shared => Role::Pembaca,
            Self::Known(person) => person.role,
        }
    }

    /// Nama yang boleh mencatat keputusan rekomendasi.
    pub(crate) fn manager(&self) -> Option<&str> {
        matches!(self.role(), Role::Administrator | Role::Manager).then(|| self.name())
    }

    /// Jejak akses menyebut nama orang, jadi hanya administrator yang membacanya.
    pub(crate) fn administrator(&self) -> bool {
        self.role() == Role::Administrator
    }
}

pub struct People {
    list: Vec<Person>,
    folder: PathBuf,
    writing: Mutex<()>,
}

fn private(path: &Path) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        ensure!(fs::metadata(path)?.permissions().mode() & 0o077 == 0, "Berkas GRUN_PEOPLE harus bermode 0600.");
    }
    let _ = path;
    Ok(())
}

impl People {
    pub(crate) fn load(path: &Path, tasks: &Path) -> Result<Self> {
        private(path)?;
        Self::parse(&fs::read_to_string(path)?, tasks).context("Berkas GRUN_PEOPLE tidak valid")
    }

    fn parse(text: &str, tasks: &Path) -> Result<Self> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct File {
            orang: Vec<Person>,
        }
        // Pesan serde mengutip isi berkas, jadi tidak diteruskan: di dalamnya ada kode.
        let list = serde_json::from_str::<File>(text).map_err(|_| anyhow::anyhow!("isinya bukan daftar orang"))?.orang;
        ensure!(!list.is_empty(), "daftarnya kosong");
        let (mut names, mut codes) = (HashSet::new(), HashSet::new());
        for person in &list {
            ensure!(
                (1..=NAME).contains(&person.name.chars().count()) && person.name.trim() == person.name && person.name.chars().all(|c| c.is_alphanumeric() || " .'-".contains(c)),
                "ada nama yang tidak sah"
            );
            ensure!(names.insert(person.name.to_lowercase()), "ada nama yang sama");
            ensure!(person.code.len() == CODE && person.code.bytes().all(|byte| byte.is_ascii_digit()), "setiap kode harus {CODE} angka");
            ensure!(codes.insert(&person.code), "ada kode yang sama");
        }
        Ok(Self { list, folder: tasks.join("akses"), writing: Mutex::default() })
    }

    /// Semua kode dibandingkan, supaya lamanya tidak menunjukkan kode mana yang hampir benar.
    pub(crate) fn find(&self, token: &str) -> Option<&Person> {
        let hits: Vec<Choice> = self.list.iter().map(|person| person.code.as_bytes().ct_eq(token.as_bytes())).collect();
        self.list.iter().zip(hits).find_map(|(person, hit)| bool::from(hit).then_some(person))
    }

    /// Satu baris per pembukaan laporan, unduhan, pertanyaan, dan percobaan masuk. Kode, isi pertanyaan, dan angka tidak dicatat.
    pub(crate) fn record(&self, visitor: Option<&Visitor>, action: &str, target: &str, status: u16) {
        let now = crate::clock::now().with_timezone(&WITA);
        let line = json!({
            "waktu": now.to_rfc3339_opts(SecondsFormat::Secs, false), "siapa": visitor.map(Visitor::name),
            "aksi": action, "sasaran": target, "status": status,
        });
        let _writing = self.writing.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let written = fs::create_dir_all(&self.folder).and_then(|()| {
            let mut options = OpenOptions::new();
            options.create(true).append(true);
            #[cfg(unix)]
            std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
            writeln!(options.open(self.folder.join(format!("{}.jsonl", now.format("%Y-%m"))))?, "{line}")
        });
        // Catatan yang gagal ditulis tidak menahan laporannya, tetapi harus terlihat di log layanan.
        if let Err(error) = written {
            eprintln!("Jejak akses: {error}");
        }
    }

    /// Jejak bulan berjalan, terbaru lebih dulu. Baris yang rusak dihitung, tidak disembunyikan.
    pub(crate) fn trail(&self, now: DateTime<FixedOffset>) -> Result<String> {
        let now = now.with_timezone(&WITA);
        let text = match fs::read_to_string(self.folder.join(format!("{}.jsonl", now.format("%Y-%m")))) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(error) => return Err(error).context("Jejak akses tidak dapat dibuka"),
        };
        let rows: Vec<Option<Value>> = text.lines().map(|line| serde_json::from_str(line).ok()).collect();
        let known: Vec<_> = rows.iter().flatten().collect();
        if known.is_empty() {
            return Ok("Belum ada pembukaan laporan yang tercatat bulan ini.".into());
        }
        let refused = known.iter().filter(|row| row["status"] == 401).count();
        let mut out = format!("### Jejak akses bulan ini\n\n{} catatan, {refused} di antaranya kode yang ditolak.\n\n| Waktu (WITA) | Siapa | Aksi | Sasaran |\n| --- | --- | --- | --- |\n", known.len());
        for row in known.iter().rev().take(TRAIL) {
            let cell = |name: &str| row[name].as_str().filter(|text| !text.is_empty()).unwrap_or("—").replace(['|', '\n'], " ");
            let time = row["waktu"].as_str().and_then(|text| text.parse::<DateTime<FixedOffset>>().ok()).map_or_else(|| "—".into(), |at| at.with_timezone(&WITA).format("%d-%m %H:%M").to_string());
            let who = if row["status"] == 401 { "kode ditolak".into() } else { cell("siapa") };
            out += &format!("| {time} | {who} | {} | {} |\n", cell("aksi"), cell("sasaran"));
        }
        let broken = rows.len() - known.len();
        if broken > 0 {
            out += &format!("\n{broken} baris tidak terbaca.\n");
        }
        Ok(out.trim_end().into())
    }
}

/// “Jejak akses” atau “Siapa yang membuka laporan?”. Pertanyaan lain mengikuti jalur biasa.
pub(crate) fn asks_trail(text: &str) -> bool {
    let text = text.trim().trim_end_matches(['?', '.']).to_lowercase();
    ["jejak akses", "tampilkan jejak akses", "lihat jejak akses", "siapa yang membuka laporan"].contains(&text.as_str())
}

/// Permintaan yang dicatat: aksinya dan bagian alamat yang menyebut sasarannya. Pemuatan berkala tidak ikut.
pub(crate) fn action<'a>(method: &str, path: &'a str) -> Option<(&'static str, &'a str)> {
    let parts: Vec<&str> = path.strip_prefix("/api/")?.split('/').collect();
    let after = |head: &str| path.split_once(head).map_or("", |(_, rest)| rest);
    Some(match (method, parts.as_slice()) {
        ("GET", ["verify"]) => ("masuk", ""),
        ("GET", ["office", "reports", _]) => ("membuka laporan", after("/reports/")),
        ("GET", ["office", "reports", _, _]) => ("mengunduh laporan", after("/reports/")),
        ("GET", ["office", "modules", _]) => ("membuka analisis", after("/modules/")),
        ("GET", ["office", "modules", _, _]) => ("mengunduh analisis", after("/modules/")),
        ("GET", ["office", "briefing", _]) => ("membuka briefing", after("/briefing/")),
        ("POST", ["office", "briefing"]) => ("memeriksa data terbaru", ""),
        ("POST", ["chat"]) => ("bertanya", ""),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn people(text: &str) -> Result<People> {
        People::parse(text, Path::new("/tmp"))
    }

    #[test]
    fn a_code_opens_only_its_own_person_and_only_a_manager_decides() {
        let all = people(r#"{"orang":[{"nama":"Contoh Satu","peran":"manager","kode":"11112222"},{"nama":"Contoh Dua","peran":"pembaca","kode":"33334444"}]}"#).unwrap();
        let as_manager = |code: &str| all.find(code).map(|person| Visitor::Known(person).manager().map(str::to_owned));
        assert_eq!([as_manager("11112222"), as_manager("33334444")], [Some(Some("Contoh Satu".into())), Some(None)]);
        for wrong in ["", "1111", "11112223", "1111222211112222"] {
            assert!(all.find(wrong).is_none(), "{wrong}");
        }
        assert_eq!(Visitor::Shared.manager(), None, "PIN bersama tidak punya nama, jadi tidak dapat memutuskan");
        let chief = people(r#"{"orang":[{"nama":"Contoh Tiga","peran":"administrator","kode":"55556666"}]}"#).unwrap();
        let chief = Visitor::Known(chief.find("55556666").unwrap());
        assert!(chief.administrator() && chief.manager() == Some("Contoh Tiga"));
        assert!(!Visitor::Shared.administrator() && !Visitor::Known(all.find("11112222").unwrap()).administrator());
    }

    #[test]
    fn a_bad_list_is_refused_without_quoting_its_codes() {
        let one = |name: &str, code: &str| format!(r#"{{"nama":"{name}","peran":"pembaca","kode":"{code}"}}"#);
        for bad in [String::new(), one("A", "1234567"), one("A", "1234567x"), one("", "12345678"), one("A|B", "12345678"),
            format!("{},{}", one("A", "12345678"), one("a", "87654321")), format!("{},{}", one("A", "12345678"), one("B", "12345678")), one("A", "12345678").replace("pembaca", "admin")] {
            let error = people(&format!(r#"{{"orang":[{bad}]}}"#)).err().unwrap_or_else(|| panic!("{bad}"));
            assert!(!format!("{error:#}").contains("1234567"), "{error:#}");
        }
    }

    #[test]
    fn opening_and_asking_are_recorded_but_polling_is_not() {
        assert_eq!(action("GET", "/api/office/reports/2027-01-02.1/laporan.pdf"), Some(("mengunduh laporan", "2027-01-02.1/laporan.pdf")));
        assert_eq!(action("GET", "/api/office/modules/b2b-mail"), Some(("membuka analisis", "b2b-mail")));
        assert_eq!(action("POST", "/api/chat"), Some(("bertanya", "")));
        for quiet in ["/api/office/notifications", "/api/office/feed", "/api/office/briefing", "/api/config", "/assets/index.js"] {
            assert_eq!(action("GET", quiet), None, "{quiet}");
        }
    }
}
