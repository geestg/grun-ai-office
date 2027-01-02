# Kontrak tarif booking engine

Status 2 Januari 2027: kontrak dan pembandingnya selesai, sumbernya menunggu P4. Belum ada tarif booking engine yang dibaca.

## Dua tingkat validasi

| Tingkat | Pertanyaan | Sumber | Keadaan |
| --- | --- | --- | --- |
| **A. Harga tampil** | Penjual mana yang tampil lebih murah daripada Situs Resmi, dan pada malam apa? | Google Hotels lewat SerpApi, satu jalur untuk semua penjual. Situs Resmi di respons yang sama menjadi acuannya | Berjalan. Tidak memerlukan akses lain |
| **B. Paritas terkonfirmasi** | Apakah kamar, paket, dan syarat yang sama memang lebih murah di OTA? | Booking engine sebagai pembanding resmi, lalu tarif OTA yang sudah dipastikan setara | Menunggu P4 |

Tingkat A tidak menunggu tingkat B. Login atau extranet masing-masing OTA **tidak diperlukan** untuk keduanya. Selama kamar, paket, atau syarat batal satu penawaran belum diketahui, selisihnya tetap tampil sebagai harga publik dan tidak disebut pelanggaran paritas.

| Status harga tampil | Selisih terhadap Situs Resmi |
| --- | --- |
| Undercut | Kurang dari −2% |
| Parity | −2% sampai +2%, kedua batas termasuk |
| Website unggul | Lebih dari +2% |

Selisih nominal = harga OTA − harga website. Selisih persen = selisih nominal ÷ harga website × 100. Status memakai nilai sebelum pembulatan.

Bagian berikut mengatur tingkat B.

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

Angka Google Hotels di atas berasal dari 90 pengambilan: 87 pada 22 Desember 2026, dan tiga pada 30 Desember untuk malam itu saja.

**Memastikan sisi OTA:** cukup untuk penawaran yang tampil Undercut, bukan semua tarif. Salah satu dari ini memadai:

- Manager membuka halaman publik OTA untuk malam itu, lalu mencatat kamar, paket, dan syarat batalnya.
- Konektor resmi OTA. Konektor Booking.com dicoba sekali pada 2 Januari 2027 dari sesi Claude, untuk satu malam di Uluwatu: setiap tarif menyebut nama kamar, total termasuk pajak, dan batas pembatalannya. Sarapan tidak tampak di contoh itu. Aplikasi belum memakainya, dan pembacaan terjadwal belum disetujui.
- Laporan channel manager atau extranet, bila memang sudah tersedia. Ini pilihan, bukan syarat.

## Aturan

1. Tarif yang satu pembandingnya berbeda atau belum diketahui tidak menghasilkan persentase. Jawabannya menyebut apa yang belum sama.
2. Selisih = (total OTA − total resmi) ÷ total resmi. Kelasnya sama dengan tingkat A (Y6).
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
5. Tambahkan hasilnya ke harga penjual yang sudah ada di Pricing & Yielding, dengan status terkonfirmasi yang terpisah dari status harga tampil. Tidak ada halaman baru.

Pembandingnya dapat dicoba sekarang dengan data contoh: kirim `/paritas` ke agen Paritas Tarif dengan `ota` dan `official` seperti pada [fixture](../backend/fixtures/booking-engine-rates.json).
