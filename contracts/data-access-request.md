# Permintaan akses data GRÜN AI Office

Status 31 Desember 2026. Satu daftar untuk manager: apa yang diminta, kepada siapa, dan pesan yang tinggal disalin. Belum ada SQL yang dijalankan. Akses VHP langsung untuk akun Uluwatu dan Collective sudah aktif di Asus, dan pilotnya cocok dengan Supabase.

## Daftar permintaan

| Selesai | No | Permintaan | Kirim ke | Bukti yang ditunggu |
| --- | --- | --- | --- | --- |
| ☐ | A1 | Persetujuan sumber untuk tujuh view agregat | Pemilik VHP, WhatsApp, Google Analytics dan Google Ads, serta Guest Happiness | Balasan tertulis per sumber |
| ☐ | A2 | Pembuatan view yang sudah disetujui | Administrator database | Daftar view yang aktif |
| ☐ | B | Jumlah kamar jual resmi | Pemilik operasional properti | Satu angka per properti dan tanggal berlakunya |
| ☐ | C | Pembacaan Sales CRM | Pemilik CRM | Persetujuan tertulis, lalu ID Sheet disimpan di Asus |
| ☐ | D | Akun dan akses baca Meta Ads | Marketing | Akun yang ditunjuk dan akses baca aktif |
| ☐ | E | Jam pembuatan booking | Penyedia VHP dan pengelola pipeline | Jawaban tersedia atau tidak, beserta biayanya |
| ☐ | F | Pengiriman ringkasan ke GPT-6 Luna | Pemilik tiap sumber | Persetujuan tertulis per sumber |
| ☑ | G1 | Kredensial VHP Direct API | Manager, langsung di terminal Asus | `python3 scripts/vhp.py --cek` berhasil untuk kedua akun |
| ☐ | G3 | Penerimaan rekonsiliasi VHP Direct API | Pemilik data VHP bersama Revenue | Balasan tertulis atas [hasil rekonsiliasi](vhp-api.md#hasil-rekonsiliasi) |
| ☐ | G2 | Tarif, batas request, dan arti kolom VHP Direct API | Penyedia VHP | Jawaban tertulis untuk pesan G |

**Urutan:** kirim G2, G3, A1, B, dan C lebih dulu. A1 dan A2 tetap diperlukan: VHP Direct API tidak mengirim jam booking maupun nama OTA, dan On the Books tidak dapat dihitung darinya tanpa menarik seluruh riwayat. A2 menyusul setelah A1 dijawab. View boleh disetujui sebagian. Catat jawaban di Issue #18, dan khusus Guest Happiness di Issue #10.

**Definisi metrik:** bersama A1 dan B, lampirkan [daftar definisi](metric-definitions.md). V1, V3, V4, V8, V9, dan K1 dijawab sebelum view dibuat.

**Keamanan:** tidak ada password, token, API key, atau ID Sheet yang dikirim lewat chat, email, atau Issue.

## Pesan siap kirim

### A1. Pemilik sumber data

> Kami meminta persetujuan agar GRÜN AI Office membaca ringkasan data **[VHP / WhatsApp / Google Analytics / Google Ads / Guest Happiness]** untuk laporan manager.
>
> Cakupan: **[salin baris yang sesuai dari tabel di bagian A]**. Aksesnya hanya baca dan hanya berupa jumlah per hari atau per jam. Nama tamu, kontak, nomor reservasi, dan isi pesan tidak ikut.
>
> Mohon balas “setuju” atau tuliskan batasannya, beserta jawaban untuk definisi metrik terlampir. Persetujuan ini belum mencakup pengiriman data ke model AI.

### A2. Administrator database

> Mohon tinjau rancangan di `contracts/sales-production-access.review.sql`. Isinya tujuh view agregat baca-saja di skema `public`, izin `SELECT` untuk satu role aplikasi, dan perintah pembatalannya. View kedelapan masih berupa komentar dan tidak dibuat sekarang.
>
> Sumber yang sudah disetujui: **[daftar]**. Hapus view lainnya sebelum dijalankan. Mohon pastikan juga apakah role `ai_office_uluwatu_reader` tetap dipakai atau diganti role baru dengan izin yang sama.
>
> Setelah selesai, cukup kabari nama view yang aktif. Tidak perlu mengirim password atau key.

### B. Pemilik operasional properti

> Mohon tetapkan jumlah kamar yang dapat dijual di Uluwatu, Canggu, dan Ubud, beserta tanggal mulai berlakunya. Acuan kami berbeda-beda: Uluwatu 67, 66, atau 65, Canggu 15 atau 16, dan Ubud 3.
>
> Mohon jelaskan juga apakah kamar rusak jangka panjang dikurangkan, dan apakah target 80% berlaku untuk semua properti.

### C. Pemilik Sales CRM

> Kami meminta persetujuan agar GRÜN AI Office membaca Google Sheets Sales CRM untuk menyusun daftar tindak lanjut B2B: tab EVENTS kolom A sampai Q dan tab AGENTS kolom A sampai L. Yang dipakai antara lain nama klien, tahap, nilai potensi, pemilik, dan kontak terakhir.
>
> Kolom telepon, email, ringkasan, dan tab LOG tidak dibaca. Aplikasi tidak mengubah isi Sheet. Mohon balas “setuju” atau tuliskan batasannya.

### D. Marketing

> Mohon tunjuk akun Meta Ads yang dipakai untuk laporan dan siapkan akses baca performa iklan (`ads_read`). Yang dibaca hanya tayangan, klik, dan belanja harian selama 92 hari terakhir.
>
> Mohon sebutkan mata uang dan zona waktu akunnya. Token tidak perlu dikirim. Pemasangannya dilakukan langsung di laptop Asus.

### E. Penyedia VHP dan pengelola pipeline

> Laporan reservasi yang kami terima hanya memuat tanggal pembuatan, tanpa jam. Apakah VHP dapat mengirim jam pembuatan booking, termasuk untuk reservasi 56 hari terakhir? Mohon sebutkan zona waktu dan biayanya.
>
> Untuk pengelola pipeline: apakah pemuatan VHP dapat berjalan setiap jam? Bila jam pembuatan tidak tersedia, dapatkah total hari berjalan disimpan pada setiap pemuatan?

### F. Pemilik tiap sumber, untuk GPT-6 Luna

> Kami meminta persetujuan terpisah untuk mengirim ringkasan **[nama sumber]** ke model GPT-6 Luna milik OpenAI, supaya manager dapat bertanya dengan bahasa bebas. Yang dikirim ialah pertanyaan manager dan ringkasan hasil dari sumber ini. **[Untuk Sales CRM: nama klien dapat ikut terkirim.]**
>
> Mohon balas “setuju” atau “tidak” untuk sumber ini. Tanpa persetujuan, laporan PDF dan HTML tetap dapat dibuat, dan data sumber ini tidak dikirim.

### G. Penyedia VHP, untuk Direct API

> Kami memakai VHP Integration API V1.0.1 untuk akun GRÜN Uluwatu dan GRÜN Collective. Mohon jawab:
>
> 1. Berapa tarif per request dan batas request per menit atau per hari untuk endpoint laporan?
> 2. Apakah kedua server yang diberikan berisi data produksi atau staging?
> 3. Kami membaca Canggu, Ubud, dan Villa Canggu di akun Collective menurut tipe kamarnya. Apakah benar, dan adakah kolom properti yang dapat ditambahkan?
> 4. `rsvList` terbukti menyaring tanggal pembuatan. Adakah filter tanggal inap untuk On the Books?
> 5. Apa mata uang `total-revenue`, `expected-revenue`, dan `lodging`? Apakah termasuk pajak, service, dan sarapan?
> 6. Zona waktu apa yang dipakai `creation-date` dan `sessionExpiredAt`?
> 7. Dapatkah jam pembuatan reservasi dan tanggal pembatalan ditambahkan?
> 8. Apa arti kode `ind` 1, 2, dan 3 di `historyOOO`, dan apakah `to-date` termasuk malam terakhir?

## Rincian teknis

### Batas arsitektur

- GRÜN AI Office membaca sumber resmi perusahaan melalui role dan view miliknya sendiri. Semua view aplikasi bernama `ai_office_*`.
- Skema `hermes`, role `hermes_reader`, dan layanan Hermes tidak dipakai dan tidak diubah.
- Pengembangan dan runtime berada di laptop Asus. Tidak ada langkah di daftar ini yang dikerjakan di Lenovo.

Saat ini aplikasi hanya boleh membaca produksi GRÜN Uluwatu untuk booking 22 Desember 2026. Laporan untuk cakupan lain ditolak dengan alasannya.

### A. View agregat

SQL lengkapnya ada di [rancangan untuk ditinjau](sales-production-access.review.sql). Tabel dan kolomnya dicocokkan dengan metadata skema `public` tanpa membaca isi tabel. Data mencakup Uluwatu, Canggu, dan Ubud, kecuali WhatsApp, Google Analytics, dan Google Ads yang tidak dipecah per properti.

| Bagian laporan | View | Tabel resmi | Kolom hasil | Periode |
| --- | --- | --- | --- | --- |
| Pick Up, Channels, Property × Channel, MoM, YoY, Day by Day | `ai_office_sales_daily_v3` | `all_reservation_list`, `_dlt_loads` | `property`, `business_date`, `bookings`, `room_nights`, `revenue_booked_idr`, `cancelled_bookings`, `cancelled_room_nights`, `last_loaded_at`, `is_complete`, `pick_up` per kanal | Hari ini mundur 92 hari, dan 364–434 hari lalu |
| On the Books | `ai_office_on_the_books_v1` | `all_reservation_list`, `_dlt_loads` | `property`, `stay_date`, `rooms`, `rooms_booked_last_7_days`, `last_loaded_at`, `is_complete` | Malam ini dan 29 malam berikutnya |
| Room Production | `ai_office_room_production_v1` | `all_reservation_list`, `_dlt_loads` | `property`, `stay_date`, `rooms`, `complimentary_rooms`, `room_revenue_idr`, `last_loaded_at`, `is_complete` | 92 malam terakhir |
| WhatsApp | `ai_office_whatsapp_hourly_v1` | `wa_conversations` | `business_date`, `hour`, `guest_chats`, `room_enquiries`, `confirmed_enquiries`, `updated_at` | Hari ini mundur 92 hari, per jam |
| Google Analytics | `ai_office_web_daily_v1` | `site_overview_analytic`, `traffic_by_source_analytic`, `bookings_analytic` | `business_date`, `sessions`, `organic_sessions`, `paid_sessions`, `transactions`, `revenue`, `updated_at`, `is_complete` | Hari ini mundur 92 hari, dan 364–434 hari lalu |
| Google Ads | `ai_office_google_ads_daily_v1` | `account_performance_ads` | `business_date`, `account_currency`, `impressions`, `clicks`, `cost`, `conversions`, `conversion_value`, `updated_at`, `is_complete` | Hari ini mundur 92 hari, dan 364–434 hari lalu |
| Guest Happiness | `ai_office_guest_happiness_daily_v1` | `checkout_capture`, `glitch_submissions`, `review` | Jumlah checkout dan skornya, checkout happy dan unhappy; insiden, insiden berat, selesai, dan dipulihkan; ulasan, ulasan rendah, dan yang belum dibalas; waktu pembaruan tiap sumber | Hari ini mundur 92 hari |

**Jenis izin:** `SELECT` pada view yang disetujui untuk `ai_office_uluwatu_reader`, role aplikasi yang sudah dipakai pilot. Role ini tidak mendapat akses ke tabel sumber. Aplikasi memakai sesi baca yang sudah tersimpan di Asus, dan pengaturan Data API tidak berubah. Bila administrator memilih role baru, sesi dan pengaturan aplikasi perlu disesuaikan.

**Alasan:** role aplikasi sekarang hanya dapat membaca dua view pilot. Laporan periode, pembanding, dan bagian selain Pick Up memerlukan data di luar pilot itu.

**Kriteria verifikasi:**

- Role aplikasi dapat membaca view yang disetujui dan ditolak saat membaca tabel sumbernya.
- `anon` dan `authenticated` ditolak saat membaca semua view `ai_office_*`.
- Uluwatu 22 Desember 2026 di `ai_office_sales_daily_v3` dicocokkan dengan view pilot. Selisih boleh terjadi hanya karena reservasi yang dimuat ganda, dan harus dapat dijelaskan.
- Jumlah kanal sama dengan total harian untuk booking, room nights, dan revenue.
- Satu malam Room Production dan On the Books per properti cocok dengan laporan VHP.
- Kueri periode terpanjang selesai di bawah batas 8 detik milik Data API.
- `last_loaded_at` maju setelah pemuatan VHP berikutnya.
- Izin dan definisi objek di luar `ai_office_*` tidak berubah.

### B. Kapasitas kamar

- **Membuka:** Fill-up Target dan persentase okupansi.
- **Kolom:** properti, jumlah kamar, tanggal mulai dan akhir berlaku, serta perlakuan kamar rusak.
- **Jenis izin:** keputusan tertulis, bukan akses database.
- **Verifikasi:** sumber dan tanggal berlakunya tercatat, dan kamar terisi di view tidak melebihinya.

### C. Sales CRM

- **Membuka:** Prioritas B2B, untuk seluruh peluang yang masih terbuka.
- **Jenis izin:** baca saja, melalui akses Drive perusahaan milik aplikasi. Kolomnya ada di [cakupan Sales CRM](sales-crm-scope.md).
- **Pemasangan:** setelah disetujui, simpan ID Sheet di Asus, di `~/.config/grun-ai-office/sales-crm.env` dengan mode `0600`.
- **Verifikasi:** `--sales-crm-check` menampilkan jumlah catatan yang sama dengan Sheet.

### D. Meta Ads

- **Membuka:** sisi Meta di funnel pemasaran. Tabelnya tidak ditemukan di skema `public`.
- **Kolom:** platform, akun, tanggal, tayangan, klik, dan belanja rupiah, sesuai [kontrak iklan](ads-daily-v1.schema.json).
- **Pemasangan:** token disimpan di berkas konfigurasi privat di Asus. Pembacanya belum ditulis.
- **Verifikasi:** belanja harian sama dengan Ads Manager.

### E. Jam pembuatan booking

- **Membuka:** Live Now, Hour by Hour, dan Strength of the Day. Sisi chat sudah tercakup oleh view WhatsApp di bagian A.
- **Alasan:** jam booking tidak ada di `all_reservation_list`, `vhp_reservation_mirror`, maupun respons nyata VHP Direct API.
- **Pilihan utama:** VHP mengirim jam pembuatan dan pipeline memuatnya setiap jam, sehingga riwayatnya bisa ikut terisi.
- **Pilihan kedua:** pipeline menyimpan total hari berjalan setiap jam. Riwayat baru terkumpul sejak diaktifkan.
- **Kolom:** `property`, `business_date`, `hour`, `bookings`, `room_nights`, `revenue_booked_idr`, dan `last_loaded_at`, untuk hari ini dan 56 hari sebelumnya. Rancangannya, `ai_office_sales_hourly_v1`, masih berupa komentar.
- **Verifikasi:** jumlah seluruh jam sama dengan total harian.

### F. GPT-6 Luna

- **Membuka:** percakapan dan rangkuman bahasa bebas. Laporan PDF dan HTML dihitung dan ditulis oleh Rust, jadi tidak memerlukannya.
- **Sumber yang dapat disetujui sekarang:** `vhp`, `linkedin`, `google-hotels`, `company-drive`, dan `sales-crm`. WhatsApp, Google Analytics, iklan, dan Guest Happiness ditambahkan saat pembacanya dibuat. Data tamu menunggu keputusan E di Issue #10.
- **Pemasangan:** nama sumber yang disetujui ditulis di `GRUN_LUNA_APPROVED_SOURCES`, dan API key OpenAI disimpan di berkas yang sama di Asus, `~/.config/grun-ai-office/luna.env` dengan mode `0600`. Berkas ini belum ada.
- **Verifikasi:** sumber yang tidak disetujui tidak pernah masuk ke permintaan model.

### G. VHP Direct API

- **Sudah terbuka di `:43112`:** Pick Up, Channels, Day by day, pembanding, dan jumlah kamar Room Production untuk tanggal yang ditarik, dengan label sumbernya sendiri.
- **Tidak dikirim VHP:** jam booking, tanggal pembatalan, mata uang reservasi, nama OTA, dan identitas properti.
- **Kolom, endpoint, dan perintahnya:** [kontrak VHP Direct API](vhp-api.md). Voucher, transaksi outlet, dan general ledger tidak ada di kode sampai pemilik datanya menyetujui.
- **Verifikasi:** Uluwatu 22 Desember 2026 cocok dengan snapshot Supabase untuk booking, room nights, revenue, dan kanal. Sudah terpenuhi 31 Desember 2026.

## Setelah akses diberikan

Pembaca live masih dibatasi pada pilot. Yang dikerjakan di Asus, berurutan:

1. Jalankan kriteria verifikasi bagian A dengan sesi baca aplikasi.
2. Buka `ai_office_sales_daily_v3` untuk data live dan sesuaikan pembacanya, karena view ini mengirim `channel_detail`, sedangkan [kontrak yang diuji](sales-production-daily-v3.schema.json) masih memakai `source_of_business`.
3. Sambungkan On the Books, yang pembacanya sudah diuji dengan fixture.
4. Tulis pembaca Room Production, WhatsApp, Google Analytics, Google Ads, dan Guest Happiness, masing-masing dengan tes mock.
5. Buka cakupan properti dan tanggal di Koordinator setelah angkanya cocok.
