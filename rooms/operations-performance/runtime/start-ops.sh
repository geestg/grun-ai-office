#!/usr/bin/env bash
# Start runtime Operations & Performance (Rust + gateway Hermes webapp) secara idempoten.
# Aman dijalankan berulang dan bersamaan: satu kunci (flock) per run dir, komponen hanya dijalankan bila
# port-nya kosong, dan port yang terisi proses lain tidak pernah disentuh.
#
# Port dan ruang dibaca dari config.yaml home Operations (satu sumber kebenaran):
#   webapp.port                                        -> port gateway
#   mcp_servers.grun_reports.env.GRUN_HERMES_RUST_URL  -> port Rust (harus 127.0.0.1)
#   mcp_servers.grun_reports.env.GRUN_HERMES_ROOM      -> harus operations-performance
# Rust selalu berjalan dengan fixture sintetis (Tahap 4 data nyata belum disetujui).
#
# Variabel (semuanya opsional):
#   GRUN_OPS_HOME     home Hermes Operations   (bawaan ~/.local/share/grun-hermes/operations-performance)
#   GRUN_OPS_WT       checkout yang berisi biner Rust (bawaan: repo tempat skrip ini berada). Skrip TIDAK build.
#   GRUN_OPS_HERMES   checkout Hermes dengan .venv dan dist-webapp (bawaan ~/src/hermes-agent)
#   GRUN_OPS_RUN_DIR  PID file, kunci, dan log (bawaan ~/grun-ops/run)
#   GRUN_OPS_TASK_DIR TASK_DATA_DIR Rust       (bawaan ~/grun-ops/rust-tasks)
#   GRUN_OPS_FIXTURE  fixture di rooms/operations-performance/fixtures (bawaan derived/lengkap)
#
# Tidak memakai pgrep/pkill/environ. Token tidak dicetak dan tidak masuk cmdline. Log (berisi tiket
# masuk webapp) dibuat mode 600 dan tidak pernah dicetak atau dibaca oleh skrip ini.
# Exit 0 = Rust dan gateway jalan, gateway memegang home Operations, HTTP webapp 200, laporan Rust 200 dengan fixture sesuai.
set -euo pipefail
umask 077

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
OPS_HOME="${GRUN_OPS_HOME:-$HOME/.local/share/grun-hermes/operations-performance}"
WT="${GRUN_OPS_WT:-$(cd "$here/../../.." && pwd)}"
HERMES="${GRUN_OPS_HERMES:-$HOME/src/hermes-agent}"
R="${GRUN_OPS_RUN_DIR:-$HOME/grun-ops/run}"
TASKS="${GRUN_OPS_TASK_DIR:-$HOME/grun-ops/rust-tasks}"
FX="${GRUN_OPS_FIXTURE:-derived/lengkap}"
BIN="$WT/backend/target/debug/grun-ai-office"
PY="$HERMES/.venv/bin/python"
ROOM=operations-performance

die() { echo "$*" >&2; exit 1; }

# --- Pemeriksaan awal: hanya profil Operations, tanpa jejak Sales ---
[[ "$FX" =~ ^(derived/)?[a-z-]+$ ]] || die "Nama fixture tidak valid"
FX_FILE="$WT/rooms/operations-performance/fixtures/$FX.json"
[[ -f "$FX_FILE" ]] || die "Fixture tidak ada: $FX"
[[ -f "$OPS_HOME/config.yaml" ]] || die "config.yaml home Operations tidak ada"
[[ "$(basename "$OPS_HOME")" != sales-marketing ]] || die "Home Sales ditolak"
[[ ! -e "$OPS_HOME/profiles/sales-marketing" ]] || die "Symlink profil Sales ada di home Operations; berhenti"
[[ -x "$PY" && -x "$HERMES/.venv/bin/hermes" && -f "$HERMES/apps/desktop/dist-webapp/index.html" ]] \
  || die "Venv Hermes atau bundle webapp belum siap di $HERMES"

mkdir -p "$R" "$TASKS"
# Satu peluncur pada satu waktu. Peluncur kedua menunggu lalu melihat layanan yang sudah jalan.
exec 9>"$R/start-ops.lock"
flock -w 180 9 || die "Kunci $R/start-ops.lock tidak didapat dalam 180 detik"

# Baca ruang dan port (bukan token) dari config.
cfg=$("$PY" -I - "$OPS_HOME/config.yaml" <<'PY'
import sys
from pathlib import Path
from urllib.parse import urlsplit
from hermes_yaml import roundtrip_yaml
d = roundtrip_yaml().load(Path(sys.argv[1]).read_text())
env = d["mcp_servers"]["grun_reports"]["env"]
u = urlsplit(env["GRUN_HERMES_RUST_URL"])
w = d["webapp"]
ok = (env["GRUN_HERMES_ROOM"] == "operations-performance" and u.hostname == "127.0.0.1" and u.port
      and w.get("enabled") is True and str(w.get("host", "127.0.0.1")) == "127.0.0.1" and int(w["port"]))
if not ok:
    sys.exit("config bukan profil Operations lokal (room/host/port/webapp)")
print(env["GRUN_HERMES_ROOM"]); print(u.port); print(int(w["port"]))
PY
) || die "config.yaml home Operations tidak lolos pemeriksaan"
{ read -r room; read -r RUST_PORT; read -r WEB_PORT; } <<<"$cfg"
[[ "$room" == "$ROOM" && "$RUST_PORT" =~ ^[0-9]+$ && "$WEB_PORT" =~ ^[0-9]+$ && "$RUST_PORT" != "$WEB_PORT" ]] \
  || die "Port atau ruang tidak valid"

read_token() {
  "$PY" -I - "$OPS_HOME/config.yaml" <<'PY'
import sys
from pathlib import Path
from hermes_yaml import roundtrip_yaml
d = roundtrip_yaml().load(Path(sys.argv[1]).read_text())
print(d["mcp_servers"]["grun_reports"]["env"]["GRUN_HERMES_ROOM_TOKEN"])
PY
}

# Keberadaan listener (ss -ltnH, tanpa -p) dipisah dari PID pemiliknya (ss -ltnpH). Bila ss gagal, berhenti.
has_listener() { local out; out=$(ss -ltnH "sport = :$1") || die "ss gagal untuk port $1"; [[ -n "$out" ]]; }
pid_on() { ss -ltnpH "sport = :$1" | grep -oE 'pid=[0-9]+' | head -1 | cut -d= -f2 || true; }
# Rust: exe = biner checkout ini. Gateway: cmdline Hermes plus berkas terbuka di home Operations
# (hanya nama path lewat readlink). Listener adalah proses `hermes_cli.main ... gateway run`.
is_ops_rust() { [[ "$(readlink -f "/proc/$1/exe" 2>/dev/null)" == "$(readlink -f "$BIN")" ]]; }
is_ops_gateway() {
  tr '\0' ' ' <"/proc/$1/cmdline" 2>/dev/null | grep -qE 'hermes(_cli\.main| webapp)' || return 1
  local f; for f in /proc/"$1"/fd/*; do [[ "$(readlink "$f" 2>/dev/null)" == "$OPS_HOME/"* ]] && return 0; done
  return 1
}
wait_listen() { local p=""; for _ in $(seq "$2"); do p=$(pid_on "$1"); [[ -n "$p" ]] && break; sleep 0.2; done; echo "$p"; }
stamp() { date +%Y%m%d-%H%M%S; }
# owner <port> <cek>: kosong bila tidak ada listener; PID bila listener milik proses Operations yang dikenal.
# Listener tanpa PID yang terbaca (mis. milik user lain) atau milik proses lain: berhenti, tidak disentuh.
owner() {
  has_listener "$1" || return 0
  local p; p=$(pid_on "$1")
  [[ -n "$p" ]] || die "$1 dipakai listener yang PID pemiliknya tidak terbaca; tidak disentuh"
  "$2" "$p" || die "$1 dipakai proses lain (pid $p); tidak disentuh"
  echo "$p"
}

# Kedua port diperiksa sebelum apa pun dijalankan.
rust_cur=$(owner "$RUST_PORT" is_ops_rust) || exit 1
web_cur=$(owner "$WEB_PORT" is_ops_gateway) || exit 1

# --- Rust ---
if [[ -n "$rust_cur" ]]; then
  echo "$rust_cur" >"$R/rust-ops.pid"; echo "Rust sudah jalan (pid $rust_cur, port $RUST_PORT)"
else
  [[ -x "$BIN" ]] || die "Biner Rust belum ada; build dulu di $WT (cargo build --locked)"
  log="$R/rust-ops-$(stamp).log"
  (
    cd "$WT"
    tok=$(read_token); ph=$(python3 -I -c 'import secrets; print(secrets.token_urlsafe(36))')
    [[ ${#tok} -ge 32 && ${#ph} -ge 32 && "$tok" != "$ph" ]] || { echo "Token tidak valid" >&2; exit 1; }
    unset OPENAI_API_KEY GRUN_RUST_OPENAI_API_KEY
    # Token Sales = placeholder acak per start; tidak membaca home atau token Sales.
    GRUN_HERMES_OPERATIONS_TOKEN="$tok" GRUN_HERMES_SALES_TOKEN="$ph" \
    GRUN_HERMES_FIXTURE=1 GRUN_HERMES_OPERATIONS_FIXTURE_FILE="$FX_FILE" \
    PORT="$RUST_PORT" TASK_DATA_DIR="$TASKS" \
      nohup "$BIN" >"$log" 2>&1 </dev/null 9>&- &
    disown
  )
  new=$(wait_listen "$RUST_PORT" 100)
  [[ -n "$new" ]] && is_ops_rust "$new" || die "Rust tidak listen di $RUST_PORT; lihat $(basename "$log")"
  echo "$new" >"$R/rust-ops.pid"; echo "Rust dijalankan (pid $new, port $RUST_PORT, fixture $FX)"
fi

# Verifikasi fixture untuk Rust baru maupun Rust yang dipakai ulang, sebelum memulai gateway.
# Header dikirim lewat stdin agar token tidak muncul di cmdline.
rep=$(read_token | sed 's/^/Authorization: Bearer /' | curl -s -m5 -H @- -w '\n%{http_code}' \
  "http://127.0.0.1:$RUST_PORT/api/hermes/rooms/$ROOM/report" || true)
rcode=${rep##*$'\n'}
[[ "$rcode" == 200 ]] || die "Laporan Rust $RUST_PORT=$rcode"
fid=$(printf '%s' "${rep%$'\n'*}" | python3 -I -c '
import json
from pathlib import Path
import sys

expected = json.loads(Path(sys.argv[1]).read_text(encoding="utf-8"))
actual = json.load(sys.stdin)
if (
    expected.get("room") != "operations-performance"
    or expected.get("synthetic") is not True
    or not isinstance(expected.get("fixture_id"), str)
    or not expected["fixture_id"]
    or actual != expected
):
    sys.exit(1)
print(expected["fixture_id"])
' "$FX_FILE" 2>/dev/null) || die "Laporan Rust tidak cocok dengan fixture $FX; proses yang ada tidak dihentikan"

# --- Gateway Hermes webapp (home Operations) ---
web_cur=$(owner "$WEB_PORT" is_ops_gateway) || exit 1   # periksa ulang setelah Rust
if [[ -n "$web_cur" ]]; then
  echo "$web_cur" >"$R/gateway-ops.pid"; echo "Gateway sudah jalan (pid $web_cur, port $WEB_PORT)"
else
  log="$R/gateway-ops-$(stamp).log"
  (
    cd "$HERMES"
    unset OPENAI_API_KEY OPENAI_BASE_URL OPENAI_API_BASE OLLAMA_API_KEY OLLAMA_HOST LOCAL_LLM_URL HERMES_DUMP_REQUESTS
    HERMES_HOME="$OPS_HOME" HERMES_WEBAPP_DIST="$HERMES/apps/desktop/dist-webapp" \
      nohup .venv/bin/hermes webapp --no-open --skip-build >"$log" 2>&1 </dev/null 9>&- &
    disown
  )
  new=$(wait_listen "$WEB_PORT" 300)
  [[ -n "$new" ]] || die "Gateway tidak listen di $WEB_PORT (log mode 600, tidak dicetak)"
  echo "$new" >"$R/gateway-ops.pid"; echo "Gateway dijalankan (pid $new, port $WEB_PORT)"
fi

# --- Siap dipakai ---
gw=$(cat "$R/gateway-ops.pid")
is_ops_gateway "$gw" || die "Gateway $gw tidak memegang home Operations"
# Gateway bisa menjawab 503 selama pemanasan; tunggu sampai 200 (maks. ~30 detik).
code=""
for _ in $(seq 60); do
  code=$(curl -s -m3 -o /dev/null -w '%{http_code}' "http://127.0.0.1:$WEB_PORT/" || true)
  [[ "$code" == 200 ]] && break; sleep 0.5
done
[[ "$code" == 200 ]] || die "HTTP $WEB_PORT=$code (belum siap)"
echo "Selesai: rust=$(cat "$R/rust-ops.pid") gateway=$gw HTTP $WEB_PORT=$code laporan=$rcode fixture=$fid profil=$ROOM"
