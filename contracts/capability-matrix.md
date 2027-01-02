# Capability matrix GRÜN AI Office

Keadaan 2 Januari 2027. Tabel ini menjawab apa yang benar-benar dapat dipakai manager, bukan apa yang sudah punya tampilan.

## Cara membaca

| Kolom | Nilai |
| --- | --- |
| Implementasi | **Nyata**: tampil dengan data perusahaan. **Uji**: perhitungan dan tampilannya selesai, tetapi baru berjalan dengan data contoh berlabel. **Belum**: belum ditulis |
| Akses | **Aktif**, **Sebagian**, atau **Menunggu** beserta nomor permintaannya di [daftar akses](data-access-request.md) |
| Validasi | Pembanding yang sudah dicocokkan. **Belum** berarti angkanya belum pernah dibandingkan dengan sumber lain |

Sebuah kebutuhan selesai hanya bila ketiganya terpenuhi: **Nyata**, **Aktif**, dan sudah dicocokkan. Kode seperti V1 atau Y2 ada di [definisi metrik](metric-definitions.md). Bentuk grafik mengikuti [kontrak visualisasi](visualization.md). Setiap target di file acuan, beserta kode dan tesnya, ada di [traceability matrix](traceability-matrix.md).

## Ringkasan

| Modul | Dipakai dengan data nyata | Menunggu |
| --- | --- | --- |
| A. Sales Production | Pick Up, Channels, Property × Channel, Day by Day, Live Now, Strength of the Day, tahun lalu tujuh hari di Uluwatu | MoM, jam booking, kapasitas, revenue per malam inap |
| B. Pricing & Yielding | Kamar terisi dan tersedia 13 malam di Uluwatu, harga tampil setiap penjual, kalender selisih harga 90 malam | Kuota harga (P3), standard pace, revenue, forecast, target |
| C. Social Media | LinkedIn GRÜN Resorts dan Stilt Studios | Akun tujuh brand Brief di Instagram, Facebook, TikTok, dan Pinterest (S1) |
| D. Guest Analytics | Belum ada | Persetujuan pemilik data tamu |
| E. Paid Media dan funnel | Belum ada | Google Ads, Meta Ads, funnel website, WhatsApp |
| F. Operations dan B2B | Ketersediaan kamar, kamar in-house, out of order | Guest Happiness, Sales CRM |
| G. Koordinator dan A2A | Delegasi, riwayat, tanya jawab, revisi laporan, dan enam kajian lintas agen | Persetujuan Luna per sumber |
| H. Kesiapan produksi | Jadwal, pemeriksaan, cadangan tersandi, dan pemulihan di Asus | Bukti login Windows berikutnya, tempat cadangan, login perusahaan, dan server |

Belum ada modul yang selesai seluruhnya. Sesi pembaca Supabase pulih sejak 1 Januari 2027 pukul 23.50 WITA (A3). Cakupannya tetap satu tanggal, 22 Desember 2026: role itu hanya dapat membaca dua view pilot.

## A. Sales Production

Sumber resminya Supabase. Tanggal yang belum diizinkan di sana memakai VHP Direct API dengan namanya sendiri.

| Kebutuhan dan acuan | Agen | Sumber data | Definisi | Grafik | Implementasi | Akses | Validasi | Berikutnya |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Pick Up · Sales Production (4), Pick Up (15) | Revenue & Yield | Supabase 22 Des 2026, VHP untuk tanggal lain | V1–V7 | Batang terurut, garis harian | Nyata | Sebagian: A1, G3 | 22 Des cocok sampai kanal. 51 dari 56 hari-properti cocok; lima sisanya berubah di VHP sesudah ditarik | Penerimaan rekonsiliasi (G3) |
| Channels · Sales Production (4), Pick Up (15) | Revenue & Yield | Sama | V8 | Batang terurut | Nyata | Sebagian: A1, G3 | Jumlah kanal sama dengan total harian | Putuskan pengelompokan kanal (V8) |
| Property × Channel · Sales Production (4) | Revenue & Yield | Sama | ADR per kanal, V4, V8 | Heatmap | Nyata | Sebagian: A1, G3 | Sama dengan Channels | Putuskan dasar ADR (V4) |
| Day by Day · Sales Production (4), Pick Up (15) | Revenue & Yield | Sama | V3, V7 | Garis | Nyata | Sebagian: A1, G3 | 51 dari 56 hari-properti cocok. Tanggal tanpa data tampil sebagai celah, dan totalnya ditahan | Riwayat 92 hari lewat A2 |
| MoM dan YoY · Sales Production (4) | Revenue & Yield | `ai_office_sales_daily_v3` | V9, dipotong pada tanggal yang sama | Batang berkelompok, selisih | YoY satu dan tujuh hari nyata di Uluwatu. MoM uji | Sebagian: A1, A2 | YoY tujuh hari sama persis dengan Supabase | Aktifkan view, lalu cocokkan satu bulan |
| Room Production · permintaan manager | Revenue & Yield | `inhouseGuestList` VHP, nanti `ai_office_room_production_v1` | V11 | Garis | Nyata untuk jumlah kamar. Revenue belum | Sebagian: A2, V11 | In-house 24–30 Des cocok | Putuskan revenue nett atau termasuk pajak |
| On the Books · Sales Production (4), Pick Up (15) | Revenue & Yield | Daily Forecast VHP yang dicatat manual | V10 | Garis | Nyata untuk kamar, 13 malam Uluwatu | Sebagian: A2, P1 | Out of order-nya cocok 11 dari 13 malam | View `ai_office_on_the_books_v1` |
| Fill-up Target · Sales Production (4) | Revenue & Yield | Keputusan kapasitas | K1–K3 | Bullet | Uji | Menunggu B | Belum | Satu angka kamar jual per properti |
| Live Now · Sales Production (4) | Revenue & Yield | `rsvList` VHP hari berjalan | L1 | Batang terurut | Nyata saat ditarik manual, tanpa pembanding jam | Sebagian: G2, E | Satu tarikan ulang menangkap booking baru | Tarikan berkala setelah biaya jelas (G2) |
| Hour by Hour · Sales Production (4) | Revenue & Yield | Belum ada, [kontrak](booking-hours-v1.schema.json). VHP tidak mengirim jam booking | L1–L3 | Garis per jam, selisih | Uji | Menunggu E | Belum | Jawaban VHP tentang jam pembuatan |
| Strength of the Day · Sales Production (4) | Revenue & Yield | VHP, hari penuh | L2 | Batang terurut | Nyata, dengan total hari | Sebagian: G3 | Dihitung dari Pick Up yang sudah cocok | Batas dan jumlah minimum (L2). Pencilan 30 Des menunggu E1 |
| Price check · Sales Production (4) | Paritas Tarif | Google Hotels | Y6, tingkat A | Selisih per penjual, dengan harga, selisih nominal, dan status | Nyata, diambil manual | Aktif | 46 dari 46 baris penjual sama dengan respons mentah | Kuota (P3). Laporan menandai umurnya |

## B. Pricing & Yielding

Perhitungan mengikuti Pricing Cockpit untuk 30, 90, dan 120 malam. Angka pace, gap, dan forecast belum pernah tampil dengan data nyata.

| Kebutuhan dan acuan | Agen | Sumber data | Definisi | Grafik | Implementasi | Akses | Validasi | Berikutnya |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Occupancy · Pricing Cockpit | Paritas Tarif | `ai_office_pricing_pace_v1` | Y1, K1 | Garis, heatmap | Uji | Menunggu B, P1 | Belum | Kapasitas resmi, lalu view P1 |
| Room availability · Pricing Cockpit | Paritas Tarif | Daily Forecast VHP | Terisi dan tersedia setelah out of order | Garis | Nyata, 13 malam Uluwatu | Sebagian: P1 | Cocok dengan daftar out of order pada 11 dari 13 malam | Perluas ke 120 malam dan tiga properti |
| Standard pace · Pricing Cockpit | Paritas Tarif | `ai_office_pricing_pace_v1` | Y2 | Garis pembanding | Uji | Menunggu P1 | Belum | Cocokkan beberapa malam dengan Cockpit |
| Booking pace · Pricing Cockpit | Paritas Tarif | Sama | Y4 | Selisih | Uji | Menunggu P1 | Belum | Sama |
| Revenue gap · Pricing Cockpit | Paritas Tarif | Sama | Y3 | Selisih per pekan | Uji | Menunggu B, P1 | Belum | Sama |
| ADR · Pricing Cockpit | Paritas Tarif | Sama | V4 | KPI, batang berkelompok | Uji | Menunggu P1, V4 | Belum | Putuskan pajak dan service |
| RevPAR · Brief AI Office | Revenue & Yield | Sama | Y7 | Batang berkelompok | Uji | Menunggu B, P1 | Belum | Kapasitas resmi |
| Pickup 1, 7, dan 14 hari · Brief AI Office | Revenue & Yield | Sama. Booking baru per bulan inap dari `rsvList` VHP | Y10 | Selisih, batang terurut | Uji | Menunggu P1. Booking baru per bulan inap menunggu G2 dan G3 | Belum | Penarikan terjadwal mengisinya setelah 14 hari lengkap |
| Pickup yang dibutuhkan · Brief AI Office | Revenue & Yield | Sama, ditambah target | Y8 | Bullet | Uji | Menunggu P1, P2 | Belum | Target bulanan yang disahkan |
| Kalender tindakan · Yielding & Sales | Revenue & Yield | Sama | Y9 | Selisih per malam | Uji. Hanya saran | Menunggu P1 | Belum | Batas dorong dan naikkan per properti |
| Revenue forecast · Pricing Cockpit | Paritas Tarif | Sama | Y5 | Bullet | Uji | Menunggu P2 | Belum | Metode dan asumsi yang disahkan |
| Target revenue · Pricing Cockpit | Paritas Tarif | Revenue | Y5 | Bullet | Uji | Menunggu P2 | Belum | Target bulanan per properti |
| Perbandingan historis · Pricing Cockpit | Paritas Tarif | `ai_office_pricing_pace_v1` | V9 | Batang berkelompok | Uji | Menunggu P1 | Belum | View P1 memuat tahun lalu |
| Selisih harga per malam · Brief AI Office | Paritas Tarif | Google Hotels | Y6, tingkat A | Kalender warna 90 malam, satu baris per properti. Memilih satu malam mengganti harga penjual di laporan yang sama | Nyata, diambil manual. Terisi sejauh malam yang sudah diambil | Aktif, umur datanya disebut | 57 dari 57 malam sama dengan hitungan ulang dari respons mentah | Kuota (P3). Penjadwalnya siap, belum dipasang |
| Hotel pembanding · Yielding, Brief AI Office | Paritas Tarif | Belum ada, [kontrak](compset-prices-v1.schema.json) | Y11, Y12 | Garis, batang terurut | Uji | Menunggu P3 dan P5 | Belum | Daftar hotel yang disahkan Revenue |
| Peringkat OTA · Brief AI Office | Rank OTA | Belum ada, [kontrak](ota-rank-v1.schema.json). Parameter pencariannya wajib sama dengan Brief | N1–N4 | Peta warna OTA × Jumat, batang berdampingan, batang terurut | Uji | Menunggu P6 | Belum | Metode yang diizinkan dan anggarannya |
| Paritas terkonfirmasi · Brief AI Office | Paritas Tarif | [Booking engine](booking-engine-rates.md) sebagai pembanding resmi | Y6, tingkat B | Selisih | Uji, lewat `/paritas` | Menunggu P4. Tidak menahan harga tampil | 88 pengambilan diperiksa: tidak satu pun memuat tipe kamar atau syarat pembatalan untuk Situs Resmi, dan paket OTA tidak disebut. Konektor Booking.com menyebut nama kamar, pajak, dan batas pembatalan | Tarif resmi per tipe kamar dan pemetaan nama kamar |

## C. Social Media

Satu modul dengan filter platform, brand, metrik, dan periode. Cakupan Brief adalah tujuh brand: GRÜN Uluwatu, Canggu, Ubud, Retreat, Bukit Restaurant, Stilt Studios, dan Family Village. Aplikasi mengenal ketujuhnya, ditambah halaman GRÜN Resorts yang sudah tersambung. Brand tanpa akun menyebut alasannya dan tidak pernah memakai angka brand lain. Windsor.ai diperiksa ulang 31 Desember 2026, hanya baca: yang tersambung hanya LinkedIn kedua brand dan satu akun Instagram yang bukan milik perusahaan. Akun Instagram itu tidak dipakai.

| Kebutuhan dan acuan | Agen | Sumber data | Definisi | Grafik | Implementasi | Akses | Validasi | Berikutnya |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| LinkedIn · LinkedIn kedua brand | Social Media | LinkedIn Organic lewat Windsor.ai | M1–M4 | Garis, selisih, batang terurut | Nyata: tayangan, reach, interaksi, engagement rate, followers, konten | Aktif | Nama dan ID akun dicocokkan setiap kali dibaca. Engagement rate dihitung ulang dari deret hariannya: total dibagi total, kedua brand, 7 dan 30 hari. GRÜN Resorts sama dengan ekspor resmi LinkedIn pada 31 dari 31 hari. Stilt Studios baru tiga hari | Ekspor Stilt Studios dan per konten (S4) |
| Skor dan format konten · Brief AI Office | Social Media | Sama | M5 | Selisih terhadap biasanya, batang terurut | Uji. Pada data nyata skornya ditahan: hanya empat konten dalam 90 hari, di bawah lima per format | Aktif | Interaksi sama dengan klik, suka, komentar, dan bagikan pada keempat konten itu | Terisi sendiri setelah kontennya cukup |
| Pola isi konten: subjek, pembuka video, teks, caption, dan waktu · Brief AI Office | Social Media | Skor konten dan [tanda isi konten](content-tags-v1.schema.json) | M5, M6 | Selisih terhadap biasanya, heatmap per platform | Uji. Subjek iklan Meta memakai daftar yang sama | Menunggu S1 dan S3 | Belum | Pemberi tanda. Waktu tonton video belum dibaca |
| Instagram · Brief AI Office | Social Media | Windsor.ai | M1–M3 | Sama | Uji | Menunggu S1 | Belum | Daftar akun tujuh brand |
| Facebook · Brief AI Office | Social Media | Windsor.ai | M1–M3 | Sama | Uji | Menunggu S1 | Belum | Sama |
| Pinterest · Brief AI Office | Social Media | Windsor.ai | M1–M3 | Sama | Uji | Menunggu S1 | Belum | Sama |
| TikTok · Brief AI Office | Social Media | Windsor.ai | M1–M3 | Sama. Persentase ditonton sampai habis belum dibaca | Uji | Menunggu S1 | Belum | Sama |

## D. Guest Analytics

Pencocokan identitas terjadi di dalam database. Aplikasi menolak respons yang memuat kolom pribadi atau kelompok berisi 1 sampai 4 tamu.

| Kebutuhan dan acuan | Agen | Sumber data | Definisi | Grafik | Implementasi | Akses | Validasi | Berikutnya |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Frekuensi kunjungan · Tamu repeater | Belum ditetapkan | `ai_office_repeat_guest_v1` | T1–T5 | Batang menurut jumlah kunjungan | Uji | Menunggu R1 | Belum | Persetujuan pemilik data tamu |
| Repeat guest rate · Tamu repeater | Belum ditetapkan | Sama | T5, batas minimum | KPI, garis bulanan | Uji | Menunggu R1 | Belum | Cocokkan dengan pemilik data |
| Segmentasi asal tamu · Tamu repeater | Belum ditetapkan | Sama | Kelompok sedikitnya lima tamu | Batang terurut | Uji | Menunggu R1 | Belum | Sama |
| Sumber booking · Tamu repeater | Belum ditetapkan | Sama | Kanal booking terakhir | Batang terurut | Uji | Menunggu R1 | Belum | Sama |
| Tamu baru dan tamu kembali · permintaan manager | Revenue & Yield | Sama | T5. Bulan dengan 1–4 tamu baru disembunyikan | Garis, dua seri | Uji | Menunggu R1 | Belum | Sama |
| Lead time, lama inap, properti dikunjungi kembali · permintaan manager | Revenue & Yield | Sama | T6, T7 | Batang terurut | Uji | Menunggu R1 | Belum | Sama |
| Booking mendatang · Tamu repeater | Belum ditetapkan | Sama | Reservasi berstatus aktif | KPI | Uji | Menunggu R1 | Belum | Sama |

## E. Paid Media dan marketing funnel

Iklan, website, WhatsApp, dan booking VHP belum punya kunci penghubung. Karena itu setiap funnel hanya memakai satu sumber, dan konversi selalu disebut menurut platform yang mencatatnya. Aplikasi tidak menghitung atribusi antarsumber.

| Kebutuhan dan acuan | Agen | Sumber data | Definisi | Grafik | Implementasi | Akses | Validasi | Berikutnya |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Google Ads · Sales Production (4) | Google Ads | `ai_office_google_ads_daily_v1` atau Windsor.ai | G4, G7–G9 | Garis, selisih | Uji: belanja, klik, CTR, biaya per klik, konversi, biaya per konversi, ROAS, dan CPM menurut Google Ads | Menunggu A1, A2, atau S2 | Belum | Pilih satu jalur, lalu tulis pembacanya |
| Meta Ads · Sales Production (4) | Meta Ads | Meta atau Windsor.ai | G5, G7–G11 | Sama dengan Google Ads | Uji: sama dengan Google Ads, ditambah reach, biaya per chat, hook rate, dan hold rate | Menunggu D | Belum | Akun dan izin `ads_read` |
| Search term, headline, serta ROAS per negara, perangkat, dan jam · Brief AI Office | Google Ads | [Kontrak search term](google-ads-terms-v1.schema.json), 30 hari | G14–G17 | Batang terurut | Uji. Kata yang dikecualikan atau ditambahkan hanya diusulkan | Menunggu S2 dan kedua sasaran | Belum | Sasaran biaya per Purchase dan ROAS |
| Materi iklan dan tiga lapis ROAS · Brief AI Office | Meta Ads | [Kontrak materi iklan](meta-creative-v1.schema.json), 30 hari, beserta booking dari chat | G18–G20 | Batang terurut | Uji. Pola menurut format, setup, dan subjek gambar | Menunggu D dan S3, lalu A1 untuk booking dari chat | Belum | Teks pembuka WhatsApp per campaign |
| Website dan funnel · Sales Production (4) | Reporting Desk | `ai_office_web_daily_v1`, lalu [kontrak funnel](web-funnel-v1.schema.json) | G1–G3, G12 | Garis, batang per tahap, selisih | Uji | Menunggu A1, A2. Tahap booking engine dan checkout belum dimuat ke database | Belum | Persetujuan sumber dan nama event |
| WhatsApp enquiries · Sales Production (4) | Reporting Desk | `ai_office_whatsapp_hourly_v1`, [kontrak](whatsapp-hourly-v1.schema.json) | W1–W4, G13 | Garis, batang per tahap dan per jam, selisih | Uji. Tanggal tanpa penandaan tidak dipakai sebagai pembanding | Menunggu A1, A2 | Belum | Persetujuan sumber |
| Funnel · Sales Production (4) | Revenue & Yield | Keempat sumber di atas dan VHP | Rasio hanya pada periode dan properti yang sama | Tabel tahap | Nyata untuk booking dan room nights. Tahap lain kosong dengan alasannya | Menunggu A1, D | Belum | Kunci penghubung sebelum atribusi |

## F. Operations dan B2B

| Kebutuhan dan acuan | Agen | Sumber data | Definisi | Grafik | Implementasi | Akses | Validasi | Berikutnya |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Kamar out of order · permintaan manager | Operations | `historyOOO` VHP | Satu kamar dihitung sekali per malam. K2 untuk kapasitas | Garis, batang terurut | Nyata. Canggu dan Ubud masih satu angka | Aktif, ditarik manual | Cocok dengan Daily Forecast pada 11 dari 13 malam | Kode properti dan arti `ind` dari VHP (G2) |
| Ketersediaan kamar, kamar in-house, dan malam yang perlu diperiksa · permintaan manager | Operations | Daily Forecast dan `inhouseGuestList` VHP | H10–H12 | Garis, tabel | Nyata. Ketersediaan baru untuk Uluwatu | Aktif, ditarik dan dicatat manual | In-house cocok dengan Supabase (lihat [VHP API](vhp-api.md)) | Daily Forecast untuk Canggu dan Ubud |
| Guest Happiness · Morning Board | Operations | `ai_office_guest_happiness_daily_v1` | H1–H6 | Batang berkelompok | Uji | Menunggu A1, Issue #10 | Belum | Keputusan pemilik proses |
| Volume, rating, distribusi, dan sentimen · Guest Happiness Board | Operations | `ai_office_guest_happiness_v1` | H1, H2, H6, H9 | Garis, batang terurut | Uji | Menunggu Issue #10 | Belum | Sama. Teks ulasan tidak dibaca |
| Masalah berulang dan prioritas perbaikan · Guest Happiness Board | Operations | Sama | H7, H8 | Batang berkelompok | Uji | Menunggu Issue #10 | Belum | Daftar kategori resmi |
| Kesiapan tim · Morning Board | Operations | Belum ada sumber yang disetujui | Beban per petugas, masih usulan | Batang berkelompok | Uji | Menunggu Issue #10 | Belum | Tentukan sumber jadwal petugas |
| Prioritas B2B · Pick Up (15), Morning Board | GRÜN Mail dan Revenue & Yield | Sales CRM di Google Sheets | C1, C2 | Batang terurut | Uji | Menunggu C | Belum | Persetujuan pemilik CRM |
| Tahapan Sales CRM · permintaan manager | GRÜN Mail | Sama | Peluang hidup menurut tahap CRM, tanpa agen | Batang menurut tahap | Uji | Menunggu C | Belum | Cocokkan jumlah per tahap dengan Sheet |
| Jenis akun, langkah yang belum selesai, travel agent, dan beban per pemilik · Sales priorities | GRÜN Mail | Sama | C4–C6 | Batang terurut | Uji | Menunggu C | Belum | Sama |
| Antrean kotak masuk · permintaan manager | GRÜN Mail | Belum ada, [kontrak](mail-queue-v1.schema.json). Hanya jumlah, tanpa pengirim, subjek, atau isi | C7 | Batang terurut, garis | Uji | Menunggu C3 | Belum | Kotak masuk dan label yang disetujui |

## G. Koordinator dan A2A

| Kemampuan | Keadaan | Bukti | Yang belum |
| --- | --- | --- | --- |
| Agent discovery dan daftar kemampuan | Nyata. `GET /api/agents?skill=` dan kartu A2A per agen | `test/office.test.js` | — |
| Delegasi, handoff, dan pembatalan | Nyata untuk laporan dan pembacaan sumber. Rencana bebas dari model menunggu Luna | `test/office.test.js`, `test/luna-sources.test.js` | F |
| Konteks bersama dan keadaan tersimpan | Nyata. Setiap tugas, turunan, dan hasilnya tersimpan dan bertahan setelah server mati | `test/office.test.js` | — |
| Pemulihan dan percobaan ulang | Pembacaan LinkedIn, Drive, dan Supabase diulang sekali atau lebih bila jaringannya putus atau servernya menjawab 5xx. Penolakan akses, batas kuota, VHP, dan permintaan berbayar tidak diulang. Tugas yang terputus ditandai gagal dan dapat diajukan ulang | `backend/src/retry.rs`, `test/office.test.js` | — |
| Paralel, ketergantungan, dan prioritas | Nyata untuk dua topik dalam satu pesan: setiap agen membaca sumbernya pada saat yang sama. Tugas yang memerlukan hasil agen lain menunggu, dan tercatat gagal bila hasil itu tidak ada. Manager didahulukan, dan tiga tempat antrean tidak dapat diisi agen luar | `test/reports.test.js`, `backend/src/planner.rs` | Rencana bebas dari model menunggu F |
| Kajian lintas agen | Nyata untuk penurunan booking dan harga terhadap pickup. Pemasaran, B2B, dan Guest Happiness tersusun dari fungsi yang sudah punya data, dan menyebut yang belum. Setiap agen membaca laporannya sendiri; Koordinator menyusunnya berdampingan tanpa menyimpulkan sebab | `backend/src/studies.rs`, `test/studies.test.js` | Sumber B2B, iklan, dan Guest Happiness |
| Jejak audit | Setiap perubahan status tugas tercatat dengan waktunya. Request VHP dicatat satu per satu | `backend/src/store.rs`, `test/reports.test.js` | — |
| Loop rekomendasi | Rekomendasi pekanan mendapat kode, misalnya R-2027-01-01, dan menunggu keputusan manager. Hipotesis, angka prediksi, tenggat, eksperimen, dan porsi 70/20/10 ikut dicatat. Hasilnya dibandingkan dengan prediksi, lalu tingkat tepat dan keyakinan per fungsi dihitung. Mencatat keputusan tidak menjalankan apa pun | `backend/src/decisions.rs`, `test/reports.test.js` | Keputusan pertama dari manager. Nama orangnya ikut tercatat setelah kode per orang dipakai (O6) |
| GPT-6 Luna | Mati sampai pemilik data menyetujuinya. Angka tetap dari Rust, dan angka buatan model ditahan | `test/luna-sources.test.js` | F |

## H. Kesiapan produksi

| Kemampuan | Keadaan | Yang belum |
| --- | --- | --- |
| Jadwal dan susulan | Nyata di Asus (O1). Asal setiap versi briefing dapat dibaca: dari jadwal atau dari browser | Bukti tanpa terminal (O3) dan pada login Windows berikutnya (O4) |
| Pemulihan layanan | Terpasang (O2, O4). Kedua preview hidup sendiri bersama WSL pada 2 Januari 2027 | Bukti setelah Windows dimulai ulang |
| Pemeriksaan kesehatan dan kesegaran | Nyata. `scripts/operasi.py` | Pemberitahuan di luar aplikasi |
| Cadangan dan uji pemulihan | Nyata, sekali sehari, di laptop yang sama. Salinan AES-256 sudah dibuat dan dibuka kembali | Tempat di luar laptop (O5) |
| Biaya dan batas request | VHP dihitung per hari dan per bulan. Google Hotels dicatat per pencarian, dan jadwalnya menolak berjalan tanpa kuota yang disetujui | Tarif VHP (G2), kuota SerpApi (P3) |
| Jejak audit | Request VHP dan pemeriksaan harian. Pembukaan laporan tercatat beserta namanya setelah kode per orang dipakai | Nama orangnya dan lama simpan jejaknya (O6) |
| Autentikasi dan hak akses | PIN kantor, batas percobaan, hanya `127.0.0.1`, hak baca saja. Kode per orang dengan peran administrator, manager, dan pembaca sudah diuji, belum dipakai | O6. Login perusahaan sebelum dipakai di server |
| Panduan | [Operasional, lingkungan, dan pindah mesin](../docs/operasional.md) | — |

## Roadmap

Urutannya mengikuti jawaban yang paling banyak membuka angka.

1. **U1 dan mulai ulang Windows:** manager mencoba lima target yang siap digunakan, lalu Windows dimulai ulang pada [jendela yang aman](../docs/operasional.md#memulai-ulang-windows) untuk membuktikan O3 dan O4.
2. **E1:** pastikan dua booking Event Uluwatu. Sampai dijawab, Pick Up 30 Desember dibaca sebagai pencilan.
3. **G2, G3, dan V1–V8:** biaya VHP, penerimaan rekonsiliasi, dan pengesahan definisinya. Bersama-sama membuka delapan target untuk naik ke siap digunakan. Scheduler sudah terpasang dalam mode rencana. Setelah keduanya dicatat, penarikan berjalan bertahap dan Live Now diperbarui sendiri.
4. **B:** kapasitas resmi. Membuka okupansi, Fill-up Target, dan syarat P1.
5. **A1 lalu A2:** view Supabase. Membuka MoM, YoY, On the Books, Room Production, WhatsApp, Google Analytics, dan Google Ads.
6. **P3:** kuota harga Google Hotels. Membuka pemantauan harga harian dan uji lima hari berturut-turut dari Brief. Tidak menunggu booking engine maupun OTA.
7. **P1 dan P2:** pace, revenue, forecast, dan target di Pricing & Yielding. Sekaligus memilih metode forecast (Y5).
8. **P4 dan P6:** paritas terkonfirmasi lewat booking engine, dan metode membaca peringkat OTA. Keduanya terpisah dari P3.
9. **S4, C, D, S1, S2, dan R1:** ekspor pembanding LinkedIn, Sales CRM, kanal pemasaran, dan Guest Analytics.
10. **O5 dan O6:** tempat cadangan dan nama orangnya. Keduanya tidak menunggu sumber data, jadi dapat diputuskan kapan saja.
11. **F:** GPT-6 Luna, terakhir dan terpisah per sumber.

Untuk setiap jawaban, pekerjaan di Asus sama: sambungkan pembacanya, cocokkan dengan sumbernya, lalu ubah barisnya di tabel ini. Baris tidak naik ke **Nyata** hanya karena tampilannya sudah ada.

## Acuan

| Berkas | Dipakai untuk | Catatan |
| --- | --- | --- |
| Grün · Sales Production (4) | A, E | Isi dan definisi laporan |
| Pricing Cockpit Grün | B | Rumus pace, gap, dan forecast |
| Pick Up GRÜN Uluwatu 30 Desember 2026 (15) | A, F | Keluaran GRÜN AI Office sendiri dengan data contoh. Dipakai sebagai acuan susunan, bukan angka |
| Tamu repeater Grün Uluwatu | D | Aturan pencocokan. Data tamunya tidak disalin |
| Brief AI Office Grün (Revised) | Seluruh modul | Enam agen, metrik, jadwal, dan loop rekomendasi. Yang diganti keputusan pengembangan ada di [audit kesesuaian](traceability-matrix.md#audit-kesesuaian) |
| Yielding & Sales | B | Pekan, kalender tindakan, dan penjualan per tanggal booking |
| Guest Happiness Board | F | Memuat nama tamu. Hanya susunan metriknya yang dipakai |
| Sales priorities | F | Memuat nama klien. Hanya aturan prioritasnya yang dipakai |
| Grün Morning Board dan panduan Sales Production | Morning Board | Dari tahap sebelumnya |
| VHP Integration API V1.0.1 dan koleksi Postman | A, F | [Ringkasan yang dipakai](vhp-api.md) |
| LinkedIn kedua brand | C | Halaman GRÜN Resorts dan Stilt Studios |
| Social media candidates | Tidak dipakai | Daftar pelamar kerja, bukan acuan metrik. Tidak menjadi modul HR |
