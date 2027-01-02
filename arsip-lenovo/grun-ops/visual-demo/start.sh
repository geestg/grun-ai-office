#!/bin/bash
# Menyalakan demo mandiri GRÜN AI Office Visual (npm run dev: backend lokal + mock Luna + Vite :33197).
# Kode akses dibaca dari access-code.txt (izin 600); dibuat acak bila belum ada. Tidak pernah dicetak.
#   start.sh               → latar belakang (setsid/nohup), PID ke pids.txt (cara manual)
#   start.sh --foreground  → tetap di depan (exec npm run dev); dipakai grun-visual-demo.service agar systemd mengawasi proses
set -euo pipefail
MODE="${1:-background}"
D="$HOME/grun-ops/visual-demo"
REPO="$HOME/src/grun-ai-office-visual-standalone"
umask 077
[ -s "$D/access-code.txt" ] || openssl rand -hex 16 > "$D/access-code.txt"
chmod 600 "$D/access-code.txt"
# Backend: 4310 bila bebas; jika tidak, port bebas lain (tidak pernah 3001/9121).
PORT=4310
if ss -ltn | grep -q ":$PORT "; then PORT=$(node -e "const s=require('net').createServer().listen(0,'127.0.0.1',()=>{console.log(s.address().port);s.close()})"); fi
case "$PORT" in 3001|9121) echo "port terlarang" >&2; exit 1;; esac
cd "$REPO"
if [ "$MODE" = "--foreground" ]; then
  echo "== $(date -Is) grun-visual-demo: branch $(git rev-parse --abbrev-ref HEAD) @ $(git rev-parse --short HEAD), backend :$PORT, vite :33197"
  {
    echo "# Demo mandiri Visual lewat systemd (grun-visual-demo.service), dimulai $(date -Is)."
    echo "# Kelola dengan: systemctl --user status|stop|restart grun-visual-demo.service (bukan kill manual)."
    echo "unit-main=$$         # start.sh --foreground → exec npm run dev (MainPID unit)"
    echo "# backend-port=$PORT vite-port=33197"
    echo "# Ops (jangan disentuh): 3001=434, 9121=605"
  } > "$D/pids.txt"
  export ACCESS_CODE="$(cat "$D/access-code.txt")" PORT VITE_PORT=33197 GRUN_NO_DOTENV=1
  exec npm run dev
fi
ACCESS_CODE="$(cat "$D/access-code.txt")" PORT="$PORT" VITE_PORT=33197 GRUN_NO_DOTENV=1 \
  setsid nohup npm run dev >> "$D/dev.log" 2>&1 < /dev/null &
LAUNCH=$!
for i in $(seq 1 60); do ss -ltn | grep -q ":33197 " && ss -ltn | grep -q ":$PORT " && break; sleep 0.5; done
VITE=$(ss -ltnp | grep ":33197 " | grep -o 'pid=[0-9]*' | head -1 | cut -d= -f2)
BACK=$(ss -ltnp | grep ":$PORT " | grep -o 'pid=[0-9]*' | head -1 | cut -d= -f2)
{
  echo "# Demo mandiri Visual, dimulai $(date -Is). Hentikan: kill \$(grep -o '^[a-z-]*=[0-9]*' $D/pids.txt | cut -d= -f2)"
  echo "npm=$LAUNCH        # npm run dev (pemimpin sesi setsid)"
  echo "sh=$(ps -o pid= --ppid "$LAUNCH" | tr -d ' ' | head -1)         # sh -c node scripts/dev.mjs"
  echo "dev-node=$BACK     # node scripts/dev.mjs: backend lokal :$PORT + mock Luna (port loopback acak)"
  echo "vite=$VITE         # node vite :33197"
  echo "# backend-port=$PORT vite-port=33197"
  echo "# Ops (jangan disentuh): 3001=434, 9121=605"
} > "$D/pids.txt"
echo "npm=$LAUNCH dev-node=$BACK (port $PORT) vite=$VITE (port 33197)"
