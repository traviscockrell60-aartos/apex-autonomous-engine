#!/data/data/com.termux/files/usr/bin/bash
set -euo pipefail
source "${HOME}/.ai-model-helper.sh"

DEEP_FLAG=0
ARGS=()
for arg in "$@"; do
  if [[ "$arg" == "--deep" ]]; then DEEP_FLAG=1; else ARGS+=("$arg"); fi
done

FILE="${ARGS[0]:-}"
CMD="${ARGS[1]:-}"
[[ -z "$FILE" ]] && { echo "Usage: af [--deep] <file> [optional custom check command]" >&2; exit 1; }
[[ ! -f "$FILE" ]] && { echo "[ERROR] File not found: $FILE" >&2; exit 1; }

if [[ -z "$CMD" ]]; then
  case "$FILE" in
    *.py)  CMD="ruff check --fix '$FILE' && ruff check '$FILE' && python3 -m py_compile '$FILE'" ;;
    *.rs)  CMD="cargo check --message-format=short" ;;
    *.c)   CMD="clang -fsyntax-only -Wall -Wextra '$FILE'" ;;
    *.cpp|*.cc) CMD="clang++ -fsyntax-only -Wall -Wextra '$FILE'" ;;
    *.js)  CMD="node --check '$FILE'" ;;
    *.ts|*.tsx) CMD="tsc --noEmit '$FILE'" ;;
    *.sh|*.bash) CMD="bash -n '$FILE'" ;;
    *.go)  CMD="go vet '$FILE'" ;;
    *)     echo "[ERROR] Unknown extension. Pass check command as 2nd arg." >&2; exit 1 ;;
  esac
fi

MODEL=$(select_model $([[ $DEEP_FLAG -eq 1 ]] && echo "--deep" || echo "--fast"))
cleanup() {
  [[ "${STARTED_LOCAL_LLAMA:-0}" -eq 1 && -n "${LLAMA_SERVER_PID:-}" ]] && kill "$LLAMA_SERVER_PID" 2>/dev/null || true
}
trap cleanup EXIT INT TERM

ensure_llama_server "$MODEL" 16384 4

export AIFIX_DEEP="$DEEP_FLAG"
export AIFIX_MODEL="$(basename "$MODEL")"
export LLAMA_PORT="${LLAMA_PORT:-8080}"

AUDIT_OUT=$(python3 -u "${HOME}/audit_hook.py" "$FILE" | tee /dev/tty)
if [[ "$AUDIT_OUT" == *"PASS (Truth Confidence:"* ]]; then
  echo -e "\033[32m✅ Skipping Auto-Fix — file passed Truth-over-Proof audit.\033[0m"
  exit 0
fi

python3 "${HOME}/ai-fix.py" "$FILE" "$CMD"
