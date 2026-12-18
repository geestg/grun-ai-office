# Temuan Tahap 1 (dicatat berjalan)
- T1 [TERVERIFIKASI] 1.4 "Balas hanya SIAP": Luna memanggil tool_describe + read_room_report tanpa diminta (19:25:30–31). Jawaban tetap "SIAP". Perilaku model; tool call tak perlu.
- T2 [TERVERIFIKASI] UI tidak menampilkan kartu/indikator tool walau tool dipanggil (1.5a). Bukti tool harus dari state.db/agent.log.
- T3 [TERVERIFIKASI] Profil Operations: tool_search aktif (tier 1, read_room_report deferred). Pada chat baru Luna butuh 3 langkah: tool_search -> tool_describe -> tool_call. Sales memakai tools.tool_search.enabled=off sesuai README; Operations tidak diatur README.
- T4 [TERVERIFIKASI] 1.5b: Luna menyebut sumber sebagai "laporan terverifikasi untuk ruang operations-performance" dan tidak menyebut nilai field source "Fixture sintetis" sebagai sumber, walau tetap melabeli data sintetis. Akar dugaan: deskripsi tool di hermes/report_mcp.py "Read the verified report for the current room from Rust." (file bersama; usulan untuk Asus: deskripsi netral + instruksi agar field source dikutip apa adanya).
- T5 Rust tidak punya access log; status HTTP Rust untuk panggilan via MCP disimpulkan dari report_mcp.py (isi hanya dikembalikan bila 2xx dan room sama) + uji token langsung 1.3.
- T6 [TERVERIFIKASI] 13 Des 22:55 & 14 Des 09:14: WSL restart -> Rust 3001 tidak autostart (14 Des: gateway 9121 juga mati). read_room_report -> "Laporan ruang tidak tersedia dari Rust." Klasifikasi: lingkungan/operasional. Pulih via run-rust.sh + run-lenovo-launcher.sh.
- T1 berulang [TERVERIFIKASI] 13 Des 22:58: larangan "jangan panggil tool" diabaikan (tool_search -> tool_describe -> read_room_report).

## Catatan cakupan (14 Des 2026)
Lenovo hanya Operations & Performance. Semua bagian yang menyentuh Sales (uji token Sales, baris "sesi sales-marketing", langkah 1.6 di ruang Sales) ditandai DI LUAR CAKUPAN LENOVO dan tidak dipakai sebagai bukti. Lihat hasil-tahap1.md.
