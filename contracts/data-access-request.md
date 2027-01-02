# Permintaan akses data GRÜN AI Office

Status 2 Januari 2027. Satu daftar untuk manager: apa yang diminta, kepada siapa, dan pesan yang tinggal disalin. Belum ada view yang dibuat. Akses VHP langsung untuk akun Uluwatu dan Collective sudah aktif di Asus, dan pilotnya cocok dengan Supabase.

## Daftar permintaan

| Selesai | No | Permintaan | Kirim ke | Bukti yang ditunggu |
| --- | --- | --- | --- | --- |
| ☐ | A1 | Persetujuan sumber untuk tujuh view agregat | Pemilik VHP, WhatsApp, Google Analytics dan Google Ads, serta Guest Happiness | Balasan tertulis per sumber |
| ☐ | A2 | Pembuatan view yang sudah disetujui | Administrator database | Daftar view yang aktif |
| ☑ | A3 | Login ulang sesi pembaca Supabase di Asus | Manager, langsung di terminal Asus | `python3 scripts/supabase-ro-login.py` berhasil |
| ☐ | B | Jumlah kamar jual resmi | Pemilik operasional properti | Satu angka per properti dan tanggal berlakunya |
| ☐ | C | Pembacaan Sales CRM | Pemilik CRM | Persetujuan tertulis, lalu ID Sheet disimpan di Asus |
| ☐ | D | Akun dan akses baca Meta Ads | Marketing | Akun yang ditunjuk dan akses baca aktif |
| ☐ | E | Jam pembuatan booking | Penyedia VHP dan pengelola pipeline | Jawaban tersedia atau tidak, beserta biayanya |
| ☐ | F | Pengiriman ringkasan ke GPT-6 Luna | Pemilik tiap sumber | Persetujuan tertulis per sumber |
| ☑ | G1 | Kredensial VHP Direct API | Manager, langsung di terminal Asus | `python3 scripts/vhp.py --cek` berhasil untuk kedua akun |
| ☐ | G3 | Penerimaan rekonsiliasi VHP Direct API | Pemilik data VHP bersama Revenue | Balasan tertulis atas [hasil rekonsiliasi](vhp-api.md#hasil-rekonsiliasi) |
| ☐ | G2 | Tarif, batas request, dan arti kolom VHP Direct API | Penyedia VHP | Jawaban tertulis untuk pesan G. Putuskan sekaligus apakah empat pekan terakhir dibaca ulang sekali sepekan, tambahan tiga request per akun |
| ☐ | P1 | View pace dan on the books 120 malam | Pemilik VHP bersama Revenue, lalu administrator database | Persetujuan tertulis dan nama view yang aktif |
| ☐ | P2 | Metode forecast dan target revenue bulanan | Revenue | Metode, sumber, asumsi, dan target per properti yang disahkan |
| ☐ | R1 | View agregat tamu berulang | Pemilik data tamu, lalu administrator database | Persetujuan tertulis atas definisi T1–T7 dan nama view yang aktif |
| ☐ | S1 | Akun sosial resmi tujuh brand: GRÜN Uluwatu, Canggu, Ubud, Retreat, Bukit Restaurant, Stilt Studios, Family Village | Marketing | Daftar akun per brand dan platform, lalu akun yang ada tersambung di Windsor.ai dengan akses baca |
| ☐ | S2 | Akun Google Ads di Windsor.ai, bila view Google Ads tidak dibuat | Marketing | Akun yang ditunjuk tersambung dengan akses baca |
| ☐ | S3 | Tanda isi konten dan iklan | Marketing | Siapa yang mengisi [daftar tandanya](content-tags-v1.schema.json). Bila memakai model, perlu persetujuan mengirim gambar konten ke penyedianya |
| ☐ | P3 | Kuota pengambilan harga Google Hotels | Manager | Satu dari [tiga pilihan](#p3-kuota-google-hotels). Jadwal Brief memerlukan 3.510 pencarian pada Januari 2027; paket Free 250 |
| ☐ | P4 | Tarif resmi booking engine, untuk paritas terkonfirmasi. Pemantauan harga tampil tidak menunggunya | Pengelola booking engine, bersama Revenue | Cara baca yang disetujui, atau ekspor tarif per tanggal inap. Syaratnya di [kontrak tarif](booking-engine-rates.md). Extranet OTA tidak diperlukan |
| ☑ | O1 | Memasang `scripts/briefing_job.py` versi baru ke jadwal resmi | Glen | Disetujui dan terpasang 2 Januari 2027 dari `cef968b`. Unit lama dicadangkan |
| ☑ | O2 | Menyalakan `:43102` dan `:43112` otomatis saat WSL hidup | Glen | Disetujui dan terpasang 2 Januari 2027. Terbukti setelah WSL berikutnya hidup |
| ◐ | O3 | Mencegah WSL berhenti saat terminal ditutup | Glen | Disetujui dan berlaku. Bukti terakhirnya: kantor tetap terbuka setelah semua terminal ditutup. [Langkahnya](../docs/operasional.md#memulai-ulang-windows) |
| ☑ | O4 | Menyalakan WSL sendiri saat masuk ke Windows | Glen | Disetujui dan terpasang 2 Januari 2027. Terbukti pada login Windows berikutnya lewat `python3 scripts/operasi.py --setelah-mulai-ulang` |
| ☐ | O5 | Tempat cadangan di luar laptop | Glen | Satu dari [tiga pilihan](../docs/operasional.md#cadangan-di-luar-laptop). Salinan tersandinya sudah siap dan teruji, belum dikirim ke mana pun |
| ☐ | O6 | Kode masuk per orang dan jejak akses | Glen | Nama dan peran orangnya (administrator, manager, atau pembaca), serta berapa lama jejak akses disimpan. Saran: 12 bulan. [Caranya](../docs/operasional.md#kode-per-orang) |
| ☐ | U1 | Tanda terima lima target yang siap digunakan | Manager | Setelah mencoba `:43112`: susunan laporan, PDF dan HTML, arsip, notifikasi, dan log. Balas “diterima” atau sebutkan yang perlu diubah |
| ☐ | DM | Pengesahan definisi metrik | Pemilik tiap sumber | “Setuju saran” atau koreksi per kode di [definisi metrik](metric-definitions.md). Yang membuka paling banyak target: V1–V8, V11, M1–M4, J1–J5 |
| ☐ | S4 | Ekspor resmi LinkedIn | Marketing | Dua ekspor dari LinkedIn Page Analytics: Konten Stilt Studios 30 hari, dan daftar postingan kedua brand 90 hari |
| ☐ | P5 | Daftar hotel pembanding per properti | Revenue | Nama hotel yang disahkan, dan kuota P3 yang mencakupnya |
| ☐ | P6 | Sumber peringkat OTA | Manager, bersama pengelola OTA | Metode yang diizinkan untuk pencarian publik tanpa login di Booking.com, Traveloka, Trip.com, dan Expedia, beserta anggarannya. [Pilihannya](#p6-pengelola-ota-untuk-peringkat) |
| ☐ | C3 | Akses baca kotak masuk GRÜN Mail | Pemilik kotak masuk | Kotak masuk yang ditunjuk, cakupan labelnya, dan persetujuan tertulis |
| ☐ | E1 | Kepastian dua booking Event besar yang dibuat 30 Desember 2026 | Sales/Event | Jawaban: pasti, tentatif, atau salah input |

Dampak setiap jawaban per modul ada di [capability matrix](capability-matrix.md).

## Menurut pemilik keputusan

| Pemilik | Yang diputuskan | Yang terbuka setelahnya |
| --- | --- | --- |
| Glen | O5, O6, dan waktu memulai ulang Windows | Cadangan di luar laptop dan keputusan yang bernama |
| Manager | U1, P3, P6, J1–J5 | Lima target diterima resmi, harga tampil diperbarui sendiri, peringkat OTA terbaca, dan loop rekomendasi dimulai |
| Penyedia VHP | G2, E | Penarikan terjadwal, Live Now, dan Hour by Hour |
| Pemilik data VHP dan Revenue | G3, A1 (VHP), P1, P2, P5, V1–V11, Y1–Y12 | Sales Production penuh, pace, forecast, target, dan kalender tindakan |
| Pemilik operasional properti | B, K1–K3 | Okupansi, RevPAR, dan Fill-up Target |
| Sales/Event | E1 | Pick Up 30 Desember tidak lagi dibaca sebagai pencilan |
| Administrator database | A2, setelah persetujuan sumbernya | View yang sudah disetujui dapat dibaca |
| Marketing | D, S1, S2, S3, S4, M1–M4, dan A1 untuk Google Analytics serta WhatsApp | LinkedIn naik ke siap digunakan, kanal sosial lain, iklan, dan funnel |
| Pengelola booking engine | P4 | Paritas terkonfirmasi. Harga tampil tidak menunggunya |
| Pengelola OTA | N1–N4 | Definisi peringkat OTA |
| Pemilik CRM dan kotak masuk | C, C3, C7 | Prioritas B2B, pipeline, dan tindak lanjut |
| Pemilik data tamu dan Guest Happiness | R1, Issue #10, T1–T7, H1–H9 | Repeat Guest dan Guest Happiness |
| Pemilik tiap sumber | F | Ringkasan GPT-6 Luna |

Target bisnis di balik setiap kode ada di [traceability matrix](traceability-matrix.md).

## Urutan tindak lanjut

**A3 selesai** pada 1 Januari 2027 pukul 23.50 WITA. Login memulihkan sesi, bukan memperluas izin: yang dapat dibaca tetap dua view pilot untuk 22 Desember 2026. Tabel mentah ditolak database, dan view usulan A1, A2, P1, dan R1 belum ada.

**O1 sampai O4 terpasang.** Kedua preview sudah terbukti hidup sendiri bersama WSL. Yang tersisa adalah bukti pada login Windows berikutnya, dengan langkah di [panduan operasional](../docs/operasional.md#memulai-ulang-windows).

**Otomatisasi VHP disetujui secara operasional** pada 2 Januari 2027. Scheduler-nya berjalan dalam mode rencana, tanpa request, sampai jawaban G2 dan G3 dicatat di Asus.

Per 2 Januari 2027 belum ada jawaban yang tercatat untuk permintaan lain. Pesannya siap disalin di bawah; pengirimannya oleh manager.

| Urutan | Yang dipastikan | No | Kepada | Yang sudah disiapkan |
| --- | --- | --- | --- | --- |
| 1 | Dua booking Event Uluwatu | E1 | Sales/Event | Diperiksa: bukan duplikasi. Laporan menandainya sebagai pencilan |
| 2 | Biaya dan batas request VHP | G2 | Penyedia VHP | Kebutuhan request sudah dihitung di pesan G. Penarikan otomatis tetap mati |
| 3 | Penerimaan rekonsiliasi VHP | G3 | Pemilik data VHP bersama Revenue | [Hasil rekonsiliasi](vhp-api.md#hasil-rekonsiliasi) |
| 4 | Jumlah kamar jual per properti | B | Pemilik operasional properti | Pembanding dari VHP ditambahkan di pesan B |
| 5 | Persetujuan sumber data | A1, lalu A2 dan P1 | Pemilik tiap sumber | Rancangan view siap ditinjau, belum dijalankan |
| 6 | Sales CRM dan kanal marketing | C, D, S1, S2 | Pemilik CRM dan Marketing | Pembaca CRM dan filter kanal sudah diuji dengan data contoh |
| 7 | Kuota harga Google Hotels | P3 | Manager | Harga untuk malam ini dan seterusnya terakhir diambil 22 Desember 2026. Penjadwalnya sudah ditulis dan diuji, belum dipasang. Cukup satu perintah setelah kuotanya dijawab |
| 8 | Tarif booking engine | P4 | Pengelola booking engine | Hanya untuk paritas terkonfirmasi. Selisih harga tampil, klasifikasi, dan kalender 90 malam sudah berjalan tanpa jawaban ini |
| 9 | GPT-6 Luna | F | Pemilik tiap sumber | Dikonfigurasi terakhir, setelah persetujuan per sumber |

P2 dan R1 dapat berjalan bersamaan dengan nomor 5. P1 menunggu B, karena persentasenya memerlukan jumlah kamar jual. A1 dan A2 tetap diperlukan: VHP Direct API tidak mengirim jam booking maupun nama OTA, dan On the Books tidak dapat dihitung darinya tanpa menarik seluruh riwayat. A2 menyusul setelah A1 dijawab. View boleh disetujui sebagian. Catat jawaban di Issue #18, dan khusus Guest Happiness di Issue #10.

**Definisi metrik:** bersama A1 dan B, lampirkan [daftar definisi](metric-definitions.md). V1, V3, V4, V8, V9, dan K1 dijawab sebelum view dibuat. Y1–Y5 dan T1–T7 dijawab bersama permintaannya masing-masing.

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

> Mohon tetapkan jumlah kamar yang dapat dijual di Uluwatu, Canggu, dan Ubud, beserta tanggal mulai berlakunya. Acuan kami berbeda-beda: Uluwatu 67, 66, atau 65, Canggu 15 atau 16, dan Ubud 3. Daily Forecast VHP yang dibaca 30 Desember 2026 mencatat 71 kamar aktif di Uluwatu, sebelum dikurangi kamar out of order.
>
> Mohon jelaskan juga apakah kamar rusak jangka panjang dikurangkan, dan apakah target 80% berlaku untuk semua properti. Menurut VHP, kamar out of order di Uluwatu bertambah banyak mulai 8 Januari 2027. Mohon pastikan jadwal itu benar.

### C. Pemilik Sales CRM

> Kami meminta persetujuan agar GRÜN AI Office membaca Google Sheets Sales CRM untuk menyusun daftar tindak lanjut B2B: tab EVENTS kolom A sampai Q dan tab AGENTS kolom A sampai L. Yang dipakai antara lain nama klien, tahap, nilai potensi, pemilik, dan kontak terakhir.
>
> Kolom telepon, email, ringkasan, dan tab LOG tidak dibaca. Aplikasi tidak mengubah isi Sheet. Mohon balas “setuju” atau tuliskan batasannya.

### C3. Pemilik kotak masuk GRÜN Mail

> Kami meminta izin menghitung email yang belum dibalas: jumlah per jenis, umur antrean, serta email masuk dan dibalas per hari. Pengirim, alamat, subjek, dan isi tidak disimpan, dan aplikasi tidak mengirim email.
>
> Mohon sebutkan kotak masuk dan label yang boleh dibaca, siapa yang memberi akses, dan jawaban definisi C7.

### D. Marketing

> Mohon tunjuk akun Meta Ads yang dipakai untuk laporan dan siapkan akses baca performa iklan (`ads_read`). Yang dibaca: tayangan, klik, dan belanja harian selama 92 hari terakhir, serta performa per iklan selama 30 hari terakhir. Tidak ada iklan yang diubah.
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
> 1. Berapa tarif per request dan batas request per menit atau per hari untuk endpoint laporan? Rencana awal kami satu putaran per hari: tiga request per akun, jadi enam untuk kedua akun. Bila Live Now diperbarui setiap jam, kebutuhannya menjadi sekitar 144 per hari.
> 2. Apakah kedua server yang diberikan berisi data produksi atau staging?
> 3. Kami membaca Canggu, Ubud, dan Villa Canggu di akun Collective menurut tipe kamarnya. Apakah benar, dan adakah kolom properti yang dapat ditambahkan?
> 4. `rsvList` terbukti menyaring tanggal pembuatan. Adakah filter tanggal inap untuk On the Books?
> 5. Apa mata uang `total-revenue`, `expected-revenue`, dan `lodging`? Apakah termasuk pajak, service, dan sarapan?
> 6. Zona waktu apa yang dipakai `creation-date` dan `sessionExpiredAt`?
> 7. Dapatkah jam pembuatan reservasi dan tanggal pembatalan ditambahkan?
> 8. Apa arti kode `ind` 1, 2, dan 3 di `historyOOO`, dan apakah `to-date` termasuk malam terakhir?

### G3. Pemilik data VHP bersama Revenue, untuk rekonsiliasi

> Kami membandingkan VHP Direct API dengan data VHP di Supabase, hanya berupa jumlah:
>
> - Uluwatu 22 Desember 2026: booking, room nights, revenue, dan kedua kanal sama.
> - Pick Up 17–30 Desember 2026 di empat properti, dibandingkan ulang 2 Januari: 51 dari 56 hari-properti sama. Lima sisanya berubah di VHP sesudah kami tarik, yaitu empat hari dengan pembatalan atau revisi di Uluwatu dan satu di Canggu. Penarikan berikutnya membaca ulang tujuh hari terakhir.
> - Pick Up 25–31 Desember 2025: semua hari sama untuk Uluwatu, dan untuk Collective secara total tanpa pemisahan properti.
> - Kamar in-house 24–30 Desember 2026: sama untuk kedua akun.
> - Kamar out of order Uluwatu: 11 dari 13 malam sama dengan Daily Forecast yang dibaca sehari sebelumnya. Dua malam berselisih satu kamar.
>
> Mohon balas “diterima” bila VHP Direct API boleh dipakai untuk tanggal yang belum tersedia di Supabase, atau tuliskan tanggal dan angka yang perlu diperiksa lagi. Supabase tetap sumber resmi untuk tanggal yang sudah tersedia.

### P. Revenue, untuk Pricing & Yielding

> Kami menyiapkan Pricing & Yielding di GRÜN AI Office mengikuti Pricing Cockpit: on the books, standard pace, gap, dan target untuk 30, 90, dan 120 hari. Mohon putuskan definisi Y1–Y5 di daftar terlampir dan setujui view agregatnya.
>
> Mohon kirim juga target revenue bulanan per properti yang sudah disahkan, beserta metode dan asumsi forecast bila angkanya ingin ditampilkan. Tanpa itu, target dan forecast tidak kami tampilkan.

### P3. Kuota Google Hotels

Satu pencarian memuat semua penjual untuk satu properti dan satu malam. Akun SerpApi sekarang paket Free: 250 pencarian sebulan, tanpa biaya.

| Pilihan | Yang diambil | Pencarian sebulan | Biaya |
| --- | --- | --- | --- |
| 1. Paket Free | Sekitar tiga malam terdekat untuk tiga properti, setiap hari | 250 | Tidak ada |
| 2. Harian tanpa Senin penuh | 30 malam setiap hari. Hari ke-31 sampai 90 tetap kosong | 2.790 pada Januari 2027 | Paket berbayar |
| 3. Jadwal Brief | 30 malam setiap hari, 90 malam setiap Senin | 3.510 pada Januari 2027 | Paket berbayar |

Harga paketnya diperiksa di situs SerpApi sebelum dipilih. Setelah dijawab, catat di Asus lalu pasang jadwalnya:

```bash
python3 scripts/google-hotels-capture.py --izinkan 2027-01-05 "Issue #18" 250
python3 scripts/google-hotels-capture.py --pasang
```

Angka terakhir adalah batas pencarian sebulan, dan tidak pernah dilewati. Batas yang lebih kecil dari jadwal Brief dibagi rata per hari, mulai dari malam terdekat.

### P4. Pengelola booking engine, bersama Revenue

> Kami ingin memastikan tarif situs resmi dan OTA setara, untuk malam yang di Google Hotels tampak lebih murah di OTA. Mohon beri akses baca, atau ekspor terjadwal, untuk tarif publik ketiga properti GRÜN: 1 kamar, 2 dewasa, 1 malam, mulai dari 30 malam ke depan.
>
> Yang diperlukan per tarif: tipe kamar, paket, syarat pembatalan, serta total sesudah pajak, service, dan biaya wajib. Mohon sebutkan juga batas request per hari dan biayanya. Data tamu dan reservasi tidak diperlukan.
>
> Untuk Revenue: mohon kirim nama kamar di Booking.com, Agoda, dan Trip.com untuk setiap tipe kamar resmi. Akses extranet tidak diperlukan.

### P5. Revenue, untuk hotel pembanding

> Laporan hotel pembanding sudah siap dan diuji dengan data contoh: harga kita terhadap median pasar, dan malam yang pasarnya ramai. Mohon kirim empat sampai enam nama hotel sejenis untuk setiap properti, lalu jawab definisi Y11 dan Y12.
>
> Harganya dibaca untuk 30 malam ke depan, jadi jumlah hotel ikut menentukan biaya. Pengambilan baru dimulai setelah kuota P3 disetujui.

### P6. Pengelola OTA, untuk peringkat

Peringkat OTA adalah posisi kita di hasil pencarian setiap OTA. Urutan penjual di Google Hotels bukan peringkat OTA dan tidak dipakai untuk itu.

| Pilihan | Keadaan |
| --- | --- |
| Sumber resmi atau konektor OTA yang mengembalikan urutan pencarian | Belum ada yang terbukti memuat urutan lengkap sampai hasil ke-400 untuk keempat OTA |
| Penyedia data yang berizin, misalnya Apify yang disebut Brief sebagai cadangan | Berbayar per baris. Perlu anggaran, dan pemeriksaan ketentuan setiap OTA |
| Browser sendiri dengan proxy Indonesia, jalur utama di Brief | Biaya Brief USD 15–50 sebulan. Perlu persetujuan tertulis, karena ketentuan OTA umumnya membatasi pembacaan otomatis |
| Pencatatan manual dari browser bersih | Tanpa biaya. 36 pencarian per OTA untuk 12 Jumat di tiga properti |

> Kami ingin memantau posisi ketiga properti di Booking.com, Traveloka, Trip.com, dan Expedia dari pencarian publik tanpa login: destinasi Uluwatu, Canggu, dan Ubud, dua dewasa, dua malam, check-in Jumat, IDR, lokasi Indonesia, dan urutan bawaan OTA-nya.
>
> Mohon pilih metode yang boleh dipakai dan anggarannya. Yang dicatat per pencarian: posisi sampai hasil ke-400, halaman, harga tampil, harga coret, badge, dan status tampil, tersembunyi, atau habis terjual. Mohon jawab juga definisi N1 sampai N4.

### R. Pemilik data tamu, untuk Repeat Guest

> Kami meminta persetujuan untuk satu view agregat tamu berulang GRÜN Uluwatu. Pencocokan memakai email dan telepon di dalam database. Yang keluar hanya jumlah: tamu teridentifikasi, tamu berulang, sebaran kunjungan, sumber reservasi, asal tamu, tren bulanan, dan booking mendatang.
>
> Nama, email, telepon, dan nomor reservasi tidak keluar dari database. Kelompok berisi kurang dari lima tamu tidak ditampilkan. Datanya tidak dikirim ke model AI.
>
> Mohon balas “setuju” atau tuliskan batasannya, beserta jawaban definisi T1–T7.

### S. Marketing, untuk Social Media

> Brief meminta laporan untuk tujuh brand: GRÜN Uluwatu, Canggu, Ubud, Retreat, Bukit Restaurant, Stilt Studios, dan Family Village. Mohon isi akun resmi setiap brand di Instagram, Facebook, TikTok, Pinterest, dan LinkedIn, beserta ID-nya. Tulis “tidak ada” bila brand itu tidak punya akun di platform tersebut.
>
> Mohon sambungkan akun yang ada di Windsor.ai dengan akses baca. Yang sudah tersambung baru LinkedIn GRÜN Resorts dan Stilt Studios. Akun Instagram yang tersambung sekarang bukan milik ketujuh brand, jadi tidak kami pakai.
>
> Untuk mengetahui isi konten yang menang (S3), setiap konten perlu tanda: subjek utama, detik pertama video, teks atau harga di gambar, dan jenis caption. Mohon tentukan apakah Marketing yang mengisinya. Model juga bisa mengisinya, tetapi gambarnya harus dikirim ke penyedia model, jadi perlu persetujuan tertulis.

### E1. Sales/Event

> Dua reservasi Event di GRÜN Uluwatu dibuat pada 30 Desember 2026 untuk kedatangan tahun 2027. Ukurannya jauh di atas booking Event biasa, sehingga Pick Up hari itu tampak sebagai pencilan. Mohon pastikan apakah keduanya sudah pasti, masih tentatif, atau salah input. Angkanya tidak kami ubah.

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
- **Kolom:** platform, akun, tanggal, tayangan, klik, dan belanja rupiah, sesuai [kontrak iklan](ads-daily-v1.schema.json). Bila tersedia: konversi dan nilainya, serta untuk Meta reach, percakapan dimulai, dan tayangan video.
- **Materi iklan:** nama, format, setup, belanja, tayangan, klik link, percakapan dimulai, dan tayangan video per iklan, sesuai [kontrak materi iklan](meta-creative-v1.schema.json). ROAS riil per penawaran memerlukan A1 (WhatsApp) dan teks pembuka WhatsApp yang berbeda untuk setiap campaign.
- **Google Ads (S2):** search term, headline, serta hasil per negara, perangkat, dan jam selama 30 hari, sesuai [kontrak search term](google-ads-terms-v1.schema.json). Search term yang memuat email atau nomor telepon ditolak.
- **Sasaran dari Marketing:** biaya per Purchase, ROAS Google Ads, dan biaya per booking Meta (G14, G15, G18). Selama kosong, usulannya tidak dibuat.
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
- **Sumber yang dapat disetujui sekarang:** `vhp`, `linkedin`, `google-hotels`, `company-drive`, dan `sales-crm`. Nama `website` dan `whatsapp` sudah dikenal tetapi ditolak sampai pemilik datanya menyetujui. Guest Happiness termasuk data Operations. Data tamu menunggu keputusan E di Issue #10.
- **Pemasangan:** nama sumber yang disetujui ditulis di `GRUN_LUNA_APPROVED_SOURCES`, dan API key OpenAI disimpan di berkas yang sama di Asus, `~/.config/grun-ai-office/luna.env` dengan mode `0600`. Berkas ini belum ada.
- **Verifikasi:** sumber yang tidak disetujui tidak pernah masuk ke permintaan model.

### G. VHP Direct API

- **Sudah terbuka di `:43112`:** Pick Up, Channels, Day by day, pembanding, dan jumlah kamar Room Production untuk tanggal yang ditarik, dengan label sumbernya sendiri.
- **Tidak dikirim VHP:** jam booking, tanggal pembatalan, mata uang reservasi, nama OTA, dan identitas properti.
- **Kolom, endpoint, dan perintahnya:** [kontrak VHP Direct API](vhp-api.md). Voucher, transaksi outlet, dan general ledger tidak ada di kode sampai pemilik datanya menyetujui.
- **Verifikasi:** Uluwatu 22 Desember 2026 cocok dengan snapshot Supabase untuk booking, room nights, revenue, dan kanal. Sudah terpenuhi 31 Desember 2026.

### P dan R. Pricing dan Repeat Guest

SQL-nya ada di [rancangan untuk ditinjau](pricing-repeat-guest-access.review.sql). Tabel, kolom, dan tipenya sudah diperiksa dengan `EXPLAIN` pada 31 Desember 2026, tanpa menjalankan kuerinya dan tanpa membaca data tamu. Pada 2 Januari 2027 rancangannya diperbaiki: email dan telepon kini diambil dari `all_reservation_list`, karena kolomnya di `guest_activities` kosong dan hasilnya akan nol. Standard pace-nya juga disesuaikan menjadi per bulan inap, mengikuti Pricing Cockpit; rancangan sebelumnya merata-ratakan seluruh tahun 2025. Versi baru dijalankan di Postgres lokal dengan data buatan, belum terhadap database perusahaan. View Guest Happiness punya [rancangan sendiri](guest-happiness-access.review.sql) dan menunggu Issue #10.

| View | Tabel resmi | Hasil | Bentuk |
| --- | --- | --- | --- |
| `ai_office_pricing_pace_v1` | `all_reservation_list`, `_dlt_loads` | Kamar dan revenue on the books, standard pace, posisi 7 hari lalu, dan tahun lalu untuk 120 malam di tiga properti | [Skema](pricing-yielding-v1.schema.json) |
| `ai_office_repeat_guest_v1` | `guest_activities`, `all_reservation_list` | Satu baris agregat untuk Uluwatu | [Skema](repeat-guest-v1.schema.json) |

**Kriteria verifikasi:**

- Okupansi dan pace beberapa malam dicocokkan dengan Pricing Cockpit pada tanggal data yang sama.
- Jumlah repeat guest dicocokkan dengan pemilik data memakai aturan yang disetujui, bukan dengan snapshot HTML.
- Aplikasi menolak respons yang memuat kolom pribadi atau kelompok berisi 1 sampai 4 tamu.
- Kedua kueri selesai di bawah 8 detik. Bila tidak, administrator memilih materialized view.

### S. Kanal organik dan iklan

Keadaan Windsor.ai pada 31 Desember 2026, diperiksa dua kali dan hanya baca: LinkedIn Organic GRÜN Resorts dan Stilt Studios tersambung. Lima brand Brief lainnya belum punya akun yang tersambung di platform mana pun. Instagram tersambung ke akun yang bukan milik perusahaan dan tidak dipakai. Facebook, Pinterest, TikTok, YouTube, Google Ads, Meta Ads, dan Google Analytics belum dikonfigurasi. Analitik organik dan iklan tetap terpisah walaupun lewat penyedia yang sama.

Kolom yang akan dipakai, menurut daftar kolom resmi Windsor.ai per 2 Januari 2027. Belum satu pun dibaca dari akun nyata.

| Laporan | [Instagram](https://windsor.ai/documentation/fields/instagram/) | [Facebook](https://windsor.ai/data-field/facebook_organic/) | [Pinterest](https://windsor.ai/data-field/pinterest_organic/) | [TikTok](https://windsor.ai/documentation/fields/tiktok-organic/) |
| --- | --- | --- | --- | --- |
| Tayangan | `views`. `impressions` sudah usang | `post_impressions_organic`, per konten | `pin_impression` | `video_views` |
| Reach harian | `reach` | `page_total_media_view_unique`, perkiraan | Tidak tersedia | `unique_video_views` |
| Interaksi | `total_interactions` | `page_post_engagements` | `pin_save`, `pin_click`, `pin_outbound_click`, `pin_total_reactions`, `pin_total_comments` | `likes`, `comments`, `shares` |
| Followers baru | `follower_count_1d`, 30 hari terakhir saja | `page_daily_follows` | Tidak tersedia, hanya jumlah saat ini | `followers_count`, nilai bersih |
| Konten | `media_views`, `media_reach`, `media_engagement` | `post_impressions_organic`, `post_clicks` | Semua kolom `pin_` di atas | `video_views_count`, `video_reach` |

Tiga hal yang perlu diputuskan atau diperiksa sebelum angkanya tampil:

1. **Facebook:** tayangan datang per konten sedangkan interaksi per halaman, jadi engagement rate-nya belum boleh dihitung dari keduanya.
2. **Instagram:** `total_interactions` mencakup interaksi pada konten yang dipromosikan. Sebut begitu, atau pakai jumlah per konten.
3. **Instagram dan TikTok:** riwayat pendek. Followers baru tidak dapat diambil mundur lebih dari yang disediakan platform.

Setiap akun dicocokkan dengan ID dan nama brand pada setiap pembacaan, seperti LinkedIn sekarang. Akun yang tidak ada di daftar itu ditolak.

### Kebutuhan dari keempat berkas acuan

| Acuan | Yang masih kurang | Permintaan |
| --- | --- | --- |
| Sales Production (4) | Jam booking, WhatsApp, Google Analytics, iklan, kapasitas | A1, B, D, E, S2 |
| Pricing Cockpit | Riwayat pace per bulan, revenue per malam inap, kapasitas, target, metode forecast | B, P1, P2 |
| Pick Up (15) | Tanggal selain pilot dari sumber resmi, B2B, on the books | A1, C, G3, P1 |
| Tamu repeater | Persetujuan pencocokan identitas dan view agregat | R1 |

## Setelah akses diberikan

Pembaca live masih dibatasi pada pilot. Yang dikerjakan di Asus, berurutan:

1. Jalankan kriteria verifikasi bagian A dengan sesi baca aplikasi.
2. Buka `ai_office_sales_daily_v3` untuk data live dan sesuaikan pembacanya, karena view ini mengirim `channel_detail`, sedangkan [kontrak yang diuji](sales-production-daily-v3.schema.json) masih memakai `source_of_business`.
3. Sambungkan On the Books, yang pembacanya sudah diuji dengan fixture.
4. Sambungkan `Cockpit` dan `Guests` di `backend/src/modules/` ke view P1 dan R1. Perhitungan dan validasinya sudah diuji dengan fixture sintetis.
5. Tulis pembaca Room Production, WhatsApp, Google Analytics, Google Ads, dan Guest Happiness, masing-masing dengan tes mock.
6. Buka cakupan properti dan tanggal di Koordinator setelah angkanya cocok.
