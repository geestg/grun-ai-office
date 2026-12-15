# Aturan Guest Happiness untuk dikonfirmasi pemilik proses

Ruang **Operations & Performance**, pilot **GRÜN Uluwatu**. Aturan di bawah diturunkan dari pedoman di Guest Happiness Board ("every glitch, every time", "the score decides", "what happens", "what we give", "rules that make the board honest", "for you to decide"). Statistik 30 hari dan contoh kasus di acuan tidak disalin.

Setiap aturan punya status **[USULAN — perlu konfirmasi]** sampai pemilik proses Operations menyetujui, mengoreksi, atau menolaknya. Briefing bersifat **baca saja**: ia hanya menampilkan status, tindakan tercatat, usulan, dan keputusan yang dibutuhkan. Penugasan resmi, pesan ke tamu, kompensasi, pembayaran, dan eskalasi tetap dilakukan petugas berwenang.

Kolom "Dipakai fixture" menunjukkan apakah aturan itu sudah dihitung di `../fixtures/derive.mjs`.

## 1. Pencatatan insiden

| # | Aturan usulan | Sumber acuan | Dipakai fixture | Pertanyaan konfirmasi |
|---|---|---|---|---|
| 1.1 | Setiap keluhan dicatat **segera** di GOS oleh siapa pun yang mendengarnya: tamu (ID aman), kamar, apa yang terjadi, waktu. | "Log it · at once · whoever hears it" | Ya (`logged_at`) | Apakah keluhan dari WhatsApp/check-out wajib disalin ke GOS oleh penerima pertama? |
| 1.2 | Keluhan yang hanya ada di WhatsApp atau hanya terdengar saat check-out dilaporkan sebagai **kekosongan data**: "tidak ada di catatan insiden GOS". | GH 08 Missing | Ya (`source: SRC-WA-SCAN`, `in_gos: false`) | Siapa yang memindahkan dari kanal ke GOS, dan dalam berapa lama? |
| 1.3 | Insiden kedua pada tamu yang sama: Ops Manager mengambil alih, dan kasus dihitung **unhappy** berapa pun skornya. | "Second glitch, same guest" | Ya (`glitch_count ≥ 2`) | Benar Ops Manager, atau FO Manager on duty? |

## 2. Pemilik senior

| # | Aturan usulan | Sumber acuan | Dipakai fixture | Pertanyaan konfirmasi |
|---|---|---|---|---|
| 2.1 | Dalam **30 menit** setelah dicatat, kasus punya pemilik senior (FO Manager · Ops Manager · senior on shift yang dinamai), **bukan** orang yang mencatat. | "Name a senior owner · 30 min" | Ya (`senior_owner`, batas waktu turunan) | Daftar nama senior per shift per properti (lihat §8) |
| 2.2 | Pemilik kosong ditampilkan **"belum tersedia"**, bukan ditebak dari jadwal. | Goal §4 | Ya | — |
| 2.3 | Bila jadwal tidak mencakup tanggal bisnis, briefing menyebut "jadwal tidak mencakup tanggal; nama shift tidak tercatat". | GH 03/04/08 | Ya (`SRC-ROSTER.covers_until`) | — |

## 3. Prioritas

| # | Aturan usulan | Sumber acuan | Dipakai fixture | Pertanyaan konfirmasi |
|---|---|---|---|---|
| 3.1 | Urutan: pita **unhappy** (0–6) → **not sure** (7–8 atau tanpa skor) → **happy** (9–10). | "Unhappy guests first · worst first" | Ya | — |
| 3.2 | Dalam pita yang sama: skor efektif terendah dulu, lalu yang **berangkat hari ini**, lalu jumlah insiden terbuka terbanyak. | GH 01/05 | Ya | Apakah berangkat hari ini harus mengalahkan skor lebih rendah? |
| 3.3 | Check-out kemarin/hari ini yang belum terkonfirmasi happy dan belum punya follow-up tercatat masuk daftar prioritas setelah kasus in-house unhappy. | GH 05 | Ya | — |

## 4. Check-out

| # | Aturan usulan | Sumber acuan | Dipakai fixture | Pertanyaan konfirmasi |
|---|---|---|---|---|
| 4.1 | Pemilik (atau pengganti yang dinamai) memimpin percakapan perpisahan, membaca suasana, lalu **mencatat** skornya. Tamu tidak diminta angka. | "Owner takes the check-out" | Ya (`checkout_by`) | Siapa yang menanyakan skor: pemilik di meja, atau WhatsApp yang dijawab tamu? (§8) |
| 4.2 | Skor berasal dari tamu (ditanyakan pemilik senior atau diketik tamu), **bukan** dari staf yang menangani insiden. | Rule 1 "The player is not the referee" | Ya (`score_by_role` ≠ `handled_by_role`) | — |
| 4.3 | Tidak ada skor = **not sure**, dan butuh follow-up. Tidak ada skor tidak pernah dianggap 10. | Rule 2 "No score means not sure" | Ya | — |

## 5. Follow-up sampai penutupan

| # | Aturan usulan | Sumber acuan | Dipakai fixture | Pertanyaan konfirmasi |
|---|---|---|---|---|
| 5.1 | Pita **not sure**: naik satu level (Ops Manager/GM), apology via WhatsApp + giveaway, tanyakan skor lagi, **dalam 24 jam**. | "The score decides" | Ya (tenggat turunan) | — |
| 5.2 | Pita **unhappy**: Ops Manager atau GM secara langsung, pesan/telepon + giveaway besar, **sebelum tamu pergi atau dalam 24 jam**. | "The score decides" | Ya | Apakah eskalasi ke Anda hanya untuk 0–6, atau juga setiap insiden kedua? (§8) |
| 5.3 | Pertama kali terdengar saat check-out: senior on shift menangani di tempat; dihitung **not sure**. | "What happens" | Ya | — |
| 5.4 | Ulasan ≤3★ (atau ≤6/10): balas dalam 24 jam, cari stay-nya, follow-up pribadi (Guest Relations; restaurant lead untuk ulasan restoran). | "What happens" | Ya (indikator ulasan rendah) | — |
| 5.5 | Tamu menyatakan sakit karena makanan: perawatan dulu, jangan pernah menyangkal; restaurant lead memeriksa hidangan hari itu; kasus kedua dalam 48 jam langsung ke GM. | "What happens" | Ya (`category: kesehatan-makanan`, flag eskalasi) | — |
| 5.6 | Tidak bisa diperbaiki (kebisingan konstruksi, bocor hujan): sampaikan apa adanya, pindah atau upgrade di hari yang sama. | "What happens" | Tidak | — |

## 6. Bukti penutupan

| # | Aturan usulan | Sumber acuan | Dipakai fixture | Pertanyaan konfirmasi |
|---|---|---|---|---|
| 6.1 | Kasus **selesai** hanya bila **solved-by, check-out-by, dan follow-up-by** terisi **dan** ada bukti penutupan dari sistem (sumber + referensi entri). | Rule 3 "Nothing closes without a name"; Goal §4 | Ya | Sistem mana yang dihitung sebagai bukti (GOS saja, atau juga log WhatsApp resmi)? |
| 6.2 | Pernyataan "sudah beres" di chat tanpa entri sistem → tetap **masih terbuka**, dengan catatan "bukti penutupan belum tersedia". | Goal Tahap 3 | Ya | — |
| 6.3 | Status follow-up check-out: **belum tercatat** (tidak ada follow-up-by/entri), **masih terbuka** (follow-up dimulai, belum ada bukti penutupan), **selesai** (6.1 terpenuhi). | Goal §4 | Ya | — |
| 6.4 | Kasus yang belum lengkap tetap merah di Morning Board sampai ketiga nama terisi. | Rule 3 | Ya (ditampilkan "belum lengkap") | — |

## 7. Cara skor dan cap

| # | Aturan usulan | Sumber acuan | Dipakai fixture | Pertanyaan konfirmasi |
|---|---|---|---|---|
| 7.1 | Pita: **9–10 happy**, **7–8 not sure**, **0–6 unhappy**. | "The score decides" | Ya | — |
| 7.2 | **Cap 6**: selama ada insiden terbuka, skor efektif = min(skor, 6). | GH 01 "glitch open, cap 6"; keterangan "never above 6 while a glitch is open" | Ya | — |
| 7.3 | Keluhan WhatsApp menurunkan skor efektif **1 poin**. | Keterangan GH 02 (diinterpretasikan) | Ya | **Interpretasi perlu dipastikan**: −1 per keluhan atau sekali saja? |
| 7.4 | Skor yang dilaporkan (terbaru) dan skor sistem ditampilkan berdampingan; skor efektif dipakai untuk prioritas. | GH 02 keterangan | Ya | — |
| 7.5 | Target proses: setiap tamu yang mengalami insiden pergi dengan skor 9 atau 10, atau orang yang lebih senior kembali menemui tamu. | GH 08 "one rule" (proposal) | Tidak (indikator) | Disetujui sebagai target? |

## 8. Pemberian (giveaway) — hanya ditampilkan sebagai usulan

| Tingkat | Kapan | Contoh | Siapa yang memutuskan |
|---|---|---|---|
| 1 · selama menginap | Kasus baru | Voucher minuman, upgrade, hidangan gratis | Pemilik, sendiri, di tempat |
| 2 · not sure / unhappy | Setelah insiden | Makan malam, perawatan spa, voucher menginap berikutnya | Ops Manager atau GM |
| Terakhir · kasus sangat berat | Voucher tidak cukup | Refund | CEO atau GM |

Acuan menyarankan menghentikan isyarat yang tidak merata, seperti keranjang buah atau late check-out yang kurang dihargai tamu. Briefing **tidak** memutuskan pemberian. Ia hanya menulis "keputusan diperlukan: tingkat pemberian, oleh <peran>".

## 9. Ambang hari sibuk (perlu konfirmasi)

| Rasio | Aman | Ketat | Titik macet |
|---|---|---|---|
| Tamu sarapan per server | < 8 | 8 – < 10 | ≥ 10 |
| Kamar keluar per agen desk | < 2 | 2 – < 3,5 | ≥ 3,5 |
| Kamar per stylist (housekeeping) | < 4 | 4 – < 5 | ≥ 5 |

## 10. Keputusan pemilik proses (dari "for you to decide")

1. **Pemilik senior**: nama siapa, per shift, per properti.
2. **Batas pemberian**: berapa yang boleh diberikan pemilik tanpa bertanya.
3. **Kapan sampai ke pimpinan**: hanya skor 0–6, atau juga setiap insiden kedua.
4. **Siapa menanyakan skor**: pemilik di meja, atau WhatsApp yang dijawab tamu.
5. Konfirmasi aturan 1.3, 3.2, 6.1 (sistem bukti), 7.3, 7.5, dan ambang §9.

| Keputusan | Disetujui / dikoreksi / ditolak | Oleh (peran) | Tanggal |
|---|---|---|---|
| (diisi pemilik proses) | | | |
