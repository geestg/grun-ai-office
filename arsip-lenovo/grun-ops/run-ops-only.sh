#!/usr/bin/env bash
# [PENYIMPANGAN LOKAL] Gateway/webapp Hermes hanya untuk home Operations (port 9121), tanpa register_rooms.py.
# Setara hermes/launch.sh minus pendaftaran dua ruang. Log berisi tiket masuk: jangan disalin.
set -euo pipefail
umask 077
. "$HOME/grun-ops/env.sh"
upstream="$HOME/src/hermes-agent"
export HERMES_HOME="$HOME/.local/share/grun-hermes/operations-performance"
export HERMES_WEBAPP_DIST="$upstream/apps/desktop/dist-webapp"
[[ -f "$HERMES_HOME/config.yaml" && -f "$HERMES_WEBAPP_DIST/index.html" && -x "$upstream/.venv/bin/hermes" ]] \
  || { echo "Home Operations, Webapp renderer, atau venv Hermes belum siap." >&2; exit 1; }
[[ ! -e "$HERMES_HOME/profiles/sales-marketing" ]] || { echo "Symlink profil Sales masih ada di home Operations; berhenti." >&2; exit 1; }
unset OPENAI_API_KEY OPENAI_BASE_URL OPENAI_API_BASE OLLAMA_API_KEY OLLAMA_HOST LOCAL_LLM_URL
# Opsional, untuk verifikasi: GRUN_OPS_DUMP_REQUESTS=1 -> Hermes menulis request_dump_*.json (key disamarkan Hermes)
# ke home Operations, berisi array tools yang benar-benar dikirim ke model. Matikan lagi setelah verifikasi.
if [[ "${GRUN_OPS_DUMP_REQUESTS:-0}" == 1 ]]; then export HERMES_DUMP_REQUESTS=1; else unset HERMES_DUMP_REQUESTS; fi
cd "$upstream"
exec .venv/bin/hermes webapp --no-open --skip-build
