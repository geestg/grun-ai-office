# Cakupan Sales Production v3

| Sumber | Properti dan tanggal | Status akses |
| --- | --- | --- |
| `ai_office_sales_uluwatu_pilot` | GRÜN Uluwatu, 22 Desember 2026 WITA | Pilot live baca-saja yang sudah diizinkan |
| `ai_office_sales_uluwatu_pickup_pilot` | GRÜN Uluwatu, 22 Desember 2026 WITA, kanal VHP pada pemuatan yang sama | Pilot live baca-saja yang sudah diizinkan |
| `ai_office_sales_daily_v3` | Uluwatu, Canggu, Ubud dan periode kalender di bawah | Kontrak usulan, diuji pada mock loopback |

“Hari ini” dan “kemarin” adalah satu tanggal WITA. “7 hari” dan “30 hari” berakhir kemarin, sesuai acuan, karena hari berjalan belum lengkap. “Minggu lalu” adalah Senin–Minggu sebelum minggu ini. “Bulan lalu” adalah seluruh bulan kalender sebelumnya. Tanggal menyatakan waktu pembuatan booking di `Asia/Makassar`. Permintaan memakai satu properti dan satu periode atau tanggal eksplisit.

Pemeriksaan 30 Desember 2026 pada kontrak ini, Issue #10, #12, dan #18, serta email dan Drive pemilik proyek tidak menemukan persetujuan tertulis untuk memperluas VHP. Cakupan live tetap Uluwatu, 22 Desember 2026. Selama itu, briefing menyebut tanggal datanya dan menyatakan data hari ini belum tersedia, tanpa kueri ke tanggal lain.

## Kontrak perluasan

[Skema respons agregat](sales-production-daily-v3.schema.json) berlaku untuk satu GET ke `/rest/v1/ai_office_sales_daily_v3`. Filter `property=eq.<properti>` dan `business_date=eq.<tanggal>` atau batas inklusif `gte` dan `lte` wajib dikirim. Satu permintaan mencakup maksimal 31 tanggal. Kunci unik respons adalah `(property, business_date)`. Baris ganda atau di luar filter membuat hasil ditolak.

- Gunakan definisi pilot VHP untuk pembatalan, complimentary, room nights, dan revenue booked. Tetapkan satu tanggal pembuatan WITA, properti, dan kanal kanonis untuk setiap reservasi unik sebelum menghitung agregat. Hitung tiap reservasi sekali. Jika reservasi memiliki beberapa baris kamar yang sah, agregasikan room nights dan revenue-nya sekali di reservasi itu. Duplikat ingestion bukan baris kamar tambahan. Bila identitas atau alokasi reservasi konflik, tandai metrik terkait belum tersedia. Invarian satu tanggal per reservasi memungkinkan penjumlahan booking unik harian dalam satu properti.
- `last_loaded_at` berasal dari pemuatan VHP yang berhasil untuk cakupan baris. Breakdown kanal membawa timestamp pemuatan yang sama. Jumlah booking, room nights, dan revenue IDR tiap kanal harus sama dengan total harian. Gunakan satu baris per label VHP asli, termasuk paling banyak satu label `null` bila kanal belum tercatat. Kirim nilai IDR sebagai teks desimal bulat untuk menjaga presisi pada konsumen JSON.
- Baris tanpa bukti pemuatan atau metrik `null` berarti data belum tersedia. Nol produksi yang dikonfirmasi memiliki pemuatan sah, `is_complete: true`, tiga metrik bernilai nol, dan breakdown kanal kosong. Breakdown `null` berarti kanal belum tersedia. Status hari ini masih bisa parsial karena hari berjalan. Jika ada tanggal atau metrik hilang, jangan terbitkan total periode seolah lengkap.

## Blok acuan

Definisi berikut mengikuti acuan “Grün · Sales Production”. Produksi memakai tanggal booking. Booking batal dan complimentary dikecualikan. Laporan ada di **Sales & Pick Up** pada halaman Koordinator dan di chat lewat `Tampilkan Sales Production lengkap <properti> <tanggal>`.

| Blok | Definisi | Sumber dan status |
| --- | --- | --- |
| Fill-up target | Room nights terjual per hari dibagi 80% kamar yang dapat dijual | Pilot harian. Target belum terverifikasi sampai kapasitas resmi dikonfirmasi, jadi hanya room nights aktual yang tampil |
| Channels | Booking, room nights, revenue, ADR, porsi revenue, dan revenue tahun lalu per kanal | Pilot Pick Up. VHP di view ini hanya memakai label `OTA`, tanpa nama OTA. Tahun lalu di luar izin |
| Property × Channel | ADR dan room nights per hari untuk tiap properti dan kanal, dengan tanda bila di bawah satu room night per hari | Pilot Pick Up untuk Uluwatu. Canggu dan Ubud di luar izin |
| Pick Up Report | Room nights, porsi room nights, revenue, ADR, dan booking per grup Direct, B2B, OTA | Pilot Pick Up. Persentase kamar menunggu kapasitas; sarapan hanya ada di workbook |
| Pembanding | Periode dengan panjang sama tepat sebelumnya, dan hari yang sama 52 minggu sebelumnya. Hari berjalan tidak dibanding tahun lalu | Dihitung di Rust dan diuji pada mock. Tanggalnya di luar izin |
| Sales by Channels | Tanggal 1 sampai kemarin, dibanding tanggal yang sama bulan lalu (MoM) dan tahun lalu (YoY), apa pun periode yang dipilih | Dihitung di Rust dan diuji pada mock. Tanggalnya di luar izin |
| Price check Google Hotels | Satu harga per platform untuk inap malam ini di ketiga properti, selisih terhadap Situs Resmi properti yang sama, dan rata-rata selisihnya | Snapshot SerpApi privat. Umurnya mengikuti pengambilan terakhir dan selalu ditampilkan |
| Day by day | Room nights per tanggal booking, minimal 14 tanggal, dengan rata-rata bila semuanya terbaca | Pilot harian, satu tanggal |
| Room Production | Kamar terjual dan revenue per malam inap yang sudah lewat | Rancangan `ai_office_room_production_v1` siap ditinjau. View belum ada |
| On the books | Kamar per malam: kedatangan ≤ malam < keberangkatan, status in-house atau dijamin, tanpa tentative dan batal. Acuan tetap menghitung complimentary di sini | [Kontrak](on-the-books-v1.schema.json) dan pemetaan siap, diuji dengan fixture sintetis. View belum ada |
| Live now, Today hour by hour, Strength of the day | Hari ini dibanding kemarin dan hari yang sama minggu lalu pada jam yang sama. Kuat sedikitnya 10% di atas rata-rata keduanya, lemah lebih dari 10% di bawahnya. Jam booking tidak ada di data yang dimuat, jadi acuan memperkirakan pembandingnya dari waktu chat | Izin VHP hari ini dan izin WhatsApp belum ada |
| WhatsApp Enquiries | Chat tamu baru selain internal dan keluhan, serta yang bertipe permintaan kamar, menurut tanggal pesan pertama WITA. Penandaan mati 28 November–5 Desember 2026, jadi tanggal itu tidak dipakai sebagai pembanding | `wa_conversations` ada, role pembaca belum punya akses |
| Google Analytics | Sesi grunresorts, organik dan berbayar. Berbayar mencakup medium iklan serta kanal Paid, Cross-network, dan Display | `site_overview_analytic` dan `traffic_by_source_analytic` ada, role pembaca belum punya akses |
| Marketing funnel | Atas: tayangan dan klik iklan. Tengah: chat WhatsApp dan sesi web. Bawah: booking VHP. Tahap yang berbeda populasinya tidak dibagi satu sama lain | Baris yang sumbernya belum tersambung disebut belum tersedia |
| Google Ads, Meta Ads | Tayangan, klik, dan belanja harian per akun | [Kontrak](ads-daily-v1.schema.json) siap. Akun belum dihubungkan |

Acuan memakai dua pengelompokan kanal, dan keduanya dipertahankan:

- **Channels:** Direct (WhatsApp, Website, Walk-in), Event, OTA, serta Agen & wholesale, yang juga menampung “Other”.
- **Pick Up Report dan Sales by Channels:** Direct termasuk Event, B2B (Travel Agent, Wholesaler, Affiliate), dan OTA termasuk “Other”.

Acuan mengelompokkan `channel_detail`, sedangkan view pilot membawa `source_of_business`. Label yang tidak punya padanan tampil “Belum terpetakan”. Nama tiap OTA baru bisa tampil bila view berikutnya membawa `channel_detail`.

Pick Up memakai tanggal booking. Room Production dan On the books memakai tanggal inap. Ketiganya tidak saling menggantikan: permintaan Room Production atau On the books dijawab “data belum tersedia” tanpa kueri, bukan dengan angka Pick Up. Definisi Room Production di atas perlu dicocokkan dengan laporan bernama sama di VHP sebelum view-nya dibuat.

### On the books dan forecast VHP

`backend/src/on_the_books.rs` memetakan view tanggal inap dan membandingkannya dengan Daily Forecast VHP:

- Baris yang membawa tanggal booking, properti lain, malam di luar rentang, atau malam ganda ditolak seluruhnya. Malam tanpa baris tampil “belum tersedia”, bukan nol.
- Forecast dibandingkan hanya untuk properti dan tanggal inap yang sama. Forecast tidak pernah mengisi angka On the books.
- Definisinya harus sama dengan acuan Yielding, yaitu kamar in-house dan dijamin. Karena itu catatan hanya diterima dengan *Simulate Guaranteed As In-house* aktif, serta *Exclude Inhouse* dan *Show Occupied Include Tentative* nonaktif.
- Kolomnya diperiksa: kamar aktif − terisi = Available Rooms, lalu dikurangi OOO. Catatan yang tidak cocok ditolak seluruhnya.
- Catatan nyata berada di berkas privat yang ditunjuk `GRUN_VHP_FORECAST`, bentuknya sama dengan `vhp_forecast` di `backend/fixtures/on-the-books.json`. Selama view belum ada, malam yang tercatat tampil di “Dipantau” sebagai “Forecast VHP”, tanpa selisih.
- Kamar aktif dan OOO dari forecast tidak dipakai sebagai kapasitas. Okupansi tidak dihitung sampai `CAPACITIES` terisi.
- Laju tahun lalu dan anggaran dari acuan Yielding belum punya sumber, jadi temuan ini tampil di “Dipantau”, bukan prioritas.

Untuk memakai data nyata diperlukan view dengan bentuk kontrak itu dan izin tertulis pemilik VHP.

### Waktu pemuatan VHP

| Pemuatan terakhir yang terlihat (WITA) | Masih terakhir saat dibaca |
| --- | --- |
| 24 Desember 07:57:07 | 24 Desember sekitar 11:00 |
| 26 Desember 12:56:47 | 26 Desember sekitar 17:00 |
| 28 Desember 18:57:12 | 28 Desember sekitar 21:00 |
| 29 Desember 18:57:19 | 30 Desember 03:25 |
| 30 Desember 07:57:09 | 30 Desember 09:53 |

Polanya konsisten dengan tiga pemuatan sehari, sekitar 07:57, 12:57, dan 18:57 WITA. Pola ini disimpulkan dari `last_loaded_at`, bukan dari konfigurasi pipeline, jadi pemilik pipeline perlu mengonfirmasinya. Pukul 08:05, 13:05, dan 19:05 WITA untuk job briefing masih usulan. Bila pemuatan belum tiba saat job berjalan, snapshot terakhir dan waktu pemuatannya tetap tampil, lalu pemuatan itu terbaca pada jadwal berikutnya.

### Pembanding dari browser VHP

Pemilik proyek memeriksa dua laporan di browser VHP pada 30 Desember 2026. Angkanya disimpan lokal di Asus, bukan di repo. Room Production tidak masuk aplikasi; Daily Forecast tampil di preview sebagai pembanding.

- **Room Production, 29 Desember:** satu hari inap, berisi kolom Room dan room revenue. Properti, filter, dan arti kolom Room belum dicatat.
- **Daily Forecast of Room Occupancy, dibaca 30 Desember:** GRÜN Uluwatu – Kuta-Bali, mulai 30 Desember 2026, tabelnya sampai 12 Januari 2027. Pembacaan ulang pada hari yang sama mencatat ke-14 malamnya dan menggantikan catatan awal yang hanya memuat 30 Desember. Available Rooms adalah kamar aktif dikurangi terisi, dan OOO dikurangkan setelahnya, jadi kamar aktif masih memuat OOO. Semua baris lolos pemeriksaan kolom. Angka ini tidak menetapkan kapasitas jual.

Keduanya memakai basis dan tanggal yang berbeda dari Pick Up 22 Desember, jadi tidak mengoreksi maupun membuktikan angka Pick Up. Keduanya baru dapat dicocokkan setelah view tanggal inap tersedia.

### VHP x GRÜN Integration API

Endpoint, kolom, aturan pengolahan, dan status aksesnya ada di [kontrak VHP Direct API](vhp-api.md). Pilotnya selesai 31 Desember 2026 dan hasilnya cocok. Supabase tetap sumber resmi; VHP Direct API hanya mengisi tanggal dan properti yang belum ada di sana, dengan labelnya sendiri.

### Perbedaan antaracuan

- **Kapasitas Uluwatu:** belum ada inventaris resmi bertanggal berlaku. Sales Production memakai 67 kamar (parameter rancangan di Issue #18), Yielding dan Morning Board 66, Guest Happiness 65. Canggu 15 atau 16.
  - Lembar harga buyout 2026–2028 menjumlah ke 67 unit, sedangkan fact sheet resor (berkas 21 Oktober 2026) menulis 66 dan meminta konfirmasi ulang. Selisihnya di Treehouse Villa: 6 dan 5 unit.
  - Ekspor tipe kamar VHP (berkas 14 September 2026) berisi `Max Avail` 0 untuk semua tipe.
  - Setelah dikonfirmasi, catat jumlah, sumber, dan masa berlakunya di `CAPACITIES` pada `backend/src/sales_blocks.rs`. Target 80% di Sales & Pick Up, chat, dan briefing lalu dihitung dari sana.
- **Kapasitas di dalam HTML yang sama:** Fill-up memakai 67, 15, dan 3 kamar (85), sedangkan Pick Up Report memakai 65, 16, dan 3 unit (84). Keduanya tidak dipakai.
- **Mata uang:** Channels memakai rupiah dari VHP. Tabel Pick Up Report dan Sales by Channels di HTML akhirnya memakai USD dari workbook dengan kurs 16.100, padahal catatannya menulis juta rupiah. Kurs konversi harga hotel di berkas itu 18.420. Aplikasi memakai rupiah asli dari VHP dan tidak mengonversi.
- **Periode:** tombol periode mengubah Channels, tetapi tabel Pick Up Report versi akhir selalu bulan berjalan. Tahun lalu berarti 52 minggu sebelumnya di Channels dan tanggal yang sama di Sales by Channels. Snapshot HTML berhenti pada 15 Desember untuk VHP dan 21 Desember untuk workbook, jadi tidak satu pun dipakai sebagai data live.
- **Sumber Canggu dan Ubud:** sejak awal Desember, HTML mengganti data VHP keduanya dengan workbook, yang jumlah booking-nya hanya perkiraan.
- **Target:** Sales Production mengukur room nights terjual per hari terhadap 80% kapasitas. Yielding mengukur kamar per malam inap terhadap laju tahun lalu dan anggaran. Keduanya tidak saling menggantikan.
- **Penjualan langsung:** Morning Board menghitung booking dari catatan WhatsApp, sedangkan Sales Production menghitung kanal VHP. Angkanya tidak dijumlahkan.
- **Versi Sales Production:** berkas (1) dan (2) identik. Versi (3) menambah funnel dan Meta Ads dengan definisi produksi yang sama. Versi (4) menyusun funnel menjadi atas, tengah, dan bawah, serta menampilkan on the books 30 malam per properti.

### Pencilan 30 Desember 2026

Pick Up Uluwatu 30 Desember ditandai pencilan karena dua reservasi kanal Event. Pemeriksaan agregat di Supabase pada 31 Desember, tanpa membaca data tamu:

- Keduanya berstatus dijamin, berisi beberapa tipe kamar, dan datang pada dua tanggal berbeda di tahun 2027.
- Semuanya berasal dari satu pemuatan, bukan muatan ganda. Tidak ada complimentary, dan ADR-nya wajar.
- Bersama-sama ukurannya jauh di atas booking Event biasa sepanjang 2026.

Menurut sumbernya ini grup nyata, bukan duplikasi. Angkanya tidak diubah dan tetap ditandai. Kepastian akhirnya menunggu tim Sales/Event (E1 di [permintaan akses](data-access-request.md)).

### Status blok di Sales & Pick Up

| Blok | Dengan data nyata sekarang |
| --- | --- |
| Pick Up, Day by Day, Channels, Strength of the Day | Tampil dari pilot Supabase atau VHP Direct API |
| Live Now | Total hari berjalan, tanpa pembanding per jam |
| Room Production | Jumlah kamar dari VHP Direct API, tanpa revenue |
| On the Books | Kamar per malam dari Daily Forecast VHP yang tercatat, tanpa okupansi |
| Price check | Snapshot Google Hotels terakhir beserta umurnya |
| MoM dan YoY | Hanya bila ketiga periodenya terbaca |
| Today hour by hour, Fill-up Target, Marketing funnel atas dan tengah | Belum tersedia. Alasannya tampil di laporan |

## Izin yang masih diperlukan

Daftar lengkap beserta langkah manager ada di [permintaan akses data](data-access-request.md). Bagian yang tersisa memerlukan persetujuan untuk delapan view agregat milik GRÜN AI Office di [rancangan yang belum dijalankan](sales-production-access.review.sql). Tujuh dapat dibuat dari tabel yang ada, sedangkan produksi per jam menunggu sumber jam booking. Tabel, kolom, dan tipenya sudah dicocokkan dengan skema Supabase lewat `EXPLAIN` pada 30 Desember 2026, tanpa membaca isi tabel. Skema `hermes` tidak dipakai.

| View | Tabel sumber | Cakupan | Bagian yang terbuka |
| --- | --- | --- | --- |
| `ai_office_sales_daily_v3` | `all_reservation_list`, `_dlt_loads` | Tiga properti. Tanggal booking 92 hari terakhir dan 364–434 hari lalu | Pick Up, Channels, Property × Channel, Sales by Channels, MoM, YoY, Day by day, pembatalan, serta total hari ini di Live now dan penjualan di Fill-up |
| `ai_office_sales_hourly_v1` | Belum ada | Tiga properti. Hari ini dan 56 hari sebelumnya, per jam WITA | Booking di Today hour by hour, pembanding jam yang sama di Live now dan Strength of the day |
| `ai_office_on_the_books_v1` | `all_reservation_list`, `_dlt_loads` | Tiga properti. Malam ini dan 29 malam berikutnya | On the books |
| `ai_office_whatsapp_hourly_v1` | `wa_conversations` | 92 hari terakhir, per jam | WhatsApp Enquiries, sisi chat di Today hour by hour dan Strength of the day |
| `ai_office_web_daily_v1` | `site_overview_analytic`, `traffic_by_source_analytic`, `bookings_analytic` | grunresorts. 92 hari terakhir dan 364–434 hari lalu | Google Analytics |
| `ai_office_google_ads_daily_v1` | `account_performance_ads` | 92 hari terakhir dan 364–434 hari lalu | Google Ads, dikerjakan terakhir |
| `ai_office_room_production_v1` | `all_reservation_list`, `_dlt_loads` | Tiga properti. 92 malam inap terakhir | Room Production |
| `ai_office_guest_happiness_daily_v1` | `checkout_capture`, `glitch_submissions`, `review` | Tiga properti. 92 hari terakhir | Guest Happiness |

Batas 92 hari menampung bulan lalu beserta periode sebelumnya. Rentang 364–434 hari menampung pembanding tahun lalu.

Jam booking tidak tersimpan di mana pun: `all_reservation_list`, `vhp_reservation_mirror`, dan API VHP V1.0.1 hanya punya tanggal pembuatan. VHP dimuat sekitar 07:57, 12:57, dan 18:57 WITA, jadi waktu pemuatan juga tidak dapat menggantikannya. Produksi per jam memerlukan pemuatan setiap jam dan salah satu dari dua hal ini:

1. Kolom jam pembuatan dari VHP, yang diutamakan. Riwayat 56 hari terisi bila VHP mengirim jam untuk reservasi lama.
2. Total hari berjalan yang disimpan pada setiap pemuatan. Selisihnya menjadi produksi per jam, dan riwayatnya baru terkumpul sejak diaktifkan.

Definisi yang menunggu jawaban pemilik data ada di [daftar definisi metrik](metric-definitions.md). Latar belakangnya:

- **Kapasitas:** jumlah kamar jual per properti, tanggal mulai berlaku, dan perlakuan kamar rusak jangka panjang. Tanpa ini target 80% dan persentase kamar tetap kosong.
- **Status reservasi:** HTML acuan hanya mengecualikan `CANCEL RESERVATION`. Rancangan On the books memakai `GUARANTEED`, `IN HOUSE`, dan `CHECK OUT`, sama dengan Morning Board. Rancangan produksi masih mengikuti HTML, jadi `TENTATIVE`, `NO SHOW`, dan `ROOM SHARER` ikut terhitung sampai diputuskan.
- **Pemuatan ganda:** satu reservasi dapat muncul di beberapa pemuatan, jadi rancangan hanya memakai pemuatan terakhirnya. View pilot dan HTML acuan belum melakukannya.
- **Definisi VHP:** satu kanal per reservasi, aturan hari lengkap, serta kelengkapan riwayat Canggu dan Ubud.
- **Google Analytics:** mata uang revenue. Rancangan hanya memakai snapshot terakhir per tanggal.

Tabel Meta Ads tidak ditemukan di skema `public`, jadi sumbernya perlu ditetapkan tersendiri. Persetujuan mengirim agregat ke GPT-6 Luna terpisah dari izin baca.

Setelah view tersedia, adapter live masih perlu dibuka dari cakupan pilot dan membaca `channel_detail`, pembatalan, serta view WhatsApp, web, dan On the books.

Acuan: [Issue #18](https://github.com/geestg/grun-ai-office/issues/18) dan [Sales Production v3](../README.md#sales-production-v3-di-koordinator).
