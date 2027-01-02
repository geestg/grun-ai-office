# Progres GRÜN AI Office — 15 Des 2026

## Operations & Performance (Lenovo)

- **Sinkronisasi dengan main:** `operations-performance` di-merge dengan `origin/main` tanpa rebase dan tanpa konflik, dua kali:
  - setelah PR #2 (a3ca58e): merge commit ff66a80;
  - setelah PR #4 (**f3748be**, `origin/main` sekarang): merge commit **1c0f028**.
- **Cakupan diff PR #3** (`origin/main...operations-performance`): hanya `rooms/operations-performance/` (27 file) dan file progres ini. `backend/src/hermes.rs` dan `test/hermes.test.js` **tidak** ada di diff; keduanya sudah di `main` lewat PR #4 dan identik dengan versi di branch ini.
- **Build Rust:** biner dibangun dari worktree Operations di **1c0f028** (berisi `hermes.rs` dari `main`), bukan lagi dari branch lokal `ops/rust-fixture-path`. Runtime Lenovo: `GRUN_OPS_WORKTREE` dan `GRUN_OPS_FIXTURE_WT` = worktree Operations.
- **Hasil tes di 1c0f028:**
  - `node --test rooms/operations-performance/`: 24/24 lulus.
  - `node rooms/operations-performance/fixtures/build-derived.mjs --check`: sinkron.
  - `cargo test --locked --all-targets`: 36 lulus, 0 gagal (termasuk 9 tes `hermes::tests`).
  - `CARGO_NET_OFFLINE=true npm test`: lulus (Node 5/5).
- **Uji live** lewat jalur webapp (setara browser), SOUL v4j (hash prompt a34e5e87), fixture sintetis saja. Untuk setiap skenario:
  - isi tool `read_room_report` di state.db sama dengan `derived/<skenario>.json`;
  - skor sistem → efektif, pita, cap 6, dan urutan prioritas (bagian 1 dan 2) di jawaban sama dengan field `derived`.

  | Skenario | Isi tool = derived | Skor / pita / prioritas | Hasil |
  |---|---|---|---|
  | SIAP | — (0 tool call) | — | lulus |
  | lengkap | ya | 4 kasus cocok; urutan GH-UL-001, 005, 004, 002 | lulus |
  | kosong | ya | 0 kasus; "0 kasus terbuka (terkonfirmasi)" | lulus |
  | gagal-dibaca | ya | GH-UL-031 5 → 5, unhappy; angka ulasan tidak disajikan | lulus |
  | terlambat | ya | GH-UL-011 9 → 6, unhappy, cap 6; angka historis + waktu terakhir | lulus |
  | insiden-terbuka-tanpa-bukti | ya | 3 kasus cocok; urutan GH-UL-041, 042, 043 | lulus |
  | bertentangan | ya | GH-UL-021 9 → 8, not sure; ketiga konflik "perlu verifikasi" | lulus |

- **PR #3** (`operations-performance` → `main`): **draft**, menunggu review Glen. Aturan skor dan prioritas masih [USULAN] dan belum dikonfirmasi pemilik proses.
- **PR #4** (`ops/rust-fixture-file` → `main`): **sudah di-merge** (f3748be).
- **Status pilot:** lulus fixture, pilot resmi tertunda. Tahap 4 menunggu persetujuan tertulis pemilik proses; belum ada data nyata yang diakses.
- **T2: kartu tool MCP tidak terlihat di WebUI (investigasi baca saja, tanpa perubahan kode atau config):**
  - Hermes yang berjalan: checkout 2e0157dd. `display` tidak diset di home Operations, jadi nilai efektif `display.tool_progress` = **`all`** (bawaan tui_gateway).
  - Uji Morning Board (`derived/lengkap`, hash prompt a34e5e87):
    - state.db mencatat `mcp__grun_reports__read_room_report`, isinya sama dengan fixture;
    - klien WebSocket menerima `tool.start` (+4,6 s) dan `tool.complete` (+4,8 s) untuk tool itu.
  - Server tidak bermasalah. Renderer `apps/desktop` melipat semua alat MCP ke baris "Worked for N s" yang tertutup secara bawaan setelah giliran selesai:
    - `lib/tool-render-class.ts:60-71`: MCP tidak ada di `VISIBLE_WHEN_WORK_FOLDED`;
    - `thread/response-group.tsx:234-235`: lipatan tertutup secara bawaan;
    - `tool/fallback.tsx:1495-1499`: baris tool yang terlipat difilter.
  - `tool_progress` hanya menentukan ada atau tidaknya tool feed (`off` menyembunyikan semuanya), bukan apakah kartu MCP tetap terlihat.
  - Bukti tool tetap diambil dari state.db (dan access log Rust setelah T5).

## Sales Production Uluwatu (Asus) · 23 Des 2026

- Build `ca6361c` aktif di `grun-ai-office.service` pada port `:3101`. Build dan launcher `c3a7da1` dicadangkan sebelum restart.
- Supabase Auth memperbarui pasangan token di profil privat bermode `0600`. Empat respons Koordinator saat dan setelah refresh cocok dengan view pilot untuk GRÜN Uluwatu, 22 Desember 2026 WITA. Proses uji dihentikan sebelum layanan memakai sesi yang sama.
- Setelah restart, metrik dan waktu pemuatan di `:3101` kembali cocok dengan view Supabase. Koordinator menampilkan sumber Supabase dan status “kelengkapan belum terverifikasi”. Aset dashboard dimuat, PIN kosong dan salah ditolak, PIN kantor diterima, dan price check Google Hotels menampilkan tabel.

## Uji briefing Operations di Koordinator Asus · 24 Des 2026

- Enam skenario sintetis diuji lewat chat Koordinator Rust di `:43102`: lengkap, kosong, gagal dibaca, terlambat, bertentangan, dan insiden terbuka tanpa bukti. Ringkasan mempertahankan urutan prioritas dari fixture dan status aturan `[USULAN]`. Data lengkap menunjukkan tiga angka beban harian yang cocok dan tingkat ulasan. Nol terkonfirmasi, sumber ulasan gagal dibaca, sumber terlambat, dan konflik yang perlu verifikasi dapat dibedakan.
- Briefing enam bagian belum lulus. Respons belum memuat rincian skor dan bukti insiden, tabel check-out dan follow-up, rasio kesiapan, empat indikator selain tingkat ulasan, serta bagian celah data dan keputusan. Skenario insiden terbuka belum menampilkan keterangan bukti penutupan yang hilang.
- Uji data resmi menunggu persetujuan baca tertulis per sumber dari pemilik data, termasuk cakupan GRÜN Uluwatu dan periode uji. Sumber yang masih menunggu ialah catatan insiden GOS, PMS mirror, skor check-out, Review Database, Report workbook, Morning Report, jadwal petugas, dan ringkasan WhatsApp anonim. VHP memerlukan persetujuan Operations tersendiri. Izin kolom, penyamaran identitas, dan izin pengiriman ringkasan tersaring ke Luna juga masih menunggu keputusan. Semua aturan bisnis tetap `[USULAN]`. [Matriks sumber](rooms/operations-performance/docs/matriks-sumber.md), [Issue #10](https://github.com/geestg/grun-ai-office/issues/10).

## Uji live Pick Up Report Uluwatu di Koordinator Asus · 24 Des 2026

- Pilot untuk 22 Desember 2026 WITA lulus rekonsiliasi pada `:43101` dengan role `ai_office_uluwatu_reader` dan sesi Supabase terpisah dari layanan `:3101`. `RSV BY WHATSAPP`, `TRAVEL AGENT`, dan `OTA` tampil dengan label VHP asli serta grup Direct, B2B, dan OTA.
- Booking, room nights, dan revenue booked cocok antara jumlah kanal, laporan Koordinator, dan view harian pada pemuatan 24 Desember 2026 pukul 07:57:07 WITA. Status “kelengkapan belum terverifikasi” tampil. Uji fixture juga mencakup label VHP tersebut. Hasil ini dicatat sebelum pemasangan.

## Uji ulang briefing Operations di Koordinator Asus · 24 Des 2026

- Chat Koordinator di `:43102` menampilkan enam bagian lengkap dari fixture turunan. Urutan prioritas, skor dan status insiden, check-out, rasio kesiapan, serta angka dan status lima indikator dicocokkan dengan fixture. Aturan bisnis terlihat sebagai `[USULAN]`.
- Enam skenario lulus. *Lengkap* menampilkan bukti penutupan dan rasio per tanggal. *Kosong* membedakan nol terkonfirmasi dari data kosong. *Gagal dibaca* menampilkan galat sumber dan mengosongkan angka ulasan. *Terlambat* memberi label historis dan menandai rasio dari jadwal lama sebagai perkiraan. *Bertentangan* mencatat tiga konflik dan menyajikan workbook serta Morning Report terpisah. *Insiden terbuka tanpa bukti* mempertahankan status terbuka dan menampilkan alasan skor yang dikecualikan.
- Uji hanya memakai fixture sintetis. Akses data resmi masih menunggu persetujuan tertulis di [Issue #10](https://github.com/geestg/grun-ai-office/issues/10).

## Pemasangan Pick Up Report dan briefing Operations di Asus · 26 Des 2026

- Build `26579ca` lulus rekonsiliasi live pada `:43101` dengan sesi Supabase uji terpisah. Keenam skenario briefing Operations lulus pada biner kandidat. Proses uji dihentikan sebelum pemasangan.
- Build dan launcher `ca6361c` dicadangkan dan diperiksa sebelum restart `grun-ai-office.service`. Build `26579ca` aktif pada `:3101` dengan konfigurasi privat layanan dan sesi Supabase terkelola yang masih valid.
- Satu PIN kantor membuka Koordinator. Untuk GRÜN Uluwatu, 22 Desember 2026 WITA, jumlah kanal dan ketiga metrik Koordinator cocok dengan view harian pada pemuatan 26 Desember 2026 pukul 12:56:47 WITA. Direct dan OTA tampil sesuai view. Pemuatan tersebut tidak memiliki baris B2B. Status “parsial (kelengkapan belum terverifikasi)” tampil.
- Briefing Operations menampilkan enam bagian dengan sumber fixture sintetis dan label `[USULAN]`. Price check Google Hotels untuk inap 26 Desember 2026 menampilkan 27 baris penjual dan hasil yang sama dengan build sebelumnya.

## Perluasan cakupan Sales Production v3 · 26 Des 2026

- Koordinator menyediakan pilihan Uluwatu, Canggu, dan Ubud serta enam periode Asia/Makassar. Uji fixture mencakup batas tengah malam WITA, minggu dan bulan kalender, reservasi dengan beberapa baris kamar, isolasi properti dan tanggal, serta pembeda nol terkonfirmasi dan data yang belum tersedia. Pilihan Canggu dan 7 hari juga diuji melalui browser di `:43102`.
- Regresi live Uluwatu 22 Desember 2026 pada `:43101` memakai sesi terpisah. Direct dan OTA sesuai view Pick Up, tanpa baris B2B. Booking, room nights, dan revenue booked cocok dengan view harian pada pemuatan 26 Desember 2026 pukul 12:56:47 WITA. Status kelengkapan tetap parsial.
- [Daftar cakupan dan kontrak view](contracts/sales-production-scope.md) mencatat persetujuan VHP serta batas role pembaca yang diperlukan sebelum perluasan live. Proses uji dihentikan. Build aktif Asus tetap `26579ca`.

## Pemasangan perluasan Sales Production v3 di Asus · 26 Des 2026

- Paket `46585c2` disusun dari checkout bersih dengan bukti 71 tes Rust dan 44 tes Node lulus. Smoke test `:43101` dengan sesi terpisah memverifikasi pemilih di browser, periode WITA, rekonsiliasi pilot, briefing Operations, dan price check Google Hotels. Proses uji dihentikan sebelum pemasangan.
- Build dan launcher `26579ca` dicadangkan serta diverifikasi. Hanya `grun-ai-office.service` yang direstart. Build `46585c2` aktif di `:3101` dengan sesi Supabase layanan yang tetap valid.
- Delapan permintaan di luar cakupan menampilkan “data belum tersedia” tanpa kueri Supabase, baik pada smoke test maupun layanan. Pick Up Uluwatu 22 Desember 2026 kembali cocok dengan view harian pada pemuatan 26 Desember pukul 12:56:47 WITA. Direct dan OTA tampil, B2B tidak memiliki baris, dan status kelengkapan tampil sebagai parsial.
- Briefing Operations menampilkan enam bagian dengan label fixture dan `[USULAN]`. Price check Google Hotels menampilkan 27 baris penjual untuk inap 26 Desember 2026 dengan hasil yang sama seperti build sebelumnya.

## Replay Pick Up Report Uluwatu di Asus · 28 Des 2026

- Di Koordinator pada `:43101`, build `46585c2` dan `69496ea` menerima pasangan respons fixture sintetis yang identik untuk GET produksi harian dan GET Pick Up Uluwatu 22 Desember WITA. Kedua build menampilkan total dan rincian kanal yang sama, merekonsiliasi jumlah kanal dengan view harian, dan melabeli kelengkapan sebagai parsial. Ketiga tes Supabase lulus pada setiap build.
- Total yang tercatat memungkinkan perbandingan pemuatan 26 dan 28 Desember. Penelusuran per kanal atau per reservasi memerlukan data historis yang belum ditemukan di penyimpanan lokal yang diperiksa.
- Kedua GET baca-saja ke view Supabase dengan token yang tersimpan di profil layanan mengembalikan HTTP 401 (`PGRST303`, JWT kedaluwarsa). Jalur refresh sengaja tidak diuji. Proses replay ditutup, `:43101` kembali tertutup, dan `:3101` tetap merespons dari proses, build, dan profil sesi yang sama.

## Refresh sesi layanan Asus · 28 Desember 2026

Permintaan Pick Up di layanan aktif memicu refresh resmi Supabase pada sesi yang sama. Masa berlaku token bertambah dan profil tetap bermode 0600. Jumlah kanal cocok dengan view harian untuk Uluwatu 22 Desember pada pemuatan 28 Desember pukul 18:57:12 WITA. Status kelengkapan parsial. Proses layanan tetap berjalan.

## Handoff Coordinator Workspace di Asus · 30 Desember 2026, 14.55 WITA

**Kode:** branch lokal `feat/coordinator-workspace` di worktree `.local-work/coordinator-workspace`, mulai dari `1e31ced`. Belum di-push dan belum punya PR. `1e31ced` juga belum ada di GitHub.

| Commit | Hasil |
| --- | --- |
| `5e65bdb` | Laporan PDF dan HTML yang divalidasi Rust, diminta lewat Koordinator |
| `442f80f` | Halaman Koordinator dan pusat notifikasi |
| `60ee54c`, `fccb8cc` | Rencana akses data melalui view milik GRÜN AI Office, tanpa skema `hermes` |
| `f258662`, `6f44191` | Daftar permintaan akses untuk manager, definisi metrik, dan preview `:43112` |

**Tes:** 122 tes Rust dan 64 tes Node lulus pada `6f44191`. Ke-14 langkah E2E lulus pada kode aplikasi yang sama sebelum perubahan dokumen.

**Proses di Asus:**

| Alamat | Isi | Perlakuan |
| --- | --- | --- |
| `:3101` | Layanan aktif | Jangan direstart |
| `:43102` | Baseline `f62b24e` dan timer briefing 08:05, 13:05, 19:05 WITA | Pertahankan sampai run 19:05 diverifikasi |
| `:43112` | Preview Coordinator Workspace, `6f44191` | `python3 scripts/preview_workspace.py`, atau `--restart` untuk menyalin briefing terbaru |

**Uji live di `:43112`:** laporan Uluwatu 22 Desember 2026 terbit dengan status parsial. Permintaan Canggu 7 hari ditolak dengan alasan cakupan. Pratinjau, riwayat laporan, Morning Board, dan notifikasi terbuka tanpa galat JavaScript. Penyimpanan `:43102` tidak berubah.

**Yang masih kurang:**

- **Akses data:** [daftar permintaan](contracts/data-access-request.md) siap dikirim. Belum ada persetujuan baru dan DDL belum dijalankan.
- **Definisi metrik:** [daftarnya](contracts/metric-definitions.md) menunggu pemilik data. V1, V3, V4, V8, V9, dan K1 dijawab lebih dulu.
- **GPT-6 Luna:** `luna.env` belum ada, jadi pertanyaan bahasa bebas belum dijawab. Laporan dan perintah backend tetap berjalan.
- **Integrasi ke `main`:** `origin/main` maju 7 commit. Uji gabung tanpa mengubah branch menunjukkan 19 konflik, di antara enam file yang berubah di kedua sisi: `sales-production.json`, `sales_production.rs`, `index.html`, `main.js`, `style.css`, dan `office.test.js`.
- **Timer 19:05 WITA:** hasil run 30 Desember belum diverifikasi saat catatan ini dibuat.

**Batas kerja:** tanpa DDL, push, merge, atau restart `:3101`. Skema `hermes`, layanan Hermes, dan laptop Lenovo tidak disentuh.

**Langkah berikutnya:** verifikasi run 19:05 WITA, tindak lanjuti masukan manager dari `:43112`, lalu ikuti urutan “Setelah akses diberikan” di daftar permintaan.

## Dashboard Koordinator di preview Asus · 30 Desember 2026, 16.50 WITA

Bagian ini menggantikan status `:43112` dan jumlah tes pada handoff 14.55 WITA. Batas kerjanya tetap berlaku.

| Commit lokal | Hasil |
| --- | --- |
| `cf4d922` | Dashboard berisi laporan terbaru, hasil setiap agen, dan laporan sebelumnya. Ask Coordinator hanya terbuka bila dipilih |
| `18ab0a9` | Revisi memakai jenis, properti, dan periode laporan yang sedang dibuka |
| `a390a14` | Aktivitas tugas yang selesai tidak menetap di panel percakapan |

- **Tes:** 125 tes Rust dan 68 tes Node lulus. E2E penuh lulus 14 dari 14 pada satu kali jalan sebelum `cf4d922`. Setelah kode percakapan berubah, hanya langkah yang memakainya dijalankan ulang, dan semuanya lulus pada kode terakhirnya. Laporan khusus dan notifikasi tidak timeout lagi.
- **Temuan yang diperbaiki:** bubble agen tertinggal saat koneksi putus di tengah delegasi, dan revisi menanyakan lagi properti laporan yang sedang dibuka.
- **Uji live di `:43112`:** laporan langsung tampil tanpa permintaan chat, PDF dan HTML terunduh, revisi Uluwatu 22 Desember mempertahankan cakupannya, dan bubble agen hilang sendiri.
- **Briefing:** `2026-12-30.7` sama di `:43102` dan `:43112`. Proses pengikut menyalin versi baru setiap menit dan hanya membaca penyimpanan `:43102`.
- **Restart host:** Windows dimulai ulang pukul 16:25 WITA. `:3101` dan timer pulih sendiri. `:43102` dan `:43112` tidak, jadi `:43102` dijalankan lagi dengan `--restart` pada rilis yang sama, `f62b24e`.
- **Timer 19:05 WITA:** belum jatuh tempo saat catatan ini dibuat. Run terakhir pukul 13:05 WITA berhasil.

## Kantor tanpa label dan halaman Koordinator bertab · 30 Desember 2026, 17.33 WITA

Bagian ini menggantikan tampilan dashboard pada catatan 16.50 WITA. `:43112` menjalankan `70583fa`. Commit ini masih lokal.

- **Kantor:** papan nama di lantai serta label dan titik di atas karakter dihapus. Nama tampil saat karakter diarahkan kursor atau mendapat fokus keyboard, dan ada di menu Tim. Bubble aktivitas kini menyebut nama agennya.
- **Halaman Koordinator:** Ringkasan, Hasil Agen, dan Arsip. Ringkasan menempatkan Morning Board di samping laporan terbaru. Analisis, tabel, dan grafik dibuka lewat **Baca laporan**.
- **Arsip:** semua versi, lima baris per halaman. Batas 200 entri di server dihapus supaya versi lama tidak hilang dari daftar. Versi briefing tetap disimpan 14 hari.
- **Perbaikan:** detail laporan melebar melewati layar 390 px.
- **Tes:** 125 tes Rust, 67 tes Node, dan E2E penuh berurutan 14 dari 14 pada kode yang di-commit.
- **Uji live, zoom 100%:** pada 1366×768 laporan terbaru berakhir di piksel 616 dari 768, tanpa menggulir. Arsip memuat 18 versi dalam empat halaman dan versi tertua `2026-12-30.1` terbuka. PDF dan HTML terunduh. Pada 390×844 tidak ada yang melebar.
- **Pembaruan otomatis:** halaman memeriksa hasil baru setiap 60 detik. Satu dari enam pengukuran tidak mencatat pemeriksaan itu dalam 64 detik; penyebabnya belum diketahui dan tidak terulang.

## Handoff: Koordinator satu halaman dan gerak · 31 Desember 2026, 00.45 WITA

Bagian ini menggantikan tampilan bertab dan status `:43112` pada catatan 17.33 WITA. `:43112` menjalankan `fe6a50e`. Semua commit masih lokal di `feat/coordinator-workspace`. Batas kerjanya tetap: tanpa DDL, push, merge, atau restart `:3101`.

| Commit lokal | Hasil |
| --- | --- |
| `7d01f75` | Halaman Koordinator satu halaman, skala visual tunggal, gerak, kaca, dan perbaikan regresi |
| `fe6a50e` | Satu kalimat temuan per baris Hasil agen, dan kanal terbesar pada temuan Pick Up |

- **Halaman:** Morning Board di kiri dan laporan terbaru di kanan. Di ponsel laporan lebih dulu. **Baca laporan**, Hasil agen, dan Arsip dibuka di tempat. Arsip menampilkan lima versi per tanggal, dengan tombol untuk seluruh versinya.
- **Gerak:** angka hanya bergerak bila metrik, properti, periode, dan satuannya sama. Menu Tim, notifikasi, dan Tanya Koordinator mengembang dari tombolnya. Lenis hanya menghaluskan roda tetikus. Dengan `prefers-reduced-motion`, semuanya langsung ke keadaan akhir.
- **Dependensi baru, versi tetap:** `motion` 15.0.3 dan `lenis` 1.3.32. Yang sudah ada: `three` 0.186.1, `vite` 8.4.4, `concurrently` 10.0.6, Node 22.22.2.

**Regresi yang diperbaiki**

| Gejala | Penyebab | Perbaikan |
| --- | --- | --- |
| PageDown setelah roda hanya bergeser 178 dari 602 px | Sisa animasi Lenis menimpa gulir bawaan | Tombol gulir, batang gulir, dan sentuhan menghentikan Lenis |
| Agen tertinggal dalam status bekerja | Status di layar menunggu bingkai berikutnya, tugas turunan tidak ditutup saat jawaban selesai, dan koneksi yang mati tanpa ditutup ditunggu selamanya | Status ditulis langsung, tugas ditutup di setiap akhir jawaban, dan 45 detik tanpa data dianggap terputus |
| Reduced motion masih mencatat animasi | Transisi CSS dipersingkat, tidak dimatikan | Transisi dimatikan |
| E2E dapat memakai biner Rust lama | Runner tidak membangunnya | Runner menjalankan `cargo build` lebih dulu |
| E2E gagal setelah WSL dimulai ulang | Pendaftaran `WSLInterop` hilang, dan Chrome 159 `--dump-dom` macet juga untuk halaman kosong | Program Windows dipanggil lewat `/init`, dan DOM dibaca lewat CDP |

- **Polling 64 detik:** pada `:43112`, pemeriksaan tercatat di detik 61,6, 121,6, dan 181,6. Penyebab satu pengukuran lama yang kosong tidak terbukti. Satu celah yang bisa menimbulkannya sudah ditutup: permintaan yang macet kini berakhir setelah 20 detik.
- **Tes:** 125 tes Rust, 73 tes Node, build produksi, dan 15 dari 15 langkah E2E lulus. E2E dijalankan pada `fe6a50e` dalam dua bagian bersamaan. Kontras teks terendah 5,11:1.
- **Uji live `:43112`, zoom 100%:** pada 1366×768 dan 1920×1080, judul, periode, status, KPI, dan **Baca laporan** terlihat tanpa menggulir (tepi bawah tombol di piksel 481). Pada 390×844 tidak ada yang melebar. PDF dan HTML terunduh, dan tidak ada galat JavaScript.

**Run timer 19:05 WITA, 30 Desember 2026: tidak berhasil**

- WSL mati pukul 18:27 sampai 23:54 WITA, jadi run tidak berjalan pada waktunya.
- Run susulan dari `Persistent=true` mulai 23:54:59 WITA. Refresh Supabase gagal pukul 23:55:10; layanan lain di host juga gagal memakai jaringan pada menit itu. Pukul 23:55:15 manajer pengguna systemd dihentikan dan prosesnya ikut berhenti: `Result=signal`, `code=killed, status=15/TERM`.
- Timer sudah mencatat pemicunya, jadi run tidak diulang. Briefing terakhir tanggal itu tetap `2026-12-30.7` (13:38 WITA). Tidak ada versi baru atau ganda. Snapshot Pick Up mempertahankan angkanya dan mencatat `failed_at` 23:54:59.
- `2026-12-30.7` di `:43102` dan `:43112` sama kecuali waktu pemeriksaannya: 13:38 dan 17:02 WITA.
- Briefing tidak dijalankan manual. Pembuatan versi baru oleh jadwal sore dan penyalinannya ke `:43112` belum terbukti.

**Yang masih kurang**

- **Nomor versi 31 Desember:** membuka `:43112` setelah tengah malam menerbitkan `2026-12-31.1` di penyimpanannya sendiri. Run 08:05 di `:43102` akan memakai nomor yang sama, lalu salinannya menimpa versi itu. Bila `:43112` sudah punya nomor lebih tinggi, versi jadwal tidak tampil sebagai yang terbaru.
- **Ketahanan jadwal:** run susulan mulai sebelum jaringan siap dan tidak diulang setelah dihentikan. Unit belum diubah karena termasuk baseline.
- **`:43102`** dijalankan lagi pada rilis yang sama, `f62b24e`, setelah WSL dimulai ulang.
- **Dari handoff sebelumnya:** akses data, definisi metrik, `luna.env`, dan integrasi dengan `main` masih menunggu.

**Langkah berikutnya:** periksa jurnal run 08:05 WITA 31 Desember, cocokkan versinya di `:43102` dan `:43112`, lalu putuskan perbaikan unit timer.

Tangkapan layar memuat data perusahaan, jadi disimpan di luar repo: `~/.local/state/grun-ai-office/preview-workspace/tangkapan-2026-12-31/`.

## Handoff: satu sumber briefing dan jadwal yang tahan restart · 31 Desember 2026, 10.00 WITA

Bagian ini menggantikan status `:43112`, unit timer, dan daftar “Yang masih kurang” pada catatan 00.45 WITA. Batas kerjanya tetap: tanpa DDL, push, merge, atau restart `:3101`. Kode ada di commit lokal `bfd1921`, branch `feat/coordinator-workspace`.

**Run terjadwal 08:05 WITA, 31 Desember 2026: berhasil, terlambat 27 menit**

- Mulai 08:31:47 dan selesai 08:31:53 WITA. Jurnal mencatat unit selesai tanpa galat. Ini run timer, bukan run manual.
- Jurnal seluruh sistem kosong dari 08:03 sampai 08:31 WITA, lalu mencatat perubahan jam. Itu cocok dengan laptop yang tidur, tetapi penyebabnya tidak tercatat langsung.
- Versi `2026-12-31.1`, snapshot Pick Up 22 Desember 2026 v1, pemuatan VHP 07:57 WITA. Tidak ada sumber yang gagal dibaca. Status Pick Up parsial. Room Production, On the books, Guest Happiness, dan B2B belum tersedia karena izin atau view-nya belum ada.
- Penyalin lama membawa versi itu ke `:43112` pukul 08:32 WITA, dan kedua berkasnya identik.
- **Yang hilang:** `:43112` sudah menerbitkan `2026-12-31.1` sendiri sekitar 00:30 WITA, dan penyalin lama menimpanya. Isinya tersisa hanya di tangkapan layar 31 Desember.

**Yang berubah**

| Bagian | Sekarang |
| --- | --- |
| Nomor versi | Hanya `:43102` yang menerbitkan. `:43112` menyamakan salinannya setiap kali halaman meminta data, tanpa proses penyalin terpisah |
| Versi lokal yang bentrok | Dipindahkan ke `briefings-lokal`, tidak ditimpa. Saat ini tidak ada |
| Ganti hari atau penyimpanan resmi tidak terbaca | Briefing terakhir tetap tampil dengan keterangan |
| Laporan khusus dan revisi | Tetap dibuat dan disimpan di `:43112` |
| Jadwal | `scripts/briefing_job.py`: menunggu jaringan, percobaan terbatas, satu kali per jadwal, dan melanjutkan run yang terputus. Rinciannya di README |

**Tes pada kode `bfd1921`:** 128 tes Rust, 79 tes Node, build produksi, dan 16 dari 16 langkah E2E lulus. Bagian yang tidak saling bergantung dijalankan bersamaan. Tiga skenario gagal, pulih, dan terputus juga lulus dengan biner rilis `f62b24e`. Semua kegagalan diuji dengan sumber sintetis.

**Keadaan di Asus**

- Unit baru terpasang tanpa menghentikan apa pun. Timer aktif. Unit dijalankan sekali: jadwal 08:05 sudah selesai, jadi job berhenti tanpa membaca sumber.
- `:43102` dijalankan lagi pada rilis yang sama, `f62b24e`, karena WSL dimulai ulang pukul 09:19 dan 09:38 WITA. `:43112` menjalankan `bfd1921`. `:3101` tidak direstart.
- `2026-12-31.1` sama di kedua preview, juga setelah `:43112` direstart. Arsip dan notifikasi tidak ganda.
- Cadangan kedua penyimpanan dan unit lama: `~/.local/state/grun-ai-office/backup-before-briefing-sync.2026-12-31/`. Untuk mengembalikan unit, salin berkas dari folder `units`, lalu `systemctl --user daemon-reload`.

**Yang masih kurang**

- **Bukti job baru:** belum ada run terjadwal yang membaca sumber nyata dengan job ini. Yang pertama pukul 13:05 WITA. Periksa dengan `python3 scripts/briefing_job.py --status` dan `journalctl --user -u grun-briefing-preview`.
- **Laptop tidur atau WSL mati:** timer tidak dapat berjalan pada jamnya. Jadwal terakhir hari itu disusulkan setelah hidup lagi.
- **Preview setelah restart WSL:** `:43102` dan `:43112` belum hidup sendiri. Briefing terjadwal tetap berjalan tanpa keduanya.
- **Dari handoff sebelumnya:** akses data, definisi metrik, `luna.env`, dan integrasi dengan `main` masih menunggu.

## Handoff: VHP Direct API, konektor siap dan menunggu kredensial · 31 Desember 2026, 11.00 WITA

Konektor baca-saja untuk akun VHP Uluwatu dan Collective ada di `backend/src/vhp.rs` dan `backend/src/vhp/`. Endpoint, kolom, dan aturannya ada di [kontrak VHP Direct API](contracts/vhp-api.md). Batas kerjanya tetap: hanya Asus, tanpa DDL, push, merge, restart `:3101`, atau perubahan jadwal briefing.

**Yang belum terjadi:** tidak ada login atau request laporan ke VHP. Username dan password belum diisi di `~/.config/grun-ai-office/vhp.env`; berkas itu baru berisi dua base URL (`0600`). Sertifikat TLS kedua server diperiksa tanpa mengirim kredensial, dan sah.

| Bagian | Keadaan |
| --- | --- |
| Audit dokumen | Selesai. Pagination, filter perubahan, mata uang, jam booking, tanggal pembatalan, dan identitas properti tidak ada di dokumen |
| Input rahasia | `scripts/vhp.py --isi`. Password tidak tampil dan berkas disimpan utuh dengan mode `0600` |
| Konektor | Sesi terpisah per akun, percobaan terbatas, batas sendiri 24 request per akun per hari, hanya empat endpoint laporan |
| Pilot dan rekonsiliasi | Perintahnya siap. Belum ada hasil nyata |
| Penarikan otomatis | Perintah dan unit `grun-vhp-pull` siap, belum dipasang dan belum aktif |
| Agen dan laporan | Belum disambungkan. Aturannya: sumber resmi tidak diganti sebelum rekonsiliasi diterima |

**Tes, semuanya sintetis:** 142 tes Rust, 88 tes Node, build produksi, dan 16 dari 16 langkah E2E lulus. E2E dijalankan sebelum perbaikan terakhir pada keluaran `--pilot`, yang tidak dipakai server atau halaman. Tes server tiruan mencakup sesi yang ditolak dan habis, login salah, gangguan sementara, pembatasan request, respons kosong dan rusak, baris ganda, proses yang dimatikan paksa, dan dua penarikan bersamaan.

**Preview:** `:43112` tetap menjalankan `bfd1921`, karena perubahan ini tidak mengubah server atau halaman.

**Langkah berikutnya**

1. Manager menjalankan `python3 scripts/vhp.py --isi` di terminal Asus.
2. `--cek` untuk kedua akun, lalu `--pilot uluwatu rsvList 2026-12-22` dan `--rekonsiliasi 2026-12-22`.
3. Pilot endpoint lain dan akun Collective, lalu perbarui kontrak dengan kolom yang benar-benar datang.
4. Kirim pesan G di [permintaan akses](contracts/data-access-request.md) ke penyedia VHP. Jadwal menunggu jawaban tarif dan batas request.
5. Sambungkan Revenue & Yield dan Operations setelah rekonsiliasi diterima.

## Handoff: halaman Koordinator satu layar dengan panel baca · 31 Desember 2026, 12.00 WITA

Halaman Koordinator di desktop kini satu layar tanpa gulir. Laporan, temuan, dan arsip dibuka di panel yang tumbuh dari kartunya, bukan di accordion. Kodenya di commit `a2423b0` dan terpasang hanya di `:43112`. Backend, konektor VHP, dan scheduler tidak berubah dari `fb995e1`.

| Bagian | Keadaan |
| --- | --- |
| Morning Board | Kolom kiri, paling banyak tiga prioritas. Temuan lain, data yang belum ada, dan sumbernya dibuka dari baris terbawah |
| Laporan terbaru | Kartu di kanan. Pada layar setinggi minimal 880 px, sampai dua grafiknya ikut tampil |
| Panel baca | `src/reader.js`. Gulirnya sendiri; tombol tutup atau Escape kembali ke kartu asal beserta fokusnya |
| Arsip | `src/archive.js`. Kelompok jenis, properti, dan periode; lima entri per halaman; pencarian, jenis, dan tanggal terbit WITA |
| Gerak | `src/motion.js`. Dengan `prefers-reduced-motion` semuanya langsung ke keadaan akhir |
| Huruf judul | Newsreader (lisensi OFL), disimpan di repo dan tidak diambil dari luar. Teks dan angka tetap Segoe UI |

**Tes:** 142 tes Rust dengan `cargo test --all-targets` (131 tanpa contoh), 91 tes Node, build produksi, dan 16 dari 16 langkah E2E lulus. E2E dijalankan dalam bagian terpisah. Setelah putaran itu hanya satu ambang di langkah gerak yang diubah: Chrome uji tanpa GPU hanya sempat menggambar 2–3 bingkai kantor 3D. Langkah itu lalu lulus dua kali.

**Diperiksa langsung di `:43112` dengan data tersimpan**

- 1366×768 dan 1920×1080, zoom 100%: halaman tidak menggulir. Pada 1366×768 tingginya juga tetap saat laporan dan arsip dibuka. Ke-22 versi ada di arsip.
- Unduhan PDF dan HTML, notifikasi, isian Tanya atau revisi, reduced motion, dan ponsel 390×844. Tidak ada galat konsol. Revisi sampai menjadi laporan baru hanya diuji di E2E dengan data sintetis.
- Gerak di GPU Asus: median 11,1 ms per bingkai (sekitar 90 fps), bingkai terlama 44,5 ms pada pembukaan laporan pertama. Blur kaca panel dihitung sekali saat halaman sudah diam; tanpa itu pembukaan pertama macet sekitar 0,2 detik.
- Polling selama 64 detik: satu putaran permintaan, tanpa menggambar ulang laporan dan tanpa animasi yang tertinggal.

Video 40 detik dan potret layar berisi data perusahaan, jadi disimpan di luar repo: `~/.local/state/grun-ai-office/preview-workspace/tangkapan-2026-12-31-panel/`. Digit bergulir di akhir video memakai angka simulasi dan diberi label di layar.

**Yang masih kurang**

- Digit bergulir belum pernah terlihat pada perubahan data nyata, karena data VHP masih berhenti di 22 Desember.
- Run terjadwal pertama yang membaca sumber nyata, 13:05 WITA, belum terjadi saat catatan ini ditulis.

## Handoff: VHP Direct API berjalan dan Koordinator berbasis grafik · 31 Desember 2026, 14.00 WITA

Pilot VHP selesai dan hasilnya sudah dipakai agen, Reporting Desk, dan Koordinator. Halaman Koordinator kini berpusat pada grafik. Semuanya ada di branch lokal `feat/coordinator-workspace` dan terpasang hanya di `:43112`.

**VHP Direct API** (`1608db8` sampai `5c641e0`)

| Bagian | Keadaan |
| --- | --- |
| Koneksi | Kedua akun aktif. Sesi dipakai sampai server menolaknya; kedaluwarsa pada login nyata belum pernah tercatat |
| Pilot | `rsvList`, `inhouseGuestList`, `historyOOO`, dan `foJournal` terbaca. Hanya agregat yang disimpan |
| Rekonsiliasi | Pick Up 22 Desember cocok sampai kanal. Pick Up 17–30 Desember sama pada 55 dari 56 hari-properti. In-house 24–30 Desember cocok. Out of order Uluwatu cocok 11 dari 13 |
| Sumber resmi | Tetap Supabase. VHP hanya mengisi tanggal dan properti yang belum ada di sana, dengan labelnya sendiri |
| Penarikan otomatis | Tidak aktif. Menunggu kepastian biaya dan batas request dari penyedia |

**Grafik** (`c0f6590` dan commit sesudahnya)

- Satu `ChartSpec` di Rust dipakai dashboard, Morning Board, Sales Production, HTML, dan PDF. Aturannya ada di [kontrak visualisasi](contracts/visualization.md).
- Bentuk yang tampil dengan data nyata: batang terurut, batang berkelompok, selisih, garis harian, dan heatmap. Bullet siap, tetapi menunggu jumlah kamar jual resmi.
- MoM dan YoY baru tampil bila sumbernya memuat ketiga periode. Untuk periode VHP langsung, datanya belum cukup.
- Laporan lama tetap terbuka. Room Production yang tersimpan sebelum perubahan ini belum punya garis complimentary; laporan baru memilikinya.

**Bukti dari data nyata**

- Run terjadwal 13:05 WITA membaca sumber dan selesai pada percobaan pertama. Isinya tidak berubah, jadi versi briefing tetap sama.
- Tarikan ulang Pick Up Uluwatu pukul 13:38 WITA memuat booking baru. Digitnya bergulir sekali dan satu notifikasi muncul. Pemeriksaan ulang tanpa data baru tidak menggerakkan apa pun.
- Pada empat laporan nyata, 143 angka grafik sama dengan tabel, HTML, dan PDF.

**Tes:** 159 tes Rust, 94 tes Node, build produksi, dan 16 dari 16 langkah E2E lulus. Sesudah putaran E2E itu hanya indentasi dan posisi satu panah di papan yang berubah; langkah Morning Board diulang dan lulus.

**Potret:** `~/.local/state/grun-ai-office/preview-workspace/tangkapan-2026-12-31-grafik/`, folder `sebelum` dan `sesudah`. Berisi data perusahaan, jadi tidak masuk repo.

**Yang masih menunggu**

1. Jawaban penyedia VHP tentang biaya dan batas request.
2. Penerimaan rekonsiliasi oleh pemilik data.
3. Jumlah kamar jual resmi, definisi revenue per malam, dan baseline Strength of the Day.
4. Pemeriksaan dua booking kanal Event di Uluwatu pada 30 Desember. Keduanya membuat hari itu menjadi pencilan.

## Handoff: Kantor sebagai visualisasi dan Koordinator satu pintu · 31 Desember 2026, 15.10 WITA

Kantor kini hanya memperlihatkan aktivitas agen. Percakapan, analisis, laporan, unduhan, dan arsip hanya ada di halaman Koordinator. Aturannya ada di README, bagian [Ketentuan interaksi](README.md#ketentuan-interaksi), dan dijaga `test/architecture.test.js` serta langkah E2E **Satu pintu**. Semuanya di branch lokal `feat/coordinator-workspace`, terpasang hanya di `:43112`.

| Bagian | Keadaan |
| --- | --- |
| Kantor | Panel chat, panel laporan, panel Operations, panel LinkedIn, dan bubble briefing lama dihapus. Bubble menyebut tahap yang dikirim backend, lalu hilang |
| Alamat lama | Diterjemahkan ke konteks yang sama di Koordinator, termasuk tautan di briefing dan notifikasi lama |
| Fungsi bisnis | Tujuh fungsi di satu panel baca dengan filternya sendiri. PDF dan HTML dibuat dari dokumen yang tampil |
| Social Media | LinkedIn menjadi kanal, dengan filter platform, brand, dan periode. ID dan isi laporan lama tidak berubah |
| Pricing & Yielding | Data nyata: kamar per malam dari Daily Forecast VHP dan harga tampil. Pace, gap, heatmap, dan target siap, tetapi baru diuji dengan fixture sintetis |
| Repeat Guest | Perhitungan dan tampilannya siap, baru diuji dengan fixture sintetis. Di mode nyata tampil sebagai belum tersedia |
| Pencilan 30 Desember | Dua booking Event dari satu pemuatan, bukan duplikasi. Angkanya tidak diubah; laporan meminta manager memastikannya ke Sales |

**Kontrak baru:** [Pricing & Yielding](contracts/pricing-yielding-v1.schema.json), [Repeat Guest](contracts/repeat-guest-v1.schema.json), dan [rancangan kedua view](contracts/pricing-repeat-guest-access.review.sql). Kedua kueri hanya diperiksa dengan `EXPLAIN`. Belum ada view yang dibuat.

**Tes:** 168 tes Rust, 102 tes Node, build produksi, dan 17 langkah E2E lulus.

**Langkah berikutnya**

1. Manager mengirim permintaan di [satu daftar](contracts/data-access-request.md). Yang baru: P1, P2, R1, S1, S2, dan E1.
2. Setelah view P1 atau R1 aktif, sambungkan ke `Cockpit` dan `Guests` di `backend/src/modules/`.
3. Penarikan VHP otomatis tetap mati sampai biaya, batas request, dan rekonsiliasi dikonfirmasi.

## Handoff: susunan laporan bersama, Morning Board per fungsi, dan konteks Tanya Koordinator · 31 Desember 2026, sore

Semua modul Koordinator kini memakai satu susunan laporan, dan percakapan mengikuti laporan yang sedang terbuka. Semuanya di branch lokal `feat/coordinator-workspace`, terpasang hanya di `:43112`. Belum ada modul yang selesai seluruhnya; keadaannya per kebutuhan ada di [capability matrix](contracts/capability-matrix.md), termasuk roadmap.

| Bagian | Keadaan |
| --- | --- |
| Kantor | Hanya klik karakter Koordinator yang membuka halaman kerja. Agen lain memunculkan bubble sementara berisi pekerjaan aktual atau terakhirnya. Diuji untuk setiap karakter |
| Susunan laporan | Kepala, angka utama, grafik utama, grafik pembanding, temuan, rekomendasi, lalu rincian yang tertutup. Kodenya di `src/report-layout.js`, aturannya di README bagian [Susunan laporan](README.md#susunan-laporan) |
| Morning Board | Dikelompokkan menurut fungsi bisnis. LinkedIn tampil di dalam Social Media. Isi dan versi briefing resmi tidak berubah |
| Tanya Koordinator | Membawa modul beserta filternya, atau ID dan versi laporan. Kolom pesan tidak pernah diisi otomatis dan draf tidak ditimpa. Pertanyaan tentang isi laporan dijawab Rust dari dokumennya, tanpa Luna |
| Operations | Kamar out of order nyata dari VHP. Guest Happiness dan kesiapan tim masih menunggu izin |
| B2B | Prioritas dan tahapan Sales CRM siap, baru diuji dengan data contoh |
| Social Media | Filter metrik ditambahkan. Di Windsor.ai hanya LinkedIn kedua brand yang dapat dipakai; akun Instagram yang tersambung bukan milik perusahaan |

**Perubahan tes:** `test/report.test.js` dihapus karena fungsi yang diujinya sudah tidak dipakai. Pemeriksaan tentang sumber yang terlambat, gagal, dan bertentangan dipindah ke tes Rust di `backend/src/modules/operations.rs`.

**Tes:** 173 tes Rust, 102 tes Node, build produksi, dan 18 langkah E2E lulus. Pada putaran E2E pertama lima langkah gagal: satu menyebut berkas tes yang sudah dihapus, satu menemukan bubble yang tertinggal saat halaman dibuka, dan tiga lulus saat diulang dengan beban lebih ringan. Dua yang pertama diperbaiki, lalu ke-18 langkah diulang dalam tiga kelompok bersamaan.

**Langkah berikutnya**

1. Manager mengirim permintaan menurut [urutan tindak lanjut](contracts/data-access-request.md#urutan-tindak-lanjut), mulai dari dua booking Event Uluwatu.
2. Setiap jawaban dikerjakan dengan cara yang sama: sambungkan pembacanya, cocokkan dengan sumbernya, lalu ubah barisnya di capability matrix.
3. Penarikan VHP otomatis tetap mati sampai biaya, batas request, dan rekonsiliasi dikonfirmasi.

## Handoff: perbaikan final dan integrasi ke `main` · 31 Desember 2026, malam

Seluruh progres Coordinator Workspace kini ada di `main`. Mulai sekarang `main` menjadi acuan kedua laptop.

| Bagian | Keadaan |
| --- | --- |
| Kantor | Status Siaga, pekerjaan terakhir, dan bubble hasil dihapus. Bubble dan menu Tim hanya menyebut pekerjaan yang sedang berjalan. Hanya karakter Koordinator yang membuka halamannya |
| Laporan | Deretan Tabel, Metodologi, Data belum tersedia, Sumber, dan Riwayat versi dihapus beserta panelnya. Informasinya tetap ada di PDF, HTML, arsip, dan backend. Kepala laporan tidak berubah |
| Grafik | Semua grafik laporan tampil langsung di halaman yang sama. Fungsi tanpa data menampilkan status di kepalanya dan satu alasan |
| Morning Board | Isinya menyesuaikan tinggi layar, jadi grafik yang tampil tidak terpotong pada 1366×768 |
| Isi `main` sebelumnya | Pembanding tahun lalu, OTB 30 malam, dan matriks ADR sudah ada di branch ini sebagai commit setara. Isinya diperiksa identik |

**Riwayat commit ditulis ulang sebelum dipublikasikan.** Repo ini publik, sedangkan beberapa commit lokal memuat angka produksi nyata di tes dan catatan. Angkanya diganti contoh atau dihapus, dan SHA di catatan ini disesuaikan. Riwayat aslinya hanya ada di Asus, di branch lokal `feat/coordinator-workspace`. **Jangan push branch itu.** Hal yang sama berlaku untuk branch lokal lain yang dibuat sebelum integrasi ini.

**Tes pada hasil gabungan:** 173 tes Rust, 102 tes Node, build produksi, dan 18 langkah E2E lulus. Regresi baru memeriksa tidak adanya status menganggur, bubble tanpa pekerjaan, dan deretan rincian, serta bahwa semua grafik tampil dan grafik papan utuh.

**Proses di Asus:** `:3101`, baseline `:43102`, dan timer briefing tidak diubah. Hanya `:43112` yang memakai build baru. Nama rilis yang sudah terpasang masih memakai SHA lama: baseline `:43102` di `release-0d98940` sama dengan `f62b24e`, dan job briefing di `c949a54` sama dengan `bfd1921`. Penarikan VHP otomatis tetap mati.

**Mulai dari clone baru**

1. Ikuti [Jalankan setelah clone](README.md#jalankan-setelah-clone). Tanpa konfigurasi sumber, fungsi yang belum punya data menyebut alasannya.
2. Kredensial, ID Sheet, dan snapshot disimpan di luar repo, di `~/.config/grun-ai-office` dan `~/.local/state/grun-ai-office`.
3. Di Asus, `python3 scripts/preview_workspace.py` memasang HEAD ke `:43112`.

**Langkah berikutnya:** [permintaan akses data](contracts/data-access-request.md) dan [roadmap](contracts/capability-matrix.md#roadmap).

## Handoff: hasil per fungsi dan arsip di tempat, harga per malam · 1 Januari 2027, malam

Halaman Koordinator tetap satu halaman. Memilih fungsi atau versi arsip kini mengganti area laporan utama di tempat, dan Pricing & Yielding punya grafik selisih harga per malam inap.

| Bagian | Keadaan |
| --- | --- |
| Hasil per fungsi | Setiap baris berisi kelengkapan data, satu angka, dan satu grafik kecil dari laporan tersimpan. Di ponsel grafiknya selebar kartu |
| Arsip laporan | Batang jumlah versi per kategori membuka daftar versi di kartu yang sama |
| Fokus | Kembali ke tombol asalnya setiap kali panel ditutup. Diuji delapan kali berturut-turut pada dua ukuran layar |
| Laporan yang terbit saat pemeriksaan berjalan | Tampil lewat satu pemeriksaan susulan, tanpa menunggu menit berikutnya |
| Gulir halus | Lenis juga dipakai di percakapan. Jawaban yang sedang ditulis tidak menarik manajer yang sedang menggulir ke atas |
| Selisih harga per malam | Garis terhadap Situs Resmi, sampai 30 malam. Malam kosong memutus garisnya. Cakupan dan umur harganya disebut di laporan |
| Label tanggal | Sesudah pergantian tahun, "25–31 Des 2026" menimpa angka di sebelahnya. Tahunnya kini hanya disebut bila tanggalnya lebih dari setengah tahun dari hari ini |

**Tes:** 181 tes Rust, 105 tes Node, dan build produksi lulus. Pada putaran E2E penuh, 18 dari 19 langkah lulus dan **Satu halaman** gagal di 390 px. Setelah susunan barisnya diperbaiki, langkah itu diulang bersama **Halaman Koordinator satu layar** dan **Gerak dan tampilan**, dan ketiganya lulus. E2E dijalankan dalam tiga grup bersamaan; empat grup membuat halaman pertama melewati batas tunggunya. Kegagalan lain dan sebabnya:

- Pengukuran buka-tutup panel ikut menghitung polling 60 detik. Polling itu kini ditahan selama pengukuran, jadi yang dihitung hanya pemeriksaan yang dipicu panel.
- Langkah **Satu halaman** tidak termasuk yang membangun ulang biner Rust. Sudah ditambahkan.
- Status baris yang terpotong di 390 px ditemukan oleh assertion baru.

**Briefing terjadwal, diperiksa 1 Januari 2027 pukul 23.20 WITA**

- WSL mati dari 31 Desember 18.18 sampai 1 Januari 22.33 WITA. Jadwal 31 Desember 19.05, lalu 1 Januari 08.05 dan 13.05, tidak berjalan dan tidak disusulkan. Hanya jadwal terakhir hari itu yang disusulkan, sesuai rancangannya.
- Jadwal 1 Januari 19.05 berjalan mulai 22.59 setelah sekali terputus. Statusnya **gagal**: Supabase menolak memperpanjang sesi pembaca. Jaringannya hidup, dan perintah `--supabase-ro-refresh` mendapat penolakan yang sama.
- Terbit satu versi, `2027-01-01.1`. Pick Up disebut gagal dibaca dan angka terakhirnya dipertahankan. Percobaan berikutnya mencatat isi tidak berubah dan tidak menerbitkan versi baru.
- **Yang dibutuhkan:** manager login ulang di terminal Asus dengan `python3 scripts/supabase-ro-login.py` (A3).

**Proses di Asus:** `:3101` hidup kembali sendiri setelah WSL dimulai ulang. `:43102` mati bersama WSL dan tidak dinyalakan dalam sesi ini, karena perintahnya melarang menyentuhnya. Briefing tetap terbit tanpa server itu, dan `:43112` membaca penyimpanannya langsung. Untuk menyalakannya: `python3 scripts/preview.py --restart` dari worktree `ui-grun`. Penarikan VHP otomatis tetap mati.

## Handoff: engagement rate harian dan status roadmap · 1 Januari 2027, menjelang tengah malam

PR #31 sudah masuk `main` sebagai `76ecf9d` dan terpasang di `:43112`. Diperiksa dengan data nyata pada 1366×768, 1920×1080, dan 390×844: briefing yang tampil `2027-01-01.1`, 28 laporan dan 14 notifikasi tanpa duplikasi, dan tidak ada data contoh.

**Social Media:** engagement rate kini punya tren harian dan dapat dipilih di filter **Metrik**. Hari tanpa tayangan dibiarkan kosong. PDF dan HTML menandai puncak seri pertama saja, sama dengan layar.

**Tes:** 182 tes Rust, 105 tes Node, build produksi, dan seluruh 19 langkah E2E lulus dalam satu putaran pada commit `dc9c9f3`.

| Modul | Nyata sekarang | Yang menahan sisanya |
| --- | --- | --- |
| A. Sales Production | Pick Up, Day by Day, kanal, properti, pembanding periode sebelumnya untuk 7 hari, kamar in-house per malam | A3 untuk angka resmi. A1 dan A2 untuk MoM, YoY bulanan, dan On the Books. B untuk target. E untuk jam booking |
| B. Pricing & Yielding | Kamar terisi 12 malam ke depan di Uluwatu, harga tampil, selisih harga per malam | P1 dan P2 untuk pace, gap, dan forecast. P3 untuk harga terbaru. P4 untuk paritas yang setara |
| C. Social Media | LinkedIn kedua brand: tayangan, reach, interaksi, engagement rate, followers, konten | S1 untuk kanal lain |
| D. Guest Analytics | Belum ada | R1 |
| E. Paid Media dan funnel | Booking dan room nights | A1, A2, D, atau S2 |
| F. Operations dan B2B | Kamar out of order | Issue #10 dan C |
| G. Coordinator dan Luna | Semua fungsi di satu halaman. Jawaban disusun dari laporan yang terbuka | F, lalu key Luna |
| H. Kesiapan produksi | Briefing terjadwal memulihkan run yang terputus dan tidak menerbitkan versi kembar | Asus atau WSL yang mati melewatkan jadwal. `:43102` dan `:43112` tidak menyala sendiri setelahnya |

Pick Up resmi belum bertambah sejak sesi Supabase ditolak. Langkah pertama berikutnya tetap A3.

## Handoff: sesi Supabase, jadwal briefing, dan pemulihan preview · 2 Januari 2027, dini hari

**Supabase:** login ulang berhasil 1 Januari pukul 23.50 WITA. Refresh sesi, yang sebelumnya ditolak, sudah dicoba sekali dan berhasil.

| Diperiksa | Hasil |
| --- | --- |
| Cakupan role | Hanya `SELECT` pada dua view pilot. Tabel mentah ditolak (42501), sembilan view usulan belum ada (404), dan skema lain tidak terbuka lewat API |
| Hanya baca | Role tidak punya hak tulis pada objek data perusahaan. |
| Periode | Kedua view hanya memuat 22 Desember 2026 |
| Isi | Booking, room nights, revenue, dan kanal sama dengan snapshot briefing 30 Desember sampai 1 Januari |
| VHP yang tersimpan | 22 Desember dicocokkan ulang tanpa tarikan baru: total dan kedua kanal sama |

**Jadwal yang gagal**

| Jadwal (WITA) | Sebab | Bukti |
| --- | --- | --- |
| 31 Des 19.05, 1 Jan 08.05 dan 13.05 | Laptop mati | Windows dimatikan 31 Des 18.18 dan menyala lagi 1 Jan 22.32 |
| 1 Jan 19.05, mulai 22.33 | WSL berhenti | WSL hanya hidup 27 detik. Pada 22.41 terulang, 37 detik |
| 1 Jan 19.05, 22.59 sampai 23.34 | Autentikasi ditolak | Tiga run, sembilan percobaan, semuanya gagal memperbarui sesi. Data sumbernya sendiri sudah siap sejak 18.57 |

Jaringan dan backend tidak bermasalah. Kode penolakan sesi lama tidak pernah tercatat, jadi sebab Supabase menolaknya tidak diketahui. Mulai versi ini kodenya ditulis.

**Yang diperbaiki di kode**

- Sesi yang ditolak tidak lagi dicoba berulang, baik oleh backend maupun oleh job. Login baru membuka lagi jadwal yang sama tanpa menambah versi atau notifikasi.
- `scripts/pemulihan.py` menyiapkan unit yang menyalakan kedua preview dari rilis tercatat. Unitnya diuji sebagai unit sementara: menyala, pulih setelah mati mendadak, dan tidak melawan penggantian rilis.

**Belum diubah di Asus:** jadwal resmi masih memakai job `c949a54`, dan unit pemulihan serta `.wslconfig` belum dipasang. Ketiganya menunggu O1, O2, dan O3.

`:43102` dinyalakan lagi pukul 23.52 WITA dari rilis lamanya, `0d98940`. Biner dan 38 berkas penyimpanannya tidak berubah, dan `:3101` tidak tersentuh.

**Koreksi:** handoff sebelumnya menyebut pembanding tahun lalu sudah tampil untuk 7 hari. Yang tampil hanya pembanding periode sebelumnya. Pembanding tahun lalu untuk 25–31 Desember membutuhkan 1 Januari 2026, yang belum ditarik dari VHP.

## Handoff: Sales, Pricing, Social Media, dan Paid Media · 2 Januari 2027

| Modul | Yang berubah |
| --- | --- |
| Sales & Pick Up | Periode yang satu tanggalnya belum dimuat tetap menampilkan Day by Day dengan celahnya. Total, kanal, dan pembanding ditahan sampai periodenya utuh. Sebelumnya seluruh laporan ditolak |
| Rekonsiliasi VHP | [Perbedaan definisi dan cakupan](contracts/vhp-api.md#perbedaan-definisi-dan-cakupan) ditulis per hal, untuk diputuskan pemilik data (G3). VHP Direct API belum menjadi sumber resmi |
| Pricing & Yielding | [Kontrak tarif booking engine](contracts/booking-engine-rates.md) dan pembandingnya selesai. Selisih hanya dihitung bila kamar, tanggal, okupansi, paket, pembatalan, dan biayanya sama |
| Social Media | Engagement rate dibuktikan sebagai total dibagi total, dihitung ulang pada data nyata kedua brand untuk 7 dan 30 hari. Periode sebelumnya ikut ditampilkan. Followers baru kini hanya yang organik, sesuai M4 |
| Paid Media | Belanja, klik, CTR, dan biaya per klik selesai dengan data contoh. Di produksi alasannya tetap tampil sampai akunnya terhubung |

**Temuan untuk P4:** tarif booking engine saja belum cukup untuk paritas yang setara. Dari 90 pengambilan Google Hotels, tidak satu pun menyebut paket OTA, dan hanya 374 dari 1.726 penawaran OTA menyebut nama kamar. Sisi OTA perlu dibaca dari extranet atau channel manager, atau diperiksa manager.

**Briefing 2 Januari:** versi `2027-01-02.1` terbit pukul 00.11 WITA karena pemeriksaan sinkronisasi membuka `:43102`, bukan karena penjadwal. Rilis di sana membuat briefing pertama hari itu saat alamatnya dibuka. `:43112` mengikutinya dalam beberapa detik. Bukti penjadwal berikutnya adalah catatan job pukul 08.05 WITA.

**Uji E2E:** dua langkah pernah gagal sekali saat beberapa kelompok berjalan bersamaan, lalu lulus saat diulang sendiri. Pemeriksaan ticker kini menunggu digitnya berhenti sebelum membaca nilai akhirnya.

### Lanjutan: periode parsial dan Tanya Koordinator

- **Periode parsial:** angka utama yang kosong tidak lagi ditampilkan. Lonjakan yang jauh di atas hari lain ditandai untuk dipastikan dengan tim Sales, sama seperti di laporan lengkap.
- **Tanya Koordinator:** pertanyaan seperti “Kanal mana yang terbesar?” kini dijawab satu baris dari laporan yang terbuka. Sebelumnya pertanyaan itu diteruskan ke Luna. Bila angkanya sedang ditahan, jawabannya menyebut tanggal yang belum ada.
- **Yang masih diteruskan ke Luna:** pertanyaan yang tidak menyebut apa pun di laporan, dan pertanyaan dengan periode lain dari yang sedang dibuka.

| Modul roadmap | Keadaan | Menunggu |
| --- | --- | --- |
| D. Guest Analytics | Pengolahan dan penjaga data pribadi selesai dengan data contoh | R1 |
| E. Paid Media | Pengolahan Google Ads selesai dengan data contoh | A1, A2, D, atau S2 |
| F. Operations dan B2B | Kamar out of order nyata. Guest Happiness dan Sales CRM dengan data contoh | Issue #10 dan C |
| G. Coordinator, A2A, dan Luna | Menjawab dari laporan yang terbuka tanpa mengirim isinya ke model | F, lalu key Luna |
| H. Kesiapan produksi | Pemulihan dan penanganan sesi ditolak sudah diuji, belum dipasang | O1, O2, dan O3 |

## Handoff: otomatisasi, operasional, dan matriks target · 2 Januari 2027

**Disetujui Glen 2 Januari 2027:** O1, O2, O3, dan otomatisasi VHP secara operasional.

| Hal | Keadaan di Asus | Membatalkan |
| --- | --- | --- |
| O1, jadwal briefing | Terpasang dari `cef968b`. Jamnya tetap 08.05, 13.05, dan 19.05 WITA | Salin `briefing-job/unit-sebelum-cef968b` ke `~/.config/systemd/user`, lalu `daemon-reload` |
| O2, pemulihan preview | Kedua unit aktif untuk awal WSL berikutnya. Prosesnya tidak diganti | `systemctl --user disable grun-preview-43102 grun-preview-43112` |
| O3, WSL tidak berhenti sendiri | `.wslconfig` ditulis. Sebelumnya berkas itu tidak ada. Berlaku setelah Windows dimulai ulang | Hapus `.wslconfig`, lalu mulai ulang Windows |
| Scheduler VHP | Mode rencana: tanpa login dan tanpa request sampai G2 dan G3 dicatat | `systemctl --user disable --now grun-vhp-pull.timer` |
| Pemeriksaan dan cadangan | `grun-operasi`, lima menit setelah WSL hidup dan pukul 13.45 WITA | `systemctl --user disable --now grun-operasi.timer` |

**Windows belum dimulai ulang.** Jendela yang aman dan langkah pemeriksaannya ada di [panduan operasional](docs/operasional.md#memulai-ulang-windows). `python3 scripts/operasi.py --siap-mulai-ulang` menolak bila ada pekerjaan yang berjalan.

**Temuan setelah Windows dinyalakan:** WSL baru hidup saat terminalnya dibuka, atau saat tugas pilot LinkedIn berjalan. `scripts/wsl-otomatis.ps1` menyiapkan tugas login untuk itu. Belum dipasang; menunggu O4.

**Roadmap** kini mengikuti [traceability matrix](contracts/traceability-matrix.md): 64 target dari file acuan, masing-masing dengan kode, tes, tingkat, dan hambatannya. Belum ada yang di tingkat 5, karena belum ada definisi metrik yang disahkan.

**Perbaikan keamanan:** PIN kantor yang salah kini dibatasi 20 kali per 15 menit per alamat. Sebelumnya pembatas baru dihitung setelah PIN-nya benar, jadi PIN empat angka itu dapat dicoba satu per satu.

## Pricing, pickup, dan skor konten · 2 Januari 2027

- **Pricing & Yielding** kini memuat RevPAR, pickup 1, 7, dan 14 hari, pickup yang dibutuhkan untuk mencapai target, dan kalender tindakan per malam. Kalender hanya menampilkan malam yang perlu tindakan, dan isinya saran: tarif tidak pernah diubah aplikasi. Semuanya masih fixture sampai P1 dan P2 disetujui.
- **VHP:** penarikan baru menyimpan room nights per bulan inap, sehingga booking baru per bulan dapat dibaca setelah scheduler diaktifkan (G2, G3). Simpanan lama tidak berubah dan bagian ini menyebutkan alasannya.
- **Social Media** memberi skor setiap konten terhadap median 90 hari akun dan format yang sama. Pada LinkedIn nyata skornya ditahan, karena jumlah kontennya masih di bawah lima per format. Jumlah klik, suka, komentar, dan bagikan sama dengan total interaksi Windsor pada seluruh konten yang dapat diperiksa.
- **Definisi usulan:** Y7–Y10 dan M5 di [daftar definisi](contracts/metric-definitions.md).
- **Tes:** Rust 201, Node 114, build produksi, dan 19 langkah E2E lulus. “Gerak” dijalankan sendirian.
- **Kegagalan E2E yang ditemukan:** putaran pertama gagal di 15 langkah karena halaman tidak dimuat. Penyebabnya pohon kerja uji: paket `vite` di sana berupa symlink, sehingga skrip menyalin tautannya dan Vite menolak menyajikan kliennya dari `.local-work`. Setelah `node_modules` diarahkan ke folder aslinya, seluruh langkah lulus tanpa perubahan kode atau assertion.

## Guest Analytics · 2 Januari 2027

- **Repeat Guest** kini memuat tamu baru dan tamu kembali per bulan, lead time, lama inap, dan properti yang dikunjungi kembali. Kelompok 1–4 tamu tetap disembunyikan, termasuk bila hanya terlihat dari selisih dua angka.
- **Guest Happiness** menjadi pilihan laporan kedua di Guest Analytics, tanpa halaman baru: rating, volume, distribusi, sentimen dari skor check-out, rating per platform, dan masalah berulang dengan urutan perbaikan. Nama, nomor kamar, dan teks ulasan tidak ada di kontraknya.
- **Kesalahan rancangan yang diperbaiki:** view Repeat Guest membaca email dan telepon dari `guest_activities`, padahal kolom itu kosong di Supabase menurut acuan Tamu repeater. Hasilnya akan nol tamu teridentifikasi. Kontak kini diambil dari `all_reservation_list` lewat nomor reservasi dan properti.
- **Pemeriksaan view:** ketiga rancangan (pace, Repeat Guest, Guest Happiness) dijalankan di Postgres lokal dengan data buatan. Kolomnya sama dengan kontrak, jumlahnya sesuai, dan kategori isian bebas tidak ikut keluar. Belum ada yang dijalankan di database perusahaan.
- **Status:** fixture sintetis. Angka nyata menunggu R1 dan Issue #10.
- **Gerbang Luna:** analisis tanpa sumber yang tercatat kini ditahan, dan Guest Happiness tercatat sebagai data Operations. Datanya tetap tertutup untuk Luna sampai Issue #10 dijawab.
- **Tes:** Rust 206, Node 114, build produksi, dan 19 langkah E2E lulus. “Gerak” dijalankan sendirian.

## Paid Media dan funnel · 2 Januari 2027

- **Iklan:** Google Ads dan Meta Ads kini punya dua laporan. “Belanja dan klik” tetap tanpa konversi. “Hasil menurut platform” memuat konversi, biaya per konversi, ROAS, dan CPM, ditambah reach, biaya per chat, hook rate, dan hold rate untuk Meta. Nilainya selalu disebut menurut platform yang mencatatnya.
- **Funnel:** website dihitung dari sesi, WhatsApp dari percakapan. Keduanya tidak disambung ke booking VHP, dan data yang tahapnya lebih besar daripada tahap sebelumnya ditolak.
- **W4:** 28 November sampai 5 Desember 2026 tidak dipakai sebagai pembanding WhatsApp, karena penandaan percakapan mati.
- **Kesalahan yang diperbaiki:** baris iklan tanpa kolom wajib dulu dibaca sebagai kosong. Sekarang ditolak.
- **Perubahan tes:** Meta Ads kini punya data contoh, jadi pemeriksaan “alasan Meta Ads tampil” dipindah ke tes mode nyata dan berlaku untuk keempat sumber.
- **Status:** fixture sintetis. Angka nyata menunggu A1, A2, S2, dan D. Data website dan WhatsApp punya izin Luna sendiri dan masih ditolak.

## Operations dan B2B · 2 Januari 2027

- **Operations:** kini memuat kamar siap jual 14 malam ke depan, kamar in-house tujuh malam terakhir, dan daftar malam yang perlu diperiksa. Ketersediaan baru ada untuk Uluwatu, karena Daily Forecast hanya dicatat untuk properti itu.
- **B2B:** ditambah langkah yang belum selesai menurut tenggat, jenis akun, tahap kerja sama travel agent, dan beban per pemilik. Aturannya C4 sampai C6.
- **Diperiksa pada data nyata:** Operations Uluwatu lolos validasi dan terbit dengan lima bagian. Dua dari tujuh malam in-house kosong karena belum ditarik, dan tampil kosong, bukan nol.
- **Status:** B2B masih fixture sintetis dan menunggu C. Kotak masuk GRÜN Mail menunggu C3. Tidak ada email yang dikirim dan CRM tidak diubah.

## Koordinator dan A2A · 2 Januari 2027

- **Loop rekomendasi:** manager menyetujui atau menolak rekomendasi lewat Tanya Koordinator. Keputusan mendapat kode, angka saat diusulkan ikut disimpan, dan hasilnya dicatat kemudian. Tidak ada tindakan yang dijalankan.
- **Bersamaan:** dua topik dalam satu pesan dibaca dua agen pada saat yang sama. Sebelumnya topik kedua tidak dijawab. Tugas yang memerlukan hasil agen lain menunggu hasil itu.
- **Prioritas:** pertanyaan manager mendahului tugas A2A di antrean Luna, dan tiga tempat antrean selalu tersisa untuk manager.
- **Jejak:** setiap perubahan status tugas tersimpan di `metadata.trail`. Tugas lama tanpa jejak tetap terbaca.
- **Percobaan ulang:** pembacaan LinkedIn dan Drive diulang sekali bila jaringannya putus atau servernya menjawab 5xx. Unggahan, login, VHP, dan permintaan berbayar tidak diulang.
- **Batasan:** kantor memakai satu PIN, jadi keputusan belum menyebut nama orangnya.

## Pasar, jam booking, dan kotak masuk · 2 Januari 2027

- **Empat analisis baru di fungsi yang sudah ada:** Hour by Hour, hotel pembanding, peringkat OTA, dan antrean kotak masuk. Masing-masing menjadi pilihan “Laporan”, tanpa halaman baru.
- **Status:** semuanya fixture sintetis dengan kontrak data sendiri. Tanpa sumber, panel dan Koordinator hanya menyebut apa yang ditunggu: E, P3 dan P5, P6, dan C3.
- **Kesalahan yang diperbaiki sebelum terbit:** pada malam yang pembandingnya hampir habis, tidak ada median, tetapi laporan sempat menyebut harga kita tidak di bawah median. Malam seperti itu kini disebut belum dapat dibandingkan.
- **Grafik garis per jam:** sumbu waktu kini menerima jam yang berurutan, selain hari dan bulan. Jam yang belum berjalan tetap kosong.
- **Kode definisi:** kode loop rekomendasi berubah dari L1–L3 menjadi J1–J3, karena L1 dan L2 sudah dipakai untuk Live Now dan Strength of the Day.

## Kode per orang dan jejak akses · 2 Januari 2027

- **Baru, belum dipakai:** `scripts/orang.py` membuat kode delapan angka untuk setiap orang dengan peran manager atau pembaca. Tanpa daftar itu perilaku kantor tidak berubah.
- **Hak:** setelah dipakai, hanya manager yang mencatat keputusan rekomendasi, dan namanya ikut tersimpan. PIN bersama hanya dapat membaca.
- **Jejak akses:** pembukaan, unduhan, pertanyaan, dan kode yang salah tercatat beserta waktu dan namanya. Kode, isi pertanyaan, dan angka tidak ikut.
- **Menunggu O6:** nama orangnya dan lama simpan jejaknya. Untuk server di jaringan, login perusahaan tetap diperlukan.

## Search term dan materi iklan · 2 Januari 2027

- **Google Ads:** pilihan “Search term dan headline” menampilkan kata yang layak dikecualikan, search term yang layak ditambahkan, tema headline yang menang, dan ROAS per negara, perangkat, serta jam. Akun iklan tidak pernah diubah.
- **Meta Ads:** pilihan “Materi iklan” membandingkan iklan yang datanya sudah cukup, pola per format dan setup, serta tiga lapis ROAS: menurut Meta, riil per penawaran, dan blended. Ketiganya tidak dijumlahkan.
- **Tanpa nilai konversi:** iklan Meta dibandingkan dengan biaya per chat. Iklan yang mahal disarankan diganti setelah penggantinya siap, bukan langsung dihentikan.
- **Data pribadi:** search term yang memuat email atau nomor telepon ditolak saat dibaca.
- **Status:** keduanya fixture sintetis. Menunggu S2, D, A1, dan tiga sasaran dari Marketing.
- **Jam yang mundur:** satu tes urutan arsip gagal sekali. Sebabnya jam WSL yang mundur sekitar 0,6 detik setiap setengah menit, jadi laporan baru bisa tercatat lebih tua. Diperbaiki di `backend/src/clock.rs`. Pada uji 1.900 laporan dengan empat kali jam mundur, kode lama salah menempatkan 100 laporan dan kode baru tidak satu pun. Tesnya tidak diubah.

## Pola isi konten · 2 Januari 2027

- **Social Media:** pilihan Metrik “Pola isi konten” menunjukkan subjek, pembuka video, teks, caption, hari, dan jam yang biasanya menang, dari skor terhadap kebiasaan akunnya sendiri. Tidak ada kontrol baru.
- **Terbukti atau dugaan:** pola disebut terbukti hanya bila menang di lebih dari satu brand atau lebih dari satu bulan. Tanda dengan kurang dari lima konten tidak ditampilkan.
- **Iklan Meta:** subjek gambarnya memakai daftar tanda yang sama, jadi polanya dapat dibandingkan dengan konten organik.
- **Skor Pinterest:** kini memakai bobotnya sendiri: klik pin 1, simpan 3, klik ke situs 4. Sebelumnya konten Pinterest tidak dapat dinilai.
- **Status:** fixture sintetis. Menunggu S1 dan S3, yaitu siapa yang memberi tanda. Gambar tidak dikirim ke model mana pun.
- **Tes tata letak:** langkah “Satu layar” pernah gagal sekali di tengah beban. Kolom laporan bergeser saat percakapan dibuka, dan tes mengukurnya setelah jeda tetap 500 ms. Pada 12 percobaan di bawah beban posisi akhirnya selalu benar, tetapi gerakannya bisa berlangsung sampai 1,2 detik. Tes kini menunggu gerakannya selesai. Pemeriksaannya tidak diubah.

## Handoff: validasi data nyata dan kesiapan produksi · 2 Januari 2027, malam

**Status target:** lima naik ke siap digunakan manager (susunan laporan, PDF dan HTML, arsip, notifikasi, log). LinkedIn naik ke tervalidasi. Tiga baris lain kini tampil dengan data nyata: YoY, kajian lintas agen, dan jadwal. Rincian dan bukti rekonsiliasinya di [traceability matrix](contracts/traceability-matrix.md#acceptance-testing).

- **O4:** tugas Windows terpasang dan dipicu sekali tanpa proses ganda. Belum terbukti pada login Windows berikutnya.
- **Briefing 08:05 dan 13:05 WITA 2 Januari tidak berjalan**, karena WSL mati dari 03:54 sampai 19:29 WITA. Run 19:05 selesai dari timer dan menerbitkan `2027-01-02.2`. Versi `2027-01-02.1` dibuat pukul 00:11 dari kantor yang dibuka di browser. `briefing_job.py --status` kini menyebut asal setiap versi dan sebab jadwal yang terlewat.
- **Sales & Pick Up:** hari yang ditarik sebelum selesai tidak lagi dibandingkan, dan halaman dibuka pada hari lengkap terakhir. Pilihan periode **7 hari sampai …** tampil selama kemarin belum ditarik.
- **VHP:** setiap penarikan membaca ulang tujuh hari terakhir dengan jumlah request yang sama. Tetap dry-run: belum ada jawaban G2 dan G3.
- **Koordinator:** enam kajian lintas agen dan loop rekomendasi lengkap dengan prediksi, eksperimen, tingkat tepat, dan keyakinan. Belum ada keputusan nyata dari manager.
- **Cadangan:** salinan AES-256 dibuat dan dibuka kembali. Kuncinya perlu disalin Glen ke pengelola sandi. Tidak ada yang dikirim ke luar laptop.
- **Peran:** administrator, manager, dan pembaca diuji terpisah. Belum dipakai.
- **Tidak berubah:** `:3101`, `:43102`, Lenovo, dan database. Luna tetap mati.

**Berikutnya:** semua keputusan yang tersisa ada di satu [daftar](contracts/data-access-request.md#daftar-permintaan). Setelah Windows dimulai ulang, jalankan `python3 scripts/operasi.py --setelah-mulai-ulang`.

## Handoff: audit file acuan dan koreksi Pricing · 2 Januari 2027, malam

Semua 68 target diperiksa ulang terhadap 12 file acuan. Hasil per berkas, jadwal, dan persyaratan yang diganti ada di [audit kesesuaian](contracts/traceability-matrix.md#audit-kesesuaian). Tingkat target tidak berubah, karena belum ada akses atau pengesahan baru.

- **Harga tampil:** kini dipantau tanpa menunggu booking engine. Setiap penjual punya harga, selisih nominal, selisih persen, dan status Undercut, Parity, atau Website unggul. Syarat extranet OTA dicabut dari P4 dan P6.
- **Kalender 90 malam:** satu baris per properti. Memilih satu malam mengganti harga penjual di laporan yang sama. Filter “Malam inap” ditambahkan di baris filter yang ada, tanpa halaman, panel, atau menu baru.
- **Pengambilan harga:** penjadwal dengan batas kuota sudah ditulis dan diuji terhadap server tiruan. Belum dipasang, dan tidak ada pencarian SerpApi yang dijalankan. Menunggu P3: jadwal Brief memerlukan 3.510 pencarian pada Januari, sedangkan paket Free 250.
- **Rank OTA:** parameter pencarian diperiksa per baris menurut Brief, perubahan dihitung dari Jumat yang sama, dan peta OTA × Jumat menjadi grafik utama. Datanya masih contoh, menunggu P6.
- **Social Media:** mengenal tujuh brand Brief, ditambah halaman GRÜN Resorts. Yang punya akun tersambung baru GRÜN Resorts dan Stilt Studios.
- **Standard pace:** rancangan view P1 merata-ratakan seluruh 2025, padahal Pricing Cockpit memakai bulan yang sama. Diperbaiki dan dicoba di Postgres sementara dengan data buatan. Belum dijalankan di database perusahaan.
- **Forecast (Y5):** Brief dan Pricing Cockpit memakai rumus berbeda. Revenue perlu memilih salah satunya.
- **Cacat lama yang diperbaiki:** dua penulisan briefing pada waktu ubah yang sama membuat versi lama terbaca dari memori, sehingga jeda coba-ulang salah dihitung. Ditemukan dari satu tes yang gagal sekali, lalu dimunculkan dengan pasti sebelum diperbaiki.
- **Tidak berubah:** `:3101`, `:43102`, Lenovo, dan database. VHP tetap dry-run dan Luna tetap mati.

**Berikutnya:** P3 membuka pemantauan harga harian dan uji lima hari berturut-turut. Setelah diisi, jalankan [dua perintahnya](docs/operasional.md#mengizinkan-harga-google-hotels).
