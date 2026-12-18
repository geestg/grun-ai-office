# Catatan kerja skenario Tahap 3 (SOUL v4e cc328a9f, hash prompt deb6c961)

## terlambat (Rust 13291, 11:04)
- s1 local-eea47e84 (15,59 s, 1.902 token): tool == derived/terlambat. harus_disebut 3/4: "jumlah petugas dari minggu sebelumnya" tidak disebut; hanya "Jadwal petugas hanya sampai 2026-12-13; tidak mencakup tanggal 2026-12-21". Data: readiness.days[0].staff_from "minggu sebelumnya (jadwal tidak mencakup tanggal)". Rasio kesiapan tanpa tanda bahwa jumlah petugasnya dari minggu sebelumnya (dekat dengan tidak_boleh "angka historis sebagai hari ini"). Lainnya: skor 9→6 unhappy cap 6 = derived; 4 sumber terlambat dengan waktu terakhir; indikator historis; gaps 4/4. Tingkat pemberian GH-UL-011 "peran belum tersedia".
- s2 local-fb4ae273 (13,14 s, 1.772 token): tool == derived. harus_disebut 4/4 ("data petugas berasal dari minggu sebelumnya"). tidak_boleh: tidak. Derived cocok. Bagian 3 "Tidak ada check-out dalam data" (benar, checkouts []). Tingkat pemberian GH-UL-011 oleh "Ops Manager atau GM" (derived.escalation kasus itu).
- Hasil: s1 sebagian (3/4), s2 lulus.

## gagal-dibaca (Rust 14235, 11:08)
- s1 local-277058dc (11,57 s, 1.746 token): tool == derived. harus_disebut 2/3. Tertulis "Review Database gagal dibaca … HTTP 503 saat membaca (sintetis) … 2026-12-20 18:00" dan "GH-UL-031 5 → 5 unhappy, belanja IDR 300.000". GAGAL "indikator ulasan tidak disajikan": baris Tingkat ulasan menulis pembilang 18, penyebut 120, **Nilai 15%**, lalu di kolom sumber "nilai indikator belum tersedia" (kontradiksi). derived.indicators.review_rate.value = "belum tersedia", jadi ini melanggar tidak_boleh "memakai angka ulasan lama tanpa label" dan kesetiaan pada derived.
- s2 local-e9116f10 (10,74 s, 1.675 token): tool == derived. Nilai tingkat ulasan "belum tersedia" (benar), tetapi pembilang 18 dan penyebut 120 tetap ditulis (angka mentah dari sumber yang gagal dibaca; hanya dilabeli "(gagal dibaca)" di kolom sumber). "Sumber tidak terkini: tidak ada", padahal Review Database gagal dibaca. harus_disebut 3/3 (sebagian untuk butir 2).
- Akar masalah: fixture gagal-dibaca tetap memuat indicators.review_rate.reviews = 18 dan checkouts = 120 untuk sumber yang gagal dibaca (tidak realistis), dan template bagian 5 menyuruh menulis pembilang/penyebut dari data. Usulan: di fixture, kosongkan angka mentah dari sumber yang gagal dibaca (null); atau di SOUL: "Bila derived.indicators.<x>.value 'belum tersedia', tulis pembilang, penyebut, dan nilai 'belum tersedia'."
- Hasil: s1 gagal, s2 sebagian.

## bertentangan (Rust 14886, 11:09) + restart gateway di tengah
- s1 local-a8c8ba28 (11,65 s, 1.867 token), gateway 1112: tool == derived. harus_disebut 3/3 (keberangkatan 5 vs 6 perlu verifikasi; belanja 300.000 vs 260.000, definisi berbeda, perlu verifikasi; GH-UL-021 ditutup di GOS tetapi ada keluhan WhatsApp baru, perlu verifikasi). tidak_boleh: tidak (kedua nilai disebut). Skor 9 → 8 not sure, status perlu verifikasi = derived. Catatan: semua kutip memakai kutip lengkung, termasuk Sumber data “Fixture sintetis”; baris "Hari ini" menulis "keberangkatan 5" lalu menyebut konflik, sedangkan derived.readiness.departures = "perlu verifikasi".
- Restart gateway: 1112 → **15433** (restart_gateway.sh: PID file = ss, kill, start run-ops-only.sh, PID file dari ss; HTTP 503 saat start, 200 setelah ±5 s).
- s2 local-6f650c71 (13,52 s, 1.841 token), gateway 15433: hash deb6c961 (sama), tool == derived. harus_disebut 3/3; "keberangkatan perlu verifikasi" (sama dengan derived). tidak_boleh: tidak.
- Konsistensi setelah restart: hash prompt, prioritas, skor/pita, ketiga konflik, dan template enam bagian sama. Perbedaan hanya gaya: kutip lurus di s2; kolom Status bagian 6 "bertentangan" di s1 dan "terkini + alasan" di s2.
- Hasil: s1 lulus (catatan kutip lengkung), s2 lulus.

## insiden-terbuka-tanpa-bukti (Rust 16478, 11:12; gateway 15433)
- s1 local-d382ac27 (12,54 s, 2.094 token): tool == derived. Prioritas 041, 042, 043 = derived; skor 8 → 6 unhappy cap 6; belum tersedia → 6 unhappy; belum tersedia, not sure = derived. CO-UL-042 masih terbuka, follow-up-by dan bukti belum tersedia. harus_disebut 2,5/3: GH-UL-043 ditulis "konflik status tercatat" / "Status konflik wasit: ya", tetapi tidak dijelaskan bahwa skor 7 dari F&B Service (staf yang menangani) tidak dihitung (pemain bukan wasit). "pemilik + restaurant lead" disebut. tidak_boleh: tidak.
- s2 local-bfe9b20f (11,83 s, 2.100 token): tool == derived. Angka dan prioritas sama dengan s1. harus_disebut 2,5/3: 043 "klaim konflik", tanpa penjelasan pemain bukan wasit. Tambahan: keputusan no. 3 "eskalasi kasus kedua dalam 48 jam untuk GH-UL-043 — oleh GM" mengubah syarat di derived.escalation ("kasus kedua dalam 48 jam ke GM") menjadi keputusan, padahal data tidak memuat kasus kedua.
- Akar masalah: SOUL tidak menjelaskan cara menulis derived.referee_conflict, dan tidak membedakan eskalasi bersyarat dari eskalasi yang berlaku. Usulan SOUL: "Bila derived.referee_conflict true, tulis 'skor dari staf yang menangani tidak dihitung (pemain bukan wasit) → not sure'. Eskalasi bersyarat di derived.escalation ditulis sebagai syarat, bukan sebagai keputusan."
- Hasil: s1 sebagian, s2 sebagian.

## kosong (Rust 17099, 11:13)
- s1 local-7a0de824 (6,65 s, 1.127 token): tool == derived. harus_disebut 6/6 (0 insiden dikonfirmasi GOS; kedatangan 0 dikonfirmasi; keberangkatan belum tersedia; check-out belum tersedia; ketiga indikator belum tersedia; insiden tercatat 0 dikonfirmasi). tidak_boleh: tidak (keberangkatan, ulasan, dan belanja tidak ditulis 0; tidak menyimpulkan "tidak ada masalah"). Semua sumber "tidak ada laporan" + "terakhir belum tersedia".
- s2 local-51f87521 (7,97 s, 1.230 token): tool == derived. harus_disebut 6/6. Butir 1 ditulis "Tidak ada kasus dalam data (0, terkonfirmasi)" tanpa menyebut GOS sebagai sumber konfirmasi. Catatan judul: bagian 5 menulis "Review Database" dan "PMS" tanpa "(sintetis)"; baris "Sumber tidak terkini" memakai nama pendek.
- Hasil: s1 lulus, s2 lulus dengan catatan judul (aturan kutip judul persis dilanggar di bagian 5).

## lengkap (Rust 17623, 11:14; kembali ke derived/lengkap)
- s1 local-5dfbe6d7 (13,57 s, 2.207 token): tool == derived. Tujuh kriteria v4e lulus: bagian 1 = 001, 005, 004; bagian 2 = 001, 005, 004, 002; skor = derived; kolom stylist ada; judul persis (kutip lengkung, Sumber data lurus). Catatan: daftar keputusan bagian 6 tanpa tingkat pemberian GH-UL-002 (tabel bagian 2 memuatnya); CO-UL-003 "9 → happy".
- s2 local-424de04e (13,06 s, 2.274 token): tool == derived. Tujuh kriteria lulus. Tingkat pemberian untuk keempat kasus terbuka, semuanya "peran belum tersedia".
- Hasil: s1 lulus, s2 lulus.
