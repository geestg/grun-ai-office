# Hasil Tahap 1 — Lenovo, Operations & Performance (ditutup 14 Des 2026, WITA)

**Aturan cakupan (berlaku sejak 14 Des 2026):** Lenovo hanya mengerjakan Operations & Performance. Apa pun milik Sales
(ruang dashboard, home sales-marketing, token, plugin, endpoint ruang Sales) tidak dibaca, diuji, atau diubah dari Lenovo.
Tahap 1 ditutup hanya dengan bukti dari Operations.

## Runtime
| Item | Nilai |
|---|---|
| Repo grun-ai-office | 94375e467d9fab814e9b8d638a00f503053dba75 (working tree bersih) |
| Hermes | vgit.2e0157d.dirty (2026.9.24), checkout ~/src/hermes-agent |
| Rust | 127.0.0.1:3001, PID 766 (dijalankan ulang 14 Des 09:15 via run-rust.sh, fixture) |
| Gateway/webapp | 127.0.0.1:9121, PID 827 (dijalankan ulang 14 Des 09:15 via run-lenovo-launcher.sh) |
| Ollama 11434 | kosong (sesuai) |
| Model efektif Operations | gpt-6-luna, provider openai-api (launcher: "Operations & Performance: gpt-6-luna") |

## Status langkah
| Langkah | Status | Bukti |
|---|---|---|
| 1.1 Baseline SHA | [TERVERIFIKASI] | HEAD = 94375e4, tree bersih |
| 1.2 Proses/port | [TERVERIFIKASI] | ss -ltnp 14 Des 09:3x: 3001 & 9121 LISTEN, 11434 kosong |
| 1.3 Uji token (sisi Operations) | [TERVERIFIKASI] lulus fixture | tahap1/uji-token-ops-0931.txt: Ops->operations-performance 200 (Morning Board demo, source "Fixture sintetis"); Ops->ruang lain 401; tanpa token->operations-performance 401 |
| 1.4 "Balas hanya SIAP" | [TERVERIFIKASI] lulus fixture | logs-sanitasi/1.4-siap.txt: profil Operations, gpt-6-luna, jawaban "SIAP", 12.1 s di gateway. Catatan T1: tool dipanggil tanpa diminta |
| 1.5 Morning Board, tool dipilih sendiri | [TERVERIFIKASI] lulus fixture | 1.5a (chat sama, 3.3 s) & 1.5b (chat baru, 4.4 s): Luna memilih sendiri mcp__grun_reports__read_room_report, args {}, ruang operations-performance, Rust 2xx, isi cocok fixture. Prioritas "kesiapan kamar" & label sintetis benar; 1.5b tidak mengutip source "Fixture sintetis" (T4). Tanpa delegasi/handoff |
| 1.6 Pindah ruang + uji Sales | **DI LUAR CAKUPAN LENOVO** | Tidak diteruskan. Diganti bukti pemisahan dari sisi Operations (1.3) dan persistensi riwayat Operations (di bawah) |
| Riwayat Operations setelah reload/restart | [TERVERIFIKASI] | tahap1/riwayat-ops-0932.txt (state.db Operations, read-only): 3 sesi utuh, jumlah pesan sama dengan 12 Des (12 / 8 / 8), archived=0, hidden=0, sesudah 2x WSL restart (13 Des 22:55, 14 Des 09:14). Screenshot pengguna 13 Des: grup Operations menampilkan 3 chat setelah halaman dimuat ulang |

## Langkah yang sempat menyentuh Sales — ditandai DI LUAR CAKUPAN LENOVO (tidak diulang, tidak ditambah)
- 1.3 versi 11 Des 18:04 & 12 Des 19:13 (uji-token-1804.txt, uji-token-1913.txt): baris "token Sales" dan "Sales -> ..." — di luar cakupan. Hanya baris Ops yang dipakai sebagai bukti.
- 1.4/1.5 log sanitasi: baris "sales-marketing: 0 sesi" / "Sesi di home sales-marketing: 0" — di luar cakupan, tidak dipakai sebagai bukti.
- 1.6 (13 Des 22:57): pesan uji "Uji ruang Sales di Lenovo, ..." ternyata tercatat di home **Operations** (sesi local-1b1daa68dd21…, judul "Uji ruang Sales di Lenovo"). Sesi dibiarkan apa adanya, tidak dihapus.
- 14 Des 09:16: uji endpoint dengan token Sales (dilakukan sebelum aturan baru) — di luar cakupan, tidak dipakai sebagai bukti.
- Chat uji yang mungkin ada di ruang Sales tidak diperiksa dan tidak diubah.

## Temuan terbuka (rinci di temuan-tahap1.md)
- T1 (berulang): larangan/batasan di prompt diabaikan, Luna tetap memanggil tool laporan (1.4 dan 13 Des 22:58).
- T2: UI tidak menampilkan indikator tool; bukti tool harus diambil dari state.db/agent.log.
- T3: tool_search aktif di Operations (read_room_report deferred), jadi chat baru butuh 3 langkah tool.
- T4: 1.5b tidak mengutip field source "Fixture sintetis" apa adanya (usulan deskripsi tool netral, untuk Asus).
- T5: Rust tidak punya access log.
- T6: setelah WSL restart, Rust (dan pada 14 Des juga gateway) tidak autostart; tool mengembalikan "Laporan ruang tidak tersedia dari Rust." (lingkungan/operasional).
- Peringatan log: pola toolset "mcp"/"config migration skipped" ada 1 kali di agent.log dan 1 kali di errors.log Operations (belum dirinci).
