# Traceability matrix

Keadaan 2 Januari 2027. Setiap target di file acuan punya satu baris di sini, dan roadmap mengikuti baris yang belum selesai. Alasan rinci per modul ada di [capability matrix](capability-matrix.md), dan setiap kode hambatan ada di [daftar akses](data-access-request.md) atau [definisi metrik](metric-definitions.md).

## Tingkat status

| Tingkat | Arti |
| --- | --- |
| 1 | Belum diimplementasikan |
| 2 | Sudah diimplementasikan, menunggu akses. Belum diuji sampai tampilannya |
| 3 | Sudah diuji dengan data contoh sampai tampil. **3 · nyata**: sudah tampil dengan data perusahaan, tetapi belum dicocokkan dengan sumber lain |
| 4 | Tampil dengan data nyata dan sudah dicocokkan pada cakupan yang tersedia |
| 5 | Siap digunakan manager: tingkat 4, diperbarui sendiri, dan definisinya sudah disahkan pemiliknya. Baris tanpa metrik bisnis tidak punya definisi untuk disahkan, jadi naik setelah lulus [acceptance testing](#acceptance-testing) |

Lima baris di tingkat 5 adalah cara kerja aplikasinya: susunan laporan, PDF dan HTML, log, arsip, dan notifikasi. Belum ada baris angka bisnis di sana, karena belum ada definisi metrik yang disahkan. Grafik yang sudah tampil tidak menaikkan tingkat.

| Tingkat | 1 | 2 | 3 | 4 | 5 | Jumlah |
| --- | --- | --- | --- | --- | --- | --- |
| Baris | 0 | 1 | 47 | 15 | 5 | 68 |

Delapan dari 47 baris tingkat 3 sudah tampil dengan data nyata. Perubahan dari awal hari: lima baris naik dari 4 ke 5, satu dari 3 · nyata ke 4, dan tiga dari 3 ke 3 · nyata.

## Grün · Sales Production (4)

Juga versi (3) dan versi awal, yang isinya sudah tercakup di versi ini.

| Fungsi bisnis | Metrik | Sumber data | Agen | Backend | Dashboard | Pengujian | Status | Hambatan |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Pick Up dan booking per hari | Booking, room nights, revenue booked, ADR, pembatalan, complimentary | Supabase RO, VHP Direct API | Revenue & Yield | `backend/src/sales_blocks.rs` | `src/modules.js` | `test/supabase-sales.test.js`, `test/workspace.test.js` | 4 | A1, A2, G3. Supabase hanya 22 Des 2026 |
| Day by Day | Booking per tanggal booking | Sama | Revenue & Yield | `backend/src/sales_blocks.rs` | `src/modules.js` | `test/workspace.test.js` | 4 | A2 untuk riwayat 92 hari |
| Sales by Channels | Direct, OTA, B2B, Event | Sama | Revenue & Yield | `backend/src/sales_blocks.rs` | `src/modules.js` | `test/supabase-sales.test.js` | 4 | V8 |
| Property × Channel | ADR dan booking per properti dan kanal | Sama | Revenue & Yield | `backend/src/sales_blocks.rs` | `src/modules.js` | `test/supabase-sales.test.js` | 4 | V4, V8 |
| Live Now dan Today | Booking hari berjalan | VHP Direct API | Revenue & Yield | `backend/src/vhp/live.rs` | `src/modules.js` | `test/vhp.test.js` | 3 · nyata | G2. Angkanya bagian dari total akhir hari. Jam yang sama tidak dapat dicocokkan karena VHP tidak menyimpan jam |
| Hour by Hour | Booking, room nights, dan revenue booked berjalan per jam | Belum ada. VHP tidak mengirim jam | Revenue & Yield | `backend/src/modules/hours.rs` | `src/modules.js` | `backend/src/modules/hours.rs`, `test/architecture.test.js` | 3 | E |
| Strength of the Day | Hari ini terhadap kemarin dan hari yang sama pekan lalu | VHP Direct API | Revenue & Yield | `backend/src/vhp/live.rs` | `src/modules.js` | `backend/src/vhp/live.rs` | 4 | L2 |
| Fill-up Target | Room nights terjual terhadap kamar jual | Keputusan kapasitas | Revenue & Yield | `backend/src/sales_blocks.rs` | `src/modules.js` | `backend/src/sales_blocks.rs` | 3 | B, K1–K3 |
| On the Books 30 malam | Kamar terisi dan tersedia | Daily Forecast VHP yang dicatat manual | Revenue & Yield | `backend/src/on_the_books.rs` | `src/modules.js` | `backend/src/on_the_books.rs` | 4 | A2, P1. 13 malam Uluwatu |
| Room Production | Kamar per malam, complimentary | VHP `inhouseGuestList` | Revenue & Yield | `backend/src/sales_blocks.rs` | `src/modules.js` | `test/vhp.test.js` | 4 | V11 untuk revenue |
| MoM dan YoY | Periode yang sama bulan lalu dan tahun lalu | Supabase RO | Revenue & Yield | `backend/src/sales_blocks.rs` | `src/modules.js` | `test/supabase-sales.test.js` | 3 · nyata | A1, A2. YoY tujuh hari Uluwatu tampil dan sama persis dengan Supabase. MoM belum pernah tampil dengan data nyata |
| Periode sebelumnya | Selisih terhadap periode dengan panjang yang sama | VHP Direct API | Revenue & Yield | `backend/src/sales_blocks.rs` | `src/modules.js` | `test/workspace.test.js` | 4 | G3 |
| Price check | Selisih harga tampil OTA terhadap situs resmi | Google Hotels | Paritas Tarif | `backend/src/google_hotels.rs` | `src/modules.js` | `backend/src/google_hotels.rs` | 3 · nyata | P3. Perhitungannya sama dengan respons mentah, tetapi harganya dari 22 Desember. Indikator, bukan bukti paritas |
| Google Ads | Belanja, tayangan, klik, CTR, biaya per klik, konversi, ROAS, CPM | Google Ads | Google Ads | `backend/src/modules/paid.rs` | `src/modules.js` | `backend/src/modules/paid.rs` | 3 | A1 dan A2, atau S2 |
| Meta Ads | Sama, ditambah reach dan chat | Meta Ads | Meta Ads | `backend/src/modules/paid.rs` | `src/modules.js` | `backend/src/modules/paid.rs` | 3 | D |
| Google Analytics | Sesi, sesi berbayar, booking conversion | Google Analytics | Reporting Desk | `backend/src/modules/audience.rs` | `src/modules.js` | `backend/src/modules/audience.rs` | 3 | A1, A2, G1–G3, G12 |
| WhatsApp enquiries | Percakapan masuk per hari dan per jam | WhatsApp | Reporting Desk | `backend/src/modules/audience.rs` | `src/modules.js` | `backend/src/modules/audience.rs` | 3 | A1, A2, W1–W4 |
| Full funnel | Tahap dari iklan sampai booking | Keempat sumber di atas dan VHP | Revenue & Yield | `backend/src/modules/audience.rs` | `src/modules.js` | `backend/src/modules/audience.rs` | 3 | A1, D. Funnel website dan WhatsApp masing-masing satu sumber. Sambungan ke booking VHP menunggu kunci penghubung |

## Pick Up GRÜN Uluwatu 30 Desember 2026 (15)

Keluaran aplikasi ini sendiri dengan data contoh. Menjadi acuan susunan laporan, bukan angka.

| Fungsi bisnis | Metrik | Sumber data | Agen | Backend | Dashboard | Pengujian | Status | Hambatan |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Susunan laporan manager | Ringkasan, grafik, temuan, rekomendasi, sumber | Laporan tersimpan | Reporting Desk | `backend/src/reports.rs` | `src/report.js`, `src/report-layout.js` | `test/reports.test.js`, `test/chart.test.js` | 5 | Tidak ada |
| PDF dan HTML | Isi yang sama dengan layar | Sama | Reporting Desk | `backend/src/reports/chart.rs` | `src/reader.js` | `test/reports.test.js` | 5 | Tidak ada |

## Pricing Cockpit Grün

Rentang 30, 90, dan 120 malam.

| Fungsi bisnis | Metrik | Sumber data | Agen | Backend | Dashboard | Pengujian | Status | Hambatan |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Occupancy dan available rooms | Okupansi on the books, kamar tersedia, out of order | `ai_office_pricing_pace_v1`, Daily Forecast VHP | Paritas Tarif | `backend/src/modules/pricing.rs` | `src/modules.js` | `backend/src/modules/pricing.rs` | 3 | B, P1. Kamar tersedia 13 malam Uluwatu sudah nyata, tanpa persentase |
| Standard pace dan delta | Okupansi biasa pada jarak hari yang sama, delta, gap room nights | `ai_office_pricing_pace_v1` | Paritas Tarif | `backend/src/modules/pricing.rs` | `src/modules.js` | `backend/src/modules/pricing.rs` | 3 | P1, Y2, Y3 |
| Pace change | Perubahan gap dalam 7 hari | Sama | Paritas Tarif | `backend/src/modules/pricing.rs` | `src/modules.js` | `backend/src/modules/pricing.rs` | 3 | P1, Y4 |
| Revenue gap | Gap room nights × ADR | Sama | Paritas Tarif | `backend/src/modules/pricing.rs` | `src/modules.js` | `backend/src/modules/pricing.rs` | 3 | P1, V4 |
| Forecast dan target | Revenue bulan inap terhadap target | Revenue | Paritas Tarif | `backend/src/modules/pricing.rs` | `src/modules.js` | `backend/src/modules/pricing.rs` | 3 | P2, Y5 |
| Bulan berjalan dan tahun lalu | Revenue, room nights, ADR | `ai_office_pricing_pace_v1` | Paritas Tarif | `backend/src/modules/pricing.rs` | `src/modules.js` | `backend/src/modules/pricing.rs` | 3 | P1, V9 |
| Harga per malam inap | Harga tampil situs resmi dan OTA | Google Hotels | Paritas Tarif | `backend/src/google_hotels.rs` | `src/modules.js` | `backend/src/google_hotels.rs` | 3 · nyata | P3, P4. Selisihnya sama dengan hitungan ulang pada 57 dari 57 malam. Belum dibandingkan dengan booking engine |
| Paritas yang setara | Selisih untuk kamar, paket, pembatalan, dan biaya yang sama | Booking engine dan extranet OTA | Paritas Tarif | `backend/src/parity.rs` | Lewat `/paritas` di chat | `backend/src/parity.rs` | 3 | P4 |

## Yielding & Sales

Tampilan kerja Revenue.

| Fungsi bisnis | Metrik | Sumber data | Agen | Backend | Dashboard | Pengujian | Status | Hambatan |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Pekan dan malam yang perlu didorong | Gap per pekan, okupansi per tanggal | `ai_office_pricing_pace_v1` | Paritas Tarif | `backend/src/modules/pricing.rs` | `src/modules.js` | `backend/src/modules/pricing.rs` | 3 | P1 |
| RevPAR dan pickup 1, 7, 14 hari | Revenue per kamar tersedia, kamar baru per rentang | Sama | Paritas Tarif | `backend/src/modules/pricing.rs` | `src/modules.js` | `backend/src/modules/pricing.rs` | 3 | B, P1. Booking baru per bulan inap: G2, G3 |
| Pickup dibutuhkan | Kamar per hari supaya target tercapai | Sama, ditambah target | Paritas Tarif | `backend/src/modules/pricing.rs` | `src/modules.js` | `backend/src/modules/pricing.rs` | 3 | P1, P2, Y8 |
| Action calendar | Dorong, tahan, atau naikkan per malam | Sama | Paritas Tarif | `backend/src/modules/pricing.rs` | `src/modules.js` | `backend/src/modules/pricing.rs` | 3 | P1, Y9. Hanya saran; tarif tidak pernah diubah |
| Harga pembanding kompetitor | Posisi harga terhadap median kompetitor, malam ramai di pasar | Belum ada daftar kompetitor yang disahkan | Paritas Tarif | `backend/src/modules/market.rs` | `src/modules.js` | `backend/src/modules/market.rs`, `test/architecture.test.js` | 3 | P3, P5, Y11, Y12 |
| Penjualan menurut tanggal booking | Booking per hari dan properti | VHP Direct API | Revenue & Yield | `backend/src/sales_blocks.rs` | `src/modules.js` | `test/workspace.test.js` | 4 | G3 |

## Brief AI Office Grün (Revised)

Enam agen dan cara kerjanya.

| Fungsi bisnis | Metrik | Sumber data | Agen | Backend | Dashboard | Pengujian | Status | Hambatan |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Rank OTA | Peringkat, zona visibilitas, tersembunyi, diskon | Belum ada sumber yang diizinkan | Rank OTA | `backend/src/modules/market.rs` | `src/modules.js` | `backend/src/modules/market.rs`, `test/architecture.test.js` | 3 | P6, N1–N4 |
| Paritas harga | Selisih terhadap situs resmi, undercut | Google Hotels | Paritas Tarif | `backend/src/google_hotels.rs` | `src/modules.js` | `backend/src/google_hotels.rs` | 3 · nyata | P3, P4. Tipe kamar dan syarat batal belum setara |
| Performa konten | Tayangan, reach, interaksi, engagement rate, konten teratas | Windsor.ai | Social Media | `backend/src/modules/social.rs` | `src/modules.js` | `backend/src/modules/social.rs` | 3 · nyata | S4 untuk urutan konten, S1 untuk selain LinkedIn. Angka tingkat akun sudah dicocokkan di baris LinkedIn |
| Skor dan grade konten | Skor tiap format terhadap median 90 hari | Windsor.ai | Social Media | `backend/src/modules/social.rs` | `src/modules.js` | `backend/src/modules/social.rs` | 3 | M5. Konten nyata masih terlalu sedikit untuk dinilai |
| Pola isi konten | Median skor per subjek, pembuka video, teks, caption, hari, jam, dan platform | Skor konten dan tanda isinya | Social Media | `backend/src/modules/patterns.rs` | `src/modules.js` | `backend/src/modules/patterns.rs`, `test/architecture.test.js` | 3 | S1, S3, M6. Waktu tonton video belum dibaca |
| Iklan Meta | Performa per iklan, hook rate, hold rate, pola format, setup, dan subjek, ROAS menurut Meta, riil, dan blended | Meta Ads, lalu booking dari chat | Meta Ads | `backend/src/modules/paid.rs`, `creative.rs` | `src/modules.js` | `backend/src/modules/creative.rs`, `test/architecture.test.js` | 3 | D, S3, A1, G18–G20 |
| Iklan Google | ROAS, search term, tema headline, negara, perangkat, dan jam | Google Ads | Google Ads | `backend/src/modules/paid.rs`, `keywords.rs` | `src/modules.js` | `backend/src/modules/keywords.rs`, `test/architecture.test.js` | 3 | S2, G14–G17 |
| Yielding | Occupancy, ADR, RevPAR, pace, pickup, forecast | `ai_office_pricing_pace_v1` | Paritas Tarif | `backend/src/modules/pricing.rs` | `src/modules.js` | `backend/src/modules/pricing.rs` | 3 | P1, P2 |
| Loop rekomendasi | Hipotesis, prediksi, keputusan manusia, eksperimen, hasil, tingkat tepat, keyakinan | Laporan dan analisis | Koordinator | `backend/src/decisions.rs` | `src/report-layout.js`, `src/ask.js` | `test/reports.test.js` | 3 | J1–J5. Keputusan pertama dari manager |
| Log setiap run agen | Agen, status, waktu, hasil | Tugas tersimpan | Koordinator | `backend/src/store.rs`, `backend/src/runtime.rs` | `src/activity.js` | `test/office.test.js` | 5 | Tidak ada |
| Delegasi dan handoff A2A | Tugas antaragen, pembatalan, klarifikasi, kajian lintas agen | Tugas tersimpan | Koordinator | `backend/src/planner.rs`, `backend/src/runtime.rs`, `backend/src/studies.rs` | `src/ask.js` | `test/office.test.js`, `test/studies.test.js`, `test/luna-sources.test.js` | 3 · nyata | F untuk pekerjaan yang memerlukan Luna |

## Grün Morning Board

| Fungsi bisnis | Metrik | Sumber data | Agen | Backend | Dashboard | Pengujian | Status | Hambatan |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Morning Board | Temuan utama, angka, dan data yang belum ada | Semua sumber aktif | Koordinator | `backend/src/briefing.rs` | `src/briefing.js`, `src/desk.js` | `test/briefing-schedule.test.js`, `test/workspace.test.js` | 4 | Bukti jadwal setelah O3 berlaku |
| Riwayat dan arsip | Versi per tanggal, cakupan, perubahan | Laporan tersimpan | Reporting Desk | `backend/src/briefing/results.rs` | `src/archive.js`, `src/shelf.js` | `test/workspace.test.js` | 5 | Tidak ada |
| Notifikasi | Laporan baru, sumber gagal, angka berubah | Laporan tersimpan | Koordinator | `backend/src/briefing.rs`, `backend/src/vhp/live.rs` | `src/notifications.js` | `test/reports.test.js` | 5 | Tidak ada |

## Guest Happiness Board

Memuat nama tamu, jadi isinya tidak disalin ke repo.

| Fungsi bisnis | Metrik | Sumber data | Agen | Backend | Dashboard | Pengujian | Status | Hambatan |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Skor dan ulasan | Volume ulasan, rating, distribusi, sentimen, tren | `ai_office_guest_happiness_v1` | Operations | `backend/src/modules/happiness.rs` | `src/modules.js` | `backend/src/modules/happiness.rs` | 3 | Issue #10, H1, H2, H9 |
| Masalah berulang dan pemulihan | Kategori masalah, yang belum selesai, prioritas perbaikan | Sama | Operations | `backend/src/modules/happiness.rs` | `src/modules.js` | `backend/src/modules/happiness.rs` | 3 | Issue #10, H7, H8 |
| Kesiapan tim | Beban kerja per petugas | Belum ada sumber | Operations | `backend/src/modules/operations.rs` | `src/modules.js` | `test/operations-briefing.test.js` | 3 | Issue #10 |
| Kamar out of order | Kamar per malam | VHP `historyOOO` | Operations | `backend/src/modules/operations.rs` | `src/modules.js` | `backend/src/modules/operations.rs` | 4 | G2. Canggu dan Ubud masih satu angka |
| Ketersediaan kamar dan in-house | Kamar siap jual, kamar in-house, malam yang perlu diperiksa | Daily Forecast dan `inhouseGuestList` VHP | Operations | `backend/src/modules/operations.rs` | `src/modules.js` | `backend/src/modules/operations.rs` | 4 | H10–H12. Daily Forecast baru dicatat untuk Uluwatu |

## Tamu repeater Grün Uluwatu

Pencocokan identitas hanya di dalam database pemilik data.

| Fungsi bisnis | Metrik | Sumber data | Agen | Backend | Dashboard | Pengujian | Status | Hambatan |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Repeat guest rate dan frekuensi | Jumlah, persentase, distribusi kunjungan, tren | `ai_office_repeat_guest_v1` | Revenue & Yield | `backend/src/modules/guests.rs` | `src/modules.js` | `backend/src/modules/guests.rs` | 3 | R1 |
| Kanal dan asal tamu | Repeat guest menurut kanal dan negara | Sama | Revenue & Yield | `backend/src/modules/guests.rs` | `src/modules.js` | `backend/src/modules/guests.rs` | 3 | R1 |
| Lead time, lama inap, properti dikunjungi ulang | Tamu baru dan tamu lama | Sama | Revenue & Yield | `backend/src/modules/guests.rs` | `src/modules.js` | `backend/src/modules/guests.rs` | 3 | R1, T6, T7 |

## Sales priorities

Memuat nama klien, jadi isinya tidak disalin ke repo.

| Fungsi bisnis | Metrik | Sumber data | Agen | Backend | Dashboard | Pengujian | Status | Hambatan |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Prioritas dan tindak lanjut B2B | Menunggu kita, jatuh tempo, nilai | Sales CRM | GRÜN Mail | `backend/src/b2b.rs` | `src/modules.js` | `backend/src/b2b.rs`, `test/luna-sources.test.js` | 3 | C |
| Pipeline per tahap | Jumlah peluang dan nilai per tahap | Sama | GRÜN Mail | `backend/src/b2b.rs` | `src/modules.js` | `backend/src/b2b.rs` | 3 | C |
| Jenis akun, langkah yang belum selesai, beban per pemilik | Corporate, event, travel agent, tenggat, pemilik | Sama | GRÜN Mail | `backend/src/b2b.rs` | `src/modules.js` | `backend/src/b2b.rs` | 3 | C, C4–C6 |
| Email yang perlu dijawab | Antrean menurut umur dan jenis, masuk dan dibalas per hari | GRÜN Mail | GRÜN Mail | `backend/src/modules/mail.rs` | `src/modules.js` | `backend/src/modules/mail.rs`, `test/architecture.test.js` | 3 | C3: akses resmi kotak masuk. C7 |

## LinkedIn kedua brand

| Fungsi bisnis | Metrik | Sumber data | Agen | Backend | Dashboard | Pengujian | Status | Hambatan |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| LinkedIn GRÜN Resorts dan Stilt Studios | Tayangan, reach, interaksi, engagement rate, followers, konten | Windsor.ai | Social Media | `backend/src/modules/social.rs`, `backend/src/linkedin.rs` | `src/modules.js` | `backend/src/modules/social.rs`, `backend/src/linkedin_report.rs` | 4 | S4. GRÜN Resorts sama dengan ekspor resmi LinkedIn pada 31 dari 31 hari. Stilt Studios baru tiga hari, dan angka per konten belum punya pembanding |
| Instagram, Facebook, Pinterest, TikTok | Sama, tanpa menjumlahkan antarplatform | Windsor.ai | Social Media | `backend/src/modules/social.rs` | `src/modules.js` | `backend/src/modules/social.rs` | 3 | S1 |

## Social media candidates

Isinya daftar pelamar kerja, bukan acuan metrik. Di luar cakupan aplikasi, dan tidak dibaca lagi.

## VHP Direct API, Uluwatu dan Collective

Dokumentasi V1.0.1 dan koleksi Postman.

| Fungsi bisnis | Metrik | Sumber data | Agen | Backend | Dashboard | Pengujian | Status | Hambatan |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Penarikan agregat | `rsvList`, `inhouseGuestList`, `historyOOO`, `foJournal` | VHP Direct API | Revenue & Yield | `backend/src/vhp/client.rs`, `backend/src/vhp/pull.rs` | `src/modules.js` | `test/vhp.test.js` | 4 | G3 |
| Scheduler bertahap | Rencana, batas request, susulan, rekonsiliasi, jejak audit | Sama | Revenue & Yield | `backend/src/vhp/schedule.rs` | Lewat `scripts/operasi.py` | `test/vhp.test.js` | 3 | G2, G3. Terpasang dalam mode rencana |

## Permintaan manager: kesiapan produksi

Dari pesan 2 Januari 2027.

| Fungsi bisnis | Metrik | Sumber data | Agen | Backend | Dashboard | Pengujian | Status | Hambatan |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Jadwal dan pemulihan | Briefing tiga kali sehari, susulan, pemulihan layanan | Asus | Koordinator | `scripts/briefing_job.py`, `scripts/pemulihan.py`, `scripts/wsl-otomatis.ps1` | Tidak perlu | `test/briefing-schedule.test.js`, `test/recovery.test.js` | 3 · nyata | O3 tanpa terminal dan O4 pada login Windows berikutnya |
| Pemeriksaan, cadangan, dan uji pemulihan | Layanan, kesegaran, kuota, cadangan | Asus | Koordinator | `scripts/operasi.py` | Tidak perlu | `test/operasi.test.js` | 4 | O5 untuk cadangan di luar laptop |
| Kode per orang, peran, dan jejak akses | Siapa yang masuk, membuka laporan, dan memutuskan | Asus | Koordinator | `backend/src/people.rs` | `src/main.js` | `test/people.test.js` | 3 | O6: nama orangnya dan lama simpan jejaknya. Tiga peran sudah diuji terpisah |
| GPT-6 Luna | Jawaban bebas dari ringkasan yang disetujui | Per sumber | Koordinator | `backend/src/luna.rs`, `backend/src/consent.rs` | `src/ask.js` | `test/luna-sources.test.js` | 2 | F |

## Acceptance testing

Dijalankan 2 Januari 2027 pada salinan data nyata, di server terpisah tanpa jaringan, dengan kode yang sama dengan rilisnya. Angka perusahaannya tetap di Asus. Tanda terima manager (U1) dicatat terpisah di [daftar keputusan](data-access-request.md).

| Yang diperiksa | Hasil |
| --- | --- |
| Setiap pilihan laporan, properti, dan periode | 392 kombinasi tanpa galat. 91 berisi data, sisanya menyebut alasannya |
| Isi layar, PDF, dan HTML | Angka, temuan, rekomendasi, dan daftar kekurangan data sama pada 91 dari 91 tampilan |
| Data contoh | Tidak satu pun muncul di mode nyata |
| Sumber gagal | Supabase dan LinkedIn sengaja dibuat tidak tersedia. Halaman menyebut sumber yang gagal, dan agen lain tetap menjawab |
| Arsip | 33 dari 33 laporan tersimpan terbuka beserta unduhannya, dan sama setelah server dimulai ulang |
| Tata letak | 1366×768, 1920×1080, dan 390×844 tanpa bagian yang melebar atau galat |

| Rekonsiliasi | Pembanding | Hasil |
| --- | --- | --- |
| Pick Up per hari dan kanal, 17–30 Des 2026, empat properti | Supabase | 51 dari 56 hari-properti sama. Lima sisanya berubah di VHP sesudah ditarik |
| Total tujuh hari, 24–30 Des 2026 | Supabase | Canggu dan Ubud sama. Uluwatu berbeda tiga booking, sekitar 1% room nights dan revenue, karena pembatalan susulan |
| Tahun lalu tujuh hari, Uluwatu | Supabase | Sama persis |
| Kamar in-house, 24–30 Des 2026 | Supabase | 28 dari 28 malam-properti sama |
| Selisih harga per malam | Hitung ulang dari respons mentah | 57 dari 57 malam dan 46 dari 46 baris penjual sama |
| LinkedIn GRÜN Resorts, 3 Nov–3 Des 2026 | Ekspor resmi LinkedIn | 31 dari 31 hari sama untuk tayangan, reach, interaksi, dan engagement rate |

Yang ditemukan dan diperbaiki:

- **Hari yang belum selesai:** tanggal yang ditarik siang hari dibandingkan dengan satu hari penuh, sehingga tampak turun tajam. Hari seperti itu kini tidak dibandingkan, dan halaman dibuka pada hari lengkap terakhir.
- **Pembatalan susulan:** tanggal yang sudah lengkap tidak pernah dibaca ulang. Setiap penarikan kini mencakup tujuh hari terakhir, dengan jumlah request yang sama.
- **Pertanyaan lintas agen:** “Kenapa booking turun?” dan lima pertanyaan sejenis dulu memerlukan Luna atau dijawab dari laporan lain. Sekarang dijawab dari laporan para agennya.
- **Waktu muat:** Pricing & Yielding dari 1,8 detik menjadi 0,1 detik.

Yang menahan baris tingkat 4 dari tingkat 5:

| Target | Menunggu |
| --- | --- |
| Pick Up, Day by Day, Sales by Channels, Property × Channel, Periode sebelumnya, Strength of the Day, Penjualan menurut tanggal booking, Penarikan agregat | Penarikan harian (G2, G3) dan pengesahan V1–V8 serta L2 |
| Room Production, Kamar out of order, Ketersediaan kamar dan in-house | Penarikan harian (G2), lalu V11 dan H10–H12 |
| On the Books 30 malam | Sumber yang diperbarui sendiri (A2 atau P1). Catatan manualnya dari 30 Desember |
| Morning Board | Izin tanggal yang lebih baru di Supabase (A1, A2). Pick Up-nya masih 22 Desember |
| LinkedIn kedua brand | Ekspor resmi Stilt Studios dan per konten (S4), serta pengesahan M1–M4 |
| Pemeriksaan, cadangan, dan uji pemulihan | Tempat cadangan di luar laptop (O5) |

Kriteria acuan yang belum dapat diuji: lima hari berturut-turut untuk peringkat OTA dan paritas (P3, P4, P6), sepuluh konten nyata untuk skor (baru empat dalam 90 hari), selisih spend Meta Ads di bawah 1% (D), dan biaya serta purchase Google Ads (A1 atau S2).
