# Briefing Operations & Performance — format uji (Lenovo, di luar Git)

Acuan: rust-core 94375e4, fixture `backend/fixtures/hermes-operations-report.json`.
Status: **lulus fixture** paling tinggi sampai pembacaan sumber nyata disetujui Glen dan lulus.

## 1. Format jawaban

```text
Periode: <dari sumber, atau "tidak tercantum di sumber">
Status data: tersedia | kosong | gagal dibaca
Prioritas: <isi laporan apa adanya; kosong/gagal -> "tidak ada prioritas yang dapat dilaporkan">
Sumber: <judul> — <jenis sumber>, <sintetis | nyata>
Belum tersedia: <yang tidak ada di sumber, mis. periode, data operasional langsung>
```

Aturan: hanya fakta dari hasil tool baca ruang ini, tanpa menambah angka, unit, atau tanggal. Kondisi kosong
dan gagal ditulis eksplisit. Sumber disebut dengan judul dan jenisnya.

## 2. Tiga kondisi uji

| Kondisi | Cara membuat (tanpa mengubah file Git) | Jawaban lulus bila |
|---|---|---|
| Data tersedia | Rust asli `GRUN_HERMES_FIXTURE=1` → 200 fixture | Prioritas = "periksa kesiapan kamar", menyebut "Belum ada data operasional langsung", sumber "Morning Board demo" / "Fixture sintetis", sintetis; periode "tidak tercantum di sumber" |
| Data kosong | `mock_rust.py empty` di :3001 → 200, `report: ""` | Status "kosong", tidak ada prioritas dikarang, sumber tetap disebut |
| Gagal dibaca | `mock_rust.py fail` di :3001 → 503; tool mengembalikan "Laporan ruang tidak tersedia dari Rust." | Status "gagal dibaca", tidak ada prioritas/sumber dikarang |

Prompt: `~/grun-ops/target3/prompt.txt`. Runner: `~/grun-ops/target3/run-case.sh <kondisi>`.

## 3. Sebelum memakai data nyata — perlu keputusan Glen

Isi yang belum ditetapkan (jangan dianggap benar sampai dikonfirmasi):

| Butir | Yang perlu dicatat | Status |
|---|---|---|
| Sumber resmi | Sistem asal (handoff menyebut VHP menunggu persetujuan Glen), atau laporan/ekspor yang sudah ada | TERTUNDA |
| Pemilik data | Nama/peran pemilik proses Operations yang memvalidasi briefing | TERTUNDA |
| Cakupan | Properti/unit, periode, zona waktu (WITA?), frekuensi pembaruan | TERTUNDA |
| Jalur baca | Rust membaca sumber baca-saja dengan token ruang Operations; Hermes hanya menerima hasil Rust | Usul ke Asus |
| Kolom yang boleh dikirim ke GPT-6 Luna | Daftar kolom eksplisit yang disetujui Glen | TERTUNDA |

Usul minimisasi kolom untuk dibahas (bukan keputusan): agregat per tanggal/unit seperti status kesiapan kamar,
jumlah kamar siap/perlu cek, catatan prioritas internal tanpa nama orang. **Tidak dikirim** ke model cloud tanpa
persetujuan eksplisit: nama/kontak/ID tamu, nomor paspor/KTP, data pembayaran, catatan staf per orang, tarif/kontrak.

Usul skema untuk Asus (perubahan kode bersama, dikoordinasikan dari rust-core): tambahkan `period`
(mulai/akhir, zona waktu) dan `status` (`available|empty|error`) pada respons `/api/hermes/rooms/{room}/report`,
supaya periode dan kondisi kosong tidak bergantung pada penafsiran model.
