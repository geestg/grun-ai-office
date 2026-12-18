#!/usr/bin/env bash
# ============================================================================
# DARURAT: skrip lama rust-core. Melanggar aturan meja Lenovo (hanya Operations).
# ============================================================================
if [[ ! -t 0 ]]; then echo "DIBATALKAN: skrip darurat ini butuh konfirmasi interaktif." >&2; exit 1; fi
echo "PERINGATAN: $(basename "$0") adalah skrip DARURAT lama." >&2
echo "Skrip ini menjalankan hermes/launch.sh dari checkout rust-core, yang memanggil register_rooms.py: MEMBACA dan MENULIS home Sales (config.yaml, .env, profile.yaml) dan memasang symlink/multiplex. Bukan bagian prosedur pemulihan." >&2
echo "Runtime normal Lenovo: ~/grun-ops/run-rust-ops.sh dan ~/grun-ops/run-ops-only.sh." >&2
IFS= read -r -p 'Ketik YA (huruf besar) untuk tetap lanjut: ' _jawab
[[ "$_jawab" == "YA" ]] || { echo "Dibatalkan." >&2; exit 1; }
unset _jawab
# ============================================================================
# Launcher Hermes Operations & Performance (port 9121) sesuai README.
set -euo pipefail
. "$HOME/grun-ops/env.sh"
cd "$HOME/src/grun-ai-office"
exec bash hermes/launch.sh "$HOME/src/hermes-agent" "$HOME/.local/share/grun-hermes" operations-performance
