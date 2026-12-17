# GRÜN AI Office Visual

Frontend kantor AI GRÜN: satu halaman, satu kantor isometrik open-plan (Three.js + Vite). Semua karakter bekerja di satu ruang besar tanpa sekat:

- **Sales & Marketing.** Sembilan agen di enam area divisi, dengan chat ke agen melalui backend. Area dibedakan secara halus lewat warna karpet dan papan nama kecil yang hampir duduk di lantai, menghadap kamera, dan di layar tepat sejajar dengan tengah karpet zonanya (diuji ≤ 12 px), bukan tembok. Divisi dengan dua agen ada di baris belakang dengan papan di lantai depan mejanya. Divisi dengan satu agen ada di baris depan dengan papan di antara lorong tengah dan kursi. Di ketiga ukuran layar, papan tidak menutupi meja, laptop, kursi, karakter yang duduk, maupun tag nama.
- **Operations & Performance.** Sudut kanan dengan aksen warnanya sendiri, layar laporan di dinding, dan karakter **Operations**. Klik karakter, atau tekan Enter/Space saat tag namanya fokus, untuk membuka briefing Operations: judul, sumber, tanggal bisnis, tiga prioritas teratas sesuai urutan `derived.priority`, dan penanda bahwa aturan masih usulan. Chat Operations sengaja belum tersedia sampai kontrak integrasinya ditetapkan.

Suasana kantor: meja rapat bundar dengan enam kursi, area sofa, rak buku, tanaman, coffee bar dengan dispenser air, jendela, jam dinding, dan dua layar laporan. Empat meja kosong (kursi dan meja saja, tanpa karakter dan label) disiapkan untuk agen berikutnya. Karakter mengetik di meja dan sesekali berjalan ke coffee bar atau meja rapat lalu kembali, lewat lorong yang tidak melewati furnitur. Paling banyak dua karakter meninggalkan meja pada saat yang sama, dan tiap karakter punya titik berhenti sendiri. Karakter melambai saat diklik.

Tata letak satu layar: top bar (tab agen, tombol **Laporan**, status), satu baris teks pembuka ringkas, lalu kanvas kantor selebar mungkin. Saat awal dibuka, seluruh ruang dipaskan ke kanvas. Di atas kepala karakter hanya ada tag kecil berisi titik status dan nama. Panel muncul satu per satu di slot kanan (chat, briefing Operations, atau laporan), masing-masing dengan tombol tutup. Saat panel terbuka, kanvas menyempit dan ruang dipaskan ulang, sehingga panel tidak pernah menutupi area kerja. Tab yang tidak muat dipindah utuh ke menu **Lainnya**, jadi tidak ada teks tab yang terpotong. `#<id-agen>` (misalnya `#coordinator`) membuka chat agen. Tautan lama `#lantai-N` dialihkan ke tampilan biasa. Ukuran yang diuji: 1366×768, 1440×900, dan 1920×1080. Di WebGL tanpa GPU (SwiftShader/llvmpipe), rasio piksel 1:1 dan peta bayangan diperkecil supaya animasi tetap lancar.


Repo ini **berdiri sendiri**: frontend, backend lokal Node (`server/`), fixture sintetis, dan mock Luna. Membangun, menjalankan, dan menguji Visual tidak memerlukan checkout [`geestg/grun-ai-office`](https://github.com/geestg/grun-ai-office), Rust/cargo, runtime di Asus, merge PR di repo inti, atau kredensial apa pun. Repo inti hanya menjadi acuan baca untuk kontrak HTTP (snapshot di `contracts/`) dan roster (salinan di `shared/roster.json`).

## Arsitektur

```
browser ──► Vite (dev, :5173) ──proxy /api, /.well-known──► backend lokal server/ (:4310) ──► Luna (OpenAI-compatible)
                                                                │                               └─ bawaan: mock Luna lokal (loopback, port bebas)
            npm start: backend lokal juga melayani dist/ ◄──────┤
                                                                └─ laporan: test/fixtures/*.json (sintetis)
```

- **`server/app.mjs`**: backend HTTP dengan Node murni (`node:http`, `fetch`), tanpa dependensi tambahan. Melayani kontrak yang dipakai frontend: `/api/config`, `/api/verify` (kode akses lewat `x-access-code` atau `Authorization: Bearer`), `/api/office/rooms/{sales-marketing|operations-performance}/report`, `/api/agents`, `/api/chat` (SSE), `/api/a2a/{agent}/agent-card.json`, `POST /api/a2a/{agent}` (JSON-RPC, `SendMessage` dan `GetTask`), dan `/.well-known/agent-card.json`. Status, pesan galat, dan header (`x-content-type-options`, `referrer-policy`, `www-authenticate`, header SSE) mengikuti backend Rust di SHA acuan. Origin asing ditolak 403, dan body dibatasi 100 KiB.
- **`server/luna.mjs`**: klien Luna untuk API chat completions yang kompatibel dengan OpenAI (streaming). Base URL dari `LUNA_BASE_URL`, kunci hanya dari `LUNA_API_KEY`. HTTP tanpa TLS hanya diizinkan ke loopback.
- **`server/mock-luna.mjs`**: mock Luna loopback dengan balasan tetap. Dinyalakan otomatis bila `LUNA_BASE_URL` kosong.
- **`server/index.mjs`**: membaca env (dan `.env` bila ada), menyalakan mock bila perlu, lalu backend. Port bawaan **4310**, bukan 3001 atau 9121 yang dipakai runtime Ops.
- **`scripts/dev.mjs`**: `npm run dev`. Menyalakan backend lokal dan mock Luna di satu proses, lalu Vite yang mem-proxy ke backend itu. Ctrl-C menghentikan semuanya.

Node dipilih karena sudah menjadi prasyarat Vite. Tidak ada toolchain atau paket baru, backend bisa diuji in-process oleh `node --test`, dan klien SSE/OpenAI cukup dengan `fetch` bawaan.

## Kontrak dan asal salinan

| Hal | Nilai |
| --- | --- |
| Kontrak HTTP | `contracts/backend-220b58e.json`, snapshot status, header, dan bentuk JSON dari backend Rust `geestg/grun-ai-office` @ `220b58e7aa1e4ae4d7f18c554b42c0a6d044fe1a` (draft PR #15). Dibaca, tidak disalin. `test/backend-contract.test.js` menguji backend lokal terhadap snapshot ini. |
| Roster | `shared/roster.json`, salinan persis dari `geestg/grun-ai-office` `main` @ `d6473a679695bfef39f77d94ce0044a377bfd800` (identik dengan 220b58e, sha256 `64ea5da9…150b`). Perubahan roster PR #17 (Paritas Tarif) **belum** diterapkan. |
| Fixture laporan | `test/fixtures/`: `sales-marketing.json` dan `operations-performance.json` dari `backend/fixtures/hermes-*-report.json`, serta `operations-lengkap.json` dan `operations-gagal-dibaca.json` dari `rooms/operations-performance/fixtures/derived/`. Semua sintetis, dengan sha256 tercatat di snapshot. |
| Laporan ruang | `GET /api/office/rooms/{room}/report`, dengan `room` = `sales-marketing` atau `operations-performance`. Keduanya tampil di panel **Laporan** (tab per ruang) dan di layar dinding kantor. `OPS_FIXTURE` memilih fixture Operations. |
| Akses | Kode akses kantor (`ACCESS_CODE`) lewat header `x-access-code`. Token ruang Hermes tidak pernah ada di repo ini maupun di browser. |
| Peta ruang | `shared/floors.json` khusus milik Visual: zona laporan dan karakter Operations, yang tidak termasuk agen backend dan tidak punya chat. |

Panel laporan hanya menampilkan field yang ada (`title`, `source`, `report`, `synthetic`, `fixture_id`, `property`, `business_date`, `read_at`, `sources`, `derived.rules_status`, `derived.priority`). Panel tidak menghitung ulang angka.

Untuk memperbarui roster atau kontrak: ubah dulu di repo inti, salin `shared/roster.json` apa adanya, perbarui SHA dan sha256 di `contracts/`, lalu jalankan `npm test`. Tes gagal bila salinan berubah tanpa pencatatan.

## Menjalankan

Prasyarat: Node ≥ 22.12 dan npm. Tidak ada prasyarat lain.

```sh
git clone https://github.com/datagrun/grun-ai-office-visual.git
cd grun-ai-office-visual
npm ci
npm run dev      # backend lokal :4310 + mock Luna + Vite http://127.0.0.1:5173
```

Produksi (build lalu backend lokal melayani `dist/` dan API dari satu port):

```sh
npm start        # = npm run build && node server/index.mjs → http://127.0.0.1:4310
npm run serve    # hanya server, memakai dist/ yang sudah ada
```

### Variabel env

Semua opsional (lihat `.env.example`, tanpa rahasia). Nilai bisa diberikan lewat env shell atau `.env` lokal yang tidak di-commit.

| Variabel | Bawaan | Arti |
| --- | --- | --- |
| `PORT` | `4310` | Port backend lokal. Jangan 3001/9121 di Lenovo (runtime Ops). |
| `HOST` | `127.0.0.1` | Alamat bind |
| `VITE_PORT` | `5173` | Port Vite untuk `npm run dev` |
| `ACCESS_CODE` | kosong | Kode akses kantor. Kosong berarti tanpa gerbang kode. |
| `ALLOWED_ORIGINS` | kosong | Origin tambahan, dipisah koma |
| `A2A_PUBLIC_URL` | `http://127.0.0.1:PORT` | URL di kartu agen A2A |
| `OPS_FIXTURE` | `operations-performance` | `operations-lengkap` atau `operations-gagal-dibaca` |
| `RATE_PER_MINUTE`, `DAILY_MAX_REQUESTS`, `MAX_TOKENS` | 15, 300, 1500 | Batas chat |
| `LUNA_BASE_URL` | kosong = mock lokal | Base URL API OpenAI-compatible, misalnya `https://api.openai.com/v1` |
| `LUNA_API_KEY` | kosong | Kunci model nyata. Hanya dari env, tidak pernah di-commit. |
| `LUNA_MODEL` | `gpt-6-luna` | Nama model |
| `GRUN_BACKEND_URL` | `http://127.0.0.1:PORT` | Hanya untuk `npm run dev:vite`/`preview` yang menunjuk backend lain |

- Bila `ACCESS_CODE` diisi, halaman meminta kode itu sebelum laporan dan chat terbuka.
- `LUNA_BASE_URL` jarak jauh tanpa `LUNA_API_KEY` membuat status "Luna belum diatur", dan chat menjawab dengan pesan galat.

## Pengujian

```sh
npm test         # unit + tes kontrak terhadap backend lokal (dinyalakan sendiri, port bebas); tidak ada tes yang dilewati
npm run build
npm run e2e      # backend lokal + mock Luna + Vite di port bebas
```

`npm run e2e` menjalankan `node server/index.mjs` dari direktori kerja sementara tanpa `.env`, dengan kode akses acak, `OPS_FIXTURE=operations-lengkap`, dan mock Luna loopback. Lalu ia memeriksa:

1. Laporan Sales & Marketing dan Operations & Performance lewat proxy Vite sama dengan `test/fixtures`, dan permintaan tanpa kode akses mendapat 401.
2. Chat Sales (Koordinator dan Social Media) selesai lewat proxy dengan balasan mock Luna.
3. Gerbang kode akses di browser: laporan tertahan sampai kode diketik, lalu laporan Sales terbuka.
4. `npm test` dengan tes kontrak diarahkan ke backend yang sedang berjalan.
5. DOM Chrome headless: kantor satu ruang dengan 10 tag karakter (9 agen + Operations), tab Kantor + 9 agen + Operations, tanpa sisa tampilan lantai (label lantai, label ruang, "Fokus lantai"). Panel laporan tersembunyi sampai tombol **Laporan** diklik, tetapi isinya sudah terbaca. `#lantai-2` dialihkan ke tampilan biasa, dan `#coordinator` membuka chat.
6. Interaksi nyata (klik mouse, tombol keyboard, ketik):
   - Klik karakter Operations di kanvas 3D membuka briefing dan karakternya melambai.
   - Isi briefing cocok dengan fixture: judul, sumber, tanggal, urutan tiga prioritas, aturan usulan, dan tidak ada input chat. Hanya satu panel yang terbuka.
   - Tombol tutup, Enter, Space, dan Esc membuka dan menutup panel, dengan fokus kembali ke tag karakter.
   - Klik karakter Social Media membuka chat dan karakternya melambai. Pesan yang diketik di chat Koordinator mendapat balasan mock Luna.
   - Dalam 60 detik ada karakter yang berjalan, dan paling banyak dua karakter meninggalkan meja.
7. Satu layar pada 1366×768, 1440×900, dan 1920×1080, dengan dan tanpa panel laporan:
   - Tidak ada elemen halaman yang saling menutupi.
   - Tidak ada teks tab yang terpotong (`scrollWidth <= clientWidth`), dan tab yang disembunyikan sama persis dengan isi menu **Lainnya**.
   - Teks pembuka tidak terpotong, dan halaman tidak bisa digulir.
   - Sepuluh tag nama karakter yang duduk tidak saling menutupi dan semuanya ada di dalam kanvas.
   - Tujuh papan nama zona minimal 48 × 10 px dan tidak tertutup tag nama karakter mana pun. Uji unit `test/layout.test.js` juga memeriksa bahwa kotak layar papan tidak bertumpuk dengan meja (beserta laptop), kursi, dan karakter yang duduk.
   - Seluruh ruang ada di dalam kanvas dan mengisi lebih dari 80% sisi terpanjangnya.
   - Panel laporan, briefing Operations (dibuka dari menu **Lainnya** di 1366), dan chat berada di slot kanan yang sama, tidak menutupi kanvas, hanya satu yang terbuka, dan masing-masing punya tombol tutup berikon. Semua ikon berukuran 18 px.
8. Screenshot `.e2e/sesudah-*.png`. Hasil lengkap ada di `.e2e/result.json`.

Chrome dicari otomatis, termasuk Chrome Windows dari WSL. Atur `CHROME` bila perlu. Langkah interaktif memakai `scripts/cdp-runner.ps1` (PowerShell Windows dan Chrome headless, port debug acak yang hanya terikat ke `127.0.0.1`). Tanpa Chrome atau di luar WSL, langkah DOM dan interaktif ditandai *dilewati*.

**Opsional, bukan syarat lulus:** menguji frontend terhadap backend Rust repo inti.

```sh
E2E_BACKEND=rust GRUN_CORE_DIR=/path/ke/grun-ai-office npm run e2e   # butuh cargo
```

### Versi yang diuji

| Komponen | Versi |
| --- | --- |
| Node / npm | v26.15.0 / 11.21.3 (minimum `engines`: Node 22.12) |
| Vite / three | 8.4.4 / 0.186.1 |
| Chrome | Chrome Windows headless dari WSL2 |
| Kontrak / roster | backend `220b58e` / roster `d6473a6` |

### Hasil uji

| Uji | Hasil |
| --- | --- |
| `npm test`, backend lokal (`feat/backend-mandiri`) | 26 lulus, 0 dilewati |
| `npm run build` | lulus |
| `npm run e2e`, backend lokal + mock Luna (`feat/backend-mandiri`) | 8/8 langkah lulus, tes kontrak 26/26 |
| `npm run e2e`, backend Rust `220b58e` (draft PR #15), kantor satu ruang (PR #4) | 8/8 langkah lulus, tes kontrak 12/12 |
| Migrasi awal (Visual `b670a95`) | 7/7 langkah, tes kontrak 10/10 |

Hasil dari clone bersih (tanpa repo inti, tanpa cargo) dicatat di PR `feat/backend-mandiri`.

Batasan yang belum teruji: inferensi Luna yang sebenarnya (chat diuji dengan mock Luna), WebUI Hermes, dan browser selain Chrome Windows headless, termasuk layar sentuh atau mobile.

## Asal migrasi

Frontend ini dipindahkan dari `geestg/grun-ai-office`, branch `visual/ai-office-dua-lantai` @ `24f50dc82250ea83dcb99ccdbdb395daffcd1028` (draft PR [#14](https://github.com/geestg/grun-ai-office/pull/14), dibuat dari SHA fondasi `d6473a679695bfef39f77d94ce0044a377bfd800`, Issue [#12](https://github.com/geestg/grun-ai-office/issues/12)). Worktree dan branch sumber tetap tersedia sebagai riwayat migrasi.

Perubahan saat pindah:

- Peta lantai dipisah dari `roster.json` ke `shared/floors.json`.
- Alamat backend kini dapat diatur (`GRUN_BACKEND_URL`).
- Tes Node yang menyalakan backend diganti dengan tes kontrak dan `npm run e2e` terhadap checkout backend. Sejak branch `feat/backend-mandiri`, keduanya memakai backend lokal di `server/`.
- `concurrently` tidak dipakai. `npm run dev` menjalankan backend lokal dan Vite dari satu skrip Node.

## Integrasi nyata yang masih dibutuhkan

- **Luna nyata**: isi `LUNA_BASE_URL` dan `LUNA_API_KEY` dari rahasia mesin (bukan repo), lalu uji chat Sales dengan model sebenarnya.
- **Laporan dari sumber data yang disetujui untuk Lenovo**: backend lokal kini hanya melayani fixture sintetis. Sumber nyata (Hermes/Drive) dan izinnya diputuskan di repo inti dan Issue #12. Lenovo hanya untuk lingkup Operations.
- **Chat Operations**: menunggu kontrak integrasi. Agen Operations berjalan di Hermes dan belum ada di roster backend.
- **Roster Paritas Tarif**: diterapkan setelah PR #17 di repo inti di-merge, dengan menyalin roster baru dan memperbarui SHA/sha256 di `contracts/`.
- **Sales Production**: PR #16 di repo inti sebagai skill Revenue & Yielding di Agent 6. Sisa fiturnya ada di Issue #18.
- Kontrak acuan `220b58e` masih berupa draft PR #15. Setelah merge, perbarui snapshot ke SHA `main`.
- Frontend lama (`src/`, `index.html`) masih ada di repo inti. Keputusan menghapus atau mempertahankannya ada di Issue #12.
