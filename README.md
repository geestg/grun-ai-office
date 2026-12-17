# GRÜN AI Office Visual

Frontend kantor AI GRÜN dalam dua lantai 3D (Three.js + Vite):

- **Lantai 1: Sales & Marketing.** Enam ruang divisi, sembilan agen, dan chat ke agen melalui backend.
- **Lantai 2: Operations & Performance.** Satu ruang Operations dengan papan laporan.

Setiap lantai menampilkan laporan ruangnya di panel kanan bawah dan di papan 3D. Tombol lantai ada di kiri bawah. Lantai 2 juga dapat dibuka langsung dengan `#lantai-2`, dan `#<id-agen>` (misalnya `#coordinator`) membuka chat agen di lantai 1.

Repo ini **hanya frontend**. Backend Rust, profil Hermes, roster agen, dan kontrak laporan bersama tetap ada di repo privat [`geestg/grun-ai-office`](https://github.com/geestg/grun-ai-office) milik Asus, yang dari sisi Visual hanya dibaca. Backend dijalankan sebagai layanan terpisah, lalu Vite meneruskan `/api` dan `/.well-known` ke sana.

## Kontrak dengan backend

| Hal | Nilai |
| --- | --- |
| Alamat backend | `GRUN_BACKEND_URL`, default `http://127.0.0.1:3001` (lihat `.env.example`) |
| Laporan lantai | `GET /api/office/rooms/{room}/report`, dengan `room` = `sales-marketing` (lantai 1) atau `operations-performance` (lantai 2) |
| Isi laporan | JSON yang sama dengan yang dibaca Hermes melalui `read_room_report` (`GET /api/hermes/rooms/{room}/report`) |
| Akses | Kode akses kantor (`ACCESS_CODE` backend) melalui header `x-access-code`. Token ruang Hermes tidak pernah dipakai di browser. |
| Mode data | Hanya fixture sintetis (`GRUN_HERMES_FIXTURE=1`). Di luar mode fixture, backend mengembalikan 503 dan tidak membaca Drive. |
| Chat dan agen | `/api/config`, `/api/verify`, `/api/chat` (SSE), `/api/agents`, A2A di `/api/a2a/*`, tidak berubah dari backend |
| Roster | `shared/roster.json` adalah salinan persis dari `shared/roster.json` di backend. Peta lantai ada di `shared/floors.json`, khusus milik Visual. |

Panel laporan hanya menampilkan field yang ada (`title`, `source`, `report`, `synthetic`, `fixture_id`, `property`, `business_date`, `read_at`, `sources`, `derived.rules_status`, `derived.priority`). Panel tidak menghitung ulang angka.

### Dependensi backend yang masih terbuka

Endpoint `/api/office/rooms/{room}/report` **belum ada di `main` backend**. Endpoint ini ada di draft PR [geestg/grun-ai-office#15](https://github.com/geestg/grun-ai-office/pull/15), branch `backend/office-report-endpoint`, SHA `220b58e7aa1e4ae4d7f18c554b42c0a6d044fe1a`. Sampai PR itu masuk `main`, jalankan backend dari SHA tersebut. Dengan `main` (`d6473a6`), panel laporan menampilkan "Laporan ruang tidak dapat dibaca", sedangkan chat dan navigasi tetap jalan.

## Menjalankan dari checkout bersih

Prasyarat: Node ≥ 22.12, Rust stable (cargo), dan git. Akses baca ke kedua repo privat diperlukan.

```sh
# 1. Backend (repo inti milik Asus, hanya dibaca) pada SHA yang sudah diuji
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
4. DOM Chrome headless: lantai 1 menampilkan Sales & Marketing beserta laporannya, lantai 2 menampilkan Operations & Performance dengan 7 sumber, `#lantai-9` kembali ke lantai 1, dan `#coordinator` membuka panel chat.
5. Screenshot `.e2e/lantai-1.png` dan `.e2e/lantai-2.png`. Hasil lengkap tersimpan di `.e2e/result.json`.

Chrome dicari otomatis, termasuk Chrome Windows dari WSL. Atur `CHROME` bila perlu. Tanpa Chrome, langkah DOM ditandai *dilewati*.

### Hasil uji migrasi (16 Des 2026, Lenovo/WSL)

| Uji | Hasil |
| --- | --- |
| `npm test` tanpa backend | 6 lulus, 4 dilewati (kontrak backend) |
| `npm run build` | lulus |
| `npm run e2e`, backend `220b58e` (draft PR #15) | 7/7 langkah lulus, tes kontrak 10/10 |
| `npm run e2e`, backend `d6473a6` (`main`) | laporan lantai gagal 404, sesuai dugaan karena endpoint belum ada. Chat dan navigasi lulus. |

Batasan yang belum teruji:

- Klik kirim pesan di UI chat. Chat diuji di level HTTP lewat proxy, dan pembukaan panel diuji di DOM. Uji interaktif belum bisa dijalankan karena port debug Chrome tidak dibuka dari WSL.
- WebUI Hermes dan inferensi Luna yang sebenarnya.
- Gerbang kode akses di browser, yang saat ini diuji hanya di HTTP.

## Asal migrasi

Frontend ini dipindahkan dari `geestg/grun-ai-office`, branch `visual/ai-office-dua-lantai` @ `24f50dc82250ea83dcb99ccdbdb395daffcd1028` (draft PR [#14](https://github.com/geestg/grun-ai-office/pull/14), dibuat dari SHA fondasi `d6473a679695bfef39f77d94ce0044a377bfd800`, Issue [#12](https://github.com/geestg/grun-ai-office/issues/12)). Worktree dan branch sumber tetap tersedia sebagai riwayat migrasi.

Perubahan saat pindah:

- Peta lantai dipisah dari `roster.json` ke `shared/floors.json`.
- Alamat backend kini dapat diatur (`GRUN_BACKEND_URL`).
- Tes Node yang menyalakan backend diganti dengan tes kontrak dan `npm run e2e` terhadap checkout backend.
- `concurrently` tidak dipakai lagi karena backend berjalan terpisah.

## Yang masih terbuka

- Merge draft PR backend #15, lalu ganti SHA backend di atas dengan SHA `main`.
- Karakter dan chat Operations di lantai 2 belum dikerjakan. Agen Operations berjalan di Hermes dan belum ada di roster backend.
- Frontend lama (`src/`, `index.html`) masih ada di repo inti. Keputusan menghapus atau mempertahankannya ada di Issue #12.
