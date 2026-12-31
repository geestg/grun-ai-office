# Kontrak VHP Direct API

Status 31 Desember 2026: konektor selesai dan diuji dengan server tiruan. **Belum ada request ke server VHP**, karena username dan password belum diisi di Asus. Semua kolom di bawah berasal dari dokumen, bukan dari respons nyata, kecuali ditulis lain.

Sumbernya dokumen VHP Integration API V1.0.1 (17 April 2026) serta koleksi API GRÜN Uluwatu dan GRÜN Collective. Kedua koleksi punya struktur endpoint yang sama. Berkas HTML-nya memuat konfigurasi autentikasi, jadi diperlakukan sebagai rahasia dan tidak disalin ke repo.

## Akun

| Akun | Server | Status koneksi | Cakupan properti |
| --- | --- | --- | --- |
| Uluwatu | Server sendiri, sertifikat TLS sah | Belum diuji: kredensial kosong | Belum terbukti |
| Collective | Server lain, sertifikat TLS sah | Belum diuji: kredensial kosong | Belum terbukti. Canggu dan Ubud tidak diasumsikan |

Dokumen tidak menyebut kolom identitas properti di endpoint mana pun. Bila respons Collective juga tidak memuatnya, tipe kamar menjadi petunjuk dan pemetaannya perlu dikonfirmasi manager. Dokumen juga tidak menyebut apakah kedua server berisi data produksi atau staging.

## Endpoint

Semua memakai `POST` dengan badan `{"request": {...}}` dan tanggal `MM/DD/YYYY`. Tanggal di respons `YYYY-MM-DD`.

| Endpoint | Dipakai untuk | Status di aplikasi |
| --- | --- | --- |
| `authentication` | Sesi | Aktif |
| `fo/report/oth/rsvList` | Pick Up, Channels, Day by Day, dan On the Books, tergantung dasar filternya | Pilot dan penarikan |
| `fo/report/oth/inhouseGuestList` | Room Production, kamar in-house | Pilot dan penarikan |
| `fo/report/oth/historyOOO` | Kamar tidak beroperasi. PDF menulis path dan nama parameter lain, jadi path koleksi yang dicoba | Pilot dan penarikan |
| `fo/report/oth/foJournal` | Belum ada metrik yang memakainya. Memuat transaksi semua outlet | Pilot kolom saja, tidak disimpan |
| `rsvListVoucher`, `outletBillTransaction`, `generalLedger` | Menunggu izin pemilik data | Tidak ada di kode |

- **Sesi:** berlaku 24 jam menurut dokumen. Aplikasi memakai `sessionExpiredAt` dari respons. Zona waktunya tidak ditulis, jadi dibaca sebagai UTC+9 supaya sesi diperbarui lebih awal dan tidak pernah terlambat. Waktu yang tidak terbaca membuat sesi tidak disimpan.
- **Batas request:** dokumen menulis “no limit” hanya pada bagian autentikasi. Untuk endpoint laporan tidak ada keterangan. Panduan ETL internal menyebut request berbayar. Sampai ada jawaban, aplikasi membatasi diri 24 request per akun per hari, termasuk login dan percobaan ulang.
- **Pagination dan incremental:** tidak ada di dokumen. Penarikan memakai rentang paling panjang 7 hari yang diulang.

## Kecocokan dengan kebutuhan

| Kebutuhan | Kolom di dokumen | Yang tidak ada di dokumen |
| --- | --- | --- |
| Pick Up dan Channels | `creation-date`, `nights`, `room-qty`, `reservation-status`, `complimentary`, `total-revenue`, `source-of-business`, `room-type` | Mata uang, dasar pajak dan service, identitas properti |
| Pembatalan | Status 9, `modified-date` | Tanggal pembatalan |
| Today, hour by hour | – | Jam pembuatan reservasi |
| On the Books | Kedatangan, keberangkatan, status | Jaminan bahwa filternya menjangkau semua reservasi yang menginap |
| Room Production | `inhouse-date`, `room-number`, `lodging`, `compliment` | Mata uang, arti `lodging` terhadap pajak |
| Kamar tidak beroperasi | `roomno`, `from-date`, `to-date`, `ind`, `rec-type` | Arti kode `ind`, dan apakah tanggal akhir ikut dihitung |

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

`--sinkron` hanya menarik endpoint yang sudah lolos pilot. `--pasang` menyiapkan unit `grun-vhp-pull` sekali sehari pukul 06:20 WITA tanpa mengaktifkannya. Aktifkan setelah tarif, batas request, dan hasil pilot disetujui.

| Berkas di Asus | Isi |
| --- | --- |
| `~/.config/grun-ai-office/vhp.env` (`0600`) | Base URL, username, password. [Contohnya](../scripts/vhp.env.example) tanpa rahasia |
| `~/.config/grun-ai-office/vhp-session-*.json` (`0600`) | Sesi per akun |
| `~/.local/state/grun-ai-office/vhp/` (`0700`) | Agregat, hasil pilot tanpa nilai, dan jumlah request |
