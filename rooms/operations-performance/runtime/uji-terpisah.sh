#!/usr/bin/env bash
# Uji start-ops.sh pada runtime Operations TERPISAH (home, port, run dir, task dir sendiri; fixture sintetis).
# Runtime Operations yang sedang dipakai tidak disentuh: port uji wajib berbeda dari port di config home
# Operations, dan hanya proses yang dibuat uji ini (dikenali dari port uji + home uji) yang dihentikan.
#
#   uji-terpisah.sh <dir-uji-baru> [port-rust=3011] [port-web=9131]
#
# Home uji dibuat oleh buat-home-uji.py dari profile.example.yaml dengan token SINTETIS acak dan port uji.
# Tidak ada yang disalin dari home Operations/Sales live (config live hanya dibaca untuk nomor port).
# Tanpa .env, tanpa kunci model, tanpa state.db. Dir uji dihapus di akhir. Butuh biner Rust di GRUN_OPS_WT.
set -uo pipefail
umask 077
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
START="$here/start-ops.sh"
D="${1:?dir uji}"; RP="${2:-3011}"; WP="${3:-9131}"
LIVE_HOME="${GRUN_OPS_LIVE_HOME:-$HOME/.local/share/grun-hermes/operations-performance}"
HERMES="${GRUN_OPS_HERMES:-$HOME/src/hermes-agent}"
export GRUN_OPS_WT="${GRUN_OPS_WT:-$(cd "$here/../../.." && pwd)}"
BIN="$(readlink -f "$GRUN_OPS_WT/backend/target/debug/grun-ai-office")"
PY="$HERMES/.venv/bin/python"

[[ ! -e "$D" ]] || { echo "Dir uji harus belum ada: $D" >&2; exit 2; }
[[ -x "$BIN" ]] || { echo "Biner Rust tidak ada di $GRUN_OPS_WT" >&2; exit 2; }
mkdir -p "$D"; D="$(cd "$D" && pwd)"
H="$D/operations-performance"; RUN="$D/run"; mkdir -p "$RUN"

lulus=0; gagal=0
ok()  { echo "LULUS  $*"; lulus=$((lulus+1)); }
bad() { echo "GAGAL  $*"; gagal=$((gagal+1)); }
pid_on() { ss -ltnpH "sport = :$1" | grep -oE 'pid=[0-9]+' | head -1 | cut -d= -f2 || true; }
n_rust() { local n=0 p; for p in /proc/[0-9]*; do [[ "$(readlink -f "$p/exe" 2>/dev/null)" == "$BIN" ]] && n=$((n+1)); done; echo $n; }
# Proses (milik user ini) yang memegang berkas di home uji. Cocokkan lewat <<<, bukan pipa ke grep -q
# (dengan pipefail, SIGPIPE pada penulis membuat pipa gagal).
pids_home() { local p f; for p in /proc/[0-9]*; do for f in "$p"/fd/*; do
  [[ "$(readlink "$f" 2>/dev/null)" == "$1/"* ]] && { echo "${p#/proc/}"; break; }; done; done 2>/dev/null; }
n_gateway() { local n=0 p; for p in $(pids_home "$H"); do
  tr '\0' ' ' <"/proc/$p/cmdline" 2>/dev/null | grep -q 'gateway run' && n=$((n+1)); done; echo $n; }

# Home uji dari profile.example.yaml; tolak port yang sama dengan runtime live.
mkcfg() { # home room
  python3 -I "$here/buat-home-uji.py" "$1" "$RP" "$WP" --room "$2" --live-config "$LIVE_HOME/config.yaml" >/dev/null
}

run_start() { GRUN_OPS_HOME="$H" GRUN_OPS_RUN_DIR="$RUN" GRUN_OPS_TASK_DIR="$D/tasks" GRUN_OPS_HERMES="$HERMES" \
  GRUN_OPS_FIXTURE="${FX:-derived/lengkap}" "$START"; }

stop_test() { # hanya proses uji: listener port uji yang memegang home uji / exe biner, lalu sisa di home uji
  local p
  p=$(pid_on "$WP"); [[ -n "$p" ]] && grep -qx "$p" <<<"$(pids_home "$H")" && kill "$p"
  p=$(pid_on "$RP"); [[ -n "$p" && "$(readlink -f /proc/$p/exe 2>/dev/null)" == "$BIN" ]] && kill "$p"
  for _ in $(seq 50); do [[ -z "$(pid_on "$WP")$(pid_on "$RP")$(pids_home "$H")" ]] && break; sleep 0.2; done
  for p in $(pids_home "$H"); do kill "$p" 2>/dev/null; done; sleep 1
}

for p in "$RP" "$WP"; do [[ -z "$(pid_on "$p")" ]] || { echo "Port uji $p sudah dipakai" >&2; rm -rf "$D"; exit 2; }; done
mkcfg "$H" operations-performance || { rm -rf "$D"; exit 2; }
rust0=$(n_rust)
echo "Runtime uji: home=$H rust=$RP web=$WP fixture=derived/lengkap (biner Rust yang sudah jalan: $rust0)"

# 1. Peluncuran dingin lewat unit systemd user sementara (pola yang sama dengan grun-ops.service).
U=grun-ops-uji-$$
t0=$(date +%s)
systemd-run --user --quiet --wait --collect --unit="$U" -p Type=oneshot -p KillMode=process -p TimeoutStartSec=240 \
  --setenv=GRUN_OPS_HOME="$H" --setenv=GRUN_OPS_RUN_DIR="$RUN" --setenv=GRUN_OPS_TASK_DIR="$D/tasks" \
  --setenv=GRUN_OPS_HERMES="$HERMES" --setenv=GRUN_OPS_WT="$GRUN_OPS_WT" "$START"
rc=$?; t1=$(date +%s)
out=$(journalctl --user -u "$U" -o cat --since "@$t0" 2>/dev/null | grep -E '^(Rust|Gateway|Selesai)' || true)
echo "$out" | sed 's/^/       /'
[[ $rc == 0 && "$out" == *"Rust dijalankan"* && "$out" == *"Gateway dijalankan"* && "$out" == *"laporan=200 fixture=OPS-UL-FX-LENGKAP profil=operations-performance"* ]] \
  && ok "1 unit systemd: dingin -> Rust + gateway jalan, HTTP 200, laporan fixture, $((t1-t0)) s" || bad "1 unit systemd (rc=$rc)"
rp1=$(pid_on "$RP"); wp1=$(pid_on "$WP")
[[ -n "$rp1" && -n "$wp1" ]] && ok "1b proses tetap hidup setelah unit oneshot selesai (KillMode=process)" || bad "1b proses mati bersama unit"
grep -qx "$wp1" <<<"$(pids_home "$H")" && ! grep -qx "$wp1" <<<"$(pids_home "$LIVE_HOME")" \
  && ok "1c gateway $wp1 memegang home Operations uji, bukan home live" || bad "1c profil gateway"

# 2. Dijalankan dua kali lagi berurutan: tidak ada proses baru.
o2=$(run_start 2>&1); o3=$(run_start 2>&1)
[[ "$o2$o3" != *dijalankan* && $(grep -c 'sudah jalan' <<<"$o2$o3") == 4 && "$(pid_on "$RP")/$(pid_on "$WP")" == "$rp1/$wp1" \
   && $(n_rust) == $((rust0+1)) && $(n_gateway) == 1 ]] \
  && ok "2 dua kali berurutan: 'sudah jalan', PID tetap $rp1/$wp1, Rust +1, gateway 1" || bad "2 berurutan: $o2 | $o3"

# 2b. Rust yang dipakai ulang masih melayani fixture awal. Pilihan lain harus ditolak.
o2b=$(FX=derived/terlambat run_start 2>&1); r2b=$?
[[ $r2b == 1 && "$o2b" == *"Laporan Rust tidak cocok dengan fixture derived/terlambat"* \
   && "$(pid_on "$RP")/$(pid_on "$WP")" == "$rp1/$wp1" ]] \
   && ok "2b fixture lama ditolak, PID Rust dan gateway tetap" || bad "2b fixture lama: $o2b"

# 3. Dua peluncur bersamaan dari keadaan dingin: tepat satu set proses.
stop_test
[[ -z "$(pid_on "$RP")$(pid_on "$WP")" && $(n_rust) == "$rust0" ]] && ok "3a runtime uji dihentikan (live tidak tersentuh)" || bad "3a stop"
run_start >"$D/a.out" 2>&1 & a=$!; run_start >"$D/b.out" 2>&1 & b=$!
wait $a; ra=$?; wait $b; rb=$?
ab=$(cat "$D/a.out" "$D/b.out")
[[ $ra == 0 && $rb == 0 && $(grep -c 'Rust dijalankan' <<<"$ab") == 1 && $(grep -c 'Gateway dijalankan' <<<"$ab") == 1 \
   && $(n_rust) == $((rust0+1)) && $(n_gateway) == 1 ]] \
  && ok "3b dua peluncur bersamaan: 1x dijalankan + 1x sudah jalan, Rust +1, gateway 1" || bad "3b bersamaan: $ab"

# 4. Port terisi proses asing: skrip menolak dan tidak menyentuhnya.
stop_test
python3 -m http.server "$RP" --bind 127.0.0.1 >/dev/null 2>&1 & asing=$!
for _ in $(seq 25); do [[ -n "$(pid_on "$RP")" ]] && break; sleep 0.2; done
o4=$(run_start 2>&1); r4=$?
kill -0 "$asing" 2>/dev/null && [[ $r4 != 0 && "$o4" == *"dipakai proses lain"* && $(n_rust) == "$rust0" && -z "$(pid_on "$WP")" ]] \
  && ok "4 port $RP dipakai proses asing: exit $r4, proses asing tetap hidup, tidak ada yang dijalankan" || bad "4 asing: $o4"
kill "$asing"; wait "$asing" 2>/dev/null

# 4b. Port web dipakai proses asing: ditolak sebelum Rust dijalankan (kedua port diperiksa dulu).
python3 -m http.server "$WP" --bind 127.0.0.1 >/dev/null 2>&1 & asing=$!
for _ in $(seq 25); do [[ -n "$(pid_on "$WP")" ]] && break; sleep 0.2; done
o4=$(run_start 2>&1); r4=$?
kill -0 "$asing" 2>/dev/null && [[ $r4 != 0 && "$o4" == *"$WP dipakai proses lain"* && $(n_rust) == "$rust0" && -z "$(pid_on "$RP")" ]] \
  && ok "4b port $WP dipakai proses asing: exit $r4, Rust tidak dijalankan" || bad "4b asing web: $o4"
kill "$asing"; wait "$asing" 2>/dev/null

# 4c/4d. Listener tanpa PID yang bisa diverifikasi (mis. milik user lain): stub ss di PATH melaporkan
# listener di port uji tanpa users:(...), juga untuk ss -ltnpH. Skrip harus menolak dan tidak menjalankan apa pun.
REAL_SS="$(command -v ss)"; STUB="$D/stub-bin"; mkdir -p "$STUB"
cat >"$STUB/ss" <<STUBSS
#!/usr/bin/env bash
if [[ "\$*" == *"sport = :\$STUB_PORT"* ]]; then echo "LISTEN 0 128 127.0.0.1:\$STUB_PORT 0.0.0.0:*"; exit 0; fi
exec "$REAL_SS" "\$@"
STUBSS
chmod 700 "$STUB/ss"
for c in "4c:$RP" "4d:$WP"; do
  id=${c%%:*}; port=${c#*:}
  o=$(STUB_PORT="$port" PATH="$STUB:$PATH" run_start 2>&1); r=$?
  [[ $r != 0 && "$o" == *"$port dipakai listener yang PID pemiliknya tidak terbaca"* && "$o" != *dijalankan* \
     && $(n_rust) == "$rust0" && -z "$(pid_on "$RP")$(pid_on "$WP")" && -z "$(pids_home "$H")" ]] \
    && ok "$id listener tanpa PID di $port: exit $r, tidak ada yang dijalankan" || bad "$id tanpa PID: $o"
done

# 5. Config bukan ruang Operations: ditolak sebelum menjalankan apa pun.
H_ok="$H"; H="$D/ruang-salah"; mkdir -p "$H"; mkcfg "$H" sales-marketing
o5=$(run_start 2>&1); r5=$?
[[ $r5 != 0 && "$o5" == *"tidak lolos pemeriksaan"* && -z "$(pid_on "$RP")$(pid_on "$WP")" ]] \
  && ok "5 config ruang sales-marketing ditolak (exit $r5), tidak ada proses" || bad "5 ruang salah: $o5"
H="$H_ok"

# 6. Saklar mati autostart: ConditionPathExists=! membuat unit dilewati.
touch "$D/NO-AUTOSTART"
systemd-run --user --quiet --wait --collect --unit="$U-mati" -p Type=oneshot -p ConditionPathExists="!$D/NO-AUTOSTART" \
  --setenv=GRUN_OPS_HOME="$H" --setenv=GRUN_OPS_RUN_DIR="$RUN" "$START"; r6=$?
[[ $r6 == 0 && -z "$(pid_on "$RP")$(pid_on "$WP")" ]] && ok "6 file NO-AUTOSTART: unit dilewati, tidak ada proses" || bad "6 saklar (rc=$r6)"

stop_test
[[ -z "$(pids_home "$D")" && $(n_rust) == "$rust0" ]] && ok "7 bersih: tidak ada proses uji tersisa" || bad "7 sisa proses"
rm -rf "$D"
echo "Hasil: $lulus lulus, $gagal gagal"
[[ $gagal == 0 ]]
