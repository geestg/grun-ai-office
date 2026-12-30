# Permintaan akses data Koordinator

Status 30 Desember 2026. Daftar ini menggabungkan seluruh akses yang masih kurang. Kolom dan izin di bawah dicocokkan dengan metadata database pada hari yang sama, tanpa membaca isi tabel. Tidak ada SQL di berkas ini yang sudah dijalankan.

Aplikasi saat ini hanya boleh membaca produksi GRÜN Uluwatu untuk booking 22 Desember 2026. Laporan untuk cakupan lain ditolak dengan alasannya.

## Ringkasan keputusan

| No | Keputusan | Pemberi | Yang terbuka |
| --- | --- | --- | --- |
| A | Akses baca ke view Hermes yang sudah ada | Pemilik VHP dan pengelola database | Pick Up, Channels, MoM, YoY, Day by Day, On the Books, WhatsApp, sesi website, Google Ads, Guest Happiness |
| B | Jumlah kamar jual resmi per properti | Pemilik operasional properti | Fill-up Target dan persentase okupansi |
| C | Jam pembuatan booking | Pengelola VHP dan pipeline | Live Now, Hour by Hour, Strength of the Day |
| D | Riwayat malam inap lebih dari 10 hari | Pengelola database | Room Production bulanan |
| E | Pembacaan Sales CRM | Pemilik CRM | Prioritas B2B |
| F | Sumber Meta Ads, sesi organik dan berbayar, serta permintaan kamar WhatsApp | Marketing dan pengelola database | Kelengkapan funnel pemasaran |
| G | Pengiriman ringkasan ke GPT-6 Luna | Pemilik tiap sumber | Rangkuman bahasa bebas. Laporan PDF dan HTML tidak memerlukannya |

A, B, dan E memberi hasil terbanyak dan tidak memerlukan view baru.

## A. View Hermes

Skema `hermes` sudah berisi agregat harian tanpa data tamu. Yang dapat membacanya hanya role `hermes_reader`. Role aplikasi, `ai_office_uluwatu_reader`, belum memiliki `USAGE` maupun `SELECT` di sana.

| Bagian laporan | View | Kolom | Periode di view | Batasan |
| --- | --- | --- | --- | --- |
| Pick Up, Day by Day | `hermes.reservasi_harian` | `properti`, `tanggal_dibuat`, `kanal`, `direct`, `booking`, `malam_kamar`, `pendapatan`, `batal`, `no_show`, `complimentary`, `status_kosong`, `status_tidak_dikenal`, `sementara` | 400 hari terakhir | Hari berjalan bertanda `sementara` |
| Channels, Property × Channel | `hermes.reservasi_harian` | Sama | 400 hari terakhir | Semua OTA tergabung. Booking.com dan Agoda tidak terpisah |
| MoM dan YoY | `hermes.reservasi_harian` | Sama | 400 hari terakhir | YoY hanya untuk sekitar 35 hari terakhir dari tanggal laporan |
| On the Books | `hermes.malam_harian` | `properti`, `malam`, `kamar`, `kamar_gratis`, `pendapatan_kamar`, dan kolom `_tahun_lalu` serta `_posisi_tahun_lalu` | 10 malam lalu sampai 125 malam ke depan | Posisi tahun lalu dapat terlalu rendah, karena booking yang kemudian batal tidak terlihat |
| Room Production | `hermes.malam_harian` | Sama | 10 malam terakhir | Periode lebih panjang memerlukan butir D |
| WhatsApp | `hermes.whatsapp_harian`, `hermes.wa_menunggu` | `tanggal`, `jenis_kontak`, `properti`, `percakapan`, `sementara`; `menunggu`, `lebih_24_jam` | Harian | Tidak ada jam dan tidak ada jenis permintaan kamar |
| Google Analytics | `hermes.website_harian` | `situs`, `tanggal`, `sesi`, `sementara`, `baris_ganda`, `waktu_muat` | Harian | Organik dan berbayar belum terpisah, booking website belum ada |
| Google Ads | `hermes.iklan_google_harian`, `hermes.iklan_kampanye_harian` | Biaya, tayangan, klik, konversi, nilai konversi, `waktu_muat` | Harian | Hanya Google |
| Guest Happiness | `hermes.checkout_harian`, `hermes.skor_inhouse`, `hermes.glitch_harian`, `hermes.glitch_rincian_harian`, `hermes.review_harian`, `hermes.review_rendah_harian` | Jumlah dan total skor, `skor_7_ke_bawah`, `diminta_review`, `kategori`, `tingkat`, `ada_recovery`, `belum_dibalas` | Harian | Agregat saja. Nomor kamar dan nama tamu tidak tersedia. Pemilik tindak lanjut menunggu keputusan di Issue #10 |
| Waktu pemuatan | `hermes.kesegaran` | `sumber`, `jenis`, `waktu` | Terakhir | Wajib untuk menandai data usang |

**Jenis izin:** `USAGE` pada skema dan `SELECT` pada 14 view di atas. Tanpa izin tulis dan tanpa akses ke tabel `public`.

**Langkah manager:**

1. Setujui secara tertulis, di Issue #18, pembacaan ketiga properti dan rentang tanggal view tersebut. Persetujuan ini memperluas izin yang sekarang hanya Uluwatu, 22 Desember 2026.
2. Minta pengelola database meninjau lalu menjalankan SQL di bawah.
3. Minta pengelola database menambahkan `hermes` di Supabase Dashboard, pada pengaturan Data API, bagian skema yang diekspos.
4. Kabari bahwa ketiganya selesai. Tidak ada password atau API key yang perlu dikirim. Aplikasi memakai sesi pembaca yang sudah tersimpan di Asus.

```sql
-- RANCANGAN, belum dijalankan. Dijalankan pengelola database setelah persetujuan.
grant usage on schema hermes to ai_office_uluwatu_reader;
grant select on
  hermes.reservasi_harian, hermes.malam_harian, hermes.whatsapp_harian, hermes.wa_menunggu,
  hermes.website_harian, hermes.iklan_google_harian, hermes.iklan_kampanye_harian,
  hermes.checkout_harian, hermes.skor_inhouse, hermes.glitch_harian, hermes.glitch_rincian_harian,
  hermes.review_harian, hermes.review_rendah_harian, hermes.kesegaran
to ai_office_uluwatu_reader;

-- Membatalkan:
-- revoke select on all tables in schema hermes from ai_office_uluwatu_reader;
-- revoke usage on schema hermes from ai_office_uluwatu_reader;
```

Nama role itu menyebut Uluwatu, sedangkan izinnya akan mencakup tiga properti. Pengelola database boleh memilih role baru dengan izin yang sama.

**Kriteria verifikasi:**

- `anon` dan `authenticated` tetap tidak dapat membaca skema `hermes` setelah skemanya diekspos.
- Role aplikasi dapat membaca 14 view itu dan ditolak saat membaca `public.all_reservation_list`.
- Uluwatu 22 Desember 2026 di `reservasi_harian` sama dengan view pilot untuk booking, room nights, dan revenue. Bila berbeda, definisi pembatalan, complimentary, dan pemuatan ganda dicocokkan dulu.
- Kueri 92 hari selesai di bawah batas 8 detik milik Data API.
- `waktu` di `kesegaran` maju setelah pemuatan VHP berikutnya.

## B. Kapasitas untuk Fill-up Target

**Sumber dan cakupan:** daftar kamar jual resmi Uluwatu, Canggu, dan Ubud. Acuan yang ada saling berbeda: Uluwatu 67, 66, atau 65, Canggu 15 atau 16, Ubud 3.

**Kolom dan periode:** `properti`, `jumlah_kamar`, `berlaku_mulai`, `berlaku_sampai`, dan perlakuan kamar rusak jangka panjang.

**Jenis izin:** keputusan tertulis, bukan akses database.

**Langkah manager:** minta pemilik operasional menetapkan satu angka per properti beserta tanggal berlakunya, lalu tulis di Issue #18.

**Alasan dan verifikasi:** target 80% dan okupansi tidak dihitung tanpa angka ini. Angka diterima bila sumber dan tanggal berlakunya tercatat, dan kamar terisi di view tidak pernah melebihinya.

## C. Live Now, Hour by Hour, dan Strength of the Day

**Sumber dan cakupan:** VHP untuk tiga properti, dan `public.wa_conversations` untuk chat.

**Yang diperlukan:** jam booking tidak tersimpan di tabel, view, atau API VHP mana pun yang sudah diperiksa. Pilih salah satu:

1. VHP mengirim jam pembuatan booking. Ini pilihan utama, karena riwayatnya bisa ikut terisi.
2. Pipeline memuat VHP setiap jam dan menyimpan total hari berjalan. Riwayat baru terkumpul sejak diaktifkan.

**Kolom dan periode:** `properti`, `tanggal`, `jam_wita`, `booking`, `malam_kamar`, `pendapatan`, `waktu_muat` untuk hari ini dan 56 hari sebelumnya. Untuk chat: `tanggal`, `jam_wita`, `jenis_kontak`, `percakapan`, dihitung dari `first_msg_ts`.

**Jenis izin:** `SELECT` pada agregat per jam yang dibuat pengelola database. Ini satu-satunya bagian penjualan yang memang memerlukan view baru.

**Langkah manager:** tanyakan ke penyedia VHP apakah jam pembuatan dapat dikirim, beserta biayanya. Bila tidak, minta pengelola pipeline menjadwalkan pemuatan per jam.

**Alasan dan verifikasi:** pembanding harus memakai jam yang sama pada hari berbeda. Jumlah seluruh jam harus sama dengan total harian.

## D. Riwayat Room Production

**Yang diperlukan:** jendela `hermes.malam_harian` diperpanjang dari 10 menjadi 92 malam ke belakang, dengan kolom yang sama.

**Jenis izin:** perubahan definisi view oleh pengelola database, lalu izin yang sama dengan butir A.

**Langkah manager:** setujui perpanjangan jendela dan cocokkan definisinya dengan laporan Room Production di VHP.

**Alasan dan verifikasi:** laporan bulanan memerlukan seluruh malam di bulan itu. Satu malam dicocokkan dengan laporan VHP yang sudah diperiksa di browser.

## E. Prioritas B2B

**Sumber dan cakupan:** Google Sheets Sales CRM, tab EVENTS A sampai Q dan AGENTS A sampai L. Nomor telepon, email, ringkasan, dan LOG tidak dibaca. Rinciannya ada di [cakupan Sales CRM](sales-crm-scope.md).

**Jenis izin:** baca saja, melalui akses Drive perusahaan yang sudah dimiliki aplikasi.

**Langkah manager:**

1. Minta pemilik CRM menyetujui secara tertulis pembacaan tab dan kolom tersebut.
2. Simpan ID Sheet di Asus, di `~/.config/grun-ai-office/sales-crm.env` dengan mode `0600`. Jangan kirim lewat chat.

**Alasan dan verifikasi:** daftar tindak lanjut memerlukan tahap, pemilik, dan kontak terakhir. `--sales-crm-check` harus menampilkan jumlah catatan yang sama dengan Sheet.

## F. Kelengkapan pemasaran

| Kebutuhan | Yang diperlukan | Langkah manager | Verifikasi |
| --- | --- | --- | --- |
| Sesi organik dan berbayar, booking website | Agregat harian dari `traffic_by_source_analytic` dan `bookings_analytic`: `situs`, `tanggal`, `kelompok_sumber`, `sesi`, `booking`, `pendapatan`, `mata_uang`, 400 hari | Minta pengelola database menambah agregatnya di skema `hermes`, dan pastikan mata uangnya | Jumlah sesi sama dengan `website_harian` |
| Permintaan kamar WhatsApp | Kolom jenis permintaan di `whatsapp_harian` | Sama seperti di atas | Jumlahnya tidak melebihi `percakapan` |
| Nama tiap OTA | Kolom `channel_detail` atau padanannya di `reservasi_harian` | Sama seperti di atas | Jumlah tiap OTA sama dengan total kanal OTA |
| Meta Ads | Akun iklan dan sumber harian. Tabelnya tidak ditemukan di database | Tunjuk akun, lalu beri akses baca iklan lewat koneksi resmi Meta | Belanja harian sama dengan Ads Manager |

## G. Pengiriman ke GPT-6 Luna

Izin baca tidak mencakup pengiriman ke model. Laporan PDF dan HTML dihitung dan ditulis oleh Rust, jadi tidak memerlukan butir ini. Untuk rangkuman bahasa bebas, pemilik setiap sumber menyetujui sumbernya satu per satu, lalu namanya ditambahkan ke `GRUN_LUNA_APPROVED_SOURCES`. Data tamu menunggu keputusan E di Issue #10.

## Setelah akses diberikan

Aplikasi belum membaca skema `hermes`. Pembacanya ditulis setelah butir A diverifikasi, karena arti `sementara` dan pemetaan `kanal` perlu dicocokkan dengan view pilot. Urutan kerjanya:

1. Jalankan kriteria verifikasi butir A dengan sesi pembaca aplikasi.
2. Petakan `reservasi_harian` ke produksi harian yang sudah dipakai laporan, dan `malam_harian` ke On the Books.
3. Uji pada mock, lalu cocokkan satu tanggal per properti.
4. Buka cakupan tanggal dan properti di Koordinator.
