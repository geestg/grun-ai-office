# Cakupan Sales Production v3

| Sumber | Properti dan tanggal | Status akses |
| --- | --- | --- |
| `ai_office_sales_uluwatu_pilot` | GRÜN Uluwatu, 22 Desember 2026 WITA | Pilot live baca-saja yang sudah diizinkan |
| `ai_office_sales_uluwatu_pickup_pilot` | GRÜN Uluwatu, 22 Desember 2026 WITA, kanal VHP pada pemuatan yang sama | Pilot live baca-saja yang sudah diizinkan |
| `ai_office_sales_daily_v3` | Uluwatu, Canggu, Ubud dan periode kalender di bawah | Kontrak usulan, diuji pada mock loopback |

“Hari ini” dan “kemarin” adalah satu tanggal WITA. “7 hari” dan “30 hari” mencakup hari ini dan masing-masing 6 atau 29 hari sebelumnya. “Minggu lalu” adalah Senin–Minggu sebelum minggu ini. “Bulan lalu” adalah seluruh bulan kalender sebelumnya. Tanggal menyatakan waktu pembuatan booking di `Asia/Makassar`. Permintaan memakai satu properti dan satu periode atau tanggal eksplisit.

Pemeriksaan 30 Desember 2026 pada kontrak ini, Issue #10, #12, dan #18, serta email dan Drive pemilik proyek tidak menemukan persetujuan tertulis untuk memperluas VHP. Cakupan live tetap Uluwatu, 22 Desember 2026. Selama itu, briefing menyebut tanggal datanya dan menyatakan data hari ini belum tersedia, tanpa kueri ke tanggal lain.

## Kontrak perluasan

[Skema respons agregat](sales-production-daily-v3.schema.json) berlaku untuk satu GET ke `/rest/v1/ai_office_sales_daily_v3`. Filter `property=eq.<properti>` dan `business_date=eq.<tanggal>` atau batas inklusif `gte` dan `lte` wajib dikirim. Satu permintaan mencakup maksimal 31 tanggal. Kunci unik respons adalah `(property, business_date)`. Baris ganda atau di luar filter membuat hasil ditolak.

- Gunakan definisi pilot VHP untuk pembatalan, complimentary, room nights, dan revenue booked. Tetapkan satu tanggal pembuatan WITA, properti, dan kanal kanonis untuk setiap reservasi unik sebelum menghitung agregat. Hitung tiap reservasi sekali. Jika reservasi memiliki beberapa baris kamar yang sah, agregasikan room nights dan revenue-nya sekali di reservasi itu. Duplikat ingestion bukan baris kamar tambahan. Bila identitas atau alokasi reservasi konflik, tandai metrik terkait belum tersedia. Invarian satu tanggal per reservasi memungkinkan penjumlahan booking unik harian dalam satu properti.
- `last_loaded_at` berasal dari pemuatan VHP yang berhasil untuk cakupan baris. Breakdown kanal membawa timestamp pemuatan yang sama. Jumlah booking, room nights, dan revenue IDR tiap kanal harus sama dengan total harian. Gunakan satu baris per label VHP asli, termasuk paling banyak satu label `null` bila kanal belum tercatat. Kirim nilai IDR sebagai teks desimal bulat untuk menjaga presisi pada konsumen JSON.
- Baris tanpa bukti pemuatan atau metrik `null` berarti data belum tersedia. Nol produksi yang dikonfirmasi memiliki pemuatan sah, `is_complete: true`, tiga metrik bernilai nol, dan breakdown kanal kosong. Breakdown `null` berarti kanal belum tersedia. Status hari ini masih bisa parsial karena hari berjalan. Jika ada tanggal atau metrik hilang, jangan terbitkan total periode seolah lengkap.

## Blok acuan

Definisi berikut mengikuti acuan “Grün · Sales Production”. Produksi memakai tanggal booking. Booking batal dan complimentary dikecualikan. Laporan ada di Reporting Desk dan di chat lewat `Tampilkan Sales Production lengkap <properti> <tanggal>`.

| Blok | Definisi | Sumber dan status |
| --- | --- | --- |
| Fill-up target | Room nights terjual per hari dibagi 80% kamar yang dapat dijual | Pilot harian. Target belum terverifikasi sampai kapasitas resmi dikonfirmasi, jadi hanya room nights aktual yang tampil |
| Channels | Booking, room nights, revenue, ADR, dan porsi revenue per kanal | Pilot Pick Up. VHP di view ini hanya memakai label `OTA`, tanpa nama OTA |
| Day by day | Room nights per tanggal booking, minimal 14 tanggal | Pilot harian, satu tanggal |
| On the books | Kamar per malam: kedatangan ≤ malam < keberangkatan, status bukan batal. Acuan tetap menghitung complimentary di sini | Belum ada view. Perlu `property`, `stay_date`, `rooms`, `last_loaded_at`, `is_complete` |
| Today, hour by hour | Chat dan permintaan kamar WhatsApp per jam. VHP tidak mencatat jam booking, jadi acuan memperkirakan pembandingnya | Izin WhatsApp belum ada |
| Google Ads, Meta Ads | Tayangan, klik, dan belanja harian per akun | [Kontrak](ads-daily-v1.schema.json) siap. Akun belum dihubungkan |

Grup kanal mengikuti kontrak v3 repo: Event masuk Direct. Acuan memisahkan Event sebagai grup sendiri.

### Perbedaan antaracuan

- **Kapasitas Uluwatu:** belum ada inventaris resmi bertanggal berlaku. Sales Production memakai 67 kamar (parameter rancangan di Issue #18), Yielding dan Morning Board 66, Guest Happiness 65. Canggu 15 atau 16.
  - Lembar harga buyout 2026–2028 menjumlah ke 67 unit, sedangkan fact sheet resor (berkas 21 Oktober 2026) menulis 66 dan meminta konfirmasi ulang. Selisihnya di Treehouse Villa: 6 dan 5 unit.
  - Ekspor tipe kamar VHP (berkas 14 September 2026) berisi `Max Avail` 0 untuk semua tipe.
  - Setelah dikonfirmasi, catat jumlah, sumber, dan masa berlakunya di `CAPACITIES` pada `backend/src/sales_blocks.rs`. Target 80% di panel, chat, dan briefing lalu dihitung dari sana.
- **Target:** Sales Production mengukur room nights terjual per hari terhadap 80% kapasitas. Yielding mengukur kamar per malam inap terhadap laju tahun lalu dan anggaran. Keduanya tidak saling menggantikan.
- **Penjualan langsung:** Morning Board menghitung booking dari catatan WhatsApp, sedangkan Sales Production menghitung kanal VHP. Angkanya tidak dijumlahkan.
- **Versi Sales Production:** berkas (1) dan (2) identik. Versi (3) menambah funnel dan Meta Ads dengan definisi produksi yang sama.

## Izin yang masih diperlukan

Kapasitas memerlukan keputusan terpisah: jumlah kamar Uluwatu yang dapat dijual, tanggal mulai berlaku, perlakuan kamar rusak jangka panjang, dan nama pemilik angkanya.

1. Persetujuan tertulis pemilik VHP untuk daftar properti dan tanggal minimum–maksimum yang boleh dibaca. Persetujuan baru diperlukan untuk tanggal Uluwatu selain 22 Desember 2026 serta seluruh tanggal Canggu dan Ubud. Periode bergulir juga memerlukan batas maju yang disetujui secara eksplisit.
2. Persetujuan pemilik database atas definisi reservasi unik, kelengkapan per tanggal, dan pemetaan satu kanal per reservasi. Setelah itu, pemilik database dapat meninjau pembuatan view agregat dan pemberian `SELECT` hanya kepada role pembaca dengan pembatasan cakupan di sisi database. Tetapkan nama view, role, dan periode yang disetujui sebelum mengubah pembatasan adapter live.
3. Untuk bagian v3 lain, persetujuan baca terpisah per sumber, periode, properti, dan kolom agregat diperlukan untuk WhatsApp, GA, Google Ads, Meta Ads, booking funnel, dan workbook. Pembanding historis dan OTB live juga memerlukan cakupan VHP tersendiri. Kontrak ini mencakup produksi harian dan Pick Up saja.

Acuan: [Issue #18](https://github.com/geestg/grun-ai-office/issues/18) dan [Sales Production v3](../README.md#sales-production-v3-di-koordinator).
