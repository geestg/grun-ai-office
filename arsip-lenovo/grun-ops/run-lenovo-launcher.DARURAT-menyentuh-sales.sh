#!/usr/bin/env bash
# ============================================================================
# DARURAT: skrip lama rust-core. Melanggar aturan meja Lenovo (hanya Operations).
# ============================================================================
if [[ ! -t 0 ]]; then echo "DIBATALKAN: skrip darurat ini butuh konfirmasi interaktif." >&2; exit 1; fi
echo "PERINGATAN: $(basename "$0") adalah skrip DARURAT lama." >&2
echo "Launcher ini menjalankan hermes/register_rooms.py yang MEMBACA dan MENULIS home Sales (config.yaml, .env, profile.yaml) dan menyalakan multiplex dua ruang. Pakai hanya untuk pemulihan darurat sesuai branch-ops/c8-d9-runtime.md." >&2
echo "Runtime normal Lenovo: ~/grun-ops/run-rust-ops.sh dan ~/grun-ops/run-ops-only.sh." >&2
IFS= read -r -p 'Ketik YA (huruf besar) untuk tetap lanjut: ' _jawab
[[ "$_jawab" == "YA" ]] || { echo "Dibatalkan." >&2; exit 1; }
unset _jawab
# ============================================================================
# Launcher dua ruang Lenovo (Operations default, port 9121). Log berisi tautan masuk: jangan disalin.
set -euo pipefail
umask 077
. "$HOME/grun-ops/env.sh"
cd "$HOME/src/grun-ai-office"
export HERMES_CHECKOUT="$HOME/src/hermes-agent" GRUN_HERMES_STATE="$HOME/.local/share/grun-hermes"
exec bash hermes/launch.sh "$HERMES_CHECKOUT" "$GRUN_HERMES_STATE" lenovo
