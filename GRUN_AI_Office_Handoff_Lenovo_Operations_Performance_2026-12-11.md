# GRÜN AI Office — Serah terima Lenovo

**Tanggal:** 11 Desember 2026 (WITA)  
**Penerima:** Laptop 2 · Lenovo · Operations & Performance  
**Pemilik integrasi bersama:** Laptop 1 · Asus · Sales & Marketing  
**Status:** Rilis WIP tersedia di `rust-core` pada `84b5a8815efd331f1b5a3676ee5810c0aaa47e4d`, menurut laporan verifikasi Asus. Lenovo dapat menjalankan Operations dengan fixture lokal. Uji di Lenovo dan uji chat Sales hingga respons berbasis sumber masih perlu diselesaikan.

## 1. Pembagian kerja

| Lingkungan | Ruang | Perangkat | Fokus |
|---|---|---|---|
| GRÜN Resort by Glen Situmorang | Sales & Marketing | Asus | Menyelesaikan migrasi Hermes, menguji chat sampai jawaban berbasis sumber tampil, dan melanjutkan pilot Sales |
| GRÜN Resort by Glen Situmorang | Operations & Performance | Lenovo | Menyiapkan ruang kerja, menguji pemisahan akses, dan menjalankan satu alur Operations dengan data sintetis |

Kedua laptop memakai [repositori GRÜN AI Office](https://github.com/geestg/grun-ai-office) dengan `rust-core` sebagai branch integrasi saat ini. Di Hermes, satu profil menyediakan pintu masuk chat untuk tiap ruang. Koordinator dapat mendelegasikan pekerjaan melalui Rust jika integrasinya tersedia dan lulus uji. Eksekusi, riwayat chat, memori, kredensial, dan jadwal disimpan sesuai profil lokal. Clone Git membawa kode dan konfigurasi contoh yang sudah di-commit.

Alamat `http://127.0.0.1:9120` yang terlihat di Opera GX adalah gateway lokal Asus. Launcher menyediakan port lokal **9121** untuk Operations & Performance. Lenovo menjalankan gateway sendiri dan mencatat alamat aktual dari launcher.

## 2. Status yang dapat dijadikan acuan

| Hal | Status terakhir | Bukti dan batasnya |
|---|---|---|
| GitHub `rust-core` | WIP dipublikasikan di `84b5a8815efd331f1b5a3676ee5810c0aaa47e4d` | Menurut laporan Asus, HEAD lokal dan SHA aktual GitHub cocok setelah push tanpa force. Working tree Asus bersih dan [PR #1](https://github.com/geestg/grun-ai-office/pull/1) masih terbuka menuju main. |
| Migrasi Hermes | Build bertema GRÜN dan kedua profil tersedia pada commit WIP | Asus melaporkan verifikasi `hermes/launch.sh` dan template Operations pada commit GitHub. Clone bersih, pembuatan kedua profil, dan launcher dengan mock lulus. |
| Dashboard dan chat | Tampilan profil terbukti. Routing chat perlu diuji. | Pada screenshot sebelum rilis, Operations dipilih tetapi placeholder menyebut Sales & Marketing dan pesan uji gagal diproses. Ulangi uji di Lenovo dengan build dari SHA WIP untuk menetapkan statusnya. |
| Sales → Rust → Drive | Uji baca jalur MCP/Rust lulus menurut catatan Asus | Laporan periode 1–3 Desember 2026 terbaca dan menampilkan 461 tayangan organik GRÜN Resorts serta 70 Stilt Studios. Alur utuh dari chat Hermes sampai jawaban tampil belum lulus. Uji sebelumnya mengalami batas konteks Ollama dan timeout. |
| Pemisahan ruang | Pernah diuji di backend, belum diuji di Lenovo | Catatan Asus menyebut fixture Operations memakai token terpisah dan uji akses silang mengembalikan HTTP 401. Ulangi pada runtime yang dijalankan Lenovo. |
| Regresi | Baseline dan migrasi punya catatan uji terpisah | Pada `32cccc9`, build frontend lulus, Rust 22/22 dan Node mock 3/3 lulus, serta simulasi jadwal lulus. Untuk rilis WIP, Asus melaporkan build frontend lulus, 26 tes offline lulus, dan simulasi jadwal LinkedIn lulus. Lenovo masih perlu mencatat hasil uji perangkatnya sendiri. |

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
| Titik awal | Riwayat chat, memori, dan jadwal Operations kosong. Satu chat smoke test boleh dibuat setelah identitas ditetapkan. |
| Cakupan uji | Satu briefing Operations dengan fixture/mocks. Gunakan data sintetis sampai sumber resmi dan aksesnya ditetapkan. |
| Akses awal | Fixture lokal Operations. Koneksi Sales, folder Drive Sales, kunci Windsor, OAuth, serta state dari Asus tetap berada pada profil asal. |
| Konektor | VHP menunggu persetujuan Glen. Meta Ads tetap di tahap akhir Sales. Penjadwal dan konektor pilot Sales tetap dikelola Asus. |

Gunakan versi dan model dari konfigurasi rilis. Asus sebelumnya memakai Ollama lokal dengan basis `qwen3.5:4b`. Nama model yang tampil di komposer belum membuktikan inferensi berhasil. Catat model efektif, kapasitas konteks yang terbaca, hasil satu pesan sederhana, dan durasinya. Jika gagal, catat pesan galat yang sudah disunting beserta sumbernya. Bedakan masalah profil, gateway, autentikasi, Rust, dan Ollama sebelum mengubah konfigurasi bersama.

Simpan `.env`, kredensial, token masuk lokal, log mentah, state Hermes, dan data perusahaan di luar Git. Gunakan konfigurasi contoh dengan placeholder. Direktori uji sementara Asus tidak menjadi ketergantungan launcher Lenovo.

## 5. Aktivasi Operations dari commit WIP

1. Pastikan commit WIP tersedia di checkout Lenovo. Periksa versi dan peluncur pada commit ini sebelum menjalankannya. Jika `rust-core` sudah memiliki commit baru, konfirmasi dengan Asus commit mana yang menjadi acuan pengujian bersama. [README integrasi Hermes](https://github.com/geestg/grun-ai-office/blob/84b5a8815efd331f1b5a3676ee5810c0aaa47e4d/README.md#integrasi-hermes-webapp-wip)
2. Ikuti versi Hermes yang dipatok di README: siapkan checkout upstream, terapkan branding GRÜN, dan build Webapp. Gunakan `hermes/launch.sh` dari repo sesuai instruksi pada README.
3. Buat profil privat **Operations & Performance** dari template repo, siapkan state kosong dan kredensial uji tersendiri sesuai instruksi, lalu jalankan Rust memakai fixture. Gunakan port Operations **9121**. Sales & Marketing di Asus memakai port **9120**.
4. Buka tautan masuk lokal sekali pakai yang diterbitkan launcher di browser Lenovo. Catat alamat gateway tanpa bagian kredensial. Di **Chats → Agents → This device**, pilih **Operations & Performance**. Pastikan profil yang aktif, percakapan baru, dan label komposer sesuai. Ulangi setelah reload.
5. Kirim satu pesan sederhana, kemudian jalankan smoke test fixture pada bagian 6. Catat SHA dan hasil dari Lenovo sebelum menyatakan ruang siap.

## 6. Uji penerimaan ruang Lenovo

Gunakan contoh fixture yang mudah diperiksa. Satu catatan menyebut unit sintetis A siap, dan satu catatan menyebut unit sintetis B perlu pemeriksaan. Catatan unit C sengaja tidak disediakan. Tentukan periode uji dan simpan rujukan fixture untuk tiap item. Prompt awal:

> Buat briefing Operations & Performance untuk periode fixture yang tersedia. Laporkan status unit sintetis A dan B dengan rujukan masing-masing, lalu tulis bahwa informasi unit C belum tersedia. Gunakan hanya sumber dari profil Operations.

| Uji | Bukti lulus |
|---|---|
| Identitas dan routing | Profil Operations aktif. Judul dan komposer menunjuk Operations. Pesan diproses pada profil Operations dan hasil tampil di chat itu. |
| Ringkasan berbasis sumber | Jawaban memuat dua status yang cocok dengan fixture, menyebut periode dan rujukan, serta menandai C sebagai belum tersedia. |
| Pembatasan akses | Profil Operations dapat membaca fixture sendiri. Permintaan memakai identitas Operations ke sumber uji milik Sales ditolak oleh backend. Gunakan fixture Sales atau endpoint uji yang aman. |
| Pemisahan state | Tampilan awal bebas dari chat, memori, dan jadwal Sales. Chat uji Operations tetap berada di profil yang sama setelah reload. |
| Delegasi jika tersedia | Jika briefing memakai pekerja khusus, log atau jejak tugas membuktikan Koordinator menyerahkan pekerjaan ke handler yang tepat. Catat nama handler dan hasilnya. Jika uji hanya memakai satu agen dengan tool, catat sesuai yang dijalankan. |
| Reproduksi | SHA Lenovo dan remote cocok, perintah launch tercatat, dan hasil dapat diulang dari clone dengan konfigurasi lokal baru. |

## 7. Cara kerja dalam satu GitHub

Asus menyelesaikan dan menerbitkan perubahan bersama untuk tema, routing profil, dan launcher. Lenovo fokus pada profil Operations, fixture, dan tes ruang dari baseline yang sama. Untuk perubahan kode Lenovo, ikuti `AGENTS.md`. Jika perlu perubahan terpisah, koordinasikan branch atau PR yang menargetkan `rust-core`. Hindari pengerjaan bersamaan pada file tema, gateway, atau autentikasi tanpa menyepakati pemilik perubahan.

Sebelum commit, tinjau diff, jalankan tes yang relevan, dan pastikan hanya kode, template aman, dokumentasi, atau fixture sintetis yang tercakup. **`main` dan deploy tetap mengikuti proses persetujuan repo.** Gunakan SHA WIP yang telah diverifikasi Asus untuk setup bersama. Status siap pakai untuk Operations baru dicatat setelah uji di Lenovo.

## 8. Posisi Sales yang perlu diketahui Lenovo

- Google Drive perusahaan dan Windsor LinkedIn sudah diuji dalam pilot Sales. Untuk 1–3 Desember 2026, hasil Windsor perusahaan cocok dengan 18 nilai harian pilot. Zona waktu Followers masih belum terverifikasi.
- Daily Revenue Report memakai tanggal posting WITA dengan cutoff 24.00 WITA berdasarkan konfirmasi Glen. Rekonsiliasi aktual Desember masih parsial. Dry run November terakhir punya satu tanggal dengan dua sumber sebanding, dengan selisih pembulatan USD 0. SerpApi belum dijalankan karena cakupan dry run belum memenuhi kriteria.
- Prioritas Asus tetap membuktikan alur **Hermes → Koordinator → Reporting Desk/Rust → jawaban dengan sumber**. Lenovo tidak perlu mengulang audit data Sales atau mengubah jadwalnya untuk menyiapkan Operations.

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
