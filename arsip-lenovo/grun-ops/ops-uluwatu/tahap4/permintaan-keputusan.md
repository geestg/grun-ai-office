# Permintaan keputusan Tahap 4 — Operations & Performance, GRÜN Uluwatu

Untuk: pemilik proses Operations (Ops Manager / GM GRÜN Uluwatu)
Dari: Lenovo (ruang Operations & Performance)
Tanggal: 15 Des 2026
Status sekarang: **lulus fixture, pilot resmi tertunda**. Belum ada data nyata yang dibaca. Semua uji Tahap 3 memakai data sintetis.

Dokumen ini berisi semua keputusan yang dibutuhkan sebelum Luna boleh membaca satu periode data resmi secara baca saja. Mohon isi kolom **Keputusan** (setuju / ubah / tolak, dan catatan). Rujukan lengkap: `rooms/operations-performance/docs/aturan-untuk-konfirmasi.md` dan `docs/matriks-sumber.md`.

---

## 1. Konfirmasi aturan bisnis [USULAN]

Aturan ini sekarang dihitung kode (`fixtures/derive.mjs`) dan ditandai di setiap briefing sebagai "masih usulan". Setelah dikonfirmasi, tanda itu bisa dihapus.

| No | Aturan (ringkas) | Usulan sekarang | Keputusan |
|---|---|---|---|
| 1.1 | Pencatatan insiden | Setiap insiden dicatat di GOS dengan waktu, kamar, dan tindakan; insiden yang hanya ada di WhatsApp ditandai "tidak ada di GOS" | |
| 1.3 | Dua insiden atau lebih pada satu tamu | Pita otomatis "unhappy" | |
| 2.1 | Pemilik senior | Wajib ada dalam 30 menit setelah insiden pertama dicatat; jika tidak, "pemilik senior terlambat" | |
| 3.1–3.3 | Urutan prioritas | In-house + unhappy → sudah berangkat + bukan happy → in-house + not sure → lainnya; lalu skor terendah, berangkat hari ini, jumlah insiden terbuka | |
| 3.2 | Kasus yang sudah selesai | Tidak masuk prioritas | |
| 4.2 | Pemain bukan wasit | Skor yang dicatat oleh staf yang juga menangani kasus tidak dihitung | |
| 5.1 / 5.2 / 5.5 | Eskalasi | not sure → naik satu level, follow-up 24 jam; unhappy → Ops Manager atau GM langsung, sebelum berangkat atau dalam 24 jam; kesehatan-makanan → pemilik + restaurant lead, kasus kedua dalam 48 jam ke GM | |
| 6.1 | Penutupan kasus | "Selesai" hanya bila solved-by, check-out-by, follow-up-by, dan bukti penutupan di sistem lengkap | |
| 7.1 | Pita skor | ≤6 unhappy, 7–8 not sure, 9–10 happy; tanpa skor = not sure | |
| 7.2 | Cap | Ada insiden terbuka → skor efektif maksimal 6 | |
| 7.3 | Keluhan WhatsApp | Mengurangi skor 1 poin (sekali, berapa pun jumlah keluhan) | |
| 7.4 / 7.5 | Skor dasar | Skor check-out yang dilaporkan, bila tidak ada pakai skor sistem | |
| 8 | Pemberian (giveaway) | Hanya ditampilkan sebagai [Usulan]; Luna tidak memutuskan | |
| 9 | Ambang hari sibuk | Sarapan per server: ketat ≥8, titik macet ≥10. Kamar keluar per agen: ketat ≥2, titik macet ≥3,5. Kamar dibersihkan per stylist: ketat ≥4, titik macet ≥5 | |
| 10.1 | Pemilik senior per shift dan properti | Belum ada | |
| 10.2 | Batas pemberian per tingkat | Belum ada | |
| 10.3 | Kapan kasus sampai ke pimpinan | Belum ada | |
| 10.4 | Siapa yang menanyakan skor saat check-out | Belum ada | |

Pertanyaan tambahan dari hasil uji:

| No | Pertanyaan | Keputusan |
|---|---|---|
| A | Siapa yang memutuskan **tingkat pemberian** per kasus (peran)? Sekarang Luna selalu menulis "peran belum tersedia". | |
| B | "Keputusan diperlukan: tingkat pemberian" ditulis untuk **setiap** kasus terbuka, atau hanya pita not sure/unhappy yang punya insiden? | |
| C | Sumber resmi yang mengonfirmasi **"0 kasus terbuka"** (misalnya catatan insiden GOS). Label sekarang: "0 kasus terbuka (terkonfirmasi)". Jika sumbernya tidak ada laporan atau gagal dibaca, statusnya yang ditulis, bukan 0. | |
| D | Bila jadwal petugas tidak mencakup tanggal, apakah jumlah petugas boleh diambil dari minggu sebelumnya (ditandai "perkiraan")? | |

## 2. Sumber resmi per blok briefing

| Blok briefing | Sumber yang diusulkan | Pemilik data (usulan) | Keputusan: sumber resmi + pemilik |
|---|---|---|---|
| 1. Ringkasan harian | Metadata semua sumber di bawah (waktu sinkron, status) | Ops Manager | |
| 2. Guest Happiness & insiden | Catatan insiden GOS; skor check-out; pindaian WhatsApp yang disetujui (ringkasan anonim) | FO Manager; Guest Relations | |
| 3. Check-out & follow-up | PMS (keberangkatan); skor check-out; catatan insiden GOS | FO Manager | |
| 4. Kesiapan & hari sibuk | PMS (in-house, kedatangan, keberangkatan, kamar per malam menginap); jadwal petugas (jumlah per peran) | Front Office; Ops Manager / HR | |
| 5. Indikator Operations | Review Database / tabel ulasan GOS; PMS; Report workbook riwayat harian; Morning Report (pembanding); catatan insiden GOS | Guest Relations; Ops Manager | |
| 6. Kekosongan data & keputusan | Metadata semua sumber | Ops Manager | |

VHP mengikuti persetujuan terpisah. Data penjualan, pace, OTA, CRM, dan kandidat **tidak** diminta (milik Sales/Asus).

## 3. Periode uji

| Pertanyaan | Usulan | Keputusan |
|---|---|---|
| Tanggal bisnis briefing yang diuji | Satu hari kerja biasa yang sudah lewat, bukan hari ini | |
| Periode indikator | 7 hari tutup sebelum tanggal bisnis (tingkat ulasan: awal bulan sampai kemarin) | |
| Jumlah briefing yang dicocokkan | 1 briefing lengkap, dicocokkan bersama pemilik proses | |
| Siapa yang mencocokkan dan kapan | | |

## 4. Kolom yang boleh dikirim ke Luna

Luna hanya menerima ringkasan baca-saja yang sudah disaring. Usulan per sumber:

| Sumber | Kolom yang diusulkan boleh dikirim | Keputusan |
|---|---|---|
| Catatan insiden GOS | ID kasus/insiden (bukan nomor booking), kode kamar, kategori, waktu catat, tindakan, status terbuka/tutup, peran (bukan nama) untuk solved-by / check-out-by / follow-up-by, ref bukti penutupan | |
| Skor check-out | ID check-out, ID kasus, tanggal berangkat, skor 0–10, peran pencatat | |
| PMS | Jumlah in-house, kedatangan, keberangkatan per tanggal; kamar per malam menginap; waktu sinkron | |
| Review Database | Jumlah ulasan per platform dan periode, jumlah ulasan rendah, jumlah belum dijawab, tanggal sinkron | |
| Report workbook / Morning Report | Total belanja F&B + aktivitas, malam tamu, jumlah makan, periode, definisi | |
| Jadwal petugas | Jumlah server, desk agent, dan stylist per tanggal; tanggal cakupan | |
| Pindaian WhatsApp | Ringkasan anonim keluhan (kategori, kamar, waktu), tanpa isi chat | |

## 5. Kolom yang disamarkan atau tidak dikirim

| Data | Usulan perlakuan | Keputusan |
|---|---|---|
| Nama tamu | Tidak dikirim; diganti ID kasus | |
| Nomor booking / reservasi | Tidak dikirim | |
| Kontak tamu (telepon, email, WhatsApp) | Tidak dikirim | |
| Isi chat WhatsApp | Tidak dikirim; hanya ringkasan anonim | |
| Nama petugas (jadwal, solved-by, dsb.) | Diganti peran (FO Manager, Ops Manager, dsb.) | |
| Isi ulasan bebas | Tidak dikirim; hanya skor, platform, tanggal, status dijawab | |
| Nominal pemberian per tamu | Tidak dikirim, kecuali diputuskan lain | |

## 6. Lokasi data mentah

| Pertanyaan | Usulan | Keputusan |
|---|---|---|
| Di mana data mentah disimpan saat uji | Tetap di sumbernya; salinan sementara (bila perlu) hanya di home privat Operations di Lenovo, di luar Git, dihapus setelah uji | |
| Siapa yang boleh membaca data mentah | Pemilik proses dan operator Lenovo | |
| Cara akses | Baca saja, lewat akun/kredensial Operations; tanpa penulisan balik, tanpa jadwal otomatis | |
| Retensi hasil uji | Briefing hasil uji (tanpa data identitas) disimpan sebagai bukti; data mentah dihapus | |

## 7. Format persetujuan tertulis per sumber

Satu persetujuan untuk setiap sumber, misalnya lewat email atau pesan tertulis dari pemilik data:

```text
Persetujuan baca data — Operations & Performance, GRÜN Uluwatu
Sumber: <nama sumber, mis. Catatan insiden GOS>
Pemilik data: <nama + peran>
Cakupan: baca saja; periode <tanggal mulai> s.d. <tanggal akhir>; properti GRÜN Uluwatu
Kolom yang boleh dikirim ke Luna: <daftar, atau "sesuai §4 dokumen permintaan keputusan">
Kolom yang disamarkan / tidak dikirim: <daftar, atau "sesuai §5">
Lokasi data mentah: <sesuai §6 atau lainnya>
Berlaku sampai: <tanggal>
Tanggal dan tanda tangan / konfirmasi tertulis: <...>
```

## 8. Setelah keputusan diterima

1. Lenovo menyesuaikan derive.mjs (aturan yang dikonfirmasi), matriks sumber, dan penyaringan kolom, lalu menguji ulang semua skenario fixture.
2. Satu periode resmi dibaca baca-saja, dan satu briefing lengkap disusun.
3. Briefing dicocokkan bersama pemilik proses: urutan prioritas, penanggung jawab, status, indikator, dan bagian yang belum tersedia. Penerimaan atau koreksi dicatat beserta buktinya.
