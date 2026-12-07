#!/usr/bin/env bash
set -euo pipefail

PLUGIN_ROOT="$(cd "$(dirname "$0")/../../.." && pwd)"
SETTINGS_FILE="${HOME}/.gemini/antigravity-cli/settings.json"

ALL_QUOTAS=0
SHOW_COST=0
NO_BOX_FLAG=0
NO_COLOR_FLAG=0
BAR_WIDTH=""
STACK_WITH_DEFAULT=0
UNINSTALL=0
DRY_RUN=0
SKIP_BUILD=0

usage() {
  cat <<'EOF'
Usage: setup.sh [OPTIONS]

Build and configure agy-statusline in Google Antigravity CLI settings.

Options:
  --all-quotas          Include --all-quotas in the configured statusLine command
  --show-cost           Include --show-cost in the configured statusLine command
  --no-box              Include --no-box in the configured statusLine command
  --no-color            Include --no-color in the configured statusLine command
  --bar-width <N>       Include --bar-width <N> in the configured statusLine command
  --stack-with-default  Set stack_with_default=true (default: false)
  --uninstall           Remove the statusLine key from settings without touching other keys
  --dry-run             Print planned changes without building or writing files
  --settings <path>     Override target settings.json path
  --skip-build          Skip cargo release build
  -h, --help            Show this help message
EOF
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --all-quotas)
      ALL_QUOTAS=1
      shift
      ;;
    --show-cost)
      SHOW_COST=1
      shift
      ;;
    --no-box)
      NO_BOX_FLAG=1
      shift
      ;;
    --no-color)
      NO_COLOR_FLAG=1
      shift
      ;;
    --bar-width)
      [[ $# -ge 2 ]] || { echo "Error: --bar-width requires a value" >&2; exit 1; }
      BAR_WIDTH="$2"
      shift 2
      ;;
    --bar-width=*)
      BAR_WIDTH="${1#*=}"
      shift
      ;;
    --stack-with-default)
      STACK_WITH_DEFAULT=1
      shift
      ;;
    --uninstall)
      UNINSTALL=1
      shift
      ;;
    --dry-run)
      DRY_RUN=1
      shift
      ;;
    --settings)
      [[ $# -ge 2 ]] || { echo "Error: --settings requires a path" >&2; exit 1; }
      SETTINGS_FILE="$2"
      shift 2
      ;;
    --settings=*)
      SETTINGS_FILE="${1#*=}"
      shift
      ;;
    --skip-build)
      SKIP_BUILD=1
      shift
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      echo "Error: unknown option: $1" >&2
      usage >&2
      exit 1
      ;;
  esac
done

if [[ -n "$BAR_WIDTH" ]] && ! [[ "$BAR_WIDTH" =~ ^[1-9][0-9]*$ ]]; then
  echo "Error: --bar-width must be a positive integer" >&2
  exit 1
fi

BIN_PATH="${PLUGIN_ROOT}/target/release/agy-statusline"

build_command_string() {
  local cmd
  if [[ "$BIN_PATH" == *" "* ]]; then
    cmd="\"${BIN_PATH}\""
  else
    cmd="${BIN_PATH}"
  fi
  [[ "$ALL_QUOTAS" -eq 1 ]] && cmd="${cmd} --all-quotas"
  [[ "$SHOW_COST" -eq 1 ]] && cmd="${cmd} --show-cost"
  [[ "$NO_BOX_FLAG" -eq 1 ]] && cmd="${cmd} --no-box"
  [[ "$NO_COLOR_FLAG" -eq 1 ]] && cmd="${cmd} --no-color"
  [[ -n "$BAR_WIDTH" ]] && cmd="${cmd} --bar-width ${BAR_WIDTH}"
  printf '%s' "$cmd"
}

update_settings_python() {
  local action="$1"
  local settings_path="$2"
  local cmd_str="$3"
  local stack_flag="$4"

  python3 - "$action" "$settings_path" "$cmd_str" "$stack_flag" <<'PY'
import json
import os
import sys
import tempfile

action, settings_path, cmd_str, stack_flag = sys.argv[1:5]

data = {}
if os.path.exists(settings_path):
    with open(settings_path, "r", encoding="utf-8") as f:
        raw = f.read().strip()
    if raw:
        parsed = json.loads(raw)
        if not isinstance(parsed, dict):
            raise SystemExit(f"Expected JSON object in {settings_path}")
        data = parsed

if action == "uninstall":
    existed = "statusLine" in data
    data.pop("statusLine", None)
    if not os.path.exists(settings_path) and not existed:
        print(f"No settings file found at {settings_path}; nothing to remove.")
        sys.exit(0)
else:
    data["statusLine"] = {
        "type": "command",
        "command": cmd_str,
        "enabled": True,
        "padding": 0,
        "stack_with_default": stack_flag == "1",
    }

parent = os.path.dirname(os.path.abspath(settings_path))
os.makedirs(parent, exist_ok=True)
fd, tmp_path = tempfile.mkstemp(prefix=".settings.", suffix=".tmp", dir=parent)
try:
    with os.fdopen(fd, "w", encoding="utf-8") as f:
        json.dump(data, f, indent=2, ensure_ascii=False)
        f.write("\n")
    os.replace(tmp_path, settings_path)
except Exception:
    if os.path.exists(tmp_path):
        os.unlink(tmp_path)
    raise
PY
}

update_settings_jq() {
  local action="$1"
  local settings_path="$2"
  local cmd_str="$3"
  local stack_flag="$4"
  local stack_bool="false"
  [[ "$stack_flag" -eq 1 ]] && stack_bool="true"

  if [[ "$action" == "uninstall" ]] && [[ ! -f "$settings_path" ]]; then
    echo "No settings file found at ${settings_path}; nothing to remove."
    return 0
  fi

  local parent
  parent="$(dirname "$settings_path")"
  mkdir -p "$parent"

  local current="{}"
  if [[ -f "$settings_path" ]] && [[ -s "$settings_path" ]]; then
    current="$(cat "$settings_path")"
  fi

  local tmp_path
  tmp_path="$(mktemp "${parent}/.settings.XXXXXX")"
  if [[ "$action" == "uninstall" ]]; then
    printf '%s\n' "$current" | jq 'del(.statusLine)' > "$tmp_path"
  else
    printf '%s\n' "$current" | jq \
      --arg cmd "$cmd_str" \
      --argjson stack "$stack_bool" \
      '.statusLine = {type: "command", command: $cmd, enabled: true, padding: 0, stack_with_default: $stack}' \
      > "$tmp_path"
  fi
  mv "$tmp_path" "$settings_path"
}

apply_settings() {
  local action="$1"
  local cmd_str="$2"
  if command -v python3 >/dev/null 2>&1; then
    update_settings_python "$action" "$SETTINGS_FILE" "$cmd_str" "$STACK_WITH_DEFAULT"
  elif command -v jq >/dev/null 2>&1; then
    update_settings_jq "$action" "$SETTINGS_FILE" "$cmd_str" "$STACK_WITH_DEFAULT"
  else
    echo "Error: python3 or jq is required to update ${SETTINGS_FILE}" >&2
    exit 1
  fi
}

if [[ "$UNINSTALL" -eq 1 ]]; then
  if [[ "$DRY_RUN" -eq 1 ]]; then
    echo "[dry-run] Would remove \"statusLine\" from ${SETTINGS_FILE}"
    exit 0
  fi
  apply_settings "uninstall" ""
  echo "Removed \"statusLine\" from ${SETTINGS_FILE}."
  exit 0
fi

CMD_STR="$(build_command_string)"

if [[ "$DRY_RUN" -eq 1 ]]; then
  stack_bool="false"
  [[ "$STACK_WITH_DEFAULT" -eq 1 ]] && stack_bool="true"
  if [[ "$SKIP_BUILD" -eq 0 ]]; then
    echo "[dry-run] Would build: cargo build --release --manifest-path \"${PLUGIN_ROOT}/Cargo.toml\" --target-dir \"${PLUGIN_ROOT}/target\""
  fi
  echo "[dry-run] Would update ${SETTINGS_FILE} with:"
  cat <<EOF
{
  "statusLine": {
    "type": "command",
    "command": "${CMD_STR}",
    "enabled": true,
    "padding": 0,
    "stack_with_default": ${stack_bool}
  }
}
EOF
  exit 0
fi

if [[ "$SKIP_BUILD" -eq 0 ]]; then
  if ! command -v cargo >/dev/null 2>&1; then
    echo "Error: cargo not found on PATH. Install Rust (https://rustup.rs) and retry." >&2
    exit 1
  fi
  cargo build --release \
    --manifest-path "${PLUGIN_ROOT}/Cargo.toml" \
    --target-dir "${PLUGIN_ROOT}/target"
fi

apply_settings "install" "$CMD_STR"
echo "Configured statusLine in ${SETTINGS_FILE}:"
echo "  command: ${CMD_STR}"

if [[ -x "$BIN_PATH" ]]; then
  preview_args=(--no-color)
  [[ "$ALL_QUOTAS" -eq 1 ]] && preview_args+=(--all-quotas)
  [[ "$SHOW_COST" -eq 1 ]] && preview_args+=(--show-cost)
  [[ "$NO_BOX_FLAG" -eq 1 ]] && preview_args+=(--no-box)
  [[ -n "$BAR_WIDTH" ]] && preview_args+=(--bar-width "$BAR_WIDTH")
  echo "Preview:"
  printf '%s\n' "{\"workspace\":{\"current_dir\":\"${PLUGIN_ROOT}\"},\"model\":{\"id\":\"Gemini 4 Neon (High)\",\"display_name\":\"Gemini 4 Neon\",\"effort\":\"high\"},\"context_window\":{\"used_percentage\":24.5,\"context_window_size\":1048576},\"cost\":{\"total_usd\":0.03},\"quota\":{\"gemini-5h\":{\"remaining_fraction\":0.85,\"reset_in_seconds\":12240},\"gemini-weekly\":{\"remaining_fraction\":0.42,\"reset_in_seconds\":475200}}}" \
    | "$BIN_PATH" "${preview_args[@]}"
fi
