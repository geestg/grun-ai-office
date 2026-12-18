# Goal GRÜN AI Office — Laptop 2 Lenovo

**Ruang kerja** Operations & Performance  
**Cakupan pilot** GRÜN Uluwatu  
**Acuan awal** `geestg/grun-ai-office`, branch `rust-core`, commit `94375e467d9fab814e9b8d638a00f503053dba75`  
**Runtime** WSL Ubuntu, Hermes Webapp, MCP, Rust, dan OpenAI `gpt-6-luna`

## 1. Hasil akhir yang dituju

Pengguna dapat membuka ruang Operations & Performance dan bertanya, “Apa yang perlu ditangani hari ini, siapa penanggung jawabnya, dan indikator mana yang datanya belum diperbarui?” Dashboard menghasilkan **satu briefing Operations Uluwatu** yang memadukan prioritas layanan tamu dan kondisi operasional. Setiap prioritas atau angka dapat dicocokkan dengan sumber, periode, dan waktu pembaruannya. Pemilik proses dapat membedakan tindakan yang telah tercatat, usulan tindak lanjut, dan keputusan yang masih diperlukan.

Pilot selesai ketika alur ini lulus di Lenovo dengan sumber resmi yang disetujui secara baca saja, hasilnya diterima pemilik proses Operations, dan orang lain dapat menjalankannya kembali dari petunjuk serah terima. Uji dengan fixture diberi status **lulus fixture**.

## 2. Posisi awal Lenovo

Berdasarkan laporan setup Lenovo 11 Desember 2026:

- Checkout WSL berada di `~/src/grun-ai-office`. Pada saat laporan dibuat, HEAD dan `origin/rust-core` cocok di `94375e4`. Build, 22 tes Rust, 4 tes Node, dan simulasi jadwal lulus.
- Launcher Lenovo menampilkan Operations sebagai ruang awal pada `http://127.0.0.1:9121` dengan Sales & Marketing di sidebar yang sama. Komposer menampilkan GPT-6 Luna. Konfigurasi dan kredensial Operations sudah dipasang.
- Pesan pertama ke Luna, pemilihan tool dari pertanyaan biasa, perpindahan ruang dan reload, serta uji token silang pada runtime `94375e4` masih tercatat tertunda. Periksa bukti yang lebih baru dan lanjutkan dari uji pertama yang belum selesai.
- Gunakan kembali state privat Lenovo dan key Operations. Sales di Lenovo tampil di dashboard dengan status belum dikonfigurasi selama key Sales memang tidak tersedia. Gunakan Rust sebagai alat baca fixture. Key inferensi langsung Rust baru relevan jika ada tahap yang benar-benar memerlukan inferensi langsung dari Rust.

## 3. Enam file acuan dan pembagian kerja

| File acuan | Kegunaan untuk Lenovo | Pemilik proses |
|---|---|---|
| `Guest Happiness Board(1).html` | Acuan utama untuk prioritas kasus tamu, tugas hari ini, kedatangan dan check-out, follow-up, hari sibuk, ulasan, capaian target, dan kekosongan data. Gunakan bagian pedoman insiden, penanggung jawab, dan penutupan kasus sebagai dasar aturan yang dikonfirmasi pemilik proses. | Lenovo · Operations |
| `Grün Morning Board(1).html` | Ambil bagian Operations mengenai ulasan, pengeluaran per tamu, F&B, aktivitas, dan insiden layanan. Tampilkan tanggal data, pemilik indikator, dan tindakan ketika sumber terlambat. Penjualan, funnel, dan performa kanal dikelola Asus. | Lenovo · Operations dan Asus · Sales |
| `Yielding & Sales(1).html` | Gunakan ringkasan okupansi per **tanggal menginap** atau sinyal hari sibuk yang sudah disetujui untuk menyiapkan layanan. Analisis kompetitor, proyeksi pendapatan, dan keputusan tarif ditangani Asus. Akses VHP mengikuti persetujuan terpisah. | Asus · Sales/Revenue, dengan ringkasan untuk Lenovo |
| `Grün · Sales Production(1).html` | Referensi tambahan bila Operations perlu membaca ringkasan beban mendatang. Gunakan angka kamar yang terpesan menurut malam menginap. Angka produksi menurut tanggal booking, pendapatan, ADR, dan kinerja kanal ditangani Asus. | Asus · Sales, dengan ringkasan untuk Lenovo bila diperlukan |
| `Sales priorities · 9 Dec(1).html` | Rujukan batas cakupan. Prioritas CRM, penawaran, closing, tanda tangan agen, dan balasan B2B tetap pada Asus. Lenovo menerima informasi kedatangan atau kegiatan yang telah dikonfirmasi hanya bila relevan untuk kesiapan layanan. | Asus · Sales |
| `Social media candidates(1).html` | Rujukan batas cakupan. Penilaian kandidat dan materi rekrutmen tetap pada Marketing dan HR. | Asus · Marketing dan HR |

Nama file lokal dapat berbeda pada akhiran `(1)`. Cocokkan judul dan versi. Perlakukan HTML historis sebagai acuan format dan aturan bisnis. Untuk angka atau status terkini, catat dan periksa sumber operasional tersendiri. Data tamu dan kandidat pada lampiran tetap diproses sesuai izin dan kebutuhan. Fixture untuk uji model menggunakan data sintetis atau anonim.

## 4. Isi briefing yang harus dihasilkan

| Bagian | Isi | Bukti yang diperiksa |
|---|---|---|
| Ringkasan harian | Properti, periode atau tanggal bisnis, waktu pembaruan dalam WITA jika diketahui, serta prioritas yang perlu ditangani terlebih dahulu. | Properti dan periode sesuai dengan sumber. Sumber yang belum diperbarui diberi tanda. |
| Guest Happiness dan insiden layanan | Kasus terbuka, dampak atau status yang tercatat, prioritas, pemilik tindakan, tenggat bila tercatat, tindakan yang tercatat, dan tindakan yang perlu diputuskan. | Setiap kasus memakai ID aman untuk uji. Status atau tindakan ditarik dari sumber. Pemilik tindakan dan tenggat yang kosong tetap ditandai belum tersedia. |
| Check-out dan follow-up | Check-out yang memerlukan perhatian dan tamu yang telah berangkat dengan tindak lanjut belum tercatat. | Bedakan status belum tercatat, masih terbuka, dan selesai. Gunakan bukti penutupan dari sistem untuk menandai selesai. |
| Kesiapan dan hari sibuk | Kedatangan, keberangkatan, dan ringkasan hari sibuk dari sumber Operations atau ringkasan okupansi yang sudah disetujui. | Gunakan tanggal menginap atau tanggal kedatangan/keberangkatan sesuai definisi. Jangan mengubah booking pace menjadi okupansi. |
| Indikator Operations | Ulasan dan tingkat ulasan, pengeluaran per tamu, F&B, aktivitas, dan insiden yang tercatat, sejauh cakupan sumber mendukung. | Tampilkan rumus, pembilang, penyebut, satuan, serta periode jika diperlukan. Data hilang atau lama diberi status yang sesuai. |
| Kekosongan data dan keputusan | Sumber yang terlambat, gagal dibaca, atau saling bertentangan. Ringkas keputusan yang perlu diambil petugas. | Sebutkan sumber, kali terakhir tersedia, dan alasan status. Bedakan angka nol yang terkonfirmasi dari kondisi tanpa laporan. |

Pedoman dari Guest Happiness Board menjadi bahan validasi aturan. Periksa pencatatan insiden, pemilik senior, check-out, dan follow-up hingga penutupan. Untuk pilot, tampilan tetap bersifat baca saja. Penugasan resmi, pengiriman pesan ke tamu, kompensasi, pembayaran, dan eskalasi berada pada petugas yang berwenang.

## 5. Tahapan, keluaran, dan syarat lulus

### Tahap 1 — Validasi runtime dan pemisahan ruang

1. Baca `AGENTS.md` dan README. Periksa branch, SHA, dan working tree. Cocokkan commit yang diuji dengan `origin/rust-core` tanpa menimpa pekerjaan lokal. Gunakan launcher Lenovo dan state yang sudah ada.
2. Di chat baru Operations pada port `9121`, kirim “Balas hanya SIAP”. Verifikasi respons, model efektif `gpt-6-luna`, dan durasi.
3. Kirim “Apa prioritas operasional yang tercatat di Morning Board ruang ini? Sebutkan sumbernya dan apakah datanya sintetis.” Buktikan dari jejak yang disanitasi bahwa Luna memilih alat yang tepat, Rust membaca fixture Operations, dan jawaban cocok. Gunakan nama alat hanya untuk diagnosis bila pilihan otomatis gagal.
4. Uji Operations → Sales → Operations, reload, dan buka kembali chat Operations. Judul, komposer, dan riwayat harus mengikuti profil aktif. Ulangi uji izin Rust pada runtime yang sama. Token ruang yang berhak mendapat 200 untuk fixture. Token silang ditolak dengan 401 pada kedua arah.

**Keluaran tahap 1** Catatan SHA, versi Hermes, port, model efektif, prompt, hasil uji, durasi, dan bukti jalur alat serta pemisahan ruang.

### Tahap 2 — Petakan sumber dan susun briefing

1. Buat matriks kebutuhan berdasarkan bagian 3 dan 4. Untuk setiap blok catat **file acuan dan bagiannya, sumber resmi yang diusulkan, pemilik data, properti, periode, kolom atau definisi, waktu pembaruan, status akses**, dan **hasil yang diharapkan**.
2. Petakan sumber yang disebut di referensi, seperti Morning Report, Review Database, catatan insiden GOS, jadwal petugas, ringkasan PMS, dan kanal komunikasi yang disetujui. Bedakan sumber yang bisa diverifikasi, referensi historis, dan sumber yang masih menunggu persetujuan.
3. Susun template briefing dan fixture anonim di luar file yang dilacak Git. Gunakan sumber dan ID fixture yang dapat ditelusuri. Untuk metrik berbasis rumus, gunakan nilai yang dapat dihitung ulang dari fixture. Selisih angka atau definisi antar-sumber dicatat terpisah.

**Keluaran tahap 2** Matriks kebutuhan dan sumber, template briefing, serta fixture anonim dengan hasil yang diharapkan.

### Tahap 3 — Uji briefing dan kondisi gagal

| Skenario | Syarat lulus |
|---|---|
| Data lengkap | Kasus prioritas, status, angka, dan sumber cocok dengan fixture. Tindakan yang disarankan dapat dibedakan dari tindakan yang sudah tercatat. |
| Data kosong | Aplikasi menyebut bagian yang belum tersedia. Angka nol hanya ditampilkan jika dikonfirmasi sumber. |
| Sumber terlambat atau bertentangan | Briefing menyebut tanggal pembaruan dan perbedaan sumber. Nilai lama ditandai historis. Nilai yang bertentangan memerlukan verifikasi. |
| Sumber gagal dibaca | Briefing melaporkan galat atau keterbatasan dengan jelas. Bagian lain yang berhasil dibaca tetap dapat disajikan dengan sumbernya. |
| Insiden terbuka atau follow-up tanpa bukti | Kasus tetap terlihat dengan status sesuai sumber. Penutupan kasus ditautkan ke bukti yang tersedia. |
| Restart dari state yang sama | Dashboard dapat dibuka ulang melalui launcher. Chat dan pengaturan tetap pada profil asal, dan uji fixture dapat diulang. |

**Keluaran tahap 3** Bukti tiap skenario, termasuk bunyi jawaban yang disanitasi dan alasan lulus atau gagal. Jika semua skenario sintetis lulus, catat status **lulus fixture**.

### Tahap 4 — Pilot sumber nyata dan serah terima

1. Minta keputusan yang diperlukan dari Glen dan pemilik proses Operations tentang sumber resmi, cakupan baca, dan kolom yang boleh dikirim ke Luna. Kerjakan matriks, fixture, dan uji lokal selama persetujuan data nyata diproses.
2. Setelah akses diberikan, gunakan satu periode terpilih untuk uji pembacaan sumber resmi secara baca saja. Pertahankan data mentah di lingkungan yang diizinkan dan lepas data identitas dari konteks model sesuai keputusan yang berlaku.
3. Cocokkan satu briefing lengkap dengan pemilik proses Operations. Verifikasi urutan prioritas, penanggung jawab, status, indikator, dan bagian yang belum tersedia. Catat penerimaan atau koreksi beserta buktinya.
4. Serahkan petunjuk menjalankan launcher, lokasi konfigurasi tanpa kredensial, model efektif, SHA, rujukan sumber yang aman dibagikan, hasil uji, dan cara menangani kegagalan yang diketahui.

**Kriteria selesai** Luna dan jalur alat lulus di browser Lenovo, pemisahan ruang lulus, matriks sumber tersedia, skenario fixture lulus, satu briefing resmi yang disetujui cocok dengan sumber, serta pemilik proses menerima hasil dan petunjuk operasi. Jika sumber nyata belum disetujui atau belum tersedia, laporkan **lulus fixture, pilot resmi tertunda** beserta keputusan yang masih diperlukan.

## 6. Aturan eksekusi dan koordinasi

- Lenovo fokus pada Operations & Performance. Asus tetap mengerjakan Sales & Marketing, pengembangan bersama, dan integrasi ke `rust-core`.
- Jalankan pekerjaan yang bisa dilakukan secara lokal tanpa menunggu persetujuan sumber nyata. Validasi lokal menggunakan fixture dan berkas kerja di luar Git, misalnya di bawah `~/grun-ops/`.
- Jika target memerlukan perubahan untuk repo bersama, sampaikan masalah, reproduksi, usulan perubahan, dan bukti uji ke Asus sebelum publikasi. Catat juga penyimpangan launcher, profil, atau toolset yang memengaruhi hasil.
- Gunakan kredensial Operations yang sudah ada melalui konfigurasi privat. Rahasia, token masuk, log mentah, dan data internal tetap di luar Git dan chat. Ambil hanya data yang diperlukan dari sumber yang disetujui. VHP dan penambahan jadwal mengikuti persetujuan yang berlaku.

## 7. Format laporan akhir Lenovo

```text
GRÜN AI Office — Operations & Performance — Lenovo
Branch, SHA aktual, dan versi Hermes:
Model efektif dan alamat dashboard tanpa tiket:
Tahap 1 — Chat, tool call, durasi, dan pemisahan ruang:
Tahap 2 — Matriks acuan, sumber, dan definisi indikator:
Tahap 3 — Hasil uji fixture per skenario:
Tahap 4 — Sumber yang disetujui, briefing yang diuji, dan penerimaan:
Hasil restart dan petunjuk reproduksi:
Perubahan lokal atau usulan perubahan repo untuk Asus:
Status pilot:
Keputusan atau akses yang masih dibutuhkan:
```
