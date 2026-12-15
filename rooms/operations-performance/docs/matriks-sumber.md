# Matriks kebutuhan dan sumber — Operations Uluwatu

Ruang **Operations & Performance**, pilot **GRÜN Uluwatu**. Disusun dari Goal Lenovo bagian 3–5 dan **struktur** enam file acuan HTML: judul, heading, nama kolom, definisi, dan rumus. Dokumen ini tidak memuat nama tamu, kontak, nomor booking, kandidat, maupun angka operasional nyata. Angka dalam contoh adalah ilustrasi rumus, bukan data.

Status per 14 Des 2026: semua sumber resmi **menunggu persetujuan** (Goal Tahap 4). Uji memakai fixture sintetis di `../fixtures/`. Hasil uji fixture diberi status **lulus fixture**.

> Catatan lokasi: Goal Tahap 2.3 meminta template dan fixture disusun di luar file yang dilacak Git. Atas instruksi pemilik meja (14 Des 2026) dan sesuai `rooms/operations-performance/AGENTS.md`, keduanya disimpan di direktori ruang ini. Syaratnya hanya data sintetis/anonim. Perbedaan ini dicatat dalam laporan Lenovo.

## 1. Acuan yang dipakai dan batas cakupan

| File acuan (judul) | Bagian yang dipakai Lenovo | Di luar cakupan Lenovo |
|---|---|---|
| Guest Happiness Board | 01 Unhappy guests first · 02 Every guest in house · 03 To do today · 04 Busy days · 05 Left today and yesterday, not confirmed happy · 06 Reviews · 07 Against target, per day · 08 Missing · pedoman "every glitch, every time" (log, pemilik senior, perbaikan, check-out), "the score decides", "what happens", "what we give", "rules that make the board honest", "for you to decide" | Peluang upsell per tamu dipakai hanya sebagai saran layanan, tanpa target penjualan |
| Grün Morning Board | Tile milik `ops`: ulasan terburuk dan ulasan per platform, catatan "data gaps and sources", tanggal data, dan pemilik tile. Tanda "dashed = old data" dipakai sebagai aturan data lama | Tile `sales`/`core`: direct sales akhir pekan, WhatsApp nights sold, pace/OTA → **Asus · Sales** |
| Yielding & Sales | Hanya "Rooms per night" (kamar per **tanggal menginap**) sebagai ringkasan yang disetujui untuk kesiapan layanan | "Where our price sits", "Where the month is won or lost", "hold or raise", "Forecast against budget and last year", "What we sold, and for when" → **Asus · Sales/Revenue** |
| Grün · Sales Production | Bila diperlukan: kamar terpesan menurut **malam menginap** sebagai beban mendatang | Produksi menurut tanggal booking, pendapatan, ADR, kanal → **Asus · Sales** |
| Sales priorities · 9 Dec | Hanya kedatangan/kegiatan yang **sudah dikonfirmasi** dan relevan untuk kesiapan layanan (mis. grup, acara) | CRM, penawaran, closing, tanda tangan agen, balasan B2B → **Asus · Sales** |
| Social media candidates | Tidak ada | Penilaian kandidat dan materi rekrutmen → **Asus · Marketing dan HR** |

## 2. Peta sumber yang disebut acuan

| ID sumber (fixture) | Sumber | Disebut di | Isi untuk Operations | Pemilik data (usulan) | Jenis | Status akses |
|---|---|---|---|---|---|---|
| `SRC-GOS-INSIDEN` | Catatan insiden GOS ("glitch log") | Guest Happiness 01/03/05/08 | Insiden per tamu/kamar, waktu catat, solved-by, check-out-by, follow-up-by, tindakan | Operations · FO Manager | Dapat diverifikasi bila akses baca diberikan | Menunggu persetujuan |
| `SRC-PMS` | Ringkasan PMS (mirror) | Guest Happiness header/02/04 | In-house, kedatangan, keberangkatan, kamar per malam, waktu sinkron | Operations · Front Office | Dapat diverifikasi; VHP mengikuti persetujuan terpisah | Menunggu persetujuan |
| `SRC-CHECKOUT-SKOR` | Skor check-out (dicatat pemilik/senior) | Guest Happiness header/02/05 | Skor 0–10 saat check-out, siapa yang mencatat | Operations · senior on shift | Dapat diverifikasi | Menunggu persetujuan |
| `SRC-REVIEW-DB` | Review Database / tabel ulasan GOS | Guest Happiness 06, Morning Board | Ulasan per platform, skor, tanggal sinkron, status dijawab | Operations · Guest Relations | Dapat diverifikasi | Menunggu persetujuan |
| `SRC-REPORT-WB` | Report workbook, riwayat harian | Guest Happiness 07 | Belanja F&B + aktivitas, malam tamu, jumlah makan, tanggal data | Operations · Ops Manager | Dapat diverifikasi | Menunggu persetujuan |
| `SRC-MORNING-REPORT` | Morning Report (angka bulan berjalan) | Guest Happiness 07, Morning Board gaps | Angka bulanan dengan definisi berbeda dari workbook harian | Operations · Ops Manager | Referensi; selisih definisi dicatat terpisah | Menunggu persetujuan |
| `SRC-ROSTER` | Jadwal petugas (tab jadwal) | Guest Happiness 03/04/08 | Nama shift per peran, jumlah server/desk/stylist | Operations · Ops Manager / HR | Dapat diverifikasi; nama petugas tidak dikirim ke model tanpa keputusan | Menunggu persetujuan |
| `SRC-WA-SCAN` | Pindaian WhatsApp tamu yang disetujui | Guest Happiness 01/02/08, Morning Board | Keluhan yang belum masuk GOS, suasana chat | Operations · Guest Relations | Kanal komunikasi; hanya ringkasan anonim | Menunggu persetujuan kanal |
| — | Laporan penjualan, pace, OTA, kompetitor, CRM, kandidat | Morning Board (sales/core), Yielding, Sales Production, Sales priorities, Social media | — | Asus · Sales/Revenue/Marketing/HR | Di luar cakupan | Tidak diminta Lenovo |

## 3. Matriks per blok briefing

Kolom mengikuti Goal Tahap 2.1. Waktu dalam WITA (UTC+8).

| Blok briefing | File acuan & bagian | Sumber resmi yang diusulkan | Pemilik data | Properti | Periode | Kolom / definisi | Waktu pembaruan | Status akses | Hasil yang diharapkan |
|---|---|---|---|---|---|---|---|---|---|
| Ringkasan harian | Guest Happiness header ("as of", waktu sinkron per sumber); Morning Board ringkasan | Semua sumber di §2, yang dibaca saja | Operations · Ops Manager | GRÜN Uluwatu | Tanggal bisnis (hari briefing) | Properti; tanggal bisnis; waktu baca; daftar sumber + waktu terakhir; 3 prioritas teratas | Per sumber; briefing menyebut waktu tiap sumber | Menunggu persetujuan | Properti dan tanggal cocok dengan sumber; sumber yang tidak terkini ditandai "terlambat" beserta tanggal terakhir |
| Guest Happiness & insiden | GH 01 (kolom: Guest·room, What happened, Solved·given, Score·touchpoints, Who takes care, Do now); GH 03; pedoman log/pemilik senior | `SRC-GOS-INSIDEN`, `SRC-CHECKOUT-SKOR`, `SRC-WA-SCAN` | FO Manager / Ops Manager | GRÜN Uluwatu | Kasus terbuka per tanggal bisnis | ID kasus (`GH-UL-…`), ID insiden (`INC-UL-…`), kamar (kode sintetis), dampak/status, skor sistem, skor efektif (cap 6 bila insiden terbuka), pita skor, pemilik senior, tenggat, tindakan tercatat, usulan, keputusan | GOS: waktu catat terakhir | Menunggu persetujuan | Kasus terurut prioritas (lihat `aturan-untuk-konfirmasi.md` §3); pemilik/tenggat kosong → "belum tersedia"; tindakan tercatat ≠ usulan ≠ keputusan |
| Check-out & follow-up | GH 05; pedoman "Owner takes the check-out", "rules that make the board honest" | `SRC-PMS` (keberangkatan), `SRC-CHECKOUT-SKOR`, `SRC-GOS-INSIDEN` | FO Manager | GRÜN Uluwatu | Keberangkatan hari ini dan kemarin, plus kasus lama yang belum tertutup | ID `CO-UL-…`, tanggal keberangkatan, skor check-out, solved-by / check-out-by / follow-up-by, bukti penutupan (sumber + referensi) | PMS sinkron; GOS | Menunggu persetujuan | Status: **belum tercatat** / **masih terbuka** / **selesai**. Selesai hanya bila ketiga nama terisi **dan** ada bukti penutupan dari sistem |
| Kesiapan & hari sibuk | GH 02 (in-house, arrivals), GH 04 Busy days; Yielding "Rooms per night"; Sales Production (malam menginap) | `SRC-PMS`, `SRC-ROSTER`; ringkasan okupansi per tanggal menginap dari Asus bila disetujui | Front Office; Asus untuk ringkasan okupansi | GRÜN Uluwatu | Hari ini + 7 hari | In-house, kedatangan, keberangkatan, kamar per malam menginap; tamu sarapan ÷ server; kamar keluar ÷ agen desk; ambang aman/ketat/titik macet | PMS sinkron; jadwal harus mencakup tanggal | Menunggu persetujuan | Memakai tanggal menginap/kedatangan/keberangkatan, bukan tanggal booking; booking pace tidak diubah menjadi okupansi; jadwal yang tidak mencakup tanggal ditandai |
| Indikator Operations | GH 06 Reviews; GH 07 Against target; Morning Board tile `ops` | `SRC-REVIEW-DB`, `SRC-PMS`, `SRC-REPORT-WB`, `SRC-MORNING-REPORT` (pembanding), `SRC-GOS-INSIDEN` | Guest Relations; Ops Manager | GRÜN Uluwatu | Bulan berjalan dan 7 hari tutup terakhir | **Tingkat ulasan** = ulasan menginap Google + Booking.com ÷ booking unik yang check-out menurut tanggal keberangkatan (%); **belanja per tamu per hari** = (F&B + aktivitas, IDR) ÷ malam tamu; **makan per malam tamu** = jumlah makan ÷ malam tamu; **ulasan rendah** = ≤3★ atau ≤6/10, dijawab/tidak; **insiden tercatat** = entri GOS dalam periode, dengan/tanpa solved-by | Review DB per platform; tanggal data workbook | Menunggu persetujuan | Rumus, pembilang, penyebut, satuan, periode ditampilkan; Morning Report bulanan dan workbook harian **tidak** dicampur (definisi berbeda) |
| Kekosongan data & keputusan | GH 08 Missing; Morning Board "data gaps and sources" | Metadata semua sumber | Ops Manager | GRÜN Uluwatu | Saat briefing | Sumber, terakhir tersedia, status (terkini/terlambat/gagal dibaca/tidak ada laporan/bertentangan), alasan; keputusan yang perlu diambil petugas | Saat briefing | — | Nol terkonfirmasi dibedakan dari "tidak ada laporan"; sumber bertentangan → "perlu verifikasi"; keputusan ditulis sebagai pertanyaan untuk petugas berwenang, bukan tindakan |

## 4. Selisih definisi antar-sumber (dicatat terpisah)

| Indikator | Sumber A | Sumber B | Selisih | Perlakuan di briefing |
|---|---|---|---|---|
| Belanja per tamu per hari | Report workbook, riwayat harian (7 hari tutup) | Morning Report, angka bulan berjalan | Acuan menyatakan keduanya "counts differently" | Tampilkan keduanya dengan periode dan definisi; jangan dirata-rata; tandai "perlu verifikasi definisi" |
| Tingkat ulasan | Google + Booking.com ÷ check-out | Platform lain (Agoda, restoran) | Platform lain tidak masuk pembilang | Sebut platform yang dihitung; sinkron per platform bisa berbeda tanggal |
| Kedatangan/keberangkatan | PMS mirror | Daftar check-out skor / jadwal | Waktu sinkron berbeda | Nilai berbeda → "perlu verifikasi", sebut kedua sumber |
| Jumlah petugas | Jadwal minggu berjalan | Jadwal minggu sebelumnya (hari yang sama) | Acuan memakai minggu lalu bila jadwal tidak mencakup | Tandai "jadwal tidak mencakup tanggal; angka petugas dari minggu sebelumnya" |

## 5. Keputusan yang masih dibutuhkan (Goal Tahap 4)

1. Sumber resmi mana yang disetujui untuk dibaca (GOS, PMS mirror, Review Database, Report workbook, jadwal, pindaian WhatsApp).
2. Kolom yang boleh dikirim ke Luna. Usulan: kode kamar, ID kasus, kategori, skor, peran pemilik. **Bukan** nama tamu, kontak, nomor booking, atau isi chat mentah.
3. Apakah nama petugas boleh tampil atau hanya peran.
4. Konfirmasi aturan di `aturan-untuk-konfirmasi.md`.
