# GRÜN AI Office Visual

Frontend kantor AI GRÜN: satu halaman, satu kantor isometrik open-plan (Three.js + Vite). Semua karakter bekerja di satu ruang besar tanpa sekat:

- **Sales & Marketing.** Sembilan agen di enam area divisi, dengan chat ke agen melalui backend. Area dibedakan secara halus lewat warna karpet dan papan nama kecil yang hampir duduk di lantai, menghadap kamera, dan di layar tepat sejajar dengan tengah karpet zonanya (diuji ≤ 12 px), bukan tembok. Divisi dengan dua agen ada di baris belakang dengan papan di lantai depan mejanya. Divisi dengan satu agen ada di baris depan dengan papan di antara lorong tengah dan kursi. Di ketiga ukuran layar, papan tidak menutupi meja, laptop, kursi, karakter yang duduk, maupun tag nama.
- **Operations & Performance.** Sudut kanan dengan aksen warnanya sendiri, layar laporan di dinding, dan karakter **Operations**. Klik karakter, atau tekan Enter/Space saat tag namanya fokus, untuk membuka briefing Operations: judul, sumber, tanggal bisnis, tiga prioritas teratas sesuai urutan `derived.priority`, dan penanda bahwa aturan masih usulan. Chat Operations sengaja belum tersedia sampai kontrak integrasinya ditetapkan.

Suasana kantor: meja rapat bundar dengan enam kursi, area sofa, rak buku, tanaman, coffee bar dengan dispenser air, jendela, jam dinding, dan dua layar laporan. Empat meja kosong (kursi dan meja saja, tanpa karakter dan label) disiapkan untuk agen berikutnya. Karakter mengetik di meja dan sesekali berjalan ke coffee bar atau meja rapat lalu kembali, lewat lorong yang tidak melewati furnitur. Paling banyak dua karakter meninggalkan meja pada saat yang sama, dan tiap karakter punya titik berhenti sendiri. Karakter melambai saat diklik.

Tata letak satu layar: top bar (tab agen, tombol **Laporan**, status), satu baris teks pembuka ringkas, lalu kanvas kantor selebar mungkin. Saat awal dibuka, seluruh ruang dipaskan ke kanvas. Di atas kepala karakter hanya ada tag kecil berisi titik status dan nama. Panel muncul satu per satu di slot kanan (chat, briefing Operations, atau laporan), masing-masing dengan tombol tutup. Saat panel terbuka, kanvas menyempit dan ruang dipaskan ulang, sehingga panel tidak pernah menutupi area kerja. Tab yang tidak muat dipindah utuh ke menu **Lainnya**, jadi tidak ada teks tab yang terpotong. `#<id-agen>` (misalnya `#coordinator`) membuka chat agen. Tautan lama `#lantai-N` dialihkan ke tampilan biasa. Ukuran yang diuji: 1366×768, 1440×900, dan 1920×1080. Di WebGL tanpa GPU (SwiftShader/llvmpipe), rasio piksel 1:1 dan peta bayangan diperkecil supaya animasi tetap lancar.

Repo ini **hanya frontend**. Backend Rust, profil Hermes, roster agen, dan kontrak laporan bersama tetap ada di repo privat [`geestg/grun-ai-office`](https://github.com/geestg/grun-ai-office). Backend dijalankan sebagai layanan terpisah, lalu Vite meneruskan `/api` dan `/.well-known` ke sana.

## Kontrak dengan backend

| Hal | Nilai |
| --- | --- |
| Alamat backend | `GRUN_BACKEND_URL`, default `http://127.0.0.1:3001` (lihat `.env.example`) |
| Laporan ruang | `GET /api/office/rooms/{room}/report`, dengan `room` = `sales-marketing` atau `operations-performance`. Keduanya tampil di panel **Laporan** (tab per ruang) dan di layar dinding kantor. |
| Isi laporan | JSON yang sama dengan yang dibaca Hermes melalui `read_room_report` (`GET /api/hermes/rooms/{room}/report`) |
| Akses | Kode akses kantor (`ACCESS_CODE` backend) melalui header `x-access-code`. Token ruang Hermes tidak pernah dipakai di browser. |
| Mode data | Hanya fixture sintetis (`GRUN_HERMES_FIXTURE=1`). Di luar mode fixture, backend mengembalikan 503 dan tidak membaca Drive. |
| Chat dan agen | `/api/config`, `/api/verify`, `/api/chat` (SSE), `/api/agents`, A2A di `/api/a2a/*`, tidak berubah dari backend |
| Roster | `shared/roster.json` adalah salinan persis dari `shared/roster.json` di backend. Peta ruang laporan dan karakter Operations ada di `shared/floors.json`, khusus milik Visual (nama file dipertahankan; `level` tidak lagi dipakai untuk tampilan). Karakter Operations tidak termasuk agen backend dan tidak punya chat. |

Panel laporan hanya menampilkan field yang ada (`title`, `source`, `report`, `synthetic`, `fixture_id`, `property`, `business_date`, `read_at`, `sources`, `derived.rules_status`, `derived.priority`). Panel tidak menghitung ulang angka.

### Dependensi backend yang masih terbuka

Endpoint `/api/office/rooms/{room}/report` **belum ada di `main` backend**. Endpoint ini ada di draft PR [geestg/grun-ai-office#15](https://github.com/geestg/grun-ai-office/pull/15), branch `backend/office-report-endpoint`, SHA `220b58e7aa1e4ae4d7f18c554b42c0a6d044fe1a`. Sampai PR itu masuk `main`, jalankan backend dari SHA tersebut. Dengan `main` (`d6473a6`), panel laporan menampilkan "Laporan ruang tidak dapat dibaca", sedangkan chat dan navigasi tetap jalan.

## Menjalankan dari checkout bersih

Prasyarat: Node ≥ 22.12, Rust stable (cargo), dan git. Akses baca ke kedua repo privat diperlukan.

```sh
# 1. Backend (repo inti) pada SHA yang sudah diuji
git clone https://github.com/geestg/grun-ai-office.git
cd grun-ai-office
git checkout 220b58e7aa1e4ae4d7f18c554b42c0a6d044fe1a   # draft PR #15; ganti dengan SHA main setelah merge
cargo build --locked --manifest-path backend/Cargo.toml

# Jalankan dengan fixture sintetis. Token hanya contoh lokal; buat sendiri dan jangan di-commit.
GRUN_HERMES_FIXTURE=1 \
GRUN_HERMES_OPERATIONS_FIXTURE_FILE="$PWD/rooms/operations-performance/fixtures/derived/lengkap.json" \
GRUN_HERMES_SALES_TOKEN="$(openssl rand -hex 24)" \
GRUN_HERMES_OPERATIONS_TOKEN="$(openssl rand -hex 24)" \
PORT=3001 backend/target/debug/grun-ai-office
```

Di terminal lain:

```sh
# 2. Frontend (repo ini)
git clone https://github.com/datagrun/grun-ai-office-visual.git
cd grun-ai-office-visual
npm ci
cp .env.example .env        # opsional; ubah GRUN_BACKEND_URL bila backend tidak di port 3001
npm run dev                 # http://127.0.0.1:5173
```

Backend memuat `.env` dari direktori kerjanya sendiri. Simpan kredensial, SQLite (`data/`), dan state Hermes hanya di perangkat masing-masing.

- Tanpa `GRUN_HERMES_OPERATIONS_FIXTURE_FILE`, sudut Operations menampilkan Morning Board sintetis bawaan backend.
- Bila backend memakai `ACCESS_CODE`, halaman meminta kode itu sebelum laporan dan chat terbuka.
- Chat memerlukan inferensi Luna di backend: `GRUN_RUST_OPENAI_API_KEY` atau mock loopback `GRUN_RUST_OPENAI_MOCK_URL`. Tanpa salah satunya, status menampilkan "GPT-6 Luna belum dikonfigurasi".
- Server dev Vite di port 5173 sudah diizinkan backend. Untuk `npm run build && npm run preview` (port 4173), tambahkan `ALLOWED_ORIGINS=http://127.0.0.1:4173` di backend.

## Pengujian

```sh
npm test                 # tes unit; tes kontrak backend dilewati tanpa GRUN_BACKEND_URL
npm run build
GRUN_CORE_DIR=/path/ke/grun-ai-office npm run e2e
```

`npm run e2e` membangun dan menjalankan backend dari `GRUN_CORE_DIR` pada SHA yang sedang di-checkout. Backend berjalan di direktori kerja sementara, sehingga tidak ada `.env` yang termuat. Uji ini memakai fixture sintetis, token dan kode akses acak, serta mock Luna loopback, lalu memeriksa:

1. Laporan Sales & Marketing dan Operations & Performance lewat proxy Vite sama dengan `test/fixtures`, dan permintaan tanpa kode akses mendapat 401.
2. Chat Sales (Koordinator dan Social Media) selesai lewat proxy.
3. `npm test` dengan tes kontrak aktif: laporan, 401, agen backend sama dengan roster, dan `roster.json` identik dengan backend.
4. Gerbang kode akses di browser: laporan tertahan sampai kode diketik, lalu laporan Sales terbuka.
5. DOM Chrome headless: kantor satu ruang dengan 10 tag karakter (9 agen + Operations), tab Kantor + 9 agen + Operations, tanpa sisa tampilan lantai (label lantai, label ruang, "Fokus lantai"). Panel laporan tersembunyi sampai tombol **Laporan** diklik, tetapi isinya sudah terbaca. `#lantai-2` dialihkan ke tampilan biasa, dan `#coordinator` membuka chat.
6. Interaksi nyata (klik mouse, tombol keyboard, ketik):
   - Klik karakter Operations di kanvas 3D membuka briefing dan karakternya melambai.
   - Isi briefing cocok dengan fixture: judul, sumber, tanggal, urutan tiga prioritas, aturan usulan, dan tidak ada input chat. Hanya satu panel yang terbuka.
   - Tombol tutup, Enter, Space, dan Esc membuka dan menutup panel, dengan fokus kembali ke tag karakter.
   - Klik karakter Social Media membuka chat dan karakternya melambai. Pesan yang diketik di chat Koordinator mendapat balasan.
   - Dalam 60 detik ada karakter yang berjalan, dan paling banyak dua karakter meninggalkan meja.
7. Satu layar pada 1366×768, 1440×900, dan 1920×1080, dengan dan tanpa panel laporan:
   - Tidak ada elemen halaman yang saling menutupi.
   - Tidak ada teks tab yang terpotong (`scrollWidth <= clientWidth`), dan tab yang disembunyikan sama persis dengan isi menu **Lainnya**.
   - Teks pembuka tidak terpotong, dan halaman tidak bisa digulir.
   - Sepuluh tag nama karakter yang duduk tidak saling menutupi dan semuanya ada di dalam kanvas.
   - Tujuh papan nama zona minimal 48 × 10 px dan tidak tertutup tag nama karakter mana pun. Uji unit `test/layout.test.js` juga memeriksa bahwa kotak layar papan tidak bertumpuk dengan meja (beserta laptop), kursi, dan karakter yang duduk.
   - Seluruh ruang (sudut lantai dan puncak dinding) ada di dalam kanvas dan mengisi lebih dari 80% sisi terpanjangnya.
   - Panel laporan, briefing Operations (dibuka dari menu **Lainnya** di 1366), dan chat berada di slot kanan yang sama, tidak menutupi kanvas, hanya satu yang terbuka, dan masing-masing punya tombol tutup berikon. Semua ikon berukuran 18 px.
8. Screenshot `.e2e/sesudah-*.png`: tiga ukuran, laporan, menu Lainnya, panel Operations, dan chat. Hasil lengkap tersimpan di `.e2e/result.json`. Salinan untuk tinjauan ada di `docs/screenshots/sesudah/`. Screenshot desain sebelumnya ada di `docs/screenshots/sebelum/` (sebelum gedung dua lantai).

Chrome dicari otomatis, termasuk Chrome Windows dari WSL. Atur `CHROME` bila perlu. Tanpa Chrome, langkah DOM ditandai *dilewati*.

Langkah interaktif (4, 6, dan 7) memakai `scripts/cdp-runner.ps1`: PowerShell Windows meluncurkan Chrome headless dengan port debug acak yang hanya terikat ke `127.0.0.1` Windows, lalu menghapus profil sementaranya. Langkah ini butuh WSL dengan Chrome Windows. Di lingkungan lain, langkah tersebut ditandai *dilewati*.

### Hasil uji

| Uji | Hasil |
| --- | --- |
| `npm test` tanpa backend | 15 lulus, 4 dilewati (kontrak backend) |
| `npm run build` | lulus |
| `npm run e2e`, backend `220b58e` (draft PR #15), kantor satu ruang | 8/8 langkah lulus, tes kontrak 12/12 |
| `npm run e2e`, backend `220b58e`, gedung dua lantai (`e89275d`, digantikan) | 10/10 langkah lulus, tes kontrak 12/12 |
| `npm run e2e`, backend `220b58e`, sebelum gedung dua lantai | 9/9 langkah lulus (dua kali berturut-turut), tes kontrak 12/12 |
| Migrasi awal (Visual `b670a95`) | 7/7 langkah, tes kontrak 10/10 |
| `npm run e2e`, backend `d6473a6` (`main`) saat migrasi | laporan lantai gagal 404, sesuai dugaan karena endpoint belum ada. Chat dan navigasi lulus. |

Batasan yang belum teruji:

- WebUI Hermes dan inferensi Luna yang sebenarnya. Chat diuji dengan mock Luna.
- Uji interaktif di browser selain Chrome Windows headless, serta di layar sentuh atau mobile.

## Asal migrasi

Frontend ini dipindahkan dari `geestg/grun-ai-office`, branch `visual/ai-office-dua-lantai` @ `24f50dc82250ea83dcb99ccdbdb395daffcd1028` (draft PR [#14](https://github.com/geestg/grun-ai-office/pull/14), dibuat dari SHA fondasi `d6473a679695bfef39f77d94ce0044a377bfd800`, Issue [#12](https://github.com/geestg/grun-ai-office/issues/12)). Worktree dan branch sumber tetap tersedia sebagai riwayat migrasi.

Perubahan saat pindah:

- Peta lantai dipisah dari `roster.json` ke `shared/floors.json`.
- Alamat backend kini dapat diatur (`GRUN_BACKEND_URL`).
- Tes Node yang menyalakan backend diganti dengan tes kontrak dan `npm run e2e` terhadap checkout backend.
- `concurrently` tidak dipakai lagi karena backend berjalan terpisah.

## Yang masih terbuka

- Merge draft PR backend #15, lalu ganti SHA backend di atas dengan SHA `main`.
- Chat Operations menunggu kontrak integrasi. Agen Operations berjalan di Hermes dan belum ada di roster backend.
- Frontend lama (`src/`, `index.html`) masih ada di repo inti. Keputusan menghapus atau mempertahankannya ada di Issue #12.
