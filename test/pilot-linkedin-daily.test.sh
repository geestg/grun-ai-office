#!/usr/bin/env bash
set -euo pipefail

repo="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
sandbox="$(mktemp -d)"
trap 'rm -rf -- "$sandbox"' EXIT
mkdir -p -- "$sandbox"/{scripts,data,bin}
cp -- "$repo/scripts/pilot-linkedin-daily.sh" "$sandbox/scripts/"
cat > "$sandbox/bin/cargo" <<'CARGO'
#!/usr/bin/env bash
set -euo pipefail
printf '%s\n' "${@:7}"
[[ ${CARGO_FAIL:-0} == 0 ]]
CARGO
chmod +x "$sandbox/bin/cargo"
export PATH="$sandbox/bin:$PATH"

script="$sandbox/scripts/pilot-linkedin-daily.sh"
cursor="$sandbox/data/pilot-linkedin-daily.last-success"
printf '2026-12-02\n' > "$cursor"
output="$(bash "$script" --dry-run --snapshot sample.json --as-of '2026-12-04T08:00:00+08:00')"
[[ "$output" == *'Batas tanggal laporan UTC: 2026-12-03'* ]]
[[ "$output" == *$'\n--dry-run\n--snapshot\nsample.json\n2026-12-03\n2026-12-03' ]]
[[ "$(<"$cursor")" == 2026-12-02 ]]
[[ ! -e "$sandbox/data/pilot-linkedin-daily.lock" ]]

if CARGO_FAIL=1 bash "$script" --dry-run --as-of '2026-12-04T08:00:00+08:00' > /dev/null; then
    printf 'A failed report unexpectedly returned success.\n' >&2
    exit 1
fi
[[ "$(<"$cursor")" == 2026-12-02 ]]

# Before 08:00 WITA the latest complete UTC day is still two WITA dates back.
output="$(bash "$script" --dry-run --as-of '2026-12-04T07:59:59+08:00')"
[[ "$output" == *'Batas tanggal laporan UTC: 2026-12-02'* ]]

# Exercise the write-side cursor logic with a local stub in place of Cargo.
cat > "$sandbox/bin/date" <<'DATE'
#!/usr/bin/env bash
if [[ "$*" == '-u -d yesterday +%F' ]]; then
    printf '%s\n' "$MOCK_DUE"
else
    exec /usr/bin/date "$@"
fi
DATE
cat > "$sandbox/bin/cargo" <<'CARGO'
#!/usr/bin/env bash
set -euo pipefail
day="${@: -1}"
printf '%s\n' "$day" >> "$MOCK_REPORTS"
if [[ "$day" == "${MOCK_FAIL_DATE:-}" ]]; then
    printf 'Data Windsor belum lengkap (status: incomplete).\n' >&2
    exit 19
fi
printf 'Kedua laporan lolos pembacaan ulang.\n'
CARGO
chmod +x "$sandbox/bin/date" "$sandbox/bin/cargo"
export MOCK_REPORTS="$sandbox/reports"
rm -- "$cursor"
retry="$sandbox/data/pilot-linkedin-daily.retry"
status=0
output="$(MOCK_DUE=2026-12-03 MOCK_FAIL_DATE=2026-12-03 bash "$script" 2>&1)" || status=$?
[[ "$status" == 19 ]]
[[ "$output" == *'Data Windsor belum lengkap'* && "$output" == *'Jadwal berikutnya mencoba tanggal ini lagi'* ]]
[[ ! -e "$cursor" && "$(<"$retry")" == 2026-12-03 ]]

status=0
output="$(MOCK_DUE=2026-12-04 MOCK_FAIL_DATE=2026-12-04 bash "$script" 2>&1)" || status=$?
[[ "$status" == 19 ]]
[[ "$output" == *'Berhasil: kedua laporan 2026-12-03 UTC terverifikasi.'* ]]
[[ "$(<"$MOCK_REPORTS")" == $'2026-12-03\n2026-12-03\n2026-12-04' ]]
[[ "$(<"$cursor")" == 2026-12-03 ]]

MOCK_DUE=2026-12-04 bash "$script" > /dev/null
[[ "$(<"$cursor")" == 2026-12-04 ]]
[[ "$(<"$MOCK_REPORTS")" == $'2026-12-03\n2026-12-03\n2026-12-04\n2026-12-04' ]]
printf 'Simulasi UTC, retry, dan pencatatan verifikasi kedua laporan lulus.\n'
