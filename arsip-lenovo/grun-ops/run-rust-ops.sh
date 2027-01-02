#!/usr/bin/env bash
# [PENYIMPANGAN LOKAL] Rust Operations dari worktree operations-performance, fixture, port 3001.
# Token Operations dibaca dari config.yaml home Operations (tidak dicetak). Token Sales = placeholder acak
# per start, hanya di environment proses ini; tidak membaca rust.env dan tidak menyentuh home Sales.
set -euo pipefail
umask 077
. "$HOME/grun-ops/env.sh"
WT="${GRUN_OPS_WORKTREE:-$HOME/src/grun-ai-office-ops}"
cd "$WT"
if [[ -n "${GRUN_OPS_FIXTURE:-}" ]]; then
  [[ "$GRUN_OPS_FIXTURE" =~ ^(derived/)?[a-z-]+$ ]] || { echo "Nama fixture tidak valid" >&2; exit 1; }
  export GRUN_HERMES_OPERATIONS_FIXTURE_FILE="${GRUN_OPS_FIXTURE_WT:-$WT}/rooms/operations-performance/fixtures/$GRUN_OPS_FIXTURE.json"
fi
ops=$("$HOME/src/hermes-agent/.venv/bin/python" -I -c '
from pathlib import Path; from hermes_yaml import roundtrip_yaml
d = roundtrip_yaml().load((Path.home()/".local/share/grun-hermes/operations-performance/config.yaml").read_text())
print(d["mcp_servers"]["grun_reports"]["env"]["GRUN_HERMES_ROOM_TOKEN"])')
ph=$(python3 -I -c 'import secrets; print(secrets.token_urlsafe(36))')
[[ ${#ops} -ge 32 && ${#ph} -ge 32 && "$ops" != "$ph" ]] || { echo "Token tidak valid" >&2; exit 1; }
unset OPENAI_API_KEY GRUN_RUST_OPENAI_API_KEY
export GRUN_HERMES_FIXTURE=1 PORT=3001 TASK_DATA_DIR="$HOME/grun-ops/rust-tasks"
export GRUN_HERMES_OPERATIONS_TOKEN="$ops" GRUN_HERMES_SALES_TOKEN="$ph"
unset ops ph
exec backend/target/debug/grun-ai-office
