#!/usr/bin/env bash
# Start Operations & Performance (Lenovo) setelah reboot. Idempoten: aman dijalankan berulang.
#   - Rust 127.0.0.1:3001 (fixture derived/lengkap, biner dari worktree Operations; skrip ini TIDAK build)
#   - Gateway Hermes webapp 127.0.0.1:9121 (home Operations)
# Komponen hanya dijalankan bila port-nya kosong. Bila port terisi oleh proses Operations yang dikenal,
# PID file diisi dari ss. Bila terisi proses lain, skrip berhenti tanpa menyentuhnya.
# Tidak memakai pgrep/pkill/environ. Log (berisi tiket) dibuat mode 600 dan tidak pernah dicetak/dibaca.
set -euo pipefail
umask 077
R="$HOME/grun-ops/run"
WT="$HOME/src/grun-ai-office-ops"
BIN="$WT/backend/target/debug/grun-ai-office"
FX="derived/lengkap"
mkdir -p "$R"

pid_on() { ss -ltnpH "sport = :$1" | grep -oE 'pid=[0-9]+' | head -1 | cut -d= -f2 || true; }

# Kenali pemilik port tanpa environ: exe untuk Rust; untuk gateway, cmdline Hermes (tanpa rahasia) plus
# path file terbuka (hanya nama path lewat readlink, bukan isinya) di home Operations.
# Listener 9121 adalah proses anak `hermes_cli.main ... gateway run` yang dilepas oleh `hermes webapp`.
OPS_HOME="$HOME/.local/share/grun-hermes/operations-performance"
is_ops_rust() { [[ "$(readlink -f "/proc/$1/exe" 2>/dev/null)" == "$BIN" ]]; }
is_ops_gateway() {
  tr '\0' ' ' <"/proc/$1/cmdline" 2>/dev/null | grep -qE 'hermes(_cli\.main| webapp)' || return 1
  local f; for f in /proc/"$1"/fd/*; do [[ "$(readlink "$f" 2>/dev/null)" == "$OPS_HOME/"* ]] && return 0; done; return 1
}

wait_listen() { # port, jumlah percobaan x 0,2 detik
  local p=""; for _ in $(seq "$2"); do p=$(pid_on "$1"); [[ -n "$p" ]] && break; sleep 0.2; done; echo "$p"
}

# --- Rust 3001 ---
cur=$(pid_on 3001)
if [[ -n "$cur" ]]; then
  is_ops_rust "$cur" || { echo "3001 dipakai proses lain (pid $cur); tidak disentuh" >&2; exit 1; }
  echo "$cur" >"$R/rust-ops.pid"; echo "Rust sudah jalan (pid $cur)"
else
  [[ -x "$BIN" ]] || { echo "Biner Rust belum ada; build dulu di $WT (npm test / cargo build --locked)" >&2; exit 1; }
  log="$R/rust-ops-$(date +%Y%m%d-%H%M%S).log"
  GRUN_OPS_WORKTREE="$WT" GRUN_OPS_FIXTURE_WT="$WT" GRUN_OPS_FIXTURE="$FX" \
    nohup bash "$HOME/grun-ops/run-rust-ops.sh" >"$log" 2>&1 </dev/null &
  disown
  new=$(wait_listen 3001 100)
  [[ -n "$new" ]] && is_ops_rust "$new" || { echo "Rust tidak listen di 3001; lihat $(basename "$log")" >&2; exit 1; }
  echo "$new" >"$R/rust-ops.pid"; echo "Rust dijalankan (pid $new, fixture $FX)"
fi

# --- Gateway 9121 ---
cur=$(pid_on 9121)
if [[ -n "$cur" ]]; then
  is_ops_gateway "$cur" || { echo "9121 dipakai proses lain (pid $cur); tidak disentuh" >&2; exit 1; }
  echo "$cur" >"$R/gateway-ops.pid"; echo "Gateway sudah jalan (pid $cur)"
else
  log="$R/gateway-ops-$(date +%Y%m%d-%H%M%S).log"
  nohup bash "$HOME/grun-ops/run-ops-only.sh" >"$log" 2>&1 </dev/null &
  disown
  new=$(wait_listen 9121 300)
  [[ -n "$new" ]] || { echo "Gateway tidak listen di 9121 (log mode 600, tidak dicetak)" >&2; exit 1; }
  echo "$new" >"$R/gateway-ops.pid"; echo "Gateway dijalankan (pid $new)"
fi

# Gateway bisa menjawab 503 selama pemanasan; tunggu sampai 200 (maks. ~30 detik).
code=""
for _ in $(seq 60); do
  code=$(curl -s -m3 -o /dev/null -w '%{http_code}' http://127.0.0.1:9121/ || true)
  [[ "$code" == 200 ]] && break; sleep 0.5
done
echo "Selesai: rust=$(cat "$R/rust-ops.pid") gateway=$(cat "$R/gateway-ops.pid") HTTP 9121=$code"
