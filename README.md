# GRÜN AI Office Visual

Frontend kantor AI GRÜN: satu halaman, satu gedung isometrik dua lantai (Three.js + Vite):

- **Lantai 1: Sales & Marketing.** Enam ruang divisi, sembilan agen, dan chat ke agen melalui backend.
- **Lantai 2: Operations & Performance.** Satu ruang Operations dengan papan laporan dan karakter **Operations**. Klik karakter, atau tekan Enter/Space saat tombol namanya fokus, untuk membuka panel laporan Operations. Panel menampilkan judul, sumber, tanggal bisnis, tiga prioritas teratas sesuai urutan `derived.priority`, dan penanda bahwa aturan masih usulan. Panel ditutup dengan tombol tutup atau Esc. Chat Operations sengaja belum tersedia sampai kontrak integrasinya ditetapkan.

Lantai 2 ditumpuk di atas lantai 1 seperti gedung yang dibelah, dan kedua lantai selalu terlihat. Tiap lantai punya pelat, label, dan warna aksen sendiri. Klik lantai di kanvas, label lantainya, atau tombol "Fokus lantai" di kiri untuk memfokuskannya: lantai itu diperbesar dan disorot, lantai lain diredupkan. Hover pada lantai lain memberi pratinjau sorotan, dan hover pada ruang menampilkan label lengkap (nama anggota).

Tata letak halaman berupa grid tiga kolom yang tidak saling menutupi: teks pembuka dan indikator lantai di kiri, gedung di tengah, kartu laporan lantai yang difokuskan di kanan. Panel briefing Operations dan chat memakai slot kanan yang sama, masing-masing dengan tombol tutup. Tab agen di atas dikelompokkan per lantai (L1 Sales & Marketing, L2 Operations) dan bergulir halus dengan tombol geser bila tidak muat. Lantai 2 dapat dibuka langsung dengan `#lantai-2`, dan `#<id-agen>` (misalnya `#coordinator`) membuka chat agen di lantai 1. Ukuran yang diuji: 1366×768, 1440×900, dan 1920×1080.

Repo ini **hanya frontend**. Backend Rust, profil Hermes, roster agen, dan kontrak laporan bersama tetap ada di repo privat [`geestg/grun-ai-office`](https://github.com/geestg/grun-ai-office). Backend dijalankan sebagai layanan terpisah, lalu Vite meneruskan `/api` dan `/.well-known` ke sana.

## Kontrak dengan backend

| Hal | Nilai |
| --- | --- |
| Alamat backend | `GRUN_BACKEND_URL`, default `http://127.0.0.1:3001` (lihat `.env.example`) |
| Laporan lantai | `GET /api/office/rooms/{room}/report`, dengan `room` = `sales-marketing` (lantai 1) atau `operations-performance` (lantai 2) |
| Isi laporan | JSON yang sama dengan yang dibaca Hermes melalui `read_room_report` (`GET /api/hermes/rooms/{room}/report`) |
| Akses | Kode akses kantor (`ACCESS_CODE` backend) melalui header `x-access-code`. Token ruang Hermes tidak pernah dipakai di browser. |
| Mode data | Hanya fixture sintetis (`GRUN_HERMES_FIXTURE=1`). Di luar mode fixture, backend mengembalikan 503 dan tidak membaca Drive. |
| Chat dan agen | `/api/config`, `/api/verify`, `/api/chat` (SSE), `/api/agents`, A2A di `/api/a2a/*`, tidak berubah dari backend |
| Roster | `shared/roster.json` adalah salinan persis dari `shared/roster.json` di backend. Peta lantai dan karakter Operations ada di `shared/floors.json`, khusus milik Visual. Karakter Operations tidak termasuk agen backend dan tidak punya chat. |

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

- Tanpa `GRUN_HERMES_OPERATIONS_FIXTURE_FILE`, lantai 2 menampilkan Morning Board sintetis bawaan backend.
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

1. Laporan lantai 1 dan lantai 2 lewat proxy Vite sama dengan `test/fixtures`, dan permintaan tanpa kode akses mendapat 401.
2. Chat Sales (Koordinator dan Social Media) selesai lewat proxy.
3. `npm test` dengan tes kontrak aktif: laporan, 401, agen backend sama dengan roster, dan `roster.json` identik dengan backend.
4. Gerbang kode akses di browser: laporan tertahan sampai kode diketik, lalu laporan Sales terbuka.
5. DOM Chrome headless: lantai 1 menampilkan Sales & Marketing beserta laporannya, lantai 2 menampilkan Operations & Performance dengan 7 sumber, `#lantai-9` kembali ke lantai 1, dan `#coordinator` membuka panel chat.
6. Interaksi nyata (klik mouse, tombol keyboard, ketik):
   - Karakter Operations terlihat, dan klik di kanvas 3D membuka panel.
   - Isi panel cocok dengan fixture: judul, sumber, tanggal, urutan tiga prioritas, aturan usulan, dan tidak ada input chat.
   - Tombol tutup, Enter, Space, dan Esc membuka dan menutup panel, dengan fokus kembali ke tombol karakter.
   - Tombol fokus lantai 1 kembali ke Sales (karakter Operations tetap terlihat, diredupkan), lalu pesan yang diketik di chat Koordinator mendapat balasan.
7. Gedung dua lantai pada 1366×768, 1440×900, dan 1920×1080: teks pembuka, gedung, kartu laporan, top bar, dan status GPT-6 Luna tidak bertumpuk; tab dikelompokkan per lantai dan tidak terpotong tanpa tombol geser; label lantai berada di area gedung; tujuh label ruang tampil tanpa saling menumpuk. Lalu hover ruang menampilkan label lengkap, klik kanvas memfokuskan lantai 2 dan kembali ke lantai 1, kartu laporan bisa ditutup dan dibuka lagi, panel Operations dan chat berada di slot kanan yang sama tanpa menutupi gedung, dan semua ikon berukuran 18 px.
8. Screenshot `.e2e/lantai-{1,2}.png`, `.e2e/lantai-2-panel-operations.png`, dan `.e2e/sesudah-*.png` (tiga ukuran, fokus lantai 1 dan 2, panel Operations, chat). Hasil lengkap tersimpan di `.e2e/result.json`. Salinan untuk tinjauan ada di `docs/screenshots/sebelum/` dan `docs/screenshots/sesudah/`.

Chrome dicari otomatis, termasuk Chrome Windows dari WSL. Atur `CHROME` bila perlu. Tanpa Chrome, langkah DOM ditandai *dilewati*.

Langkah interaktif (4, 6, dan 7) memakai `scripts/cdp-runner.ps1`: PowerShell Windows meluncurkan Chrome headless dengan port debug acak yang hanya terikat ke `127.0.0.1` Windows, lalu menghapus profil sementaranya. Langkah ini butuh WSL dengan Chrome Windows. Di lingkungan lain, langkah tersebut ditandai *dilewati*.

### Hasil uji

| Uji | Hasil |
| --- | --- |
| `npm test` tanpa backend | 11 lulus, 4 dilewati (kontrak backend) |
| `npm run build` | lulus |
| `npm run e2e`, backend `220b58e` (draft PR #15), gedung dua lantai | 10/10 langkah lulus, tes kontrak 12/12 |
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
- Chat Operations di lantai 2 menunggu kontrak integrasi. Agen Operations berjalan di Hermes dan belum ada di roster backend.
- Frontend lama (`src/`, `index.html`) masih ada di repo inti. Keputusan menghapus atau mempertahankannya ada di Issue #12.
