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

Delapan dari 47 baris tingkat 3 sudah tampil dengan data nyata. Audit kesesuaian pada 2 Januari malam mengoreksi isi dan definisi beberapa baris, tetapi tidak menaikkan tingkat baris mana pun: tidak ada akses atau pengesahan baru.

## Asal setiap target

| Asal | Arti | Baris |
| --- | --- | --- |
| Acuan | Persyaratan asli perusahaan, tertulis di salah satu file acuan | 53 |
| Keputusan | Diminta manager atau Glen selama pengembangan, tidak ada di file acuan | 15 |
| Teknis | Ditambahkan aplikasi tanpa diminta. Tidak menjadi target, dan dicatat di [audit](#tambahan-teknis-yang-tidak-diminta) | 0 |

## Grün · Sales Production (4)

Juga versi (3) dan versi awal, yang isinya sudah tercakup di versi ini.

| Fungsi bisnis | Asal | Metrik | Sumber data | Agen | Backend | Dashboard | Pengujian | Status | Hambatan |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Pick Up dan booking per hari | Acuan | Booking, room nights, revenue booked, ADR, pembatalan, complimentary | Supabase RO, VHP Direct API | Revenue & Yield | `backend/src/sales_blocks.rs` | `src/modules.js` | `test/supabase-sales.test.js`, `test/workspace.test.js` | 4 | A1, A2, G3. Supabase hanya 22 Des 2026 |
| Day by Day | Acuan | Booking per tanggal booking | Sama | Revenue & Yield | `backend/src/sales_blocks.rs` | `src/modules.js` | `test/workspace.test.js` | 4 | A2 untuk riwayat 92 hari |
| Sales by Channels | Acuan | Direct, OTA, B2B, Event | Sama | Revenue & Yield | `backend/src/sales_blocks.rs` | `src/modules.js` | `test/supabase-sales.test.js` | 4 | V8 |
| Property × Channel | Acuan | ADR dan booking per properti dan kanal | Sama | Revenue & Yield | `backend/src/sales_blocks.rs` | `src/modules.js` | `test/supabase-sales.test.js` | 4 | V4, V8 |
| Live Now dan Today | Acuan | Booking hari berjalan | VHP Direct API | Revenue & Yield | `backend/src/vhp/live.rs` | `src/modules.js` | `test/vhp.test.js` | 3 · nyata | G2. Angkanya bagian dari total akhir hari. Jam yang sama tidak dapat dicocokkan karena VHP tidak menyimpan jam |
| Hour by Hour | Acuan | Booking, room nights, dan revenue booked berjalan per jam | Belum ada. VHP tidak mengirim jam | Revenue & Yield | `backend/src/modules/hours.rs` | `src/modules.js` | `backend/src/modules/hours.rs`, `test/architecture.test.js` | 3 | E |
| Strength of the Day | Acuan | Hari ini terhadap kemarin dan hari yang sama pekan lalu | VHP Direct API | Revenue & Yield | `backend/src/vhp/live.rs` | `src/modules.js` | `backend/src/vhp/live.rs` | 4 | L2 |
| Fill-up Target | Acuan | Room nights terjual terhadap kamar jual | Keputusan kapasitas | Revenue & Yield | `backend/src/sales_blocks.rs` | `src/modules.js` | `backend/src/sales_blocks.rs` | 3 | B, K1–K3 |
| On the Books 30 malam | Acuan | Kamar terisi dan tersedia | Daily Forecast VHP yang dicatat manual | Revenue & Yield | `backend/src/on_the_books.rs` | `src/modules.js` | `backend/src/on_the_books.rs` | 4 | A2, P1. 13 malam Uluwatu |
| Room Production | Keputusan | Kamar per malam, complimentary | VHP `inhouseGuestList` | Revenue & Yield | `backend/src/sales_blocks.rs` | `src/modules.js` | `test/vhp.test.js` | 4 | V11 untuk revenue |
| MoM dan YoY | Acuan | Periode yang sama bulan lalu dan tahun lalu | Supabase RO | Revenue & Yield | `backend/src/sales_blocks.rs` | `src/modules.js` | `test/supabase-sales.test.js` | 3 · nyata | A1, A2. YoY tujuh hari Uluwatu tampil dan sama persis dengan Supabase. MoM belum pernah tampil dengan data nyata |
| Periode sebelumnya | Acuan | Selisih terhadap periode dengan panjang yang sama | VHP Direct API | Revenue & Yield | `backend/src/sales_blocks.rs` | `src/modules.js` | `test/workspace.test.js` | 4 | G3 |
| Price check | Acuan | Harga setiap penjual, selisih nominal dan persen terhadap Situs Resmi, status harga tampil | Google Hotels lewat SerpApi | Paritas Tarif | `backend/src/google_hotels.rs` | `src/modules.js` | `backend/src/google_hotels.rs` | 3 · nyata | P3. Perhitungannya sama dengan respons mentah, tetapi harganya dari 22 Desember. Naik ke 4 setelah satu pengambilan baru cocok dengan halaman Google Hotels pada hari yang sama |
| Google Ads | Acuan | Belanja, tayangan, klik, CTR, biaya per klik, konversi, ROAS, CPM | Google Ads | Google Ads | `backend/src/modules/paid.rs` | `src/modules.js` | `backend/src/modules/paid.rs` | 3 | A1 dan A2, atau S2 |
| Meta Ads | Acuan | Sama, ditambah reach dan chat | Meta Ads | Meta Ads | `backend/src/modules/paid.rs` | `src/modules.js` | `backend/src/modules/paid.rs` | 3 | D |
| Google Analytics | Acuan | Sesi, sesi berbayar, booking conversion | Google Analytics | Reporting Desk | `backend/src/modules/audience.rs` | `src/modules.js` | `backend/src/modules/audience.rs` | 3 | A1, A2, G1–G3, G12 |
| WhatsApp enquiries | Acuan | Percakapan masuk per hari dan per jam | WhatsApp | Reporting Desk | `backend/src/modules/audience.rs` | `src/modules.js` | `backend/src/modules/audience.rs` | 3 | A1, A2, W1–W4 |
| Full funnel | Acuan | Tahap dari iklan sampai booking | Keempat sumber di atas dan VHP | Revenue & Yield | `backend/src/modules/audience.rs` | `src/modules.js` | `backend/src/modules/audience.rs` | 3 | A1, D. Funnel website dan WhatsApp masing-masing satu sumber. Sambungan ke booking VHP menunggu kunci penghubung |

## Pick Up GRÜN Uluwatu 30 Desember 2026 (15)

Keluaran aplikasi ini sendiri dengan data contoh. Menjadi acuan susunan laporan, bukan angka.

| Fungsi bisnis | Asal | Metrik | Sumber data | Agen | Backend | Dashboard | Pengujian | Status | Hambatan |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Susunan laporan manager | Acuan | Ringkasan, grafik, temuan, rekomendasi, sumber | Laporan tersimpan | Reporting Desk | `backend/src/reports.rs` | `src/report.js`, `src/report-layout.js` | `test/reports.test.js`, `test/chart.test.js` | 5 | Tidak ada |
| PDF dan HTML | Keputusan | Isi yang sama dengan layar | Sama | Reporting Desk | `backend/src/reports/chart.rs` | `src/reader.js` | `test/reports.test.js` | 5 | Tidak ada |

## Pricing Cockpit Grün

Rentang 30, 90, dan 120 malam.

| Fungsi bisnis | Asal | Metrik | Sumber data | Agen | Backend | Dashboard | Pengujian | Status | Hambatan |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Occupancy dan available rooms | Acuan | Okupansi on the books, kamar tersedia, out of order | `ai_office_pricing_pace_v1`, Daily Forecast VHP | Paritas Tarif | `backend/src/modules/pricing.rs` | `src/modules.js` | `backend/src/modules/pricing.rs` | 3 | B, P1. Kamar tersedia 13 malam Uluwatu sudah nyata, tanpa persentase |
| Standard pace dan delta | Acuan | Okupansi biasa pada jarak hari yang sama, delta, gap room nights | `ai_office_pricing_pace_v1` | Paritas Tarif | `backend/src/modules/pricing.rs` | `src/modules.js` | `backend/src/modules/pricing.rs` | 3 | P1, Y2, Y3 |
| Pace change | Acuan | Perubahan gap dalam 7 hari | Sama | Paritas Tarif | `backend/src/modules/pricing.rs` | `src/modules.js` | `backend/src/modules/pricing.rs` | 3 | P1, Y4 |
| Revenue gap | Acuan | Gap room nights × ADR | Sama | Paritas Tarif | `backend/src/modules/pricing.rs` | `src/modules.js` | `backend/src/modules/pricing.rs` | 3 | P1, V4 |
| Forecast dan target | Acuan | Revenue bulan inap terhadap target | Revenue | Paritas Tarif | `backend/src/modules/pricing.rs` | `src/modules.js` | `backend/src/modules/pricing.rs` | 3 | P2, Y5 |
| Bulan berjalan dan tahun lalu | Acuan | Revenue, room nights, ADR | `ai_office_pricing_pace_v1` | Paritas Tarif | `backend/src/modules/pricing.rs` | `src/modules.js` | `backend/src/modules/pricing.rs` | 3 | P1, V9 |
| Harga per malam inap | Acuan | Kalender 90 malam × 3 properti, lalu harga penjual pada malam yang dipilih | Google Hotels lewat SerpApi | Paritas Tarif | `backend/src/google_hotels.rs` | `src/modules.js` | `backend/src/google_hotels.rs` | 3 · nyata | P3. Selisihnya sama dengan hitungan ulang pada 57 dari 57 malam. Tidak menunggu booking engine |
| Paritas terkonfirmasi | Acuan | Selisih untuk kamar, paket, pembatalan, dan biaya yang sama | Booking engine sebagai pembanding resmi. Extranet OTA tidak diperlukan | Paritas Tarif | `backend/src/parity.rs` | Lewat `/paritas` di chat | `backend/src/parity.rs` | 3 | P4 |

## Yielding & Sales

Tampilan kerja Revenue.

| Fungsi bisnis | Asal | Metrik | Sumber data | Agen | Backend | Dashboard | Pengujian | Status | Hambatan |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Pekan dan malam yang perlu didorong | Acuan | Gap per pekan, okupansi per tanggal | `ai_office_pricing_pace_v1` | Paritas Tarif | `backend/src/modules/pricing.rs` | `src/modules.js` | `backend/src/modules/pricing.rs` | 3 | P1 |
| RevPAR dan pickup 1, 7, 14 hari | Acuan | Revenue per kamar tersedia, kamar baru per rentang | Sama | Paritas Tarif | `backend/src/modules/pricing.rs` | `src/modules.js` | `backend/src/modules/pricing.rs` | 3 | B, P1. Booking baru per bulan inap: G2, G3 |
| Pickup dibutuhkan | Acuan | Kamar per hari supaya target tercapai | Sama, ditambah target | Paritas Tarif | `backend/src/modules/pricing.rs` | `src/modules.js` | `backend/src/modules/pricing.rs` | 3 | P1, P2, Y8 |
| Action calendar | Acuan | Dorong, tahan, atau naikkan per malam | Sama | Paritas Tarif | `backend/src/modules/pricing.rs` | `src/modules.js` | `backend/src/modules/pricing.rs` | 3 | P1, Y9. Hanya saran; tarif tidak pernah diubah |
| Harga pembanding kompetitor | Acuan | Posisi harga terhadap median kompetitor, malam ramai di pasar | Belum ada daftar kompetitor yang disahkan | Paritas Tarif | `backend/src/modules/market.rs` | `src/modules.js` | `backend/src/modules/market.rs`, `test/architecture.test.js` | 3 | P3, P5, Y11, Y12 |
| Penjualan menurut tanggal booking | Acuan | Booking per hari dan properti | VHP Direct API | Revenue & Yield | `backend/src/sales_blocks.rs` | `src/modules.js` | `test/workspace.test.js` | 4 | G3 |

## Brief AI Office Grün (Revised)

Enam agen dan cara kerjanya.

| Fungsi bisnis | Asal | Metrik | Sumber data | Agen | Backend | Dashboard | Pengujian | Status | Hambatan |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Rank OTA | Acuan | Posisi di hasil pencarian setiap OTA, zona per Jumat, tersembunyi, diskon | Belum ada metode yang diizinkan. Urutan penjual Google Hotels tidak dipakai | Rank OTA | `backend/src/modules/market.rs` | `src/modules.js` | `backend/src/modules/market.rs`, `test/architecture.test.js` | 3 | P6, N1–N4 |
| Paritas harga | Acuan | Malam Undercut dan Parity, selisih terjauh beserta penjual dan malamnya | Google Hotels lewat SerpApi | Paritas Tarif | `backend/src/google_hotels.rs` | `src/modules.js` | `backend/src/google_hotels.rs` | 3 · nyata | P3. Pemantauan harga tampil; paritas terkonfirmasi punya baris sendiri |
| Performa konten | Acuan | Tayangan, reach, interaksi, engagement rate, konten teratas | Windsor.ai | Social Media | `backend/src/modules/social.rs` | `src/modules.js` | `backend/src/modules/social.rs` | 3 · nyata | S4 untuk urutan konten, S1 untuk selain LinkedIn dan lima brand tanpa akun. Angka tingkat akun sudah dicocokkan di baris LinkedIn |
| Skor dan grade konten | Acuan | Skor tiap format terhadap median 90 hari | Windsor.ai | Social Media | `backend/src/modules/social.rs` | `src/modules.js` | `backend/src/modules/social.rs` | 3 | M5. Konten nyata masih terlalu sedikit untuk dinilai |
| Pola isi konten | Acuan | Median skor per subjek, pembuka video, teks, caption, hari, jam, dan platform | Skor konten dan tanda isinya | Social Media | `backend/src/modules/patterns.rs` | `src/modules.js` | `backend/src/modules/patterns.rs`, `test/architecture.test.js` | 3 | S1, S3, M6. Waktu tonton video belum dibaca |
| Iklan Meta | Acuan | Performa per iklan, hook rate, hold rate, pola format, setup, dan subjek, ROAS menurut Meta, riil, dan blended | Meta Ads, lalu booking dari chat | Meta Ads | `backend/src/modules/paid.rs`, `creative.rs` | `src/modules.js` | `backend/src/modules/creative.rs`, `test/architecture.test.js` | 3 | D, S3, A1, G18–G20 |
| Iklan Google | Acuan | ROAS, search term, tema headline, negara, perangkat, dan jam | Google Ads | Google Ads | `backend/src/modules/paid.rs`, `keywords.rs` | `src/modules.js` | `backend/src/modules/keywords.rs`, `test/architecture.test.js` | 3 | S2, G14–G17 |
| Yielding | Acuan | Occupancy, ADR, RevPAR, pace, pickup, forecast | `ai_office_pricing_pace_v1` | Paritas Tarif | `backend/src/modules/pricing.rs` | `src/modules.js` | `backend/src/modules/pricing.rs` | 3 | P1, P2 |
| Loop rekomendasi | Acuan | Hipotesis, prediksi, keputusan manusia, eksperimen, hasil, tingkat tepat, keyakinan | Laporan dan analisis | Koordinator | `backend/src/decisions.rs` | `src/report-layout.js`, `src/ask.js` | `test/reports.test.js` | 3 | J1–J5. Keputusan pertama dari manager |
| Log setiap run agen | Acuan | Agen, status, waktu, hasil | Tugas tersimpan | Koordinator | `backend/src/store.rs`, `backend/src/runtime.rs` | `src/activity.js` | `test/office.test.js` | 5 | Tidak ada |
| Delegasi dan handoff A2A | Keputusan | Tugas antaragen, pembatalan, klarifikasi, kajian lintas agen | Tugas tersimpan | Koordinator | `backend/src/planner.rs`, `backend/src/runtime.rs`, `backend/src/studies.rs` | `src/ask.js` | `test/office.test.js`, `test/studies.test.js`, `test/luna-sources.test.js` | 3 · nyata | F untuk pekerjaan yang memerlukan Luna |

## Grün Morning Board

| Fungsi bisnis | Asal | Metrik | Sumber data | Agen | Backend | Dashboard | Pengujian | Status | Hambatan |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Morning Board | Acuan | Temuan utama, angka, dan data yang belum ada | Semua sumber aktif | Koordinator | `backend/src/briefing.rs` | `src/briefing.js`, `src/desk.js` | `test/briefing-schedule.test.js`, `test/workspace.test.js` | 4 | Bukti jadwal setelah O3 berlaku |
| Riwayat dan arsip | Keputusan | Versi per tanggal, cakupan, perubahan | Laporan tersimpan | Reporting Desk | `backend/src/briefing/results.rs` | `src/archive.js`, `src/shelf.js` | `test/workspace.test.js` | 5 | Tidak ada |
| Notifikasi | Keputusan | Laporan baru, sumber gagal, angka berubah | Laporan tersimpan | Koordinator | `backend/src/briefing.rs`, `backend/src/vhp/live.rs` | `src/notifications.js` | `test/reports.test.js` | 5 | Tidak ada |

## Guest Happiness Board

Memuat nama tamu, jadi isinya tidak disalin ke repo.

| Fungsi bisnis | Asal | Metrik | Sumber data | Agen | Backend | Dashboard | Pengujian | Status | Hambatan |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Skor dan ulasan | Acuan | Volume ulasan, rating, distribusi, sentimen, tren | `ai_office_guest_happiness_v1` | Operations | `backend/src/modules/happiness.rs` | `src/modules.js` | `backend/src/modules/happiness.rs` | 3 | Issue #10, H1, H2, H9 |
| Masalah berulang dan pemulihan | Acuan | Kategori masalah, yang belum selesai, prioritas perbaikan | Sama | Operations | `backend/src/modules/happiness.rs` | `src/modules.js` | `backend/src/modules/happiness.rs` | 3 | Issue #10, H7, H8 |
| Kesiapan tim | Acuan | Beban kerja per petugas | Belum ada sumber | Operations | `backend/src/modules/operations.rs` | `src/modules.js` | `test/operations-briefing.test.js` | 3 | Issue #10 |
| Kamar out of order | Keputusan | Kamar per malam | VHP `historyOOO` | Operations | `backend/src/modules/operations.rs` | `src/modules.js` | `backend/src/modules/operations.rs` | 4 | G2. Canggu dan Ubud masih satu angka |
| Ketersediaan kamar dan in-house | Keputusan | Kamar siap jual, kamar in-house, malam yang perlu diperiksa | Daily Forecast dan `inhouseGuestList` VHP | Operations | `backend/src/modules/operations.rs` | `src/modules.js` | `backend/src/modules/operations.rs` | 4 | H10–H12. Daily Forecast baru dicatat untuk Uluwatu |

## Tamu repeater Grün Uluwatu

Pencocokan identitas hanya di dalam database pemilik data.

| Fungsi bisnis | Asal | Metrik | Sumber data | Agen | Backend | Dashboard | Pengujian | Status | Hambatan |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Repeat guest rate dan frekuensi | Acuan | Jumlah, persentase, distribusi kunjungan, tren | `ai_office_repeat_guest_v1` | Revenue & Yield | `backend/src/modules/guests.rs` | `src/modules.js` | `backend/src/modules/guests.rs` | 3 | R1 |
| Kanal dan asal tamu | Acuan | Repeat guest menurut kanal dan negara | Sama | Revenue & Yield | `backend/src/modules/guests.rs` | `src/modules.js` | `backend/src/modules/guests.rs` | 3 | R1 |
| Lead time, lama inap, properti dikunjungi ulang | Keputusan | Tamu baru dan tamu lama | Sama | Revenue & Yield | `backend/src/modules/guests.rs` | `src/modules.js` | `backend/src/modules/guests.rs` | 3 | R1, T6, T7 |

## Sales priorities

Memuat nama klien, jadi isinya tidak disalin ke repo.

| Fungsi bisnis | Asal | Metrik | Sumber data | Agen | Backend | Dashboard | Pengujian | Status | Hambatan |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Prioritas dan tindak lanjut B2B | Acuan | Menunggu kita, jatuh tempo, nilai | Sales CRM | GRÜN Mail | `backend/src/b2b.rs` | `src/modules.js` | `backend/src/b2b.rs`, `test/luna-sources.test.js` | 3 | C |
| Pipeline per tahap | Keputusan | Jumlah peluang dan nilai per tahap | Sama | GRÜN Mail | `backend/src/b2b.rs` | `src/modules.js` | `backend/src/b2b.rs` | 3 | C |
| Jenis akun, langkah yang belum selesai, beban per pemilik | Acuan | Corporate, event, travel agent, tenggat, pemilik | Sama | GRÜN Mail | `backend/src/b2b.rs` | `src/modules.js` | `backend/src/b2b.rs` | 3 | C, C4–C6 |
| Email yang perlu dijawab | Keputusan | Antrean menurut umur dan jenis, masuk dan dibalas per hari | GRÜN Mail | GRÜN Mail | `backend/src/modules/mail.rs` | `src/modules.js` | `backend/src/modules/mail.rs`, `test/architecture.test.js` | 3 | C3: akses resmi kotak masuk. C7 |

## LinkedIn kedua brand

| Fungsi bisnis | Asal | Metrik | Sumber data | Agen | Backend | Dashboard | Pengujian | Status | Hambatan |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| LinkedIn GRÜN Resorts dan Stilt Studios | Acuan | Tayangan, reach, interaksi, engagement rate, followers, konten | Windsor.ai | Social Media | `backend/src/modules/social.rs`, `backend/src/linkedin.rs` | `src/modules.js` | `backend/src/modules/social.rs`, `backend/src/linkedin_report.rs` | 4 | S4. GRÜN Resorts sama dengan ekspor resmi LinkedIn pada 31 dari 31 hari. Stilt Studios baru tiga hari, dan angka per konten belum punya pembanding |
| Instagram, Facebook, Pinterest, TikTok | Acuan | Sama untuk tujuh brand, tanpa menjumlahkan antarplatform | Windsor.ai | Social Media | `backend/src/modules/social.rs` | `src/modules.js` | `backend/src/modules/social.rs` | 3 | S1 |

## Social media candidates

Isinya daftar pelamar kerja, bukan acuan metrik. Di luar cakupan aplikasi, tidak dibaca lagi, dan tidak menjadi modul HR tanpa persetujuan.

## VHP Direct API, Uluwatu dan Collective

Dokumentasi V1.0.1 dan koleksi Postman.

| Fungsi bisnis | Asal | Metrik | Sumber data | Agen | Backend | Dashboard | Pengujian | Status | Hambatan |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Penarikan agregat | Acuan | `rsvList`, `inhouseGuestList`, `historyOOO`, `foJournal` | VHP Direct API | Revenue & Yield | `backend/src/vhp/client.rs`, `backend/src/vhp/pull.rs` | `src/modules.js` | `test/vhp.test.js` | 4 | G3 |
| Scheduler bertahap | Keputusan | Rencana, batas request, susulan, rekonsiliasi, jejak audit | Sama | Revenue & Yield | `backend/src/vhp/schedule.rs` | Lewat `scripts/operasi.py` | `test/vhp.test.js` | 3 | G2, G3. Terpasang dalam mode rencana |

## Permintaan manager: kesiapan produksi

Dari pesan 2 Januari 2027.

| Fungsi bisnis | Asal | Metrik | Sumber data | Agen | Backend | Dashboard | Pengujian | Status | Hambatan |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Jadwal dan pemulihan | Keputusan | Briefing tiga kali sehari, susulan, pemulihan layanan | Asus | Koordinator | `scripts/briefing_job.py`, `scripts/pemulihan.py`, `scripts/wsl-otomatis.ps1` | Tidak perlu | `test/briefing-schedule.test.js`, `test/recovery.test.js` | 3 · nyata | O3 tanpa terminal dan O4 pada login Windows berikutnya |
| Pemeriksaan, cadangan, dan uji pemulihan | Keputusan | Layanan, kesegaran, kuota, cadangan | Asus | Koordinator | `scripts/operasi.py` | Tidak perlu | `test/operasi.test.js` | 4 | O5 untuk cadangan di luar laptop |
| Kode per orang, peran, dan jejak akses | Keputusan | Siapa yang masuk, membuka laporan, dan memutuskan | Asus | Koordinator | `backend/src/people.rs` | `src/main.js` | `test/people.test.js` | 3 | O6: nama orangnya dan lama simpan jejaknya. Tiga peran sudah diuji terpisah |
| GPT-6 Luna | Keputusan | Jawaban bebas dari ringkasan yang disetujui | Per sumber | Koordinator | `backend/src/luna.rs`, `backend/src/consent.rs` | `src/ask.js` | `test/luna-sources.test.js` | 2 | F |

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

### Kriteria selesai menurut Brief

| Kriteria | Keadaan | Menunggu |
| --- | --- | --- |
| Laporan harga harian terbit 5 hari berturut-turut tanpa galat | Penjadwal siap dan diuji terhadap server tiruan, belum dipasang | P3 |
| Laporan peringkat harian terbit 5 hari berturut-turut tanpa galat | Perhitungan dan tampilan siap | P6 |
| Skor cocok dengan cek manual untuk 10 konten acak | Baru empat konten nyata dalam 90 hari | S1, S4 |
| Spend setiap akun Meta berselisih di bawah 1% | Belum ada akun yang terhubung | D |
| Biaya dan purchase sama dengan UI Google Ads | Belum ada akun yang terhubung | A1 atau S2 |
| Rekomendasi pertama tercatat dengan prediksi dan kode | Siap. Belum ada keputusan manager | J1–J5 |

## Audit kesesuaian

Dikerjakan 2 Januari 2027 malam. Sepuluh berkas dibaca ulang dari aslinya. Dua lainnya, dokumen VHP Direct API dan LinkedIn kedua brand, diperiksa lewat kontrak dan rekonsiliasi yang dibuat darinya, karena berkas aslinya tidak ada di folder unduhan Asus.

### Yang dikoreksi

| Bagian | Menurut acuan | Sebelumnya | Sekarang |
| --- | --- | --- | --- |
| Sumber paritas | Google Hotels lewat SerpApi, booking engine sebagai kebenaran | Extranet setiap OTA ikut disyaratkan (P4) | Dua tingkat: harga tampil berjalan sendiri, paritas terkonfirmasi memakai booking engine. Extranet dicabut |
| Status harga | Undercut, Parity, Website unggul pada ±2% | “Setara sampai 2%”, tanpa selisih nominal | Tiga status dari nilai sebelum pembulatan, dengan harga, nominal, dan persen untuk semua penjual |
| Rentang harga | 90 hari, satu kotak per tanggal, satu baris per properti, klik untuk harga penjual | Garis 30 malam untuk satu properti | Kalender 90 malam untuk tiga properti. Malam yang dipilih mengganti harga penjual di tempat |
| Pengambilan harga | 30 malam setiap hari, 90 malam setiap Senin, ID properti dicari sekali | Manual | Penjadwal dengan batas kuota dan ID tersimpan. Menunggu P3 |
| Pencarian Rank OTA | Destinasi, 2 dewasa, 2 malam, Jumat, IDR, pasar Indonesia, tanpa login, urutan bawaan dicatat | Parameter hanya tertulis di catatan | Diperiksa per baris. Pencarian dengan parameter lain ditolak |
| Perbandingan Rank OTA | Dibandingkan dengan pembacaan sebelumnya | Senin 52 Jumat dibandingkan dengan 12 Jumat | Hanya Jumat yang ada di kedua pembacaan |
| Peta Rank OTA | Kotak per OTA dan tanggal: 1–15, 16–60, 61 ke bawah, tersembunyi | Batang dan daftar | Ditambah peta OTA × Jumat sebagai grafik utama |
| Cakupan brand | Tujuh brand | Dua brand | Tujuh brand dikenal, ditambah halaman GRÜN Resorts. Yang tanpa akun menyebut alasannya |
| Standard pace | Pricing Cockpit: per bulan, dari tamu in-house 2025 | Rancangan view merata-ratakan seluruh 2025 | Rancangan view memakai bulan inap yang sama. Belum dijalankan di database |

### Menurut berkas

| Berkas | Sudah sesuai | Berbeda atau belum ada | Kode |
| --- | --- | --- | --- |
| Brief AI Office Grün (Revised) | Rumus harga, peringkat, skor dan grade, pola, tiga lapis ROAS, n-gram, RevPAR, pickup, serta loop 70/20/10 | Gambar konten dan iklan belum tampil. Waktu tonton video belum dibaca. Pace terhadap STLY belum dihitung. Harga pasar Australia (opsional, Senin) belum diambil. Keterangan Google Hotels diambil dalam bahasa Indonesia, Brief memakai Inggris; harganya tidak dipengaruhi | P1, P3, S1, S3, D |
| Grün · Sales Production (4) | Susunan, kanal, MoM/YoY, Strength of the Day, harga, funnel | Per jam tidak dapat diisi: VHP tidak mengirim jam. Warna On the Books 80% dan 50% menunggu kapasitas | E, B, V8 |
| Pick Up (15) | Susunan laporan | Keluaran aplikasi sendiri dengan data contoh, jadi bukan acuan angka | — |
| Pricing Cockpit Grün | Okupansi, delta, gap, 30, 90, dan 120 malam, bulan berjalan terhadap tahun lalu | Pace change memakai 7 hari, bukan sesi sebelumnya. Forecast berbeda dengan Brief. Ocean View Villas, revenue F&B, dan rentang sampai akhir tahun belum ada | Y4, Y5, P1, P2 |
| Yielding & Sales | Per pekan, kalender tindakan, penjualan menurut tanggal booking, hotel pembanding | Budget dan lembar harian penuh menunggu sumber | P1, P2, P5 |
| Grün Morning Board | Urutan prioritas, data yang berhenti disebut, celah data | Penjualan direct akhir pekan terhadap akhir pekan tahun lalu, dan malam terjual lewat WhatsApp per hari, belum punya bagian sendiri. Kutipan ulasan tidak dibaca | A1, Issue #10 |
| Guest Happiness Board | Skor per platform, insiden, pemulihan, masalah berulang, beban tim | Persentase check-out yang menulis ulasan, belanja per tamu per hari, belanja per dewasa per malam, skor per tahap menginap, dan target masing-masing belum ada | H13, H14, Issue #10 |
| Tamu repeater Grün Uluwatu | Aturan kunci, pengecualian, satu kunjungan, dan angka minimum | Daftar tamu dengan nama dan kontak sengaja tidak ada | R1 |
| Sales priorities | Giliran kita, peluang diam, urutan kedatangan lalu nilai, kerja sama travel agent | “Satu hal yang kurang” untuk setiap closing belum punya kolom di Sales CRM | C |
| LinkedIn kedua brand | Tayangan, reach, interaksi, engagement rate, followers | Angka per konten belum punya pembanding resmi | S4 |
| VHP Direct API | Endpoint, filter, dan status | Tarif, batas request, dan arti beberapa kode belum dijawab | G2 |
| Social media candidates | — | Daftar pelamar. Tidak dipakai dan tidak menjadi modul HR | — |

### Jadwal menurut Brief

| Agen | Ambil data | Laporan | Keadaan sekarang |
| --- | --- | --- | --- |
| Rank OTA | Harian 06:00 WITA, 52 Jumat setiap Senin | Harian | Menunggu P6 |
| Parity harga | Harian 30 malam, Senin sampai malam ke-90 | Harian | Dijadwalkan 06:40 WITA setelah P3 |
| Sosial media | Harian | Senin | LinkedIn dibaca saat briefing. Kanal lain menunggu S1 |
| Meta Ads, Google Ads | Harian, mengulang 7 hari terakhir | Senin | Menunggu D dan S2 |
| Yielding | Harian setelah night audit | Harian ringkas, mingguan lengkap | VHP 06:20 WITA dalam mode rencana, mengulang 7 hari terakhir. Menunggu G2, G3, P1 |

Briefing resmi terbit 08:05, 13:05, dan 19:05 WITA menurut keputusan pengembangan. Laporan setiap fungsi dapat dibuka kapan saja, jadi laporan Senin tidak punya dokumen terpisah.

### Persyaratan asli yang diganti keputusan

| Menurut acuan | Yang dipakai | Sebabnya |
| --- | --- | --- |
| Skema `mkt`, Vault, dan tabel log di Supabase | View `ai_office_*` dan penyimpanan privat di Asus | Keputusan tanpa DDL. View tetap menunggu administrator database |
| API langsung Meta, TikTok, Pinterest, dan LinkedIn | Windsor.ai | Brief mengizinkannya bila persetujuan API belum ada |
| Model membaca gambar setiap konten | Tanda diisi dari daftar tetap | Mengirim gambar ke model perlu persetujuan (S3) |
| Browser sendiri dengan proxy untuk Rank OTA | Belum ada | Menunggu metode yang diizinkan (P6) |
| Judul laporan berupa temuan | Judul grafik berupa pertanyaan, dan temuannya langsung di dekatnya | Keputusan tampilan Coordinator Workspace |
| Tabel lengkap di bawah grafik | Tabel di PDF dan HTML | Sama |
| Daftar tamu dan tamu in-house per nama | Hanya jumlah | Privasi tamu |

### Tambahan teknis yang tidak diminta

| Tambahan | Putusan |
| --- | --- |
| Extranet setiap OTA sebagai syarat paritas dan peringkat | Dicabut |
| Booking engine sebagai syarat pemantauan harga | Dicabut. Tetap dipakai untuk paritas terkonfirmasi |
| Pembacaan kolom `foJournal` VHP | Tidak dipakai metrik mana pun dan tidak ikut dijadwalkan. Tidak dikembangkan lagi |
| Perintah `/paritas` dan `/harga-tampil` dengan JSON | Alat uji. Tidak diperlukan manager dan tidak ditampilkan di Koordinator |
| A2A untuk agen dari luar | Tidak diminta acuan. Dipertahankan karena delegasi antaragen memakainya, tanpa pengembangan baru |
| Integrasi Hermes Webapp di repo | Di luar aplikasi yang berjalan di Asus. Tidak disentuh |
