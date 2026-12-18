#!/usr/bin/env bash
# Restart Rust Operations (port 3001) dengan fixture lain. Proses lama dihentikan HANYA lewat PID file
# yang dicocokkan dengan ss; tanpa pgrep/pkill/environ, tanpa setsid (agar $! = PID biner via exec).
# Pemakaian: ganti_fixture.sh derived/<skenario>
set -euo pipefail
umask 077
fx="$1"
[[ "$fx" =~ ^derived/[a-z-]+$ ]] || { echo "fixture tidak valid" >&2; exit 1; }
R="$HOME/grun-ops/run"
old=$(cat "$R/rust-ops.pid")
lis=$(ss -ltnpH 'sport = :3001' | grep -oE 'pid=[0-9]+' | head -1 | cut -d= -f2 || true)
if [[ -n "$lis" ]]; then
  [[ "$lis" == "$old" ]] || { echo "PID file ($old) != ss ($lis); berhenti" >&2; exit 1; }
  kill "$old"
  for _ in $(seq 50); do ss -ltnH 'sport = :3001' | grep -q . || break; sleep 0.1; done
  ! ss -ltnH 'sport = :3001' | grep -q . || { echo "3001 masih dipakai" >&2; exit 1; }
fi
log="$R/rust-ops-$(date +%Y%m%d-%H%M%S).log"
# Sejak PR #4 masuk main (15 Des 2026): biner dari worktree Operations yang sudah disinkronkan dengan main.
GRUN_OPS_WORKTREE="$HOME/src/grun-ai-office-ops" GRUN_OPS_FIXTURE_WT="$HOME/src/grun-ai-office-ops" \
  GRUN_OPS_FIXTURE="$fx" nohup bash "$HOME/grun-ops/run-rust-ops.sh" >"$log" 2>&1 </dev/null &
new=$!
disown
for _ in $(seq 100); do ss -ltnpH 'sport = :3001' | grep -q "pid=$new," && break; sleep 0.2; done
ss -ltnpH 'sport = :3001' | grep -q "pid=$new," || { echo "Rust baru ($new) tidak listen di 3001; lihat $log" >&2; exit 1; }
echo "$new" > "$R/rust-ops.pid"
echo "Rust $old -> $new fixture=$fx log=$(basename "$log")"
