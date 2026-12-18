#!/usr/bin/env bash
# Jalankan satu prompt briefing di home Operations lewat CLI Hermes (source=fixture-test), catat durasi.
set -euo pipefail
umask 077
case_name="$1"
. "$HOME/grun-ops/env.sh"
unset OPENAI_API_KEY OPENAI_BASE_URL OPENAI_API_BASE OLLAMA_API_KEY OLLAMA_HOST LOCAL_LLM_URL
export HERMES_HOME="$HOME/.local/share/grun-hermes/operations-performance"
out="$HOME/grun-ops/target3/$case_name-$(date +%H%M%S).jsonl"
cd "$HOME/src/hermes-agent"
start=$(date +%s.%N)
set +e
timeout 600 .venv/bin/hermes chat --query-file "$HOME/grun-ops/target3/prompt.txt" --oneshot \
    --format stream-json --source fixture-test --max-turns 6 < /dev/null > "$out" 2> "$out.stderr"
rc=$?
set -e
printf 'case=%s exit=%s durasi=%.1fs output=%s\n' "$case_name" "$rc" "$(echo "$(date +%s.%N) - $start" | bc)" "$out"
