#!/usr/bin/env bash
set -euo pipefail

if [[ $# != 3 ]]; then
    echo "Usage: $0 HERMES_CHECKOUT PRIVATE_STATE_DIR {asus|lenovo|sales-marketing|operations-performance}" >&2
    exit 2
fi
case "$3" in
    asus|sales-marketing) default_room=sales-marketing ;;
    lenovo|operations-performance) default_room=operations-performance ;;
    *) echo "Unknown room: $3" >&2; exit 2 ;;
esac

upstream=$(realpath -- "$1")
export HERMES_HOME
state=$(realpath -- "$2")
HERMES_HOME="$state/$default_room"
launcher_dir=$(dirname "$(realpath -- "${BASH_SOURCE[0]}")")
export HERMES_WEBAPP_DIST="$upstream/apps/desktop/dist-webapp"

if [[ ! -f "$HERMES_HOME/config.yaml" || ! -f "$HERMES_WEBAPP_DIST/index.html" || ! -x "$upstream/.venv/bin/hermes" ]]; then
    echo "Set up the room, Hermes Python environment, and Webapp renderer first." >&2
    exit 1
fi

# Resolve OpenAI credentials only inside each Hermes home.
unset OPENAI_API_KEY OPENAI_BASE_URL OPENAI_API_BASE OLLAMA_API_KEY OLLAMA_HOST LOCAL_LLM_URL
"$upstream/.venv/bin/python" "$launcher_dir/register_rooms.py" "$state" "$default_room"
cd "$upstream"
exec .venv/bin/hermes webapp --no-open --skip-build
