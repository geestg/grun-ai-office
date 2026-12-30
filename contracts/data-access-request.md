# Permintaan akses data GRÜN AI Office

Status 30 Desember 2026. Daftar ini memuat seluruh akses yang masih kurang. Tabel dan kolomnya dicocokkan dengan metadata skema `public` pada hari yang sama, tanpa membaca isi tabel. Belum ada SQL yang dijalankan.

## Batas arsitektur

- GRÜN AI Office membaca sumber resmi perusahaan melalui role dan view miliknya sendiri. Semua view aplikasi bernama `ai_office_*`.
- Skema `hermes`, role `hermes_reader`, dan layanan Hermes tidak dipakai dan tidak diubah. Aplikasi tetap berjalan bila Hermes berhenti atau berubah.
- Pengembangan dan runtime berada di laptop Asus. Tidak ada langkah di daftar ini yang dikerjakan di Lenovo.
- Aplikasi hanya membaca agregat. Nama tamu, kontak, nomor reservasi, dan isi pesan tidak keluar dari database.

Saat ini aplikasi hanya boleh membaca produksi GRÜN Uluwatu untuk booking 22 Desember 2026. Laporan untuk cakupan lain ditolak dengan alasannya.

## Ringkasan keputusan

| No | Keputusan | Pemberi | Yang terbuka |
| --- | --- | --- | --- |
| A | Tujuh view agregat milik GRÜN AI Office | Pemilik tiap sumber, lalu administrator database | Pick Up, Channels, Property × Channel, MoM, YoY, Day by Day, On the Books, Room Production, WhatsApp, Google Analytics, Google Ads, Guest Happiness |
| B | Jumlah kamar jual resmi per properti | Pemilik operasional properti | Fill-up Target dan persentase okupansi |
| C | Jam pembuatan booking | Pengelola VHP dan pipeline | Live Now, Hour by Hour, Strength of the Day |
| D | Pembacaan Sales CRM | Pemilik CRM | Prioritas B2B |
| E | Akun Meta Ads | Marketing | Meta Ads |
| F | Pengiriman ringkasan ke GPT-6 Luna | Pemilik tiap sumber | Rangkuman bahasa bebas. Laporan PDF dan HTML tidak memerlukannya |

Mulai dari A, B, dan D. View di butir A dapat disetujui sebagian, karena setiap view berdiri sendiri.

## A. View agregat

SQL lengkapnya ada di [rancangan untuk ditinjau](sales-production-access.review.sql), termasuk izin dan cara membatalkannya.

| Bagian laporan | View | Tabel resmi | Kolom hasil | Periode |
| --- | --- | --- | --- | --- |
| Pick Up, Channels, Property × Channel, MoM, YoY, Day by Day | `ai_office_sales_daily_v3` | `all_reservation_list`, `_dlt_loads` | `property`, `business_date`, `bookings`, `room_nights`, `revenue_booked_idr`, `cancelled_bookings`, `cancelled_room_nights`, `last_loaded_at`, `is_complete`, `pick_up` per kanal | Hari ini mundur 92 hari, dan 364–434 hari lalu |
| On the Books | `ai_office_on_the_books_v1` | `all_reservation_list`, `_dlt_loads` | `property`, `stay_date`, `rooms`, `rooms_booked_last_7_days`, `last_loaded_at`, `is_complete` | Malam ini dan 29 malam berikutnya |
| Room Production | `ai_office_room_production_v1` | `all_reservation_list`, `_dlt_loads` | `property`, `stay_date`, `rooms`, `complimentary_rooms`, `room_revenue_idr`, `last_loaded_at`, `is_complete` | 92 malam terakhir |
| WhatsApp | `ai_office_whatsapp_hourly_v1` | `wa_conversations` | `business_date`, `hour`, `guest_chats`, `room_enquiries`, `confirmed_enquiries`, `updated_at` | Hari ini mundur 92 hari, per jam |
| Google Analytics | `ai_office_web_daily_v1` | `site_overview_analytic`, `traffic_by_source_analytic`, `bookings_analytic` | `business_date`, `sessions`, `organic_sessions`, `paid_sessions`, `transactions`, `revenue`, `updated_at`, `is_complete` | Hari ini mundur 92 hari, dan 364–434 hari lalu |
| Google Ads | `ai_office_google_ads_daily_v1` | `account_performance_ads` | `business_date`, `account_currency`, `impressions`, `clicks`, `cost`, `conversions`, `conversion_value`, `updated_at`, `is_complete` | Hari ini mundur 92 hari, dan 364–434 hari lalu |
| Guest Happiness | `ai_office_guest_happiness_daily_v1` | `checkout_capture`, `glitch_submissions`, `review` | Jumlah checkout, skor, dan skor rendah; insiden, insiden berat, selesai, dan dipulihkan; ulasan, ulasan rendah, dan yang belum dibalas; waktu pembaruan tiap sumber | Hari ini mundur 92 hari |

**Jenis izin:** `SELECT` pada tujuh view itu untuk `ai_office_uluwatu_reader`, role milik GRÜN AI Office yang sudah dipakai pilot. Role ini tidak mendapat akses ke tabel sumber. View berada di skema `public`, jadi pengaturan Data API tidak perlu diubah.

**Alasan:** role aplikasi sekarang hanya dapat membaca dua view pilot. Laporan periode, pembanding, dan bagian selain Pick Up memerlukan data di luar pilot itu.

**Langkah manager:**

1. Minta persetujuan tertulis pemilik VHP, WhatsApp, Google Analytics, Google Ads, dan Guest Happiness di Issue #18. Sebutkan view, tiga properti, dan periodenya. Guest Happiness juga menunggu keputusan di Issue #10.
2. Serahkan rancangan SQL kepada administrator database untuk ditinjau. View yang belum disetujui dihapus dari rancangan sebelum dijalankan.
3. Setelah administrator menjalankannya, kabari view mana yang aktif. Tidak ada password atau API key yang perlu dikirim. Aplikasi memakai sesi baca yang sudah tersimpan di Asus.

**Yang perlu diputuskan saat peninjauan:**

- **Nama role:** `ai_office_uluwatu_reader` akan membaca tiga properti. Administrator boleh membuat role baru dengan izin yang sama. Nama role itu lalu perlu disesuaikan di aplikasi.
- **Status reservasi:** rancangan produksi hanya mengecualikan pembatalan dan complimentary. `TENTATIVE`, `NO SHOW`, dan `ROOM SHARER` ikut terhitung sampai pemilik VHP memutuskan.
- **Room Production:** revenue reservasi dibagi rata ke setiap malam. Definisi ini perlu dicocokkan dengan laporan Room Production di VHP.
- **Guest Happiness:** batas skor rendah 7 dari 10 masih usulan. Ulasan berskala 5 dikonversi ke 10.
- **Google Analytics:** mata uang revenue perlu dipastikan.

**Kriteria verifikasi:**

- Role aplikasi dapat membaca view yang disetujui dan ditolak saat membaca tabel sumbernya.
- `anon` dan `authenticated` ditolak saat membaca semua view `ai_office_*`.
- Uluwatu 22 Desember 2026 di `ai_office_sales_daily_v3` dicocokkan dengan view pilot. Selisih boleh terjadi hanya karena reservasi yang dimuat ganda, dan harus dapat dijelaskan.
- Jumlah kanal sama dengan total harian untuk booking, room nights, dan revenue.
- Satu malam Room Production dan On the Books per properti cocok dengan laporan VHP.
- Kueri periode terpanjang selesai di bawah batas 8 detik milik Data API.
- `last_loaded_at` maju setelah pemuatan VHP berikutnya.
- Izin dan definisi objek di luar `ai_office_*` tidak berubah.

## B. Kapasitas untuk Fill-up Target

**Sumber dan cakupan:** daftar kamar jual resmi Uluwatu, Canggu, dan Ubud. Acuan yang ada saling berbeda: Uluwatu 67, 66, atau 65, Canggu 15 atau 16, Ubud 3.

**Kolom dan periode:** properti, jumlah kamar, tanggal mulai dan akhir berlaku, serta perlakuan kamar rusak jangka panjang.

**Jenis izin:** keputusan tertulis, bukan akses database.

**Langkah manager:** minta pemilik operasional menetapkan satu angka per properti beserta tanggal berlakunya, lalu tulis di Issue #18.

**Alasan dan verifikasi:** target 80% dan okupansi tidak dihitung tanpa angka ini. Angka diterima bila sumber dan tanggal berlakunya tercatat, dan kamar terisi di view tidak melebihinya.

## C. Live Now, Hour by Hour, dan Strength of the Day

**Sumber dan cakupan:** VHP untuk tiga properti. Sisi chat sudah tercakup oleh `ai_office_whatsapp_hourly_v1` di butir A.

**Yang diperlukan:** jam booking tidak ada di `all_reservation_list`, `vhp_reservation_mirror`, maupun API VHP yang sudah diperiksa. Pilih salah satu:

1. VHP mengirim jam pembuatan booking, dan pipeline memuatnya setiap jam. Ini pilihan utama, karena riwayatnya bisa ikut terisi.
2. Pipeline memuat VHP setiap jam dan menyimpan total hari berjalan. Riwayat baru terkumpul sejak diaktifkan.

**Kolom dan periode:** `property`, `business_date`, `hour`, `bookings`, `room_nights`, `revenue_booked_idr`, dan `last_loaded_at`, untuk hari ini dan 56 hari sebelumnya. Rancangan `ai_office_sales_hourly_v1` ada di berkas SQL yang sama dan masih berupa komentar.

**Jenis izin:** `SELECT` pada view itu setelah sumber jamnya tersedia.

**Langkah manager:** tanyakan ke penyedia VHP apakah jam pembuatan dapat dikirim, beserta biayanya. Bila tidak, minta pengelola pipeline menyiapkan pemuatan per jam.

**Alasan dan verifikasi:** pembanding harus memakai jam yang sama pada hari berbeda. Jumlah seluruh jam harus sama dengan total harian.

## D. Prioritas B2B

**Sumber dan cakupan:** Google Sheets Sales CRM, tab EVENTS A sampai Q dan AGENTS A sampai L. Kolom telepon, email, ringkasan, dan tab LOG tidak dibaca. Rinciannya ada di [cakupan Sales CRM](sales-crm-scope.md).

**Periode:** seluruh peluang yang masih terbuka saat dibaca.

**Jenis izin:** baca saja, melalui akses Drive perusahaan milik aplikasi.

**Langkah manager:**

1. Minta pemilik CRM menyetujui secara tertulis pembacaan tab dan kolom tersebut.
2. Simpan ID Sheet di Asus, di `~/.config/grun-ai-office/sales-crm.env` dengan mode `0600`. Jangan kirim lewat chat.

**Alasan dan verifikasi:** daftar tindak lanjut memerlukan tahap, pemilik, dan kontak terakhir. `--sales-crm-check` harus menampilkan jumlah catatan yang sama dengan Sheet.

## E. Meta Ads

**Sumber dan cakupan:** akun iklan Meta perusahaan. Tabelnya tidak ditemukan di skema `public`.

**Kolom dan periode:** platform, akun, tanggal, tayangan, klik, dan belanja rupiah, sesuai [kontrak iklan](ads-daily-v1.schema.json), untuk 92 hari terakhir.

**Jenis izin:** baca iklan (`ads_read`) lewat koneksi resmi Meta.

**Langkah manager:** tunjuk akun yang dipakai, lalu beri akses baca kepada aplikasi yang ditentukan Marketing. Token disimpan di berkas konfigurasi privat di Asus.

**Alasan dan verifikasi:** funnel pemasaran belum memuat Meta. Belanja harian harus sama dengan Ads Manager.

## F. Pengiriman ke GPT-6 Luna

Izin baca tidak mencakup pengiriman ke model. Laporan PDF dan HTML dihitung dan ditulis oleh Rust, jadi tidak memerlukan butir ini. Untuk rangkuman bahasa bebas, pemilik setiap sumber menyetujui sumbernya satu per satu, lalu namanya ditambahkan ke `GRUN_LUNA_APPROVED_SOURCES`. Data tamu menunggu keputusan E di Issue #10.

## Setelah akses diberikan

Pembaca live masih dibatasi pada pilot. Yang dikerjakan di Asus, berurutan:

1. Jalankan kriteria verifikasi butir A dengan sesi baca aplikasi.
2. Buka `ai_office_sales_daily_v3` untuk data live dan sesuaikan pembacanya, karena view ini mengirim `channel_detail`, sedangkan [kontrak yang diuji](sales-production-daily-v3.schema.json) masih memakai `source_of_business`.
3. Sambungkan On the Books, yang pembacanya sudah diuji dengan fixture.
4. Tulis pembaca Room Production, WhatsApp, Google Analytics, Google Ads, dan Guest Happiness, masing-masing dengan tes mock.
5. Buka cakupan properti dan tanggal di Koordinator setelah angkanya cocok.
