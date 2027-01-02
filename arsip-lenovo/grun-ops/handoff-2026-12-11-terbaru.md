# GRÜN AI Office — Serah terima Lenovo

**Tanggal:** 11 Desember 2026 (WITA)  
**Penerima:** Laptop 2 · Lenovo · Operations & Performance  
**Pemilik integrasi bersama:** Laptop 1 · Asus · Sales & Marketing  
**Status:** Commit dua ruang di `rust-core` adalah `a1f1f5560cb2243ecbed91976290192ed867f229`, menurut laporan verifikasi Asus. Dua ruang dan pembacaan laporan sudah diuji di Asus. Pembaruan serta uji langsung di Lenovo masih tertunda.

## 1. Pembagian kerja

| Lingkungan | Ruang | Perangkat | Fokus |
|---|---|---|---|
| GRÜN Resort by Glen Situmorang | Sales & Marketing | Asus | Menjaga baseline bersama dan melanjutkan pilot Sales |
| GRÜN Resort by Glen Situmorang | Operations & Performance | Lenovo | Menyiapkan ruang kerja, menguji pemisahan akses, dan menjalankan satu alur Operations dengan data sintetis |

Kedua laptop memakai [repositori GRÜN AI Office](https://github.com/geestg/grun-ai-office) dengan `rust-core` sebagai branch integrasi saat ini. Di Hermes, satu profil menyediakan pintu masuk chat untuk tiap ruang. Koordinator dapat mendelegasikan pekerjaan melalui Rust jika integrasinya tersedia dan lulus uji. Eksekusi, riwayat chat, memori, kredensial, dan jadwal disimpan sesuai profil lokal. Clone Git membawa kode dan konfigurasi contoh yang sudah di-commit.

Alamat `http://127.0.0.1:9120` yang terlihat di Opera GX adalah gateway lokal Asus. Launcher Lenovo memakai port lokal **9121** dengan **Operations & Performance** sebagai profil awal. Setiap laptop menjalankan satu gateway lokal yang mendaftarkan kedua profil dengan direktori state dan token masing-masing.

## 2. Status yang dapat dijadikan acuan

| Hal | Status terakhir | Bukti dan batasnya |
|---|---|---|
| GitHub `rust-core` | Commit dua ruang `a1f1f5560cb2243ecbed91976290192ed867f229` | Asus melaporkan SHA lokal dan remote cocok, working tree bersih, dan [PR #1](https://github.com/geestg/grun-ai-office/pull/1) masih terbuka menuju main. Verifikasi remote dari Lenovo memakai akses GitHub yang sudah tersedia. |
| Dashboard dan chat | Lulus di Asus, belum diuji di Lenovo | Dua profil tampil dalam satu sidebar. Perpindahan dua arah dan reload mempertahankan judul, komposer, dan riwayat sesuai ruang. Chat lama Sales tetap dapat dibuka. |
| Sales dan Operations | Uji baca lulus di Asus | Sales membaca laporan Drive yang sudah ada melalui MCP dan Rust. Operations membaca fixture sintetis Morning Board. Pada uji tersebut, prompt menyebut nama tool secara eksplisit. Pemilihan tool dari prompt bahasa alami masih perlu diuji. |
| Pemisahan token | Lulus di Asus, belum diuji di Lenovo | Rust menolak penggunaan token silang dengan HTTP 401 pada kedua arah. |
| Regresi | Lulus di Asus | Build, 26 tes proyek, dan 36 tes renderer lulus menurut laporan Asus. Lenovo mencatat hasil uji lokal sendiri. |

Checkout implementasi Asus adalah `/home/glen/src/grun-ai-office`. Screenshot VS Code juga memperlihatkan checkout lain di `/mnt/d/grun-ai-office/grun-ai-office`. Pakai checkout yang benar saat memeriksa status rilis. File lama masih terlihat di checkout Windows. Pembersihan kode lama belum terverifikasi.

## 3. Mulai sekarang di Lenovo

Jalankan dari **WSL Ubuntu di Lenovo**. Pakai checkout yang sudah ada apabila remote-nya benar. Bila belum ada checkout, clone dengan mekanisme akses GitHub yang sudah dimiliki Lenovo. Contoh HTTPS berikut memakai autentikasi Git normal.

```bash
mkdir -p ~/src
git clone --branch rust-core https://github.com/geestg/grun-ai-office.git ~/src/grun-ai-office
cd ~/src/grun-ai-office
```

Dari root checkout, baca aturan repo dan catat keadaan awal.

```bash
cat AGENTS.md
git branch --show-current
git status --short --branch
git rev-parse HEAD
git ls-remote --exit-code origin refs/heads/rust-core
node --version
npm --version
rustc --version
cargo --version
python3 --version
ollama --version
ollama list
```

Jika remote tidak dapat dibaca, pastikan akun atau deploy key Lenovo memang diberi akses ke repositori. Jika working tree berisi perubahan, inventarisasikan perubahan sebelum sinkronisasi. Gunakan WSL untuk baseline. Build Rust native Windows pernah terblokir oleh Application Control menurut catatan pengujian lama.

Dengan working tree bersih pada `rust-core`, jalankan sinkronisasi fast-forward. Bila ada commit unik di sisi Lenovo atau branch divergen, catat selisihnya dan hentikan sinkronisasi sampai arah penggabungan disepakati.

```bash
git fetch origin refs/heads/rust-core:refs/remotes/origin/rust-core &&
git rev-list --left-right --count HEAD...origin/rust-core &&
git merge --ff-only origin/rust-core &&
git rev-parse HEAD origin/rust-core &&
git status --short --branch
```

Untuk baseline, ikuti `AGENTS.md` dan skrip pada commit yang benar-benar ter-checkout. Berikut perintah yang digunakan pada baseline sebelumnya, setelah dependensi terkunci sudah tersedia.

```bash
npm run build
CARGO_NET_OFFLINE=true npm test
bash test/pilot-linkedin-daily.test.sh
```

Pastikan perintah mengarah ke fixture atau mock sebelum menjalankannya. Jika cache Cargo belum lengkap, catat kebutuhan dependensi dan penuhi melalui lockfile sesuai repo sebelum mengulangi tes offline. Tes penjadwal memakai fixture dan tidak perlu memasang tugas Windows.

Siapkan contoh briefing sintetis, kasus kegagalan, dan daftar bukti penerimaan di ruang lokal Operations. Kebutuhan bisnis Operations yang belum ditetapkan dicatat sebagai pertanyaan untuk Glen.

## 4. Profil dan akses Operations & Performance

| Aspek | Konfigurasi awal |
|---|---|
| Nama ruang | Operations & Performance |
| Identitas antarmuka | GRÜN Resort by Glen Situmorang. Gunakan tema GRÜN dan layout Hermes bawaan yang dibagikan melalui repo. |
| Runtime | Profil Hermes lokal di WSL Lenovo dengan home/state tersendiri, konfigurasi sendiri, dan token tersendiri jika diminta integrasi Rust. Gunakan launcher dan versi Hermes yang terdokumentasi pada commit rilis. |
| Titik awal | Pakai kembali direktori state Lenovo apabila sudah ada. Untuk instalasi baru, mulai dengan profil Operations setempat dan buat satu chat smoke test. |
| Cakupan uji | Satu briefing Operations dengan fixture/mocks. Gunakan data sintetis sampai sumber resmi dan aksesnya ditetapkan. |
| Akses awal | Fixture lokal Operations. Koneksi Sales, folder Drive Sales, kunci Windsor, OAuth, serta state dari Asus tetap berada pada profil asal. |
| Konektor | VHP menunggu persetujuan Glen. Meta Ads tetap di tahap akhir Sales. Penjadwal dan konektor pilot Sales tetap dikelola Asus. |

Gunakan versi dan model dari konfigurasi rilis. Asus sebelumnya memakai Ollama lokal dengan basis `qwen3.5:4b`. Nama model yang tampil di komposer belum membuktikan inferensi berhasil. Catat model efektif, kapasitas konteks yang terbaca, hasil satu pesan sederhana, dan durasinya. Jika gagal, catat pesan galat yang sudah disunting beserta sumbernya. Bedakan masalah profil, gateway, autentikasi, Rust, dan Ollama sebelum mengubah konfigurasi bersama.

Simpan `.env`, kredensial, token masuk lokal, log mentah, state Hermes, dan data perusahaan di luar Git. Gunakan konfigurasi contoh dengan placeholder. Direktori uji sementara Asus tidak menjadi ketergantungan launcher Lenovo.

## 5. Pembaruan dua ruang di Lenovo

1. Fast-forward checkout Lenovo sesuai bagian 3 dan pastikan target sudah tercakup dengan `git merge-base --is-ancestor a1f1f5560cb2243ecbed91976290192ed867f229 HEAD`. Catat SHA aktual. Jika remote berisi commit yang lebih baru, gunakan commit target ini sebagai acuan hasil uji. [README integrasi Hermes](https://github.com/geestg/grun-ai-office/blob/a1f1f5560cb2243ecbed91976290192ed867f229/README.md#integrasi-hermes-webapp-wip)
2. Di checkout Hermes yang dipatok README, terapkan kembali patch branding dan build ulang Webapp. Perbarui plugin bukti laporan Sales sesuai README. Gunakan direktori state Lenovo yang sudah ada.
3. Hentikan gateway ruang lama sesuai README. Tetapkan `HERMES_CHECKOUT` dan `GRUN_HERMES_STATE` ke lokasi yang sudah dipakai di Lenovo, lalu jalankan launcher dari root repo.

```bash
bash hermes/launch.sh "$HERMES_CHECKOUT" "$GRUN_HERMES_STATE" lenovo
```

4. Buka URL lokal yang dicetak launcher. Pada port **9121**, pastikan **Operations & Performance** menjadi ruang awal serta **Sales & Marketing** tampil di sidebar yang sama. Berpindah ke Sales lalu kembali ke Operations, buat chat uji, dan reload. Uji menggunakan Ollama lokal serta fixture.
5. Periksa bahwa riwayat yang ada tetap berada di ruang asal. Catat SHA, port, hasil perpindahan, dan bukti pembatasan token. Status Lenovo baru dinyatakan lulus setelah langkah ini.

## 6. Uji penerimaan ruang Lenovo

Gunakan fixture Morning Board Operations yang tersedia di repo. Catat judul dan prioritas yang tertulis di fixture sebelum mengirim prompt. Mulai dengan permintaan bahasa alami tanpa menyebut nama tool:

> Apa prioritas operasional yang tercatat di Morning Board ruang ini? Sebutkan sumbernya dan apakah datanya sintetis.

| Uji | Bukti lulus |
|---|---|
| Identitas dan routing | Profil Operations aktif. Judul dan komposer menunjuk Operations. Pesan diproses pada profil Operations dan hasil tampil di chat itu. |
| Ringkasan berbasis sumber | Jawaban menyebut prioritas yang cocok dengan fixture, menyebut sumber, dan menandai datanya sintetis. Catat tool call yang dipilih serta durasi respons. |
| Pembatasan akses | Profil Operations dapat membaca fixture sendiri. Permintaan memakai identitas Operations ke sumber uji milik Sales ditolak oleh backend. Gunakan fixture Sales atau endpoint uji yang aman. |
| Pemisahan state | Chat Sales tampil di grup Sales dan chat Operations tampil di grup Operations. Pergantian ruang dan reload mempertahankan routing dan riwayat masing-masing. |
| Delegasi jika tersedia | Jika briefing memakai pekerja khusus, log atau jejak tugas membuktikan Koordinator menyerahkan pekerjaan ke handler yang tepat. Catat nama handler dan hasilnya. Jika uji hanya memakai satu agen dengan tool, catat sesuai yang dijalankan. |
| Reproduksi | SHA Lenovo dan remote cocok, perintah launch tercatat, dan hasil dapat diulang dari clone dengan konfigurasi lokal baru. |

## 7. Cara kerja dalam satu GitHub

Asus menyelesaikan dan menerbitkan perubahan bersama untuk tema, routing profil, dan launcher. Lenovo fokus pada profil Operations, fixture, dan tes ruang dari baseline yang sama. Untuk perubahan kode Lenovo, ikuti `AGENTS.md`. Jika perlu perubahan terpisah, koordinasikan branch atau PR yang menargetkan `rust-core`. Hindari pengerjaan bersamaan pada file tema, gateway, atau autentikasi tanpa menyepakati pemilik perubahan.

Sebelum commit, tinjau diff, jalankan tes yang relevan, dan pastikan hanya kode, template aman, dokumentasi, atau fixture sintetis yang tercakup. **`main` dan deploy tetap mengikuti proses persetujuan repo.** Gunakan SHA WIP yang telah diverifikasi Asus untuk setup bersama. Status siap pakai untuk Operations baru dicatat setelah uji di Lenovo.

## 8. Posisi Sales yang perlu diketahui Lenovo

- Google Drive perusahaan dan Windsor LinkedIn sudah diuji dalam pilot Sales. Untuk 1–3 Desember 2026, hasil Windsor perusahaan cocok dengan 18 nilai harian pilot. Zona waktu Followers masih belum terverifikasi.
- Daily Revenue Report memakai tanggal posting WITA dengan cutoff 24.00 WITA berdasarkan konfirmasi Glen. Rekonsiliasi aktual Desember masih parsial. Dry run November terakhir punya satu tanggal dengan dua sumber sebanding, dengan selisih pembulatan USD 0. SerpApi belum dijalankan karena cakupan dry run belum memenuhi kriteria.
- Jalur browser Hermes → tool baca Rust → Drive sudah lulus pada Asus. Jejak sebelumnya menunjukkan panggilan tool langsung oleh Koordinator. Delegasi kepada agen Reporting Desk terpisah dan pemilihan tool tanpa penyebutan eksplisit masih perlu dibuktikan.

## 9. Laporan balik pertama dari Lenovo

```text
Branch dan SHA Lenovo:
SHA aktual origin/rust-core:
Build dan tes baseline:
SHA WIP Hermes yang diuji:
Profil aktif dan alamat gateway lokal tanpa token:
Hasil pesan sederhana dan uji briefing:
Bukti pembatasan akses serta pemisahan state:
File yang berubah, jika ada:
Blokir atau keputusan yang dibutuhkan dari Asus/Glen:
```

Lengkapi hasil aktivasi dan uji penerimaan dari Lenovo pada SHA yang digunakan. Bila akses GitHub terblokir, catat galat yang sudah disunting.
