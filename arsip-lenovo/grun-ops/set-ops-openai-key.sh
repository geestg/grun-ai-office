#!/usr/bin/env bash
# Simpan OPENAI_API_KEY Operations & Performance ke .env home profilnya (mode 0600).
# Key dibaca tanpa echo dan tidak pernah dicetak.
set -euo pipefail
umask 077

home="${GRUN_HERMES_STATE:-$HOME/.local/share/grun-hermes}/operations-performance"
env_file="$home/.env"
[[ -f "$home/config.yaml" ]] || { echo "Home Operations tidak ditemukan: $home" >&2; exit 1; }

IFS= read -rsp "Key OpenAI Operations (tidak ditampilkan): " key; echo
key="${key//[$'\r\n\t ']/}"
[[ -n "$key" ]] || { echo "Key kosong, tidak ada yang disimpan." >&2; exit 1; }

tmp="$(mktemp "$home/.env.XXXXXX")"
trap 'rm -f -- "$tmp"' EXIT
if [[ -f "$env_file" ]]; then
    grep -v -E '^[[:space:]]*(export[[:space:]]+)?OPENAI_API_KEY[[:space:]]*=' -- "$env_file" > "$tmp" || true
fi
printf 'OPENAI_API_KEY=%s\n' "$key" >> "$tmp"
chmod 600 "$tmp"
mv -f -- "$tmp" "$env_file"
trap - EXIT
unset key

echo "Tersimpan di $env_file"
stat -c 'mode %a, pemilik %U' -- "$env_file"
echo "Baris OPENAI_API_KEY: $(grep -c '^OPENAI_API_KEY=' -- "$env_file") (nilai tidak ditampilkan)"
