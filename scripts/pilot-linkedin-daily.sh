#!/usr/bin/env bash
# Windows Task Scheduler starts WSL and invokes this script from the pilot checkout.
set -euo pipefail
umask 077

repo="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
cd -- "$repo"

if ! command -v cargo >/dev/null 2>&1 && [[ -f "$HOME/.cargo/env" ]]; then
    . "$HOME/.cargo/env"
fi
command -v cargo >/dev/null || { printf 'Cargo tidak tersedia di WSL.\n' >&2; exit 1; }

run_report() {
    # Prevent a manually exported access token from taking precedence over OAuth refresh.
    env -u GRUN_DRIVE_ACCESS_TOKEN GRUN_GOOGLE_REQUIRE_REFRESH=1 \
        cargo run --locked --manifest-path backend/Cargo.toml \
        --example pilot_linkedin_drive -- "$1" "$2"
}

if [[ $# -eq 2 ]]; then
    run_report "$1" "$2"
    exit
fi
if [[ $# -ne 0 ]]; then
    printf 'Gunakan tanpa argumen untuk jadwal atau berikan TANGGAL_AWAL TANGGAL_AKHIR untuk uji.\n' >&2
    exit 2
fi

export TZ=Asia/Makassar
state_dir="$repo/data"
cursor="$state_dir/pilot-linkedin-daily.last-success"
mkdir -p -- "$state_dir"
exec 9>"$state_dir/pilot-linkedin-daily.lock"
if ! flock -n 9; then
    printf 'Jadwal LinkedIn sudah berjalan.\n' >&2
    exit 1
fi

due_date="$(date -d yesterday +%F)"
next_date="$due_date"
if [[ -f "$cursor" ]]; then
    previous="$(<"$cursor")"
    if [[ ! "$previous" =~ ^[0-9]{4}-[0-9]{2}-[0-9]{2}$ ]] ||
        ! date -d "$previous" +%F >/dev/null 2>&1; then
        printf 'Tanggal keberhasilan terakhir pada %s tidak valid.\n' "$cursor" >&2
        exit 1
    fi
    next_date="$(date -d "$previous +1 day" +%F)"
fi

pending=''
trap 'if [[ -n "$pending" ]]; then rm -f -- "$pending"; fi' EXIT
# One day per report. Cap catch-up per run to avoid a burst after long downtime.
for (( count = 0; count < 7; count++ )); do
    if [[ "$next_date" > "$due_date" ]]; then
        exit 0
    fi
    printf 'Memproses laporan LinkedIn %s (WITA).\n' "$next_date"
    run_report "$next_date" "$next_date"

    pending="$(mktemp "$state_dir/.pilot-linkedin-daily.XXXXXX")"
    printf '%s\n' "$next_date" > "$pending"
    mv -f -- "$pending" "$cursor"
    pending=''
    next_date="$(date -d "$next_date +1 day" +%F)"
done

if [[ ! "$next_date" > "$due_date" ]]; then
    printf 'Masih ada tanggal yang tertunda. Jadwal berikutnya dimulai dari %s.\n' "$next_date"
fi
