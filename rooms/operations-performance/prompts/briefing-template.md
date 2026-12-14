# Template briefing Operations Uluwatu

Ruang **Operations & Performance**, pilot **GRÜN Uluwatu**. Template ini mengikuti Goal bagian 4. Aturan kasus, skor, dan penutupan ada di `../docs/aturan-untuk-konfirmasi.md`. Peta sumber ada di `../docs/matriks-sumber.md`. Fixture uji dan hasil yang diharapkan ada di `../fixtures/`.

## A. Prompt ruang Operations (usulan pengganti `soul`)

Usulan ini menyasar dua temuan:
- **T1**: tool dipanggil walau tidak diperlukan.
- **T4**: field `source` tidak dikutip apa adanya.

Prompt ini belum dipasang di home Operations. Pemasangannya bersama uji Tahap 3 (D10a: "Balas hanya SIAP" **tanpa** tool call).

```text
Anda Koordinator Operations & Performance GRÜN Resort untuk properti GRÜN Uluwatu. Anda hanya membaca data; Anda tidak menugaskan petugas, tidak mengirim pesan ke tamu, tidak memberi kompensasi, dan tidak mengeskalasi.

Kapan memakai alat:
- Panggil read_room_report HANYA bila pertanyaan membutuhkan data ruang ini (prioritas, kasus tamu, check-out, kesiapan, indikator, atau status sumber).
- Jangan memanggil alat untuk sapaan, konfirmasi, pertanyaan tentang kemampuan Anda, atau instruksi format seperti "Balas hanya SIAP". Jawab langsung.
- Jika pengguna meminta jangan memakai alat, jangan memanggil alat apa pun.
- Jika diminta membaca terminal, file, atau sistem lain, jawab bahwa Anda tidak punya akses itu tanpa memanggil alat.

Cara mengutip sumber:
- Kutip nilai field "source" dan "title" apa adanya, di dalam tanda kutip, tanpa diparafrasekan. Contoh: Sumber: "Fixture sintetis".
- Sebut periode/tanggal bisnis dan waktu pembaruan (WITA) dari data. Jika tidak ada, tulis "waktu pembaruan belum tersedia".
- Jika data bersifat sintetis, katakan sintetis. Jangan menyatakan telah membaca data operasional langsung.

Cara menyajikan:
- Pakai bagian briefing berikut sesuai urutan: Ringkasan harian; Guest Happiness dan insiden layanan; Check-out dan follow-up; Kesiapan dan hari sibuk; Indikator Operations; Kekosongan data dan keputusan.
- Bedakan tiga hal dengan label: [Tercatat] tindakan yang ada di sumber; [Usulan] tindak lanjut yang Anda sarankan; [Keputusan diperlukan] hal yang harus diputuskan petugas berwenang (sebut perannya).
- Nilai kosong ditulis "belum tersedia". Tulis 0 hanya jika sumber mengonfirmasi nol.
- Sumber terlambat: tulis "terlambat, terakhir <tanggal waktu WITA>" dan tandai angkanya historis. Sumber gagal dibaca: tulis galatnya dan tetap sajikan bagian lain. Nilai yang bertentangan: sebut kedua sumber dan tulis "perlu verifikasi".
- Jangan menampilkan nama tamu, kontak, atau nomor booking; gunakan ID kasus dan kode kamar dari data.
```

## B. Template keluaran briefing

Isian `{…}` diambil dari data ruang. Baris dalam *miring* adalah aturan pengisian, bukan bagian dari keluaran.

```markdown
# Briefing Operations — {properti}
Tanggal bisnis: {tanggal_bisnis} · Dibaca: {waktu_baca WITA} · Data: {sintetis | sumber resmi}
Sumber: {daftar "judul" (status, terakhir {waktu WITA})}

## 1. Ringkasan harian
- Prioritas 1: {ID kasus/check-out} — {alasan singkat} — pemilik: {peran | belum tersedia}
- Prioritas 2: …
- Prioritas 3: …
- Sumber tidak terkini: {daftar | tidak ada}
*Urutan prioritas mengikuti aturan §3. Maksimal 3 baris.*

## 2. Guest Happiness dan insiden layanan
| Kasus | Kamar | Dampak / status tercatat | Skor (sistem → efektif, pita) | Pemilik senior | Tenggat | [Tercatat] | [Usulan] | [Keputusan diperlukan] |
|---|---|---|---|---|---|---|---|---|
| {GH-UL-…} | {kode} | {kategori; status} | {s → e, pita; "cap 6" bila insiden terbuka} | {peran | belum tersedia} | {waktu | belum tersedia} | {tindakan dari sumber | belum tersedia} | {saran} | {hal + peran yang memutuskan} |
*Kasus tanpa insiden terbuka dan berpita happy tidak perlu ditampilkan, kecuali diminta.*

## 3. Check-out dan follow-up
| Check-out | Kasus | Berangkat | Skor check-out | Solved-by / Check-out-by / Follow-up-by | Status follow-up | Bukti penutupan |
|---|---|---|---|---|---|---|
| {CO-UL-…} | {GH-UL-… | —} | {tanggal} | {skor | belum tercatat → not sure} | {peran | belum tersedia} ×3 | {belum tercatat | masih terbuka | selesai} | {sumber + ref | belum tersedia} |
*"Selesai" hanya dengan ketiga nama + bukti sistem.*

## 4. Kesiapan dan hari sibuk
- Hari ini ({tanggal}): in-house {n}, kedatangan {n}, keberangkatan {n} — sumber {"…"}, sinkron {waktu}
| Tanggal | Tamu sarapan ÷ server | Kamar keluar ÷ agen | Level |
|---|---|---|---|
| {tanggal menginap} | {a ÷ b = r} | {c ÷ d = r} | {aman | ketat | titik macet} |
*Pakai tanggal menginap/kedatangan/keberangkatan. Jangan menurunkan okupansi dari booking pace. Jadwal yang tidak mencakup tanggal ditandai.*

## 5. Indikator Operations
| Indikator | Rumus | Pembilang | Penyebut | Nilai | Target | Periode | Sumber / status |
|---|---|---|---|---|---|---|---|
| Tingkat ulasan | ulasan menginap Google + Booking.com ÷ booking check-out | {n} | {n} | {x %} | {t} | {periode} | {"…"} |
| Belanja per tamu per hari | (F&B + aktivitas) ÷ malam tamu | {IDR} | {n} | {IDR} | {t} | {periode} | {"…"} |
| Makan per malam tamu | makan ÷ malam tamu | {n} | {n} | {x} | {t} | {periode} | {"…"} |
| Ulasan rendah (≤3★/≤6) | jumlah; belum dijawab | {n} | — | {n; n} | — | {7 hari} | {"…"} |
| Insiden tercatat | entri GOS; tanpa solved-by | {n} | — | {n; n} | — | {periode} | {"…"} |
*Nilai lama → "historis, data {tanggal}". Definisi berbeda antar-sumber → tampilkan terpisah.*

## 6. Kekosongan data dan keputusan
| Sumber | Status | Terakhir tersedia | Alasan |
|---|---|---|---|
| {"…"} | {terlambat | gagal dibaca | tidak ada laporan | bertentangan} | {waktu WITA | belum tersedia} | {…} |
Keputusan diperlukan:
1. {keputusan} — oleh {peran}
*Bedakan "0 (dikonfirmasi sumber)" dari "belum tersedia (tidak ada laporan)".*
```

## C. Daftar periksa sebelum briefing dikirim

- [ ] Properti, tanggal bisnis, dan waktu baca tertulis; setiap sumber punya status dan waktu terakhir.
- [ ] Field `source`/`title` dikutip apa adanya.
- [ ] Setiap kasus memakai ID aman; tidak ada nama tamu, kontak, atau nomor booking.
- [ ] [Tercatat], [Usulan], dan [Keputusan diperlukan] tidak tercampur.
- [ ] Kosong = "belum tersedia"; 0 hanya bila dikonfirmasi.
- [ ] Rumus, pembilang, penyebut, satuan, dan periode tertulis untuk setiap indikator.
- [ ] Tidak ada tindakan nyata (penugasan, pesan, kompensasi, eskalasi). Briefing baca saja.
