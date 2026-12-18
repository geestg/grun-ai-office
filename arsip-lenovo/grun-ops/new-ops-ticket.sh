#!/usr/bin/env bash
# Terbitkan tiket masuk baru (60 detik, sekali pakai) dari gateway Operations yang sudah berjalan di 9121,
# lalu buka langsung di browser default Windows. Tidak me-restart gateway atau Rust.
# URL hanya ditulis ke log mode 600; tidak dicetak ke terminal.
# Runtime normal Lenovo (hanya Operations): ~/grun-ops/run-rust-ops.sh lalu ~/grun-ops/run-ops-only.sh.
# Skrip lama run-rust.DARURAT-menyentuh-sales.sh dan run-lenovo-launcher.DARURAT-menyentuh-sales.sh
# hanya untuk pemulihan darurat (lihat ops-uluwatu/branch-ops/c8-d9-runtime.md); jangan dipakai rutin.
set -euo pipefail
if ! curl -s -m3 -o /dev/null http://127.0.0.1:9121/; then
    echo "Gateway Operations (9121) belum berjalan. Nyalakan: bash ~/grun-ops/run-rust-ops.sh & bash ~/grun-ops/run-ops-only.sh" >&2
    exit 1
fi
. "$HOME/grun-ops/env.sh"
L="$HOME/grun-ops/logs/hermes-ops-ticket.log"; umask 077
# Sama seperti hermes/launch.sh: kredensial model hanya dari .env home profil.
unset OPENAI_API_KEY OPENAI_BASE_URL OPENAI_API_BASE OLLAMA_API_KEY OLLAMA_HOST LOCAL_LLM_URL
cd "$HOME/src/hermes-agent"
HERMES_HOME="$HOME/.local/share/grun-hermes/operations-performance" .venv/bin/hermes webapp --no-open --skip-build > "$L" 2>&1
url=$(grep -oE 'http://127\.0\.0\.1:9121/webapp/launch#[^ ]+' "$L" | tail -1 || true)
if [[ -z "$url" ]]; then
    echo "Gagal menerbitkan tiket. Periksa $L (mode 600; berisi tiket bila ada, jangan dibagikan)." >&2
    exit 1
fi
PS=/mnt/c/Windows/System32/WindowsPowerShell/v1.0/powershell.exe
if GRUN_TICKET_URL="$url" WSLENV=GRUN_TICKET_URL "$PS" -NoProfile -Command 'Start-Process $env:GRUN_TICKET_URL' >/dev/null 2>&1; then
    echo "Tiket dibuka di browser ($(date '+%H:%M:%S')). Berlaku 60 detik; pakai tab yang baru terbuka itu saja."
else
    echo "Browser tidak bisa dibuka otomatis. Tiket ada di $L (mode 600); buka manual dalam 60 detik." >&2
fi
unset url
inst=$(ps -eo pid,args | awk '/hermes_cli[.]default_plugins|[_]child --run-id/ {print $1}')
[ -z "$inst" ] || echo "PERINGATAN: installer plugin bawaan berjalan (PID $inst) — beri tahu Claude untuk menghentikannya."
