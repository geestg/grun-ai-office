#!/usr/bin/env bash
# ============================================================================
# DARURAT: skrip lama rust-core. Melanggar aturan meja Lenovo (hanya Operations).
# ============================================================================
if [[ ! -t 0 ]]; then echo "DIBATALKAN: skrip darurat ini butuh konfirmasi interaktif." >&2; exit 1; fi
echo "PERINGATAN: $(basename "$0") adalah skrip DARURAT lama." >&2
echo "Skrip ini memuat rust.env (berisi token Sales asli) dan menjalankan biner rust-core 94375e4. Token Ops di rust.env sudah usang; hanya cocok bila config Operations lama dari backup dikembalikan." >&2
echo "Runtime normal Lenovo: ~/grun-ops/run-rust-ops.sh dan ~/grun-ops/run-ops-only.sh." >&2
IFS= read -r -p 'Ketik YA (huruf besar) untuk tetap lanjut: ' _jawab
[[ "$_jawab" == "YA" ]] || { echo "Dibatalkan." >&2; exit 1; }
unset _jawab
# ============================================================================
# Rust backend GRÜN untuk uji Operations di Lenovo (fixture). Token dimuat dari rust.env, tidak dicetak.
set -euo pipefail
cd "$HOME/src/grun-ai-office"
set -a; . "$HOME/.local/share/grun-hermes/rust.env"; set +a
export GRUN_HERMES_FIXTURE=1 PORT=3001 TASK_DATA_DIR="$HOME/grun-ops/rust-tasks"
exec backend/target/debug/grun-ai-office
