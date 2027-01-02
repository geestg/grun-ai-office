#!/usr/bin/env bash
# Restart gateway Operations (port 9121) HANYA lewat PID file yang dicocokkan dengan ss; tanpa pgrep/pkill/environ.
# `hermes webapp` melepaskan diri dari $!, sehingga PID file diisi PID listener dari ss.
# Log berisi tiket masuk: dibuat mode 600 dan tidak dibaca.
set -euo pipefail
umask 077
R="$HOME/grun-ops/run"
old=$(cat "$R/gateway-ops.pid")
lis=$(ss -ltnpH 'sport = :9121' | grep -oE 'pid=[0-9]+' | head -1 | cut -d= -f2 || true)
[[ -n "$lis" && "$lis" == "$old" ]] || { echo "PID file ($old) != ss ($lis); berhenti" >&2; exit 1; }
kill "$old"
for _ in $(seq 150); do ss -ltnH 'sport = :9121' | grep -q . || break; sleep 0.2; done
! ss -ltnH 'sport = :9121' | grep -q . || { echo "9121 masih dipakai" >&2; exit 1; }
log="$R/gateway-ops-$(date +%Y%m%d-%H%M%S).log"
nohup bash "$HOME/grun-ops/run-ops-only.sh" >"$log" 2>&1 </dev/null &
disown
new=""
for _ in $(seq 300); do
  new=$(ss -ltnpH 'sport = :9121' | grep -oE 'pid=[0-9]+' | head -1 | cut -d= -f2 || true)
  [[ -n "$new" ]] && break; sleep 0.2
done
[[ -n "$new" ]] || { echo "gateway baru tidak listen di 9121" >&2; exit 1; }
echo "$new" > "$R/gateway-ops.pid"
code=$(curl -s -m5 -o /dev/null -w '%{http_code}' http://127.0.0.1:9121/ || true)
echo "Gateway $old -> $new (HTTP $code) log=$(basename "$log")"
