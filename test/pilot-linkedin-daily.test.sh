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
