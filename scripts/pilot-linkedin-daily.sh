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

dry_run=0
run_options=()
as_of=''
if [[ ${1:-} == --dry-run ]]; then
    dry_run=1
    run_options+=(--dry-run)
    shift
    while [[ ${1:-} == --snapshot || ${1:-} == --as-of ]]; do
        if [[ $# -lt 2 || -z "$2" || "$2" == --* ]]; then
            printf '%s membutuhkan nilai.\n' "$1" >&2
            exit 2
        fi
        if [[ "$1" == --snapshot ]]; then
            run_options+=(--snapshot "$2")
        else
            as_of="$2"
        fi
        shift 2
    done
fi

run_report() {
    # Prevent a manually exported access token from taking precedence over OAuth refresh.
    env -u GRUN_DRIVE_ACCESS_TOKEN GRUN_GOOGLE_REQUIRE_REFRESH=1 \
        cargo run --locked --manifest-path backend/Cargo.toml \
        --example pilot_linkedin_drive -- "${run_options[@]}" "$1" "$2"
}

if [[ $# -eq 2 && -z "$as_of" ]]; then
    run_report "$1" "$2"
    exit
fi
if [[ $# -ne 0 ]]; then
    printf 'Gunakan [--dry-run [--snapshot FILE] [--as-of WAKTU]] [TANGGAL_AWAL TANGGAL_AKHIR].\n' >&2
    exit 2
fi

export TZ=UTC
state_dir="$repo/data"
cursor="$state_dir/pilot-linkedin-daily.last-success"
retry="$state_dir/pilot-linkedin-daily.retry"
if (( ! dry_run )); then
    mkdir -p -- "$state_dir"
    exec 9>"$state_dir/pilot-linkedin-daily.lock"
    if ! flock -n 9; then
        printf 'Jadwal LinkedIn sudah berjalan.\n' >&2
        exit 1
    fi
fi

if [[ -n "$as_of" ]]; then
    utc_date="$(date -u -d "$as_of" +%F)"
    due_date="$(date -u -d "$utc_date yesterday" +%F)"
else
    due_date="$(date -u -d yesterday +%F)"
fi
if (( dry_run )); then
    printf 'Batas tanggal laporan UTC: %s (hari UTC sebelumnya).\n' "$due_date"
fi
read_date() {
    local value
    value="$(<"$1")"
    if [[ ! "$value" =~ ^[0-9]{4}-[0-9]{2}-[0-9]{2}$ ]] ||
        ! date -u -d "$value" +%F >/dev/null 2>&1; then
        printf 'Tanggal pada %s tidak valid.\n' "$1" >&2
        return 1
    fi
    printf '%s\n' "$value"
}

next_date="$due_date"
if [[ -f "$cursor" ]]; then
    previous="$(read_date "$cursor")"
    next_date="$(date -u -d "$previous +1 day" +%F)"
elif [[ -f "$retry" ]]; then
    next_date="$(read_date "$retry")"
fi

pending=''
trap 'if [[ -n "$pending" ]]; then rm -f -- "$pending"; fi' EXIT
save_date() {
    pending="$(mktemp "$state_dir/.pilot-linkedin-daily.XXXXXX")"
    printf '%s\n' "$2" > "$pending"
    mv -f -- "$pending" "$1"
    pending=''
}

# One day per report. Cap catch-up per run to avoid a burst after long downtime.
for (( count = 0; count < 7; count++ )); do
    if [[ "$next_date" > "$due_date" ]]; then
        exit 0
    fi
    printf 'Memproses laporan LinkedIn %s (UTC).\n' "$next_date"
    if (( ! dry_run )) && [[ ! -f "$cursor" ]]; then
        save_date "$retry" "$next_date"
    fi
    # The publisher succeeds only after downloading and comparing both reports.
    if run_report "$next_date" "$next_date"; then
        if (( ! dry_run )); then
            save_date "$cursor" "$next_date"
            if [[ -f "$retry" ]]; then rm -- "$retry"; fi
            printf 'Berhasil: kedua laporan %s UTC terverifikasi.\n' "$next_date"
        fi
    else
        status=$?
        printf 'Gagal: laporan %s UTC belum ditandai selesai. Jadwal berikutnya mencoba tanggal ini lagi (kode %s).\n' "$next_date" "$status" >&2
        exit "$status"
    fi
    next_date="$(date -d "$next_date +1 day" +%F)"
done

if [[ ! "$next_date" > "$due_date" ]]; then
    printf 'Masih ada tanggal yang tertunda. Jadwal berikutnya dimulai dari %s.\n' "$next_date"
fi
