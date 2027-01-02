# Kontrak VHP Direct API

Status 31 Desember 2026: kedua akun aktif dan pilot baca-saja selesai. Pick Up dan kamar in-house cocok dengan Supabase. **Supabase tetap sumber resmi** sampai pemilik data menerima rekonsiliasinya, dan penarikan terjadwal belum aktif.

Sumbernya dokumen VHP Integration API V1.0.1 (17 April 2026) serta koleksi API GRÜN Uluwatu dan GRÜN Collective. Kedua koleksi punya struktur endpoint yang sama. Berkas HTML-nya memuat konfigurasi autentikasi, jadi diperlakukan sebagai rahasia dan tidak disalin ke repo.

## Akun

| Akun | Server | Status koneksi | Cakupan properti |
| --- | --- | --- | --- |
| Uluwatu | Server sendiri, sertifikat TLS sah | Aktif | GRÜN Uluwatu |
| Collective | Server lain, sertifikat TLS sah | Aktif | GRÜN Canggu, GRÜN Ubud, dan Villa Canggu |

Respons tidak memuat kolom identitas properti. Baris Collective dipisah menurut tipe kamar, karena daftar tipenya tidak beririsan di Supabase sejak Januari 2025:

| Properti | Tipe kamar |
| --- | --- |
| GRÜN Canggu | `THA`, `THB`, `THC`, `THCP`, `THF`, `THSP`, `HFS`, `HFSB`, `TS`, `TSS`, `SNP`, `CLV`, `FVC` |
| GRÜN Ubud | `THE`, `SE`, `SSE` |
| Villa Canggu | `VBK`, `VBTR` |

`inhouseGuestList` menambahkan satu huruf jenis tempat tidur di belakang kode itu. Bila satu tarikan memuat tipe yang belum dikenal, angkanya tidak dipisah dan tidak ditampilkan per properti. `historyOOO` memakai nama panjang tipe kamar, jadi untuk Collective belum dapat dipisah.

Isinya sama dengan data produksi di Supabase, jadi kedua server bukan staging kosong. Penyedia VHP belum menyatakannya secara tertulis.

## Endpoint

Semua memakai `POST` dengan badan `{"request": {...}}` dan tanggal `MM/DD/YYYY`. Tanggal di respons `YYYY-MM-DD`.

| Endpoint | Dipakai untuk | Status di aplikasi |
| --- | --- | --- |
| `authentication` | Sesi | Aktif |
| `fo/report/oth/rsvList` | Pick Up, Channels, Day by Day, dan On the Books, tergantung dasar filternya | Terhubung |
| `fo/report/oth/inhouseGuestList` | Room Production, kamar in-house | Jumlah kamar terhubung. `lodging` menunggu V11 |
| `fo/report/oth/historyOOO` | Kamar tidak beroperasi. Path koleksi yang benar; pembungkusnya `outputList` | Penarikan saja, belum ditampilkan |
| `fo/report/oth/foJournal` | Belum ada metrik yang memakainya. Memuat transaksi semua outlet | Pilot kolom saja, tidak disimpan |
| `rsvListVoucher`, `outletBillTransaction`, `generalLedger` | Menunggu izin pemilik data | Tidak ada di kode |

- **Sesi:** respons berisi `messageResult`, `sessionExpiredAt`, dan `sessionToken`. Waktunya datang sebagai `dd-mm-yyyyThh:mm:ssZ`, bukan bentuk di dokumen, dan karena itu `--cek` pertama tidak dapat membacanya. Umur sesi tidak diasumsikan: sesi dipakai sampai server menjawab 401 atau waktu itu lewat, lalu login diulang sekali. Zona waktunya belum terbukti, jadi dibaca sebagai batas paling akhir.
- **Batas request:** dokumen menulis “no limit” hanya pada bagian autentikasi. Untuk endpoint laporan tidak ada keterangan. Panduan ETL internal menyebut request berbayar. Sampai ada jawaban, aplikasi membatasi diri 24 request per akun per hari, termasuk login dan percobaan ulang.
- **Pagination dan incremental:** tidak ada di dokumen. Penarikan memakai rentang paling panjang 7 hari yang diulang.

## Kecocokan dengan kebutuhan menurut dokumen

| Kebutuhan | Kolom di dokumen | Yang tidak ada di dokumen |
| --- | --- | --- |
| Pick Up dan Channels | `creation-date`, `nights`, `room-qty`, `reservation-status`, `complimentary`, `total-revenue`, `source-of-business`, `room-type` | Mata uang, dasar pajak dan service, identitas properti |
| Pembatalan | Status 9, `modified-date` | Tanggal pembatalan |
| Today, hour by hour | – | Jam pembuatan reservasi |
| On the Books | Kedatangan, keberangkatan, status | Jaminan bahwa filternya menjangkau semua reservasi yang menginap |
| Room Production | `inhouse-date`, `room-number`, `lodging`, `compliment` | Mata uang, arti `lodging` terhadap pajak |
| Kamar tidak beroperasi | `roomno`, `from-date`, `to-date`, `ind`, `rec-type` | Arti kode `ind`, dan apakah tanggal akhir ikut dihitung |

## Kolom yang benar-benar datang

Dibaca 31 Desember 2026. Nama tamu, kontak, dan nomor kamar ikut datang, tetapi tidak disimpan dan tidak dicetak.

| Yang dicari | Hasil |
| --- | --- |
| Tanggal booking | `creation-date`, tanpa jam. Ini dasar filter `rsvList` |
| Jam booking | Tidak ada. `Times` di `foJournal` adalah jam transaksi, dan `checkin-time` hanya ada di in-house |
| Tanggal pembatalan | Tidak ada. Status 9 dan `modified-date` tersedia, juga tanpa jam |
| Kanal | `source-of-business`: kelompok kasar seperti OTA, RSV by Whatsapp, Hotel Website, dan Event. Nama OTA tidak datang |
| Room nights | `nights` dan `room-qty` |
| Revenue | `total-revenue`, `expected-revenue`, dan `room-rate`. Mata uang tidak disebut |
| Status | `reservation-status` berupa kode |
| Tanggal inap | `arrival-date`, `departure-date`; per malam lewat `inhouseGuestList` |
| Revenue per malam | `lodging`, nett. Pada satu malam Collective nilainya persis `room_rate` Supabase dibagi 1,21. Uluwatu lebih rendah lagi dan penyebabnya belum terbukti |
| Kamar tidak beroperasi | `from-date`, `to-date`, `reason`, `rec-type`. Hanya baris `ACTIVE` yang dihitung; `HISTORY` sudah selesai. Arti `ind` belum diketahui |
| `foJournal` | Transaksi semua outlet dengan pajak dan service terpisah serta `Currency`. Tidak dipakai dan tidak disimpan |

Kosong di semua baris yang dibaca: `rate-plan-code`, `special-request`, dan `vip-status`.

## Hasil rekonsiliasi

| Yang dibandingkan dengan Supabase | Hasil |
| --- | --- |
| Uluwatu 22 Desember 2026, tanggal pilot | Booking, room nights, revenue, dan kedua kanal sama. Nama kanal hanya beda huruf besar-kecil |
| Pick Up 17–30 Desember 2026, empat properti | Dibandingkan ulang 2 Januari 2027: 51 dari 56 hari-properti sama persis. Lima beda (Uluwatu 23, 25, 26, dan 29 Desember, Canggu 18 Desember): reservasinya berubah di VHP sesudah ditarik. Pada perbandingan pertama, 31 Desember, 55 dari 56 sama |
| Pick Up 25–31 Desember 2025 | Uluwatu 7 dari 7 hari sama. Collective 7 dari 7 hari sama secara total |
| Kamar in-house 24–30 Desember 2026 | Sama untuk kedua akun. Pada 30 Desember, lima kamar Canggu masih `GUARANTEED` di Supabase karena dimuat sebelum tamunya check-in |
| Kamar tidak beroperasi Uluwatu, 13 malam | 11 malam sama dengan forecast manual, dua berselisih satu kamar. Forecast itu dibaca sehari sebelumnya |

## Perbedaan definisi dan cakupan

Angka yang sama belum berarti sumbernya dapat saling menggantikan. Yang perlu diputuskan pemilik data ditandai **G3**.

| Hal | Supabase | VHP Direct API | Keadaan |
| --- | --- | --- | --- |
| Dasar tanggal Pick Up | Tanggal booking | `creation-date` | Setara. Selisihnya hanya dari reservasi yang berubah di antara dua waktu baca |
| Booking batal dan complimentary | Tidak dihitung | Tidak dihitung, dari kode status | Setara pada tanggal yang dicocokkan |
| Waktu baca | Pemuatan 07.57, 12.57, dan 18.57 WITA | Saat ditarik | **Berbeda.** Booking yang berubah di antaranya memberi angka berbeda. Waktunya selalu ditulis |
| Booking yang kemudian dibatalkan | Hilang pada pemuatan berikutnya | Hilang pada tarikan berikutnya | Setara, tetapi angka tanggal lama dapat berubah di keduanya |
| Kanal | Kelompok sumber, huruf besar. Nama OTA ada di tabel mentah yang belum diizinkan | Kelompok sumber saja | **Cakupan berbeda.** Rincian per OTA hanya mungkin dari Supabase (A2) |
| Revenue booked | Rupiah | Mata uang tidak disebut | Nilainya sama. Mata uangnya perlu dipastikan (**G3**) |
| Revenue per malam inap | Termasuk pajak dan service | `lodging`, nett | **Definisi berbeda**, jadi tidak ditampilkan (V11) |
| Jam booking | Tidak ada | Tidak ada | Tidak tersedia di keduanya (E) |
| Properti | Empat properti terpisah | Canggu dan Ubud dalam satu akun, dipisah dari isi barisnya | Setara untuk Pick Up. Kamar out of order Canggu dan Ubud belum dapat dipisah |
| Tanggal yang dapat dibaca | Uluwatu 22 Desember 2026 | 17–31 Desember 2026 dan 25–31 Desember 2025 | **Cakupan berbeda** |

Karena itu satu laporan hanya memakai satu sumber, dan namanya selalu ditulis. Perbandingan keduanya tidak menjadikan VHP Direct API sumber resmi; itu menunggu penerimaan G3.

## Yang memakai hasilnya

Server aplikasi hanya membaca agregat yang sudah ditarik. Ia tidak menerima kredensial VHP dan tidak pernah memanggil VHP. Fitur ini hanya aktif bila `GRUN_VHP_DATA_DIR` diisi, saat ini di `:43112` saja.

- **Sumber:** tanggal yang diizinkan di Supabase tetap memakai Supabase. Tanggal lain memakai VHP dengan nama sumbernya sendiri. Satu laporan memakai satu sumber, dan kegagalan Supabase tidak ditutup dengan VHP.
- **Revenue & Yield, Koordinator, dan Reporting Desk:** Pick Up, Channels, Property × Channel, Day by day, pembanding, dan jumlah kamar Room Production.
- **Morning Board:** satu temuan tambahan di `:43112`. Isi briefing resmi dan jadwalnya tidak berubah.
- **Pricing & Yielding:** booking baru 1, 7, dan 14 hari terakhir menurut bulan inapnya. Hanya dari simpanan yang ditarik mulai 2 Januari 2027, karena simpanan sebelumnya belum memuat bulan inap.
- **Notifikasi:** muncul bila angka satu tanggal berubah di antara dua tarikan. Tarikan pertama bukan perubahan.
- **Tetap belum tersedia:** Hour by hour (tidak ada jam booking), On the Books (`rsvList` hanya menyaring tanggal pembuatan, jadi seluruh riwayat perlu ditarik), persentase okupansi, dan target (kapasitas belum disahkan).

## Aturan pengolahan

- Definisi Pick Up dan On the Books sama dengan [rancangan view](sales-production-access.review.sql), supaya hasilnya dapat dibandingkan. Perubahannya menunggu [definisi metrik](metric-definitions.md).
- **Dasar filter `rsvList` tidak ditebak.** Pilot menghitung berapa baris yang cocok dengan tanggal pembuatan, kedatangan, dan inap. Hanya bila tepat satu tafsiran cocok untuk semua baris, angkanya disimpan.
- Baris dengan nomor reservasi dan nomor baris yang sama dihitung sekali. Bila isinya berbeda, seluruh tarikan ditolak.
- Angka atau tanggal yang tidak terbaca menggagalkan tarikan. Nilainya tidak diganti nol.
- Yang disimpan hanya agregat harian per akun, endpoint, dan tanggal. Nama, kontak, nomor reservasi, dan nomor kamar tidak disimpan dan tidak dicetak.
- Versi naik hanya bila angkanya berubah. Kegagalan, simpanan rusak, dan respons kosong untuk tanggal yang sebelumnya berisi tidak mengganti angka terakhir.
- Hasil VHP dan Supabase dibandingkan, tidak dijumlahkan. Sumber resmi tetap Supabase sampai pemilik data menerima rekonsiliasinya.

## Menjalankan pilot

Semua perintah dijalankan di Asus. Password tidak tampil di layar dan tidak masuk riwayat shell.

```bash
python3 scripts/vhp.py --isi                                   # username dan password kedua akun
python3 scripts/vhp.py --cek uluwatu                           # satu login
python3 scripts/vhp.py --pilot uluwatu rsvList 2026-12-22      # satu request, satu tanggal
python3 scripts/vhp.py --rekonsiliasi 2026-12-22               # tanpa request
python3 scripts/vhp.py --status
```

Ulangi `--cek` dan `--pilot` untuk `collective`, lalu `inhouseGuestList`, `historyOOO`, dan `foJournal`. Keluaran pilot menyebut kolom yang datang, jumlah terisi, rentang tanggal, dan nilai kategori yang muncul sedikitnya dua kali.

`--sinkron` hanya menarik endpoint yang sudah lolos pilot.

## Scheduler

`python3 scripts/vhp.py --pasang` memasang `grun-vhp-pull` dari HEAD, setiap hari pukul 06:20 WITA. Tanpa izin yang tercatat, putarannya hanya menulis rencana: tidak ada login dan tidak ada request.

| Langkah | Syarat | Yang ditarik |
| --- | --- | --- |
| Rencana | Keadaan awal, atau setelah `--cabut` | Tidak ada. `rencana.json` memuat tanggal yang akan ditarik, perkiraan request, pemakaian hari dan bulan ini, serta umur setiap simpanan |
| Tahap 1 | G2 dan G3 tercatat | `rsvList` Uluwatu |
| Tahap 2 | `--tahap 2` | Ditambah `rsvList` Collective |
| Tahap 3 | `--tahap 3` | Ditambah `inhouseGuestList` dan `historyOOO` |

`--izinkan` mencatat tanggal dan rujukan persetujuannya, misalnya tautan balasan di Issue #18. Berkas izin yang rusak menghentikan putaran, bukan membukanya.

- **Jendela tetap:** `rsvList` selalu membaca ulang tujuh tanggal booking terakhir, yaitu sebanyak yang muat dalam satu request. Booking yang diubah atau dibatalkan dalam sepekan dengan begitu ikut terbaca.
- **Susulan:** di luar jendela itu hanya tanggal yang belum tersimpan atau belum lengkap, paling jauh 14 hari, dalam rentang sampai tujuh hari per request. Riwayat yang sudah lengkap tidak ditarik ulang.
- **Yang belum tertangkap:** perubahan lebih dari sepekan setelah booking dibuat. Pada rekonsiliasi 2 Januari 2027, lima dari 56 hari-properti berubah di VHP sesudah ditarik, dan sebagian berumur lebih dari sepekan. Membaca ulang empat pekan sekali sepekan menambah tiga request per akun, jadi diputuskan bersama G2.
- **Batas:** nilai G2, dan tidak pernah lebih dari 24 request per akun per hari. Sesudah batas, putaran berhenti dan angka terakhir tetap dipakai.
- **Gangguan:** batas waktu per request, jeda yang berlipat, dan penghormatan `Retry-After`. Login yang ditolak tidak diulang.
- **Rekonsiliasi:** setelah putaran aktif, tanggal yang juga ada di Supabase dibandingkan. Hasilnya dicatat, tidak dijumlahkan.
- **Jejak:** `audit.jsonl` memuat satu baris per request: waktu, akun, endpoint, rentang, percobaan, lama, dan hasil. Tanpa kredensial, angka, atau data tamu.

| Berkas di Asus | Isi |
| --- | --- |
| `~/.config/grun-ai-office/vhp.env` (`0600`) | Base URL, username, password. [Contohnya](../scripts/vhp.env.example) tanpa rahasia |
| `~/.config/grun-ai-office/vhp-session-*.json` (`0600`) | Sesi per akun |
| `~/.local/state/grun-ai-office/vhp/` (`0700`) | Agregat, hasil pilot tanpa nilai, dan jumlah request |
