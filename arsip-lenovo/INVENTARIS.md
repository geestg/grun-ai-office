# Inventaris arsip Lenovo — 2026-12-18

Fase 0 tambahan untuk konsolidasi ke `geestg/grun-ai-office` (Issue #12,
keputusan pada komentar 7826593097). Tujuannya agar tidak ada pekerjaan
lokal Lenovo yang hanya tersimpan di Lenovo. Arsip ini tidak mengubah
layanan atau checkout mana pun.

Struktur di bawah `arsip-lenovo/` mengikuti struktur asli relatif terhadap
home Lenovo (`~`):

| Folder arsip | Asal |
| --- | --- |
| `grun-ops/` | `~/grun-ops` (script, proposal SOUL, ops-uluwatu tahap 1–4, target3, visual-demo, catatan status/handoff/temuan, salinan state-backup SOUL + config) |
| `.local/share/grun-hermes/<ruang>/` | home Hermes per ruang: `SOUL.md` terpasang (Operations = v4j), `profile.yaml`, `config.yaml` **disensor** |
| `.hermes/` | home Hermes bawaan Lenovo: `SOUL.md`, `config.yaml` |
| `src/hermes-agent/` | patch branding GRÜN yang belum di-commit di `~/src/hermes-agent` (upstream NousResearch, detached HEAD `2e0157dd930767521e3f9ed1a7f61a7b59a0576d`): `grun-branding.patch` (16 file, `git diff`) dan `untracked/` (3 file baru: logo, tema `grun.css`, `grun.ts`). Terapkan dengan `git apply` di atas commit dasar itu. |

Versi SOUL lama Operations tersimpan sebagai berkas di
`grun-ops/proposals/2026-12-1x-SOUL.v3…v4j.md` dan
`grun-ops/state-backup-*/SOUL.md`.

Semua nilai `GRUN_HERMES_ROOM_TOKEN` di 20 berkas YAML (config terpasang dan
state-backup) diganti `"<DISENSOR>"`. Struktur config selain itu utuh.

## Yang dipush (branch → SHA)

Remote `geestg/grun-ai-office` kecuali disebut lain.

| Branch | SHA | Asal |
| --- | --- | --- |
| `operations-performance` | `c6dc5310b5ead5c8b282baed0aafbf66d278c9a0` | worktree `~/src/grun-ai-office-ops`; fast-forward +3 commit (sebelumnya `71bb31c`) |
| `lenovo/wip-mnt-d-grun-ai-office-2026-12-18` | `2e4ce4cbff2c81ffddb22768236a69234a590a3d` | 17 file untracked `/mnt/d/grun-ai-office` di atas `main@50f03bc` |
| `visual/main` | `b670a9514903a598ab74238a4846c9510bfcf0da` | `datagrun/grun-ai-office-visual` `main` |
| `visual/docs/alamat-repo-datagrun` | `7183ed768af10f8caa3fda3e0ade970cd8097b3e` | datagrun |
| `visual/feat/backend-mandiri` | `cc46e4d4303305e734977d9873f38bd874bf2d81` | datagrun |
| `visual/feat/gedung-dua-lantai` | `318ce0b00e8e0fee3c09db474d26a1d797950122` | datagrun |
| `visual/feat/lantai2-karakter-operations` | `94e12722bee93e30b9104b6732e6a87fedf18799` | datagrun |
| `visual/fix/vite-audit` | `9ae9866ee880e695523039660fa1f2881fe24797` | datagrun |
| `lenovo/arsip-lokal-2026-12-18` | commit yang memuat berkas ini (lihat PR) | arsip ini, dari `d6473a6` |

Sudah ada di remote sebelum sesi ini, jadi tidak perlu dipush:

- 11 branch lain di repo inti, yaitu `rust-core`, `docs/koordinasi-github`, `ops/*`, `backend/office-report-endpoint`, dan `visual/ai-office-dua-lantai`. Masing-masing sama dengan remote atau tertinggal darinya.
- Semua branch `datagrun/grun-ai-office-visual`, yang sama dengan remote.

Tidak ada stash dan tidak ada commit detached di repo GRÜN.

## Yang sengaja tidak dipush

Semuanya masih di tempat asal. Isi `~/grun-ops` dan home Hermes juga
tercakup di `~/grun-backup/2026-12-17/` (`grun-ops.tar.gz`,
`grun-hermes.tar.gz`, `sqlite-snapshot.tar.gz`).

| Path | Alasan |
| --- | --- |
| `~/grun-ops/env.sh` | rahasia/env |
| `~/grun-ops/logs/` (41 berkas) | log |
| `~/grun-ops/run/` (`*.log` gateway/Rust, `*.pid`, `*.lock`, cap waktu) | log dan state runtime |
| `~/grun-ops/rust-tasks/.backend.lock` | state runtime |
| `~/grun-ops/visual-demo/dev.log` | log |
| `~/grun-ops/visual-demo/access-code.txt` | rahasia (kode akses demo) |
| `~/grun-ops/visual-demo/pids.txt` | state runtime |
| `~/grun-ops/refs/` (ekspor HTML board + `SHA256SUMS`) | data bisnis |
| `~/grun-ops/ops-uluwatu/tahap2/` (struktur dan teks board, cek data pribadi) | data bisnis turunan |
| `~/grun-ops/ops-uluwatu/logs-sanitasi/` | log |
| `~/grun-ops/ops-uluwatu/tahap1/riwayat-ops-0932.txt` | turunan riwayat chat state.db, yang tetap di arsip privat |
| `~/grun-ops/**/__pycache__/` | hasil build |
| `~/.local/share/grun-hermes/rust.env`, `*/.env` | rahasia |
| `~/.local/share/grun-hermes/*/state.db`, `projects.db`, `kanban.db`, `cron/executions.db` | SQLite/state |
| `~/.local/share/grun-hermes/*/{sessions,memories,logs,state,gateway*,pairing,pending_messages,cache,backups}`, `log_hash_salt`, `install_id`, `spawn-ledger.json`, `gateway-connections.json`, `gateway-starts.log` | state Hermes, log, atau rahasia |
| `~/.local/share/grun-hermes/*/{skills,plugins,tools}` | bawaan instalasi Hermes (`.bundled_manifest`), bukan pekerjaan GRÜN; `tools/` 243 MB |
| `~/.hermes/` selain `SOUL.md` dan `config.yaml` | state Hermes dan log |
| `/mnt/d/grun-ai-office/graphify-out/` | hasil build (cache graf) |
| `/mnt/d/grun-ai-office`: 26 berkas tracked yang tampak berubah | hanya beda akhir baris CRLF (`git diff --ignore-cr-at-eol` kosong), tanpa perubahan isi |
| `/mnt/d/grun-ai-office-visual`: 31 berkas tracked yang tampak berubah | sama, hanya CRLF |

Tidak ada berkas >50 MB di antara kandidat. Ukuran arsip ini sekitar 1,1 MB.

## Pindai rahasia

gitleaks tidak terpasang. Pindai memakai regex untuk kunci OpenAI/Anthropic,
token GitHub, AWS, Google API/OAuth, Slack, Telegram, private key, JWT,
Bearer, `client_secret`, penugasan rahasia generik, dan email. Pindai
mencakup kandidat arsip, berkas untracked `/mnt/d`, patch hermes-agent, dan
seluruh riwayat Visual yang dipush ke geestg. Setelah itu nilai rahasia asli
dicocokkan langsung terhadap arsip.

| Path | Jenis | Tindakan |
| --- | --- | --- |
| `~/.local/share/grun-hermes/{operations-performance,sales-marketing}/config.yaml` | token ruang Hermes (`GRUN_HERMES_ROOM_TOKEN`) | disensor dalam arsip |
| `~/grun-ops/state-backup-*/**/config*.yaml` (18 berkas) | token ruang Hermes | disensor dalam arsip |
| `grun-ops/target3/mock_rust.py:23` | positif palsu (`auth = headers.get(...)`) | disertakan |
| `/mnt/d/grun-ai-office/.claude/skills/graphify/references/update.md:151-152` | positif palsu (`input_tokens`) | disertakan |
| Riwayat Visual: `createLuna({... apiKey: env...})`, URL uji `contoh.invalid` | positif palsu | sudah ada di remote datagrun (privat) |

Pencocokan langsung 4 nilai rahasia asli terhadap arsip menemukan 0 kecocokan.
