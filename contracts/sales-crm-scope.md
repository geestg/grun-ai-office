# Cakupan Sales CRM untuk pipeline B2B

Status 30 Desember 2026: pembaca sudah diuji, tetapi belum aktif. Aplikasi belum punya persetujuan tertulis pemilik CRM. Sampai ada, briefing menulis “belum diizinkan” dan chat menjawab “data belum tersedia”. Mode fixture memakai `backend/fixtures/sales-crm.json`, berlabel “Fixture sintetis”.

## Sumber

| Sumber | Keadaan | Dipakai |
| --- | --- | --- |
| Google Sheets Sales CRM di Shared Drive “20 · Sales & Marketing” | Memuat pipeline yang dipakai tim Sales. Kredensial Drive perusahaan milik aplikasi dapat membukanya. | Ya, setelah disetujui |
| Tabel CRM di Supabase (`sales_lead` dan turunannya) | Skemanya cocok, tetapi hampir kosong dan role pembaca aplikasi tidak punya policy atau grant. | Tidak |

Sheet dibaca lewat ekspor CSV per rentang, karena Google Sheets API belum dinyalakan di proyek Google klien OAuth. Aplikasi memeriksa bahwa berkasnya Google Sheets aktif di Shared Drive tersebut sebelum membacanya. Tidak ada penulisan ke CRM.

## Kolom

| Tab | Rentang | Kolom yang dipakai |
| --- | --- | --- |
| EVENTS | A sampai Q | Client, Type, Property, Stage, Potential (Rp), Arrival, Departure, Owner, Last contact, Last from them, Ball with, Next step |
| AGENTS | A sampai L | Agent, Stage, Last contact, Last from them, Ball with, Next step + date |

Summary, Phone / WA, Email, dan tab LOG berada di luar rentang, jadi tidak pernah diminta. Nomor telepon yang tertulis di nama atau langkah berikutnya disamarkan, dan alamat email dibuang. Bila nama kolom berubah, seluruh pembacaan ditolak.

- Potensi kosong atau nol berarti belum tercatat.
- Tahap, tanggal, properti, atau nilai yang tidak dikenali tidak ditebak. Jumlahnya ditampilkan.
- Tenggat hanya diambil bila langkah berikutnya menulis batas waktu, misalnya “by 5 Jan”, “due 5 Jan”, atau “sebelum 5 Jan”.
- AGENTS tidak punya kolom pemilik, jadi pemilik travel agent selalu “belum tercatat”.
- Sheet yang terakhir diubah sebelum kemarin ditandai usang dan turun peringkat.

## Prioritas

Urutannya mengikuti acuan Sales Priorities:

1. Giliran kita, atau tenggatnya hari ini atau sudah lewat.
2. Perlu ditutup: Tentative dan Waiting signature.
3. Diam 14 hari atau lebih, atau belum ada kontak tercatat, pada tahap Inquiry, Offer sent, Contacted, dan Negotiating.

Di tiap kelompok, kedatangan dalam 30 hari tampil lebih dulu, lalu potensi terbesar, lalu yang paling lama menunggu. Yang Lost atau tanggalnya sudah lewat tidak masuk daftar. Isian pemilik dan tenggat yang kosong menjadi bagian dari rekomendasi.

## Mengaktifkan

1. Pemilik CRM menyetujui secara tertulis pembacaan tab dan kolom di atas.
2. Simpan `GRUN_SALES_CRM_SHEET=<ID Sheet>` di `~/.config/grun-ai-office/sales-crm.env` dengan mode `0600`.
3. Jalankan biner dengan variabel itu dan `--sales-crm-check`. Perintah ini hanya mencetak jumlah catatan dan umur data.
4. Jalankan `python3 scripts/preview.py --restart`.

Mengirim ringkasannya ke GPT-6 Luna memerlukan izin terpisah, `sales-crm` di `GRUN_LUNA_APPROVED_SOURCES`. Tanpa itu, angka dan daftar dari backend tetap tampil di briefing dan chat, dan pesan yang menyebut nama klien dari CRM ditolak sebelum Luna dipanggil.
