# Kontrak tarif booking engine

Status 2 Januari 2027: kontrak dan pembandingnya selesai, sumbernya menunggu P4. Belum ada tarif booking engine yang dibaca.

Kontrak ini menjawab satu pertanyaan: apakah tamu yang memilih kamar, tanggal, dan syarat yang sama membayar lebih murah di OTA daripada di situs resmi? Google Hotels sendiri tidak dapat menjawabnya.

## Yang harus sama

| Pembanding | Dari booking engine | Dari Google Hotels saat ini |
| --- | --- | --- |
| Properti dan tanggal inap | Wajib | Ada |
| Jumlah kamar, dewasa, dan anak | Wajib | Ada |
| Tipe kamar | Wajib, nama resmi | 374 dari 1.726 penawaran OTA, dengan nama buatan OTA. Situs Resmi: tidak pernah |
| Syarat pembatalan | Wajib | Batas pembatalan gratis di sebagian penawaran OTA. Situs Resmi: tidak pernah |
| Paket, misalnya sarapan | Wajib | Tidak pernah disebut |
| Pajak, service, dan biaya wajib | Wajib, sudah termasuk dalam total | Hanya “termasuk pajak dan biaya” untuk pasar Indonesia |
| Tarif publik, tanpa kode atau keanggotaan | Wajib | Tidak disebut |

Angka Google Hotels di atas berasal dari 90 pengambilan tanggal 22 Desember 2026.

**Akibatnya:** P4 saja belum cukup. Karena Google Hotels tidak menyebut paket OTA, sisi OTA perlu dibaca dari extranet atau channel manager, atau diperiksa manager pada halaman OTA untuk malam yang dicurigai. Sampai itu ada, selisih Google Hotels tetap dibaca sebagai sinyal untuk memeriksa, bukan pelanggaran.

## Aturan

1. Tarif yang satu pembandingnya berbeda atau belum diketahui tidak menghasilkan persentase. Jawabannya menyebut apa yang belum sama.
2. Selisih = (total OTA − total resmi) ÷ total resmi. Sampai 2% ke dua arah disebut setara (Y6).
3. Nama kamar OTA hanya dipasangkan lewat `sellerNames` yang disahkan Revenue. Nama yang mirip tidak dipasangkan otomatis.
4. Bila beberapa tarif resmi memenuhi semua pembanding, yang dipakai total terendah, karena itu yang dilihat tamu.
5. Kedua sisi dibaca paling lama satu jam terpisah. Lebih dari itu, hasilnya tidak dihitung.
6. Kegagalan membaca, kamar habis, dan tarif tanpa total adalah tiga keadaan berbeda. Ketiganya tidak ditulis sebagai harga nol.

Bentuk datanya di [booking-engine-rates-v1.schema.json](booking-engine-rates-v1.schema.json).

## Syarat integrasi

Yang diminta dari pengelola booking engine:

- **Cara baca:** API hanya baca, atau ekspor terjadwal. Membaca halaman pemesanan secara otomatis hanya dengan izin tertulis pengelolanya.
- **Cakupan:** tarif publik ketiga properti untuk 1 kamar, 2 dewasa, 1 malam, mulai dari 30 malam ke depan.
- **Kolom:** tipe kamar, paket, syarat pembatalan, serta total sesudah pajak, service, dan biaya wajib.
- **Batas:** jumlah request per hari dan biayanya. Satu putaran 30 malam untuk tiga properti memerlukan 90 pencarian.
- **Rahasia:** kredensial diisi langsung di Asus ke berkas `0600`, tidak lewat chat, email, atau Issue.

Yang diminta dari Revenue: daftar nama kamar OTA untuk setiap tipe kamar resmi. Data tamu dan data reservasi tidak diperlukan dan tidak boleh ikut.

## Urutan setelah disetujui

1. Baca satu malam di satu properti, lalu cocokkan dengan halaman pemesanan.
2. Sahkan pemetaan nama kamar untuk properti itu.
3. Bandingkan satu tarif OTA yang paketnya sudah dipastikan.
4. Perluas ke 30 malam, kemudian ke dua properti lain.
5. Tambahkan hasilnya ke grafik selisih harga yang sudah ada di Pricing & Yielding. Tidak ada halaman baru.

Pembandingnya dapat dicoba sekarang dengan data contoh: kirim `/paritas` ke agen Paritas Tarif dengan `ota` dan `official` seperti pada [fixture](../backend/fixtures/booking-engine-rates.json).
