# GRÜN AI Office

Kantor AI lokal Sales & Marketing untuk GRÜN Resorts dan Stilt Studios. Delapan agen berbagi satu dasbor, antrean inferensi GPT-6 Luna, direktori kemampuan, dan penyimpanan tugas. Antarmuka 3D tetap dapat digunakan melalui tombol agen pada perangkat tanpa WebGL.

## Jalankan setelah clone

Prasyarat **Rust 1.88+** dengan Cargo, **Node.js 22.12+** untuk frontend Vite. Pada Windows, target Rust MSVC memerlukan Visual Studio Build Tools dengan workload **Desktop development with C++**. Untuk Windows, jalankan berikut di PowerShell.

```powershell
git clone https://github.com/geestg/grun-ai-office.git
cd grun-ai-office
Copy-Item .env.example .env
npm ci
npm run dev
```

Buka **http://127.0.0.1:5173**. Untuk inferensi Rust, atur `GRUN_RUST_OPENAI_API_KEY` dengan key khusus backend di luar Git. Di macOS/Linux, gunakan `cp .env.example .env` untuk menyalin konfigurasi. `START-WINDOWS.cmd` menyediakan cara lain untuk membangun dan menjalankan aplikasi di Windows.

Untuk menjalankan build lokal, gunakan `npm run build`, lalu `npm start`, dan buka **http://127.0.0.1:3001**. Perintah `npm start` membangun dan menjalankan backend Rust dalam profil release. Atur `PORT` untuk mengganti port backend. Untuk memakai gerbang Visual, atur `ACCESS_CODE` secara privat sebagai teks berisi tepat 4 angka, termasuk nol di depan. PIN kantor memberi akses laporan dan chat kedua ruang serta mengautentikasi API tugas. Backend mendengarkan di loopback. Inferensi memanggil API OpenAI jika key backend tersedia. Instalasi ini ditujukan untuk pilot satu host dengan satu ruang akses bersama.

## Direktori agen

| ID agen | Ruang | Tanggung jawab |
| --- | --- | --- |
| `coordinator` | Koordinasi | Memahami tujuan, menemukan spesialis, membagi pekerjaan, dan merangkum hasil. |
| `ota-rank` | Distribusi OTA | Visibilitas dan kondisi pengamatan hasil pencarian OTA. |
| `rate-parity` | Distribusi OTA | Membandingkan harga tampil Google Hotels dan memeriksa pasangan tarif OTA dengan booking engine. |
| `social-media` | Social Media | Analisis konten dan pengikut lintas akun organik. |
| `meta-ads` | Paid Media | Analisis kreatif, belanja, dan atribusi Meta Ads. |
| `google-ads` | Paid Media | Analisis kampanye, kata kunci, biaya, dan Purchase. |
| `revenue-yield` | Revenue & Yield | Memahami OTB, pickup, pace, ADR, RevPAR, dan proyeksi. |
| `grun-mail` | GRÜN Mail | Triage dan ringkasan email dari konten yang diberikan, serta draf untuk peninjauan manusia. |

Google Drive, LinkedIn, Instagram, WhatsApp, OTA, Ads, VHP, dan penyedia email merupakan konektor bisnis untuk tahap PRD. Pada fondasi ini, agen bekerja dengan teks dan data yang diberikan pengguna. Agen Mail dapat diminta mengolah contoh email yang ditempel. Pengiriman, perubahan status baca, dan akses kotak masuk belum tersedia.

## Cara agen berbagi tugas

- Ketik permintaan biasa dari agen mana pun. Planner GPT-6 Luna menghasilkan keputusan terstruktur. Backend memvalidasi agen tujuan dan membatasi satu tugas ke maksimal tiga spesialis. Jika data penting belum diberikan, agen bisa meminta klarifikasi.
- **Delegasi:** coba `/tim Susun pemeriksaan rank OTA dan paritas untuk Uluwatu`. Tugas turunan dijalankan berurutan. Agen pengusul merangkum hasil dan menandai hasil parsial jika satu spesialis gagal.
- **Handoff:** coba `/handoff mail-triage Buat ringkasan tindak lanjut dari email berikut: ...`. Gunakan ID skill atau agen. Agen tujuan menghasilkan jawaban akhir. Anak tugas mencatat agen pengirim, induk, dan konteks bersama. Pembatasan satu tingkat menjaga jumlah panggilan Luna dan mencegah siklus.
- Tanya Koordinator menampilkan perkembangan tugas. API dapat menemukan tugas berdasarkan agen dan konteks, memeriksa hasil, membatalkan tugas, dan melanjutkan tugas yang menunggu keterangan.
- Hasil dan status tugas disimpan per tugas di `data/tasks/` secara lokal. Atur `TASK_DATA_DIR` bila diperlukan. Format rekaman tugas kompatibel dengan backend sebelumnya. Hentikan proses sebelumnya saat beralih. Tugas yang tertinggal dalam status aktif saat restart ditandai gagal dan bisa diajukan kembali. Folder ini, konfigurasi rahasia, dan hasil build dikecualikan dari Git. Riwayat chat juga disimpan di browser.

## Pilot paritas tarif (Agent 2)

Kirim `/harga-tampil` dan JSON [fixture sintetis Google Hotels](backend/fixtures/google-hotels-snapshot.json) ke agen **Paritas Tarif**. Replay memakai satu snapshot dengan cakupan satu malam, dua dewasa, IDR, dan pasar Indonesia. Opsi bersponsor dan opsi lain digabung, penawaran berbeda dipertahankan, dan harga Situs Resmi berasal dari snapshot yang sama. Rentang ±2% termasuk kedua batas. Klasifikasi ditahan jika referensi hilang, basis harga tidak sebanding, atau harga resmi bertentangan. Kesetaraan syarat tarif perlu konfirmasi terpisah.

```sh
cargo run --locked --manifest-path backend/Cargo.toml -- --google-hotels-replay backend/fixtures/google-hotels-snapshot.json
cargo run --locked --manifest-path backend/Cargo.toml -- --google-hotels-plan 2026-12-21
```

CLI perencanaan menerima tanggal WITA dan menyusun 30 tanggal menginap per properti, atau 90 pada Senin, untuk Uluwatu, Canggu, dan Ubud. Kedua perintah berjalan secara lokal.

Buka agen **Paritas Tarif** dan kirim `/paritas` diikuti objek JSON dengan dua tarif, `ota` dan `direct`. Gunakan [fixture sintetis](backend/fixtures/rate-parity.json) sebagai contoh struktur tarif. Pemeriksaan berjalan di Rust tanpa konektor atau inferensi model. Gunakan nilai `null` bila sumber belum mengonfirmasi suatu kondisi.

- Gunakan nama atau ID yang sudah disamakan untuk `property` dan `roomType`, tanggal ISO di `checkIn` dan `checkOut`, serta kode mata uang tiga huruf kapital di `currency`.
- Isi `rooms` dan jumlah `adults` serta `children` per kamar untuk okupansi yang sama di semua kamar. Untuk tarif dengan anak, sertakan usia per kamar dalam `childAges`.
- Isi `package` dan `cancellationPolicy` dengan deskripsi yang sudah disamakan dari sumber. Kebijakan pembatalan harus mencakup tenggat, zona waktu, penalti, dan biaya pembatalan yang berlaku. Gunakan `publicRate: true` hanya untuk tarif publik tanpa syarat kelayakan khusus.
- Isi `stayTotalMinor` dengan seluruh total menginap untuk semua kamar dalam satuan terkecil mata uang. Isi `taxIncluded`, `serviceIncluded`, dan `mandatoryFeesIncluded` dengan `true` hanya jika masing-masing sudah terhitung dalam total atau sumber mengonfirmasi bahwa biayanya tidak dikenakan.

Selisih dihitung sebagai `(OTA − direct) ÷ direct × 100` hanya untuk tarif yang setara. **Parity** mencakup −2% hingga +2% secara inklusif berdasarkan rasio sebelum pembulatan. Di bawah −2% hasilnya **Undercut**, dan di atas +2% **Website unggul**. Perbedaan kondisi atau informasi yang kurang menghasilkan **Tidak dapat dibandingkan** dengan alasan spesifik, tanpa persentase.

`direct` dapat diganti `official`, yaitu satu pembacaan booking engine menurut [kontraknya](contracts/booking-engine-rates.md). Agen lalu memilih tarif resmi termurah yang semua syaratnya sama. Contohnya ada di [fixture ini](backend/fixtures/booking-engine-rates.json). Sumber aslinya menunggu P4, jadi belum ada tarif booking engine yang dibaca.

**Pilot Forest Cabin, Grün Uluwatu.** Untuk 20–21 Desember 2026, satu kamar dan dua dewasa, SwiftBook menampilkan Forest Cabin Room Only Rp1.300.000 dengan label *Tax Inclusive* pada 13 Desember pukul 23.40.21 WITA. Cakupan biaya layanan belum terkonfirmasi. Penawaran Forest Cabin dari Booking.com, Agoda, dan Trip.com di SerpApi Google Hotels pada pukul 23.39.37 WITA belum memastikan paket Room Only dan total termasuk pajak serta biaya layanan. Penawaran dengan pembatalan gratis hingga 14 Desember pukul 23.59 juga berbeda dari aturan direct yang mencantumkan penalti 100% dalam tujuh hari sebelum kedatangan dan biaya pembayaran 3% untuk pembatalan. Hasil pilot **Tidak dapat dibandingkan**. [SwiftBook resmi](https://www.swiftbook.io/inst/#home?propertyId=242NT4YAfjFdRqY2Pc4NDM=&JDRN=Y) · [SerpApi Google Hotels](https://serpapi.com/google-hotels-api)

## A2A JSON-RPC

Fondasi ini mengimplementasikan subset teks [A2A 1.0 JSON-RPC](https://a2a-protocol.org/v1.0.0/specification/) untuk komunikasi antaragen dan klien HTTP. Card menyatakan protokol dan kemampuan yang tersedia. Streaming di antarmuka menggunakan SSE aplikasi. Binding JSON-RPC melayani empat operasi berikut.

| Operasi | Alamat atau metode |
| --- | --- |
| Temukan Koordinator | `GET /.well-known/agent-card.json` |
| Cari spesialis berdasarkan skill | `GET /api/agents?skill=mail-triage` |
| Temukan card spesialis | `GET /api/a2a/grun-mail/agent-card.json` |
| Kirim dan lanjutkan tugas | `POST /api/a2a/:agentId`, metode `SendMessage` |
| Periksa, daftar, atau batalkan | Endpoint yang sama, metode `GetTask`, `ListTasks`, atau `CancelTask` |

Contoh di PowerShell setelah backend berjalan.

```powershell
$headers = @{ 'A2A-Version' = '1.0' }
# Jika ACCESS_CODE aktif, isi Authorization dengan bearer yang sesuai.
$body = @{
  jsonrpc = '2.0'
  id = 1
  method = 'SendMessage'
  params = @{
    message = @{
      role = 'ROLE_USER'
      messageId = [guid]::NewGuid().ToString()
      parts = @(@{ text = '/handoff mail-triage Buat format ringkasan email' })
    }
    configuration = @{ returnImmediately = $true }
  }
} | ConvertTo-Json -Depth 8

$response = Invoke-RestMethod -Method Post -Headers $headers -ContentType 'application/json' `
  -Uri 'http://127.0.0.1:3001/api/a2a/coordinator' -Body $body
$response.result.task
```

Gunakan `GetTask` dengan `params.id` untuk membaca status eksternal. Saat statusnya `TASK_STATE_INPUT_REQUIRED`, kirim `SendMessage` berikutnya dengan `message.taskId`, `message.contextId`, dan `messageId` baru. `ListTasks` mendukung filter `contextId`, `status`, `pageSize`, `historyLength`, dan `pageToken`. `A2A_PUBLIC_URL` mengatur alamat yang diumumkan oleh card, misalnya saat layanan berada di balik proxy yang diotorisasi.

### Laporan di chat Koordinator

Masuk dengan PIN kantor, buka **Koordinator**, lalu **Tanya Koordinator**. Dalam mode fixture sintetis, pertanyaan seperti “Rangkum Sales”, “Ringkas Operations”, atau “Ringkas Sales dan Operations” mengambil data dari fixture Rust ruang yang diminta. Koordinator juga dapat menampilkan matriks ADR, pickup, dan OTB 30 malam. Angka, label sintetis, dan status ketersediaan berasal dari fixture. Permintaan koordinasi dan delegasi memakai alur chat yang sudah ada.

Endpoint laporan Office masih melayani ringkasan papan dan briefing Operations. Endpoint laporan Hermes memakai bearer khusus ruang.

### Pilot Supabase RO untuk Sales Production Uluwatu

Di chat Koordinator, minta “Tampilkan Sales Production GRÜN Uluwatu pada 22 Desember 2026 WITA”. Pilot mengirim satu GET dengan filter properti dan tanggal itu ke view agregat Data API proyek `grun-resorts`. Koordinator menghitung ADR dari revenue booked dibagi room nights dan menampilkan waktu pemuatan dalam WITA. Hasil kosong atau tidak dapat dibaca tampil sebagai “data belum tersedia”. Hasil yang belum lengkap ditandai parsial.

Untuk uji aktual, siapkan akses berikut di Asus.

- URL dasar HTTPS proyek `https://<project-ref>.supabase.co` di `GRUN_SUPABASE_RO_URL`.
- Nama view agregat yang tersedia di schema Data API default di `GRUN_SUPABASE_RO_VIEW`.
- Publishable key proyek di `GRUN_SUPABASE_RO_PUBLISHABLE_KEY` dan access token Supabase Auth pengguna baca yang masih berlaku di `GRUN_SUPABASE_RO_ACCESS_TOKEN`. Pemilik proyek perlu memastikan pengguna hanya memiliki akses SELECT ke agregat pilot dan bahwa view membatasi akses ke cakupan yang diizinkan. Jangan gunakan kunci `service_role`.
- View menghasilkan paling banyak satu baris per `property` dan `business_date`. Kolom yang dibaca adalah `property` (tepat `GRÜN Uluwatu`), `business_date` (tanggal pembuatan booking dalam WITA), `bookings`, `room_nights`, `revenue_booked_idr`, `last_loaded_at` (timestamp dengan zona dari pemuatan VHP terakhir yang berhasil), dan `is_complete` (boolean). Agregat memakai reservasi unik, mengecualikan pembatalan dan complimentary, serta memakai IDR bulat. Nilai yang tidak diketahui memakai `null`, dan nol digunakan jika sumber telah mengonfirmasi nol.

Untuk `public.ai_office_sales_uluwatu_pilot`, adapter memakai kolom `booking_date`, `booking`, dan `revenue_booked` untuk tanggal bisnis, jumlah booking, dan revenue IDR. Koordinator menampilkan “kelengkapan belum terverifikasi” karena view ini belum menyediakan flag kelengkapan. Adapter menerima role `ai_office_uluwatu_reader` khusus untuk view tersebut.

Simpan nilai aktual dalam file env privat di Asus, misalnya `~/.config/grun-ai-office/supabase-ro.env` dengan mode `0600`. Muat variabel itu ke proses Rust uji lokal pada port terpisah dengan `ACCESS_CODE` privat dan `GRUN_HERMES_FIXTURE=0`. Uji fixture memakai `GRUN_HERMES_FIXTURE=1` dan `GRUN_SUPABASE_RO_MOCK_URL` di loopback dengan nama view yang sama. Jalankan `npm test` untuk menguji jalur fixture. Pembacaan ini mengambil agregat saja dan jawaban dirender di Rust.

Untuk refresh sesi pilot, jalankan `python3 scripts/supabase-ro-login.py` di terminal Asus. Prompt login menyembunyikan input dan menyimpan pasangan token di profil privat. Atur `GRUN_SUPABASE_RO_PROFILE` ke jalur absolut profil tersebut agar Rust membacanya langsung. Profil ini dapat berjalan bersama fixture ruang lain. Adapter me-refresh sesuai kebutuhan dan mengunci profil selama rotasi dan penyimpanan pasangan token. Gunakan `--supabase-ro-refresh` pada biner Rust dengan profil yang sama untuk menguji rotasi segera. Gunakan satu profil bersama untuk proses uji dan layanan agar keduanya memakai pasangan token terbaru.

### VHP Direct API

Konektor baca-saja untuk akun VHP Uluwatu dan Collective, terpisah dari server dan briefing. Hasilnya hanya agregat harian. Preview `:43112` membacanya untuk tanggal di luar cakupan Supabase, dengan label sumbernya sendiri; Supabase tetap sumber resmi. Kredensial diisi di terminal Asus dengan `python3 scripts/vhp.py --isi`. Perintah, endpoint, dan aturannya ada di [kontrak VHP Direct API](contracts/vhp-api.md).

### Sales Production v3 di Koordinator

Buka **Sales & Pick Up** di halaman Koordinator untuk melihat blok acuan. Di chat, kirim ke Koordinator `Tampilkan Sales Production lengkap Uluwatu 22 Desember 2026` untuk blok yang sama, atau `Tampilkan Sales Production v3 Canggu minggu lalu` untuk rincian per tanggal. Pilih Uluwatu, Canggu, atau Ubud serta hari ini, kemarin, 7 hari, minggu lalu, bulan lalu, atau 30 hari. Periode 7 dan 30 hari berakhir kemarin. `Tampilkan Sales by Channels Uluwatu` menjawab MoM dan YoY bulan berjalan. Tanggal eksplisit dapat dikirim lewat chat. Batas periode mengikuti Asia/Makassar. Rincian kalender dan sumber ada di [daftar cakupan dan kontrak agregat](contracts/sales-production-scope.md).

Bentuk grafik di dashboard, HTML, dan PDF mengikuti [kontrak visualisasi](contracts/visualization.md). Rust menentukan angka, urutan, dan titik acuannya; browser hanya menggambar.

View periode `ai_office_sales_daily_v3` hanya dapat dipakai dengan mock Supabase loopback dalam mode fixture. Pilot live hanya mencakup Uluwatu, 22 Desember 2026 WITA. Permintaan di luar cakupan tersebut menampilkan “data belum tersedia” dan cakupan pilot tanpa kueri live.

Untuk cakupan pilot, kirim `Tampilkan Sales Production v3 Uluwatu pada 22 Desember 2026 WITA`. Read-only view harian tetap dipakai untuk angka VHP. Jika sudah disetujui dan tersedia, isi `GRUN_SUPABASE_RO_V3_VIEW` dengan nama view agregat kedua pada proyek dan profil baca yang sama. View kedua memakai kunci `property` dan `business_date` yang sama. Setiap bagian membawa `source`, `period_start`, `period_end`, `updated_at`, `is_complete`, dan objek atau daftar `data`. Sumber yang belum terhubung memakai nilai kosong dan tampil sebagai “data belum tersedia”.

- `hourly` memuat booking, room nights dan revenue IDR menurut jam pembuatan booking WITA. `hourly_comparisons` menerima seri pembanding yang cakupannya sudah diizinkan. Produksi VHP dan pemuatan terakhir berasal dari agregat `all_reservation_list` dan `_dlt_loads`.
- `google_ads` dan `meta_ads` memuat impresi, klik dan belanja IDR. `web` memuat sesi, `whatsapp` memuat chat tamu baru dan pertanyaan kamar, dan `direct_bookings` memuat booking direct. Masing-masing memakai sumber dan waktu pembaruan sendiri.
- `meta_objectives` memuat jumlah hasil dan belanja IDR untuk `whatsapp_conversations`, `website_forms`, `reservation_submits`, `landing_page_views`, dan `instagram_profile_visits`. Meta memerlukan ekspor harian yang disetujui dengan hasil dan biaya per jenis. Biaya per hasil dihitung di Rust.
- `pick_up_report` dan `sales_by_channels` memuat kanal, room nights, revenue USD sesuai laporan, serta room nights dengan sarapan untuk Pick Up. Gunakan tab sumber yang disetujui, dengan periode booking MTD untuk Pick Up dan tiga rentang setara untuk pembanding MoM/YoY Sales by Channels. Pemetaan v3 menempatkan WhatsApp, Website, Walk-in, dan Event di Direct, Travel Agent, Wholesaler, dan Affiliate di B2B, serta Booking.com, Agoda, dan Other di OTA.

Untuk Pick Up Report VHP harian, kirim `Tampilkan Pick Up Report per kanal GRÜN Uluwatu pada 22 Desember 2026 WITA`. Setelah [DDL view pilot](contracts/sales-production-uluwatu-pick-up.review.sql) ditinjau dan view dibuat, profil terkelola dapat memakai `GRUN_SUPABASE_RO_V3_VIEW=ai_office_sales_uluwatu_pickup_pilot`. Grup v3 memakai pemetaan yang sama, label tampil dari `source_of_business`, dan kanal yang belum dikenali tetap berstatus “Belum terpetakan”. Koordinator hanya menampilkan booking, room nights, dan revenue IDR per kanal jika jumlah dan waktu pemuatan cocok dengan agregat harian.

### Harga Google Hotels

Satu pencarian SerpApi memuat semua penjual untuk satu properti dan satu malam: 1 kamar, 2 dewasa, 1 malam, IDR, pasar Indonesia, tanpa login ke OTA mana pun. Harga Situs Resmi di respons yang sama menjadi acuannya.

**Yang tampil di Pricing & Yielding dan laporan Harga tampil:**

- Kalender 90 malam, satu baris per properti. Warnanya selisih penjual termurah terhadap Situs Resmi. Malam yang belum diambil tetap pucat, dan umur pengambilannya disebut.
- Memilih satu malam, di kalender atau lewat filter **Malam inap**, mengganti harga penjual di laporan yang sama: harga, selisih nominal, selisih persen, dan status harga tampil.
- Status: **Undercut** di bawah −2%, **Parity** −2% sampai +2%, **Website unggul** di atas +2%.

Ini pemantauan harga publik. Sebuah selisih baru disebut paritas terkonfirmasi setelah kamar, paket, dan syarat batalnya dicocokkan dengan booking engine. Keduanya dijelaskan di [kontrak tarif](contracts/booking-engine-rates.md#dua-tingkat-validasi). Peringkat OTA adalah laporan lain: posisi kita di hasil pencarian setiap OTA, bukan urutan penjual di Google Hotels.

```sh
python3 scripts/google-hotels-capture.py --rencana   # cakupan dan jumlah pencariannya, tanpa jaringan
python3 scripts/google-hotels-capture.py --backend /path/ke/grun-ai-office --directory /path/privat/google-hotels
```

Perintah pertama aman kapan saja. Perintah kedua memakai kuota: 90 pencarian pada hari biasa dan 270 pada Senin. Untuk uji satu tanggal, tambahkan `--property Uluwatu --check-in YYYY-MM-DD`. Snapshot yang sudah diambil hari itu dipakai kembali, ID properti dicari sekali lalu disimpan, dan setiap pencarian tercatat. Pengambilan terjadwal tidak berjalan sebelum [kuotanya disetujui](contracts/data-access-request.md#p3-kuota-google-hotels). Kunci dibaca dari `SERPAPI_API_KEY` di lingkungan proses atau berkas privat `~/.config/grun-ai-office/serpapi.env`.

Atur `GRUN_GOOGLE_HOTELS_SNAPSHOTS` ke direktori yang sama pada backend. Di Koordinator, kirim `Tampilkan price check Google Hotels` untuk ketiga properti, `/harga-tampil Uluwatu YYYY-MM-DD` untuk satu snapshot, atau `/harga-tampil cakupan` untuk jumlah tanggal yang sudah diambil hari itu. `display_price` untuk pasar Indonesia sudah termasuk pajak dan biaya menurut [dokumentasi SerpApi](https://serpapi.com/blog/serpapi-weekly-changelog-october-19-25-2026/). Statusnya kosong selama acuan atau basis yang sebanding belum tersedia.

### Kontrak SSE chat ruang

`POST /api/chat` dengan field `room` menerima PIN di header `X-Access-Code` untuk klien Office yang mengirim room secara eksplisit. Klien Hermes mengirim bearer ruang di header `Authorization` beserta `X-Access-Code` jika PIN aplikasi dikonfigurasi. Jalur ini memakai fixture sintetis dan mock HTTP loopback. Event SSE tetap memakai frame `data:` berisi JSON.

- Event pertama berisi `roomReport` dengan `room` dan `status` (`available` atau `unavailable`).
- Jika pembacaan berhasil, event berikutnya berisi `reportEvidence` dengan `room`, `status: "available"`, dan objek `report` yang sama dengan laporan dalam konteks mock. Objek ini memuat seluruh laporan backend, termasuk teks, judul, tautan sumber, dan metadata yang tersedia. Untuk Operations, objek ini juga memuat status per sumber dan hasil turunan.
- Jika pembacaan gagal, stream mengirim `roomReport` dengan status `unavailable` tanpa event `reportEvidence`. Permintaan dengan token ruang lain menerima HTTP 401 sebelum SSE.
- Potongan narasi tetap dikirim lewat `t`, dengan `done` atau `error` sebagai event terminal. Bukti dikirim sebelum narasi dan berasal dari satu pembacaan backend. Chat umum tetap memakai event yang sudah ada.

### GPT-6 Luna dan sumber nyata

GPT-6 Luna adalah satu-satunya model aplikasi. Isi `GRUN_RUST_OPENAI_API_KEY` pada backend. Tanpa key, atau saat OpenAI menolak permintaan, chat menampilkan penyebabnya. Log backend mencatat ID tugas, ID respons, ID permintaan, dan nama model dari provider tanpa isi pesan. ID tugas yang sama ada di event chat browser. `GRUN_RUST_OPENAI_MOCK_URL` hanya diterima bersama `GRUN_HERMES_FIXTURE=1` untuk tes otomatis.

Setiap agen membaca sumbernya sendiri: Reporting Desk dan Revenue & Yield membaca pilot VHP di Supabase, Paritas Tarif membaca snapshot Google Hotels, dan Social Media membaca tayangan organik LinkedIn lewat `WINDSOR_API_KEY`. Pertanyaan data ke Koordinator diteruskan ke pemilik sumbernya. Pembacaan memerlukan PIN kantor. Backend menghitung dan merender angkanya.

Izin membaca sumber terpisah dari izin mengirimnya ke Luna. Cantumkan sumber yang sudah disetujui pemilik datanya di `GRUN_LUNA_APPROVED_SOURCES` (`ads`, `vhp`, `linkedin`, `google-hotels`, `company-drive`, `sales-crm`). Bawaannya kosong. Izin `vhp` hanya berlaku untuk cakupan yang dapat dibaca adapter, yaitu GRÜN Uluwatu 22 Desember 2026 WITA. Operations selalu tertutup sampai [Issue #10](https://github.com/geestg/grun-ai-office/issues/10) diputuskan. Untuk sumber yang belum disetujui, hasil backend tampil langsung tanpa ringkasan Luna. Jawaban lama yang memuatnya dilepas dari riwayat dan konteks delegasi, dan pesan yang menyalin hasilnya ditolak sebelum Luna dipanggil. Untuk sumber yang disetujui, ringkasan yang angkanya tidak cocok ditahan.

Di Asus, `python3 scripts/preview.py` membangun commit saat ini dan mengganti proses preview di `http://127.0.0.1:43102` saja. Key Luna dan daftar persetujuan dibaca dari `~/.config/grun-ai-office/luna.env` dengan mode `0600`. Setelah mengubahnya, jalankan `python3 scripts/preview.py --restart`.

`python3 scripts/preview_workspace.py` menjalankan preview Coordinator Workspace di `http://127.0.0.1:43112`, dengan rilis dan penyimpanan tugas sendiri. Sumber data dan PIN-nya sama. Briefing terjadwal hanya terbit di `:43102`; `:43112` mengikutinya lewat `GRUN_BRIEFING_OFFICIAL_DIR`. Preview `:43102`, timernya, dan `:3101` tidak disentuh.

### Ketentuan interaksi

Ini ketentuan arsitektur, bukan pilihan tampilan. Perubahan berikutnya tidak boleh melanggarnya, dan `test/architecture.test.js` serta langkah E2E **Satu pintu** menggagalkan pelanggarannya.

1. **Kantor hanya memperlihatkan aktivitas.** Isinya karakter, furnitur, gerak, dan bubble selama agen bekerja. Tidak ada percakapan, formulir, laporan, tabel, atau nama permanen di sana.
2. **Koordinator satu-satunya tempat bekerja.** Analisis, laporan, revisi, unduhan, arsip, dan Morning Board hanya ada di halaman itu.
3. **Satu pintu percakapan:** tombol **Tanya Koordinator**. Agen lain tidak punya kolom pesan.
4. **Satu halaman.** Analisis baru menjadi fungsi bisnis di `src/functions.js` dan `backend/src/modules.rs`, lalu dibuka di panel baca yang sama. Agen atau konektor baru tidak mendapat halaman sendiri.
5. **Hanya karakter Koordinator yang membuka Koordinator.** Klik agen lain disambut lambaian, dan bubble hanya muncul bila ia sedang bekerja. Halaman, alamat, laporan, dan percakapan tidak berubah. Menu Tim hanya memantau: nama agen, dan progresnya selama ia bekerja. Aturannya ada di `pickCharacter` dan `workOf`, `src/activity.js`. Jalan lain ke Koordinator adalah navigasi utama, notifikasi, dan alamat lama yang diterjemahkan `readHash`.
6. **Bubble hanya selama pekerjaan nyata berjalan.** Tahapnya dikirim backend: mengambil, memvalidasi, menganalisis, atau menyusun. Setelah selesai bubble hilang, dan hasilnya ada di Koordinator dan lonceng. Status menganggur dan pekerjaan terakhir tidak ditampilkan. Tidak ada aktivitas simulasi.

| Fungsi | Isi | Agen |
| --- | --- | --- |
| Sales & Pick Up | Sales Production, Pick Up, Channels, Room Production, dan Hour by Hour | Revenue & Yield |
| Pricing & Yielding | On the books, standard pace, delta, target, kalender harga 90 malam, harga setiap penjual, hotel pembanding, dan peringkat OTA | Paritas Tarif, Rank OTA |
| Social Media | Kanal organik tujuh brand: LinkedIn, Instagram, Facebook, TikTok, Pinterest | Social Media |
| Paid Media | Google Ads beserta search term dan headline, Meta Ads beserta materi iklan, website dan funnel, WhatsApp enquiries | Google Ads, Meta Ads |
| Guest Analytics | Agregat tamu berulang, tanpa data pribadi | Belum ada |
| Operations | Ketersediaan kamar, kamar in-house, dan out of order dari VHP. Guest Happiness dan kesiapan tim menunggu izin | Operations |
| B2B | Prioritas dan tahapan Sales CRM, dan antrean kotak masuk | GRÜN Mail |

LinkedIn adalah kanal Social Media. Laporan LinkedIn lama tetap memakai ID, jenis, dan isinya; hanya pengelompokannya yang berpindah.

Data yang sudah nyata, yang baru diuji dengan data contoh, dan yang menunggu izin tercatat per kebutuhan di [capability matrix](contracts/capability-matrix.md).

### Susunan laporan

Setiap analisis, laporan tersimpan, dan temuan Morning Board memakai satu susunan di `src/report-layout.js`. Modul baru mengirim `Document` dari Rust dan tidak membuat susunan sendiri.

1. **Kepala:** nama, properti, periode, status data, filter, unduhan, dan Tanya Koordinator.
2. **Angka utama:** paling banyak lima.
3. **Grafik utama**, dengan **temuan** dan **rekomendasi** di sampingnya. Masing-masing paling banyak tiga, tanpa mengulang angka utama.
4. **Semua grafik lain** tampil langsung di bawahnya, dua atau tiga per baris di desktop dan satu per baris di ponsel. Tidak ada tab, accordion, atau panel rincian.

Tabel, metodologi, sumber, dan daftar data yang belum tersedia ada di PDF dan HTML. Versi sebelumnya ada di arsip. Fungsi yang belum punya data cukup menampilkan status **Data belum tersedia** di kepalanya dan satu alasan.

### Halaman Koordinator, laporan, dan notifikasi

**Koordinator** di bar atas membuka `#ruang-koordinator`. Isinya tampil tanpa permintaan, dalam satu layar di desktop:

- **Morning Board:** paling banyak empat fungsi bisnis yang punya temuan. Temuan briefing resmi memimpin. Angka terkini dari VHP menyusul di bawahnya dan disebut di luar briefing resmi. Platform seperti LinkedIn disebut di dalam Social Media.
- **Area laporan utama:** laporan terbaru dengan periode, status data, angka utama, dan grafiknya. Isinya berganti di tempat saat fungsi atau versi arsip dipilih, dan **Laporan terbaru** mengembalikannya.
- **Hasil per fungsi:** satu baris per fungsi bisnis, berisi kelengkapan datanya, satu angka, dan satu grafik kecil dari laporan tersimpan. Fungsi yang belum punya data dikumpulkan di satu baris beserta alasannya.
- **Arsip laporan:** batang jumlah versi per kategori. Batangnya membuka daftar versi, lima sekaligus, di kartu yang sama. **Cari arsip** menyaring menurut fungsi, properti, dan periode.

Laporan lengkap, analisis berfilter, temuan, dan pencarian arsip dibuka di satu panel baca yang tumbuh dari kartunya:

| Alamat | Isi |
| --- | --- |
| `#ruang-koordinator/fungsi/<fungsi>?<filter>` | Analisis satu fungsi beserta filternya, misalnya `social-media?platform=linkedin&brand=stilt-studios` |
| `#ruang-koordinator/pilihan/<fungsi atau id>` | Isi area laporan utama: hasil terakhir satu fungsi, atau satu versi arsip |
| `#ruang-koordinator/agen/<agen>` | Fungsi tempat agen itu bekerja |
| `#ruang-koordinator/laporan/<id>` | Satu versi laporan |
| `#ruang-koordinator/arsip` | Arsip |

Unduhan PDF dan HTML dibuat dari dokumen yang sama dengan yang tampil, termasuk filternya. Isinya berasal dari briefing terjadwal, laporan yang diminta, dan tugas agen yang tersimpan. Hasil yang isinya tidak berubah tidak terbit ulang; hanya waktu pemeriksaannya yang maju. Halaman memeriksa hasil baru setiap menit. Bila manajer sedang membaca, hasil baru menunggu tombol **Tampilkan laporan baru**. Versi briefing disimpan 14 hari; laporan khusus tidak dihapus otomatis.

**Tanya Koordinator** membuka percakapan di samping laporan untuk pertanyaan, analisis tambahan, revisi, dan laporan khusus. Agen lain tidak punya kolom percakapan. Konteksnya mengikuti laporan atau analisis yang sedang terbuka, beserta filternya, dan terlihat di atas kolom pesan. Konteks dapat dilepas. Kolom pesan tidak pernah diisi atau diganti, dan drafnya bertahan saat halaman dimuat ulang. Pertanyaan tentang isi laporan itu dijawab Rust dari dokumennya, tanpa Luna. **Percakapan baru** menyimpan percakapan sebelumnya di **Riwayat**, yang berada di browser, paling banyak 30 percakapan, dan tidak ikut ke perangkat lain. Percakapan per agen dari versi sebelumnya dipindahkan ke riwayat ini.

Rekomendasi di laporan yang terbuka dapat diputuskan di percakapan yang sama:

- `Susun rekomendasi mingguan` mengumpulkan paling banyak lima tindakan dari laporan para agen. Setiap tindakan mendapat kode, misalnya `R-2027-01-01`, dan menunggu keputusan.
- `Setujui R-2027-01-01 target 20 room nights sampai 16 Januari 2027, porsi variasi` atau `Tolak R-2027-01-01 karena stok habis`. Hipotesis dan nama eksperimen dapat ditambahkan dengan kata `hipotesis` dan `eksperimen`. Di laporan yang terbuka, `Setujui rekomendasi 1` juga berlaku.
- `R-2027-01-01 hasilnya 24 room nights` membandingkan angkanya dengan prediksi. `R-2027-01-01 berhasil` atau `gagal` mencatat hasil tanpa angka.
- `Keputusan rekomendasi` menampilkan daftar, tingkat tepat prediksi, porsi 70/20/10, dan keyakinan per fungsi.

Keputusan hanya dicatat di `keputusan/` dalam folder tugas. Tarif, booking, email, dan CRM tidak diubah.

Dua topik dalam satu pesan, misalnya Pick Up dan LinkedIn, dikerjakan dua agen pada saat yang sama. Pertanyaan yang menyilang fungsi, misalnya `Kenapa booking turun?` atau `Analisis harga terhadap pickup Uluwatu`, dibagi ke semua agen terkait. Koordinator menyusun laporan mereka berdampingan, menyebut dasarnya, dan tidak menyimpulkan sebab yang tidak tercatat di sumber mana pun. Jawabannya disusun Rust, tanpa Luna.

Di kantor, nama agen tampil saat karakternya diarahkan kursor atau mendapat fokus keyboard, dan selalu ada di menu Tim. Selama agen mengerjakan tugas, pekerjaannya tampil di bubble dan di menu Tim. Hanya klik pada Koordinator yang membuka halaman kerja.

Laporan khusus diminta lewat formulir **Laporan khusus** atau pesan, misalnya `Buat laporan Channels Uluwatu bulan lalu dalam PDF`. Bagian yang kurang ditanyakan lebih dulu. Alurnya:

1. Koordinator membaca jenis, properti, periode, dan format dari permintaan.
2. Agen pemilik sumber membaca dan menghitung angkanya.
3. Rust menolak laporan bila ada angka di kalimat yang tidak ada di tabel, total yang tidak cocok, atau status lengkap padahal ada data yang hilang.
4. Reporting Desk menyimpan satu dokumen, lalu PDF dan HTML dibuat dari dokumen itu.

Jenis yang tersedia: Sales Production, Pick Up, Channels, harga tampil, Pricing & Yielding, Social Media, Repeat Guest, Prioritas B2B, dan Morning Board. Satu laporan mencakup satu properti dan paling lama 92 hari. Bila sumbernya kosong atau belum diizinkan, Koordinator menjelaskan alasannya dan tidak menerbitkan dokumen. Laporan tidak pernah dikirim ke Luna.

| Endpoint, dengan PIN | Isi |
| --- | --- |
| `GET /api/office/feed` | Hasil terjadwal dan laporan yang diminta, terbaru di atas, beserta keadaan setiap agen, ringkasan setiap fungsi, dan jumlah versi di arsip |
| `GET /api/office/modules/{fungsi}` | Analisis satu fungsi menurut filternya, atau alasan datanya belum tersedia |
| `GET /api/office/modules/{fungsi}/laporan.pdf` dan `/laporan.html` | Unduhan analisis yang sedang tampil |
| `GET /api/office/reports` | Riwayat laporan dari `TASK_DATA_DIR/reports` |
| `GET /api/office/reports/{id}` | Isi laporan. `YYYY-MM-DD.N` untuk satu versi Morning Board, `YYYY-MM-DD.N.<agen>` untuk hasil satu agen |
| `GET /api/office/reports/{id}/laporan.pdf` dan `/laporan.html` | Berkas unduhan |
| `GET /api/office/notifications` | Notifikasi dari briefing tersimpan, kegagalan sumber, pemuatan VHP yang terlambat, dan laporan baru |

Lonceng di bar atas tampil di semua halaman. Setiap kejadian punya kunci tetap, jadi pemeriksaan ulang tidak menambah notifikasi. Popup muncul sekali per kejadian, paling banyak dua sekaligus; di dashboard hanya satu, sebentar, di sudut bawah. Status terbaca disimpan di browser. Notifikasi diperbarui setiap dua menit selama kantor terbuka dan tidak dikirim ke luar aplikasi.

Akses data yang masih diperlukan ada di [daftar permintaan akses](contracts/data-access-request.md).

### Briefing pembuka

Saat kantor dibuka setelah PIN, `GET /api/office/briefing` mengembalikan briefing untuk tanggal bisnis WITA. Bila belum ada, backend membaca sumber yang diizinkan sekali lalu menyimpannya di `TASK_DATA_DIR/briefings` sebagai `YYYY-MM-DD.N`. Morning Board dan analisis yang dibuka dari briefing memakai versi yang sama. **Periksa data terbaru** di dashboard membaca ulang sumber, dan versi baru hanya terbit bila isinya berubah. Sumber yang gagal dibaca dicoba lagi paling cepat dua menit kemudian.

`--briefing-daily` membaca ulang sumber satu kali dan aman diulang. Agregat Pick Up disimpan di `TASK_DATA_DIR/snapshots/pick-up/<properti>/<tanggal bisnis>.json`, satu berkas per properti, jenis laporan, dan tanggal bisnis WITA:

- Input yang sama tidak menambah snapshot, versi briefing, atau pesan. Pemuatan baru dengan angka yang sama hanya memajukan waktu pemeriksaan di Morning Board.
- Angka yang dikoreksi menaikkan versi snapshot dan menerbitkan versi briefing berikutnya. Kantor yang sedang terbuka menerimanya dalam lima menit tanpa muat ulang.
- Bila sumber gagal atau barisnya hilang, snapshot terakhir tetap dipakai beserta tanggalnya, statusnya tampil, dan perintah keluar dengan kode gagal. Pemuatan ditandai terlambat setelah 14 jam.

Kantor dengan `GRUN_BRIEFING_OFFICIAL_DIR` (penyimpanan tugas kantor penerbit) hanya mengikuti briefing resmi:

- Setiap permintaan briefing, hasil agen, laporan, atau notifikasi menyamakan salinannya lebih dulu. Berkas resmi hanya dibaca. Membuka halaman, **Periksa data terbaru**, dan `--briefing-daily` tidak menerbitkan versi di sini.
- Versi lokal yang nomornya bentrok atau tidak ada di penyimpanan resmi dipindahkan ke `TASK_DATA_DIR/briefings-lokal`, tidak ditimpa. Versi itu tidak tampil sebagai briefing resmi.
- Setelah tengah malam WITA, briefing terakhir tetap tampil dengan keterangan bahwa briefing hari ini belum terbit. Bila penyimpanan resmi tidak terbaca, salinan terakhir tetap tampil dan gangguannya disebutkan.
- Laporan yang diminta dan revisinya tetap dibuat dan disimpan di kantor ini.

Di Asus, `scripts/briefing_job.py` menjalankan briefing terjadwal untuk penyimpanan resmi `:43102`, memakai rilis yang tercatat di `running.json`. Jadwalnya 08:05, 13:05, dan 19:05 WITA:

- **Satu kali per jadwal:** jadwal yang sudah selesai tidak dijalankan lagi, dan dua run tidak pernah berjalan bersamaan.
- **Kesiapan:** job menunggu Supabase dan Windsor.ai terjangkau, paling lama 10 menit. Bila semuanya putus, sumber tidak dibaca.
- **Percobaan:** paling banyak tiga per run, masing-masing 3 menit, dengan jeda 1 dan 3 menit. Pemuatan VHP yang belum ada juga dicoba lagi. Run yang gagal diulang systemd setelah 10 menit, paling banyak tiga run per jadwal.
- **Hasil:** pembacaan berjalan pada salinan kerja. Penyimpanan resmi hanya berubah oleh percobaan yang berhasil, atau oleh percobaan terakhir yang mempertahankan angka lama dan menandai sumbernya gagal.
- **Run terputus:** dua menit setelah WSL hidup, timer memeriksa jadwal terakhir dan melanjutkannya. Jadwal dari tanggal sebelumnya dicatat terlewat.
- **Sesi ditolak:** bila Supabase menolak sesi pembaca, job berhenti pada percobaan itu dan mencatat jadwalnya `ditolak`. Sumber tidak ditanya lagi sampai ada login baru. Sesudah `python3 scripts/supabase-ro-login.py`, lanjutkan dengan `systemctl --user start grun-briefing-preview.service`.

Backend membedakan keduanya dari jawaban Supabase Auth: 4xx selain 408 dan 429 berarti ditolak, sisanya gangguan sementara yang boleh diulang. Kode penolakannya (misalnya `session_expired`) ditulis ke log dan ke `supabase-ro.env.ditolak` di samping profil, tanpa token. Catatan itu gugur sendiri begitu sesinya berganti.

Catatannya ada di jurnal (`journalctl --user -u grun-briefing-preview`) dan `python3 scripts/briefing_job.py --status`, tanpa angka bisnis. `python3 scripts/briefing_job.py --pasang` memasang salinan dari HEAD, memeriksa unit di direktori sementara, dan mencadangkan unit lama. Perintah itu menolak bila job sedang berjalan. Timer hanya dapat berjalan selama Windows menyala dan WSL hidup.

#### Pemulihan setelah WSL dimulai ulang

Setelah Windows atau WSL mati, `:3101` dan timer briefing kembali sendiri. Preview `:43102` dan `:43112` tidak. `python3 scripts/pemulihan.py` menampilkan keadaan keduanya dan rancangan unit systemd-nya, tanpa mengubah apa pun:

- Unit menyalakan rilis di `running.json` lewat `--layani`. Tidak ada yang dibangun, diganti, atau dihapus, dan penyimpanannya tetap.
- Bila port sudah terpakai, unit selesai tanpa berbuat apa-apa. Preview yang diganti lewat `scripts/preview.py` tidak dinyalakan lagi oleh unitnya.
- `python3 scripts/pemulihan.py --pasang` memasangnya untuk awal WSL berikutnya. Di Asus sudah terpasang sejak 2 Januari 2027.

WSL juga mematikan distro yang tidak dipakai sekitar 15 detik setelah terminal terakhir ditutup, walaupun layanan systemd masih berjalan. Supaya jadwal tidak bergantung pada terminal yang terbuka, `%UserProfile%\.wslconfig` memuat baris di bawah. Di Asus sudah berlaku.

```ini
[general]
instanceIdleTimeout=-1

[wsl2]
vmIdleTimeout=-1
```

Laptop yang dimatikan tetap melewatkan jadwal. Setelah dinyalakan, tugas Windows `GRUN WSL otomatis` menghidupkan WSL saat pengguna masuk. Tugas itu dipasang dengan `scripts/wsl-otomatis.ps1`, dan di Asus sudah terpasang sejak 2 Januari 2027.

Pemeriksaan harian, cadangan, uji pemulihan, jendela mulai ulang Windows, dan langkah pindah ke server ada di [panduan operasional](docs/operasional.md). `python3 scripts/operasi.py` memeriksa semuanya tanpa mengubah apa pun.

Jangan jalankan `systemd-analyze --user verify` pada sesi aktif: tanpa `dbus-user-session`, perintah itu mengganti soket kontrol systemd dan memutus `systemctl --user` sampai manajer pengguna dimulai ulang. Tidak ada penjadwal untuk layanan `:3101`.

Briefing memisahkan tiga waktu: tanggal briefing, tanggal bisnis data, dan waktu pemuatan sumber. Bila data VHP terakhir yang diizinkan lebih tua dari kemarin, dashboard menyebut tanggalnya dan menyatakan data hari ini belum tersedia. Permintaan laporan produksi untuk properti dan tanggal yang sama dari percakapan briefing memakai pembacaan yang tersimpan. Target 80% hanya dihitung bila kapasitas resmi beserta masa berlakunya tercatat; sampai saat itu halaman dan chat menulis "belum terverifikasi".

Papan menampilkan tanggal, temuan utama, lalu daftar singkat; tiap temuan punya satu angka dan satu konteks (`lead` dan `context`). Judul temuan membuka angka dan semua grafik fungsinya. Tabel dan catatan sumber ada di PDF dan HTML. Tinggi papan mengikuti layar desktop: bila tidak muat, kalimat pendukung dilepas lebih dulu, lalu grafik, jadi grafik yang tampil selalu utuh.

Urutan prioritas mengikuti dampak: Pick Up yang belum punya target terverifikasi atau penjualan di bawah target, penawaran di bawah Situs Resmi, tamu yang perlu dipulihkan, B2B yang menunggu tindakan kita, lalu LinkedIn bila berubah sedikitnya 20% dari pekan sebelumnya. Data usang turun peringkat dan diberi umur. Dalam mode fixture, seluruh briefing berlabel simulasi. B2B naik di atas harga bila kliennya tiba dalam 30 hari. Guest Happiness, Room Production, On the books, dan prioritas B2B tampil sebagai data yang belum tersedia sampai sumbernya diizinkan. On the books hanya terisi dalam mode fixture, dari `backend/fixtures/on-the-books.json`. `GRUN_VHP_FORECAST` menunjuk catatan privat Daily Forecast VHP, yang tampil sebagai pembanding per tanggal inap.

Pipeline B2B dibaca dari Sales CRM di Google Sheets oleh Revenue & Yield. Pembacaannya mati sampai pemilik CRM menyetujuinya dan `GRUN_SALES_CRM_SHEET` diisi. Aturan prioritas, kolom yang dibaca, dan cara mengaktifkannya ada di [contracts/sales-crm-scope.md](contracts/sales-crm-scope.md).

Matikan `GRUN_HERMES_FIXTURE` untuk mode nyata. Social Media lalu menampilkan LinkedIn untuk tujuh atau tiga puluh hari UTC terakhir dari Windsor setelah nama kedua akun cocok, dan Operations menampilkan kamar out of order dari simpanan VHP bila ada, dengan Guest Happiness disebut belum tersedia. Fixture tidak dipakai sebagai pengganti.

## Pengujian dan pengembangan

`npm run build` menghasilkan kantor Visual satu ruang di `dist/`. Rust melayani hasil build dan API pada origin yang sama. Proxy Vite mengarah ke Rust saat pengembangan.

`npm run test:visual` menjalankan tes layout, laporan, dan kontrak snapshot Visual. `npm run e2e:visual` menguji layout dan interaksi browser lewat Vite, fixture sintetis, dan mock Luna dari `test/visual-server/`. Satu bagian saja dapat dijalankan dengan pola nama langkah, misalnya `node scripts/e2e.mjs '^Satu pintu'`. Runner menulis ke direktori sementara di luar repo lalu menghapusnya bersama proses dan profil Chrome yang dibuatnya, juga saat gagal atau dihentikan. Snapshot `contracts/backend-220b58e.json` adalah acuan backend pembanding Node. `npm run e2e:visual -- 'Satu pintu|Social Media'` hanya menjalankan langkah yang namanya cocok. Langkah halaman Koordinator memakai biner Rust, yang dibangun runner sebelum mulai. Untuk melihat kantor fixture secara manual, jalankan `npm run build` lalu `node test/support/office.js 43110`; PIN acaknya dicetak di terminal. Langkah "Gerak" menghitung bingkai animasi, jadi jalankan sendiri, tidak bersama bagian lain.

```text
npm test
npm run build
```

`npm test` menjalankan tes Rust dan pengujian integrasi HTTP terhadap binari Rust. Pengujian memakai endpoint OpenAI tiruan untuk memeriksa alur HTTP, struktur prompt, discovery, rute otomatis, handoff, hasil parsial, pembatalan, klarifikasi, dan persistensi.

- `shared/roster.json` menyimpan identitas, ruang, dan kemampuan agen yang dibaca frontend dan backend.
- `backend/` berisi layanan Rust memakai Axum dan Tokio. `planner.rs` memvalidasi delegasi, `runtime.rs` menjalankan tugas, dan `store.rs` menyimpan statusnya.
- `backend/src/http.rs` menyediakan chat SSE, Agent Card, dan operasi JSON-RPC. `luna.rs` menjaga antrean inferensi GPT-6 Luna.
- `backend/src/modules.rs` menyusun analisis tiap fungsi bisnis. `backend/src/reports.rs` memvalidasi dokumennya sebelum tampil atau diunduh.
- `src/functions.js` memuat daftar fungsi dan semua alamat, `src/modules.js` menampilkan analisisnya, dan `src/desk.js` mengatur halaman Koordinator.
- `src/report-layout.js` menyusun setiap laporan, `src/chart.js` menggambar `ChartSpec` dari Rust, dan `src/activity.js` menentukan apa yang tampil di Kantor.
- `src/office.js`, `src/stage.js`, dan `src/style.css` mengatur kantor, kamera, serta tema.

PRD akan menetapkan dua lingkungan dengan basis kode yang sama. Pilot menggunakan GPT-6 Luna, Windsor.ai untuk penarikan data melalui API, dan Google Drive API untuk laporan pada folder uji. Versi kantor menggunakan identitas perusahaan, Shared Drive, model cloud yang disetujui, dan penjadwal 24/7. Pada fondasi saat ini, konektor produksi dan izin per akun masih berada pada lingkup PRD.

## Demo pilot lokal

Di WSL, jalankan `npm ci`, siapkan key khusus backend, lalu jalankan:

```sh
npm run dev
```

Buka dasbor di **http://127.0.0.1:5173/**. Backend ada di **http://127.0.0.1:3001/**. Agent Card Koordinator tersedia di `/.well-known/agent-card.json` melalui kedua port. Klik **Buka Koordinator** dan kirim:

```text
/handoff mail-triage Kirim rekap booking pukul 15.00 WITA. Data booking belum dilampirkan. Ringkas dan beri tepat satu tindak lanjut.
```

Dengan `GRUN_HERMES_FIXTURE=1`, laporan sintetis LinkedIn untuk kedua merek dibaca di Tim → Social Media dengan filter platform LinkedIn. Alamat `/api/pilot/linkedin/<merek>` yang dibuka di browser dialihkan ke sana; pemanggil API tetap menerima HTML. Untuk menyimpan salinan HTML secara lokal:

```sh
mkdir -p data/pilot-demo
cargo run --locked --manifest-path backend/Cargo.toml --example pilot_linkedin -- demo > data/pilot-demo/linkedin.json
cargo run --locked --manifest-path backend/Cargo.toml --example pilot_linkedin_report -- data/pilot-demo < data/pilot-demo/linkedin.json
cargo run --locked --manifest-path backend/Cargo.toml --example pilot_sheet -- demo
cargo test --locked --manifest-path backend/Cargo.toml --example pilot_drive
```

Untuk uji ekspor resmi, ambil ekspor Page Analytics per merek untuk periode inklusif yang sama. Salin kolom **tayangan organik** harian ke JSON seperti `backend/fixtures/linkedin-organic.json` dengan tanggal ISO, ID halaman, bilangan bulat, dan `null` untuk nilai kosong. Pertahankan tanggal kosong sebagai baris yang hilang bila memang tidak ada di ekspor. Periksa zona tanggal dan definisi kolom pada kedua sumber. Mode `pilot_linkedin -- export INPUT.json` menerima JSON ternormalisasi. Hasilnya dapat dirender dengan `pilot_linkedin_report` seperti contoh di atas. Untuk rekonsiliasi, gunakan `pilot_linkedin -- compare INPUT.json WINDSOR.json` dengan snapshot dari mode `live` untuk kedua ID halaman dan periode yang sama. Rekonsiliasi memeriksa perbedaan harian per akun, termasuk saat total sama.

Untuk uji Drive yang sudah diotorisasi, `pilot_drive` menerima HTML lokal dengan token uji yang sudah memiliki akses `drive.file`. Jalur publikasi LinkedIn terjadwal tetap menggunakan konfigurasi OAuth dan folder uji yang berlaku. Persetujuan terpisah diperlukan sebelum menjalankan uji yang menulis ke Drive perusahaan.

### Hasil uji penjadwalan LinkedIn

Pada 8 Desember 2026 pukul 14.53.12 WITA, Windows Task Scheduler menjalankan satu pemicu uji tanpa pengulangan. Task Scheduler dan WSL sama-sama selesai dengan kode `0`. Eksekusi memperbarui dua laporan pilot yang sudah ada. SHA-256 hasil unduhan ulang keduanya cocok dengan HTML yang dirender dalam eksekusi yang sama. Jadwal harian tidak diaktifkan selama uji.

### Menyiapkan jadwal harian LinkedIn

Pada Laptop 1, gunakan akun Windows operator yang mempunyai distro `Ubuntu-22.04` dan pengguna WSL `glen`. Dari PowerShell, jalankan `scripts/register-pilot-linkedin-task.ps1 -Distribution Ubuntu-22.04 -LinuxUser glen -Repository /home/glen/src/grun-ai-office` untuk meninjau XML tanpa mendaftarkan tugas. Jadwal berjalan setiap hari pukul 08.00 WITA (00.00 UTC) dengan logon `InteractiveToken`. Wrapper menjalankan WSL dari direktori Windows yang eksplisit, lalu menetapkan direktori checkout lewat `--cd`.

Sebelum aktivasi, tinjau tugas harian lama, nonaktifkan tugas itu, dan tunggu jika masih berjalan. Tambahkan `-RegisterDisabled -ReplaceExisting` untuk memasang konfigurasi pengganti dengan nama yang sama dalam kondisi nonaktif. Tinjau kembali pemicu, akun, dan folder log sebelum mengaktifkan tugas dalam sesi yang diotorisasi. Saat pemicu berjalan, pengguna Windows harus memiliki sesi interaktif.

Wrapper menyimpan log Windows dan keluaran WSL di `%LOCALAPPDATA%\GRUN-LinkedIn-Pilot-Daily\logs`. Log mencatat waktu WITA, pesan Windsor, tanggal laporan UTC, dan kode keluar yang juga diterima Task Scheduler. Jika Windsor belum lengkap, penjadwal keluar dengan kode nonnol dan tidak menandai tanggal itu berhasil. Pemicu harian berikutnya mencoba tanggal yang sama terlebih dahulu. Tanpa riwayat sukses, `data/pilot-linkedin-daily.retry` menyimpan tanggal awal yang tertunda. Setelah kedua laporan berhasil diunduh ulang dan isinya cocok dengan render, penjadwal memperbarui `data/pilot-linkedin-daily.last-success` secara atomik. Penjadwal memproses paling banyak tujuh tanggal per eksekusi.

### Laporan gabungan akun perusahaan

Gunakan klien OAuth Google yang sudah disetujui proyek. Jika klien bertipe Web application, tambahkan `http://127.0.0.1:42319/oauth/callback` ke daftar **Authorized redirect URIs**, lalu unduh ulang konfigurasi klien. Pertahankan redirect yang dipakai pilot. Jalankan dari root checkout, salin tautan dari terminal, lalu login di Chrome Work.

```sh
python3 scripts/company-drive-login.py --client-config /lokasi/privat/klien-google.json --account EMAIL_PERUSAHAAN
cargo run --locked --manifest-path backend/Cargo.toml -- --company-drive-check
```

OAuth menyimpan refresh token perusahaan di `~/.config/grun-ai-office/company-drive.json`. Backend bisa membaca lokasi lain lewat `GRUN_COMPANY_DRIVE_CREDENTIALS`. Simpan konfigurasi OAuth dan tugas perusahaan di folder privat di luar checkout. Pemeriksaan Drive meminta keanggotaan Shared Drive `20 · Sales & Marketing` dan kemampuan `canAddChildren` pada folder `AI Office` yang sudah ada di root. Akses baca atau ekspor harus diberikan pada dokumen sumber yang digunakan.

Sebelum menjalankan dasbor, arahkan `GRUN_COMPANY_LINKEDIN_EXPORT` dan `GRUN_COMPANY_LINKEDIN_WINDSOR` ke ekspor Content JSON ternormalisasi dan snapshot Windsor yang dibandingkan pada zona tanggal ekspor UTC. Windsor Followers dapat disertakan melalui `GRUN_COMPANY_LINKEDIN_FOLLOWERS`, dengan struktur `period: {start, end}` dan `accounts: [{account_id, days: [{date, organic, paid}]}]`. Followers ditandai parsial selama zona tanggal dan ekspor resminya belum diverifikasi.

Di Koordinator, kirim `/laporan-perusahaan YYYY-MM-DD YYYY-MM-DD`. Reporting Desk mencari judul yang memuat Sales atau Marketing, membaca Google Docs, teks yang dapat diunduh, atau PDF dengan teks yang dapat diekstrak oleh `pdftotext` dari paket `poppler-utils`, lalu mencatat ID, waktu baca, periode, zona tanggal, dan cakupan dari isi file. Gunakan label `Periode: YYYY-MM-DD sampai YYYY-MM-DD`, `Zona tanggal:` dan `Cakupan:` pada dokumen yang memakai format laporan ini. Bila perlu, gunakan `GRUN_COMPANY_DRIVE_SOURCE_IDS` untuk membatasi pencarian ke ID dokumen yang sudah dipilih pada Shared Drive. Kegagalan membaca sumber atau metadata yang tidak ditemukan ditampilkan sebagai parsial. GPT-6 Luna dapat memilih kutipan dari sumber yang berhasil dibaca. Angka Content berasal dari rekonsiliasi harian, dan klaim silang dengan Drive memerlukan bukti pembanding tersendiri.

Setelah memeriksa bukti dan isi hasil Koordinator, jalankan dengan `TASK_DATA_DIR` yang sama seperti dasbor.

```sh
cargo run --locked --manifest-path backend/Cargo.toml -- --publish-company-report ID_TUGAS_KOORDINATOR
```

Publikasi memerlukan dokumen Drive dengan bukti periode dan cakupan serta Content yang lolos rekonsiliasi. Laporan dibuat satu kali per periode di folder tujuan. Jalankan ulang perintah publikasi untuk memeriksa ID dan membaca isi laporan yang sama. `matchesCurrentDraft` menunjukkan apakah isi yang tersimpan identik dengan draf saat ini.

## Integrasi Hermes Webapp (WIP)

Build Webapp GRÜN, login lokal, reload, dan akses MCP → Rust dengan fixture sudah diuji. Di Opera GX pada Asus, profil Sales & Marketing menjawab pesan sederhana dan membaca laporan Drive melalui MCP → Rust. Jawaban final menampilkan kedua total tayangan organik yang cocok dengan laporan, tautan sumber, status zona waktu Followers yang belum terverifikasi, dan rekonsiliasi Revenue yang parsial. Replay fixture menunjukkan bahwa klaim tambahan dari keluaran model bisa berbeda dari bukti Rust. Profil Sales & Marketing kini memasang plugin `grun-report-evidence`. Jika alat laporan dipanggil, plugin menahan jawaban model dan menampilkan isi serta tautan sumber dari hasil alat pada giliran yang sama. Jejak ini adalah pembacaan laporan melalui MCP → Rust, dengan status terbit yang sudah ada di Drive. Alur ini tidak membuat tugas induk atau anak Reporting Desk di Rust. Dua percobaan ulang di Opera GX lulus dalam 210 dan 116 detik setelah pengaman diperbaiki agar bukti tetap tersedia saat Hermes memuat ulang plugin.

Renderer menggunakan Hermes Webapp bawaan dari commit pada `hermes/config.example.yaml`. Tema GRÜN diterapkan dengan `python3 hermes/branding/apply.py LOKASI_HERMES`. Gunakan checkout Hermes terpisah. Pertahankan lisensi MIT upstream.

Untuk checkout Hermes di Lenovo, clone `https://github.com/NousResearch/hermes-agent.git`, checkout SHA pada `hermes/config.example.yaml`, lalu jalankan patch branding dari repo GRÜN sebelum build.

Dengan Node 26, Corepack, Python 3.14, dan uv, jalankan dari checkout Hermes:

```sh
corepack pnpm@12.15.0 install --frozen-lockfile --filter hermes...
uv sync --locked --python 3.14 --no-dev --extra mcp --extra web
node scripts/build/webapp.mjs --source "$PWD" --out "$PWD/apps/desktop/dist-webapp"
```

Dari root GRÜN, buat dua home lokal di direktori privat baru di luar checkout:

```sh
python3 hermes/configure.py "$HOME/.local/share/grun-hermes"
```

Muat variabel dari `rust.env` pada shell backend Rust. Jalankan Rust dengan `GRUN_HERMES_FIXTURE=1` untuk contoh sintetis kedua ruang. Untuk Sales & Marketing aktual, isi `GRUN_HERMES_SALES_REPORT_ID` dengan ID berkas hasil publikasi Sales & Marketing di folder AI Office dan gunakan konfigurasi OAuth perusahaan yang sudah disetujui. Rust memverifikasi folder, drive, dan kunci publikasi sebelum membuka teks. Endpoint Hermes hanya menerima permintaan baca dan memverifikasi token ruang untuk setiap permintaan. Operations & Performance memakai Morning Board sintetis.

Kedua profil memakai `gpt-6-luna` melalui `openai-api`. Simpan `OPENAI_API_KEY` masing-masing di `.env` dalam home profilnya (mode 0600). Gunakan key Operations tersendiri. Launcher menampilkan status **GPT-6 Luna belum dikonfigurasi** untuk ruang yang belum punya key. Inferensi dasbor Rust memakai `GRUN_RUST_OPENAI_API_KEY` khusus backend. Alat pembacaan MCP → Rust dapat bekerja tanpa key inferensi Rust.

Launcher memigrasikan konfigurasi model lama saat dijalankan. Pertahankan home, riwayat, dan token ruang yang sudah ada. Jika perlu, ubah daftar di `platform_toolsets` dari `mcp` ke `grun_reports` di setiap profil Hermes lokal. Untuk profil Sales yang dibuat sebelum plugin ditambahkan, salin direktori `hermes/plugins/grun-report-evidence` ke subdirektori `plugins` dalam home Sales. Tambahkan `grun-report-evidence` ke `plugins.enabled`, atur `tools.tool_search.enabled` ke `"off"` agar skema alat tunggal tersedia langsung, lalu mulai ulang gateway profil Sales.

Jalankan **satu** launcher per laptop dari root GRÜN. Pakai kembali direktori state privat yang berisi kedua home agar riwayat, kredensial, dan token tetap tersedia. Untuk instalasi lama, hentikan gateway ruang yang masih berjalan sendiri sebelum memulai launcher bersama. Terapkan kembali patch branding dan build renderer sebelum upgrade.

```sh
# Asus, default Sales & Marketing, port 9120
bash hermes/launch.sh "$HERMES_CHECKOUT" "$GRUN_HERMES_STATE" asus

# Lenovo, default Operations & Performance, port 9121
bash hermes/launch.sh "$HERMES_CHECKOUT" "$GRUN_HERMES_STATE" lenovo
```

Setel `HERMES_CHECKOUT` ke checkout upstream yang sudah dibangun dan `GRUN_HERMES_STATE` ke direktori privat yang dibuat oleh `configure.py`. Untuk state yang sudah ada, salin versi terkini plugin `grun-report-evidence` ke home Sales sebelum menjalankan launcher, termasuk ketika Sales menjadi profil kedua di Lenovo.

Launcher mendaftarkan home ruang lain sebagai profil Hermes bawaan lewat symlink di bawah `profiles/` dan mengaktifkan gateway multiplex. Buka tautan masuk lokal sekali pakai, lalu pilih ruang dari daftar agen di sidebar Chats. Hermes menampilkan pesan koneksi apabila agen yang dipilih sedang tidak dilayani gateway. Kedua ruang tetap mempunyai home, riwayat, token MCP, dan izin Rust masing-masing. Dashboard loopback di satu akun OS memberikan akun tersebut akses ke kedua ruang.

Pada Asus, Opera GX membuka profil Sales & Marketing di port 9120. `gpt-6-luna` menjawab `SIAP` dan satu panggilan `read_room_report` menampilkan laporan sintetis melalui Rust. Uji memblokir akses ke port Ollama untuk gateway dan backend fixture. Launcher menampilkan status belum dikonfigurasi untuk Operations yang belum memiliki key.

### Bukti uji Sales & Marketing dengan fixture

Di chat baru Opera GX pada port 9120, pertanyaan uji berbunyi “Berapa tayangan organik tiap merek pada laporan Sales 1–3 Desember? Sebutkan sumbernya dan status rekonsiliasi Revenue.” Jejak Hermes mencatat model efektif `openai-api: gpt-6-luna`. Kedua jawaban menampilkan Merek A **12** dan Merek B **8** tayangan organik untuk 1–3 Desember 2026 UTC, sumber **Fixture sintetis**, serta rekonsiliasi **Revenue parsial**.

| Uji | Waktu hingga jawaban tampil | Permintaan tool Luna | Pembacaan Rust yang terukur |
| --- | --- | --- | --- |
| Awal | 14,1 detik | 2 × `read_room_report` | Log Rust awal hanya mencatat startup. Hermes mencatat hasil tersedia untuk kedua panggilan. |
| Satu pengulangan | 9,44 detik | 2 × `read_room_report` | 2 respons HTTP 200 berisi fixture Sales, dicocokkan menurut urutan dan waktu hasil tool. |

ID panggilan awal adalah `call_2428d24eb1684dffb92ae790d5db9a99` dan `call_0808f325e868401ba17bc02ae162bddb`. ID pengulangan adalah `call_91831594137d4a8484653836a8c5274c` dan `call_77f7745f515b463f9824ea49efb326b0`. Pada pengulangan, masing-masing respons Rust mendahului hasil tool Hermes sekitar 13 ms dan 9 ms.

Indeks Graphify 0.9.129 dibuat di luar checkout dari `git archive` dengan `GRAPHIFY_BACKEND=none graphify extract . --code-only`. Indeks membantu menelusuri `respond()` → `read_report()` di MCP dan cabang fixture di handler Rust. Kode menunjukkan satu GET per pemanggilan MCP. Plugin menyimpan bukti laporan untuk ditampilkan dan mengirim status ketersediaan ke model. Pengulangan membuktikan bahwa dua permintaan model menghasilkan dua pembacaan Rust. Alasan model meminta pembacaan kedua masih belum terverifikasi.

Verifikasi di perangkat Lenovo masih tertunda.

Jalankan `npm test` untuk memeriksa alur MCP → Rust melalui fixture serta autentikasi antarruang.


## Pilot rank OTA (Agent 1)

Observasi publik Booking.com untuk Grün Uluwatu. Kedua pencarian memakai destinasi Uluwatu, urutan bawaan **Our top picks**, IDR, satu kamar untuk dua dewasa dan dua malam, tanpa login.

| Diambil (WITA) | Menginap | Posisi tampil | Kartu yang diperiksa | Promo |
|---|---|---:|---:|---|
| 14 Desember 2026, 09.19.49 | 18–20 Desember 2026 | 1 | 15 | Late Escape Deal |
| 14 Desember 2026, 09.26.01 | 25–27 Desember 2026 | 9 | 20 | Late Escape Deal |

Label sponsor tidak terlihat pada kartu Grün di kedua observasi. Baseline diambil melalui sesi privat pada Asus. Pengamatan kedua memakai browser cloud tanpa login. Mode privat dan kesetaraan lokasi jaringan untuk browser cloud belum terverifikasi. Kedua baris adalah observasi terpisah untuk tanggal menginap dan lingkungan browser yang berbeda. Bukti baseline disimpan di luar Git.

Cakupan pilot ini satu properti pada satu OTA. Posisi 1 dan 9 berasal dari dua tanggal menginap dan lingkungan pencarian berbeda, sehingga keduanya tidak membuktikan perubahan peringkat. Gerbang Agent 1 masih mencakup empat OTA, tiga properti, 12 Jumat ke depan setiap hari, 52 Jumat pada Senin, dan lima hari penerbitan harian berturut-turut. Simpan kondisi pencarian dan pisahkan hasil bersponsor ketika mengambil bukti lanjutan.
