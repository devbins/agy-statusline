#!/usr/bin/env bash
set -euo pipefail

PLUGIN_ROOT="$(cd "$(dirname "$0")/../../.." && pwd)"
SETTINGS_FILE="${HOME}/.gemini/antigravity-cli/settings.json"
REPO="${AGY_STATUSLINE_REPO:-devbins/agy-statusline}"
BIN_DIR="${AGY_STATUSLINE_BIN_DIR:-${HOME}/.gemini/antigravity-cli/bin}"
BIN_PATH=""

ALL_QUOTAS=0
SHOW_COST=0
NO_BOX_FLAG=0
NO_COLOR_FLAG=0
BAR_WIDTH=""
STACK_WITH_DEFAULT=0
UNINSTALL=0
DRY_RUN=0
SKIP_BUILD=0
FROM_SOURCE=0
REQUESTED_VERSION=""
CUSTOM_BINARY=""
TMP_DIR=""

cleanup() {
  if [[ -n "${TMP_DIR:-}" && -d "${TMP_DIR}" ]]; then
    rm -rf "${TMP_DIR}"
  fi
}
trap cleanup EXIT

usage() {
  cat <<'EOF'
Usage: setup.sh [OPTIONS]

Install and configure agy-statusline in Google Antigravity CLI settings.
By default, downloads a precompiled release binary from GitHub Releases
(no Rust toolchain required), falling back to building from source if Cargo
is available.

Options:
  --all-quotas          Include --all-quotas in the configured statusLine command
  --show-cost           Include --show-cost in the configured statusLine command
  --no-box              Include --no-box in the configured statusLine command
  --no-color            Include --no-color in the configured statusLine command
  --bar-width <N>       Include --bar-width <N> in the configured statusLine command
  --stack-with-default  Set stack_with_default=true (default: false)
  --from-source         Force building locally with cargo instead of downloading
  --version <tag>       Pin a release tag to download (e.g., v0.1.0 or latest)
  --binary <path>       Use an existing local binary (skips download and build)
  --install-dir <path>  Override binary install directory (default: ~/.gemini/antigravity-cli/bin)
  --uninstall           Remove the statusLine key from settings without touching other keys
  --dry-run             Print planned changes without downloading, building, or writing files
  --settings <path>     Override target settings.json path
  --skip-build          Skip downloading/building and use existing binary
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
    --from-source)
      FROM_SOURCE=1
      shift
      ;;
    --version)
      [[ $# -ge 2 ]] || { echo "Error: --version requires a tag" >&2; exit 1; }
      REQUESTED_VERSION="$2"
      shift 2
      ;;
    --version=*)
      REQUESTED_VERSION="${1#*=}"
      shift
      ;;
    --binary)
      [[ $# -ge 2 ]] || { echo "Error: --binary requires a path" >&2; exit 1; }
      CUSTOM_BINARY="$2"
      shift 2
      ;;
    --binary=*)
      CUSTOM_BINARY="${1#*=}"
      shift
      ;;
    --install-dir)
      [[ $# -ge 2 ]] || { echo "Error: --install-dir requires a path" >&2; exit 1; }
      BIN_DIR="$2"
      shift 2
      ;;
    --install-dir=*)
      BIN_DIR="${1#*=}"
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

resolve_abs_path() {
  local p="$1"
  while [[ "$p" != "/" && "$p" == */ ]]; do
    p="${p%/}"
  done
  if [[ "$p" == /* ]]; then
    printf '%s' "$p"
    return 0
  fi
  if [[ "$p" == "." ]]; then
    printf '%s' "$PWD"
    return 0
  fi
  local dir
  local base
  dir="$(dirname "$p")"
  base="$(basename "$p")"
  if [[ -d "$dir" ]]; then
    local abs_dir
    abs_dir="$(cd "$dir" && pwd)"
    if [[ "$abs_dir" == "/" ]]; then
      printf '/%s' "$base"
    else
      printf '%s/%s' "$abs_dir" "$base"
    fi
  else
    printf '%s/%s' "$PWD" "${p#./}"
  fi
}

if [[ -z "$BIN_DIR" ]]; then
  echo "Error: --install-dir cannot be empty" >&2
  exit 1
fi
BIN_DIR="$(resolve_abs_path "$BIN_DIR")"
if [[ "$BIN_DIR" == "/" ]]; then
  BIN_PATH="/agy-statusline"
else
  BIN_PATH="${BIN_DIR}/agy-statusline"
fi

if [[ -n "$CUSTOM_BINARY" ]]; then
  BIN_PATH="$(resolve_abs_path "$CUSTOM_BINARY")"
elif [[ "$SKIP_BUILD" -eq 1 ]]; then
  if [[ -x "${BIN_PATH}" ]]; then
    :
  elif [[ -x "${PLUGIN_ROOT}/bin/agy-statusline" ]]; then
    BIN_PATH="${PLUGIN_ROOT}/bin/agy-statusline"
  elif [[ -x "${PLUGIN_ROOT}/target/release/agy-statusline" ]]; then
    BIN_PATH="${PLUGIN_ROOT}/target/release/agy-statusline"
  fi
fi

read_plugin_version() {
  local ver=""
  if [[ -f "${PLUGIN_ROOT}/plugin.json" ]]; then
    ver="$(sed -n 's/.*"version"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' "${PLUGIN_ROOT}/plugin.json" | head -n 1)"
  fi
  if [[ -z "$ver" && -f "${PLUGIN_ROOT}/Cargo.toml" ]]; then
    ver="$(sed -n 's/^version[[:space:]]*=[[:space:]]*"\([^"]*\)".*/\1/p' "${PLUGIN_ROOT}/Cargo.toml" | head -n 1)"
  fi
  printf '%s' "$ver"
}

detect_target() {
  local os arch
  os="$(uname -s)"
  arch="$(uname -m)"
  case "${os}:${arch}" in
    Darwin:arm64|Darwin:aarch64)
      printf 'aarch64-apple-darwin'
      ;;
    Darwin:x86_64|Darwin:amd64)
      printf 'x86_64-apple-darwin'
      ;;
    Linux:x86_64|Linux:amd64)
      printf 'x86_64-unknown-linux-musl'
      ;;
    Linux:aarch64|Linux:arm64)
      printf 'aarch64-unknown-linux-musl'
      ;;
    *)
      return 1
      ;;
  esac
}

release_base_url() {
  local tag="$1"
  if [[ -n "${AGY_STATUSLINE_RELEASE_BASE_URL:-}" ]]; then
    printf '%s' "${AGY_STATUSLINE_RELEASE_BASE_URL%/}"
  elif [[ "$tag" == "latest" ]]; then
    printf 'https://github.com/%s/releases/latest/download' "$REPO"
  else
    printf 'https://github.com/%s/releases/download/%s' "$REPO" "$tag"
  fi
}

download_file() {
  local url="$1"
  local dest="$2"
  if command -v curl >/dev/null 2>&1; then
    curl -fsSL -o "$dest" "$url"
  elif command -v wget >/dev/null 2>&1; then
    wget -qO "$dest" "$url"
  else
    echo "Error: curl or wget is required to download prebuilt binaries." >&2
    return 1
  fi
}

compute_sha256() {
  local file="$1"
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$file" | awk '{print $1}'
  elif command -v shasum >/dev/null 2>&1; then
    shasum -a 256 "$file" | awk '{print $1}'
  elif command -v python3 >/dev/null 2>&1; then
    python3 - "$file" <<'PY'
import hashlib, sys
h = hashlib.sha256()
with open(sys.argv[1], "rb") as f:
    for chunk in iter(lambda: f.read(65536), b""):
        h.update(chunk)
print(h.hexdigest())
PY
  else
    echo "Error: sha256sum, shasum, or python3 is required to verify checksums." >&2
    return 1
  fi
}

verify_sha256() {
  local file="$1"
  local sums_file="$2"
  local archive_name="$3"

  local expected actual
  expected="$(awk -v name="$archive_name" '{
    fname = $2
    sub(/^\*/, "", fname)
    if (fname == name) {
      print $1
      exit
    }
  }' "$sums_file" | tr '[:upper:]' '[:lower:]')"

  if [[ -z "$expected" ]]; then
    echo "Error: no SHA256 entry found for ${archive_name} in SHA256SUMS.txt." >&2
    return 1
  fi

  actual="$(compute_sha256 "$file" | tr '[:upper:]' '[:lower:]')"
  if [[ "$actual" != "$expected" ]]; then
    echo "Error: SHA256 mismatch for ${archive_name} (expected ${expected}, got ${actual})." >&2
    return 1
  fi
}

install_binary_atomic() {
  local src="$1"
  mkdir -p "$BIN_DIR"
  local tmp_bin
  tmp_bin="$(mktemp "${BIN_DIR}/.agy-statusline.XXXXXX")"
  cp "$src" "$tmp_bin"
  chmod +x "$tmp_bin"
  mv "$tmp_bin" "$BIN_PATH"
}

download_prebuilt() {
  local tag="$1"
  local target
  if ! target="$(detect_target)"; then
    echo "Error: unsupported platform $(uname -s)/$(uname -m) for prebuilt downloads." >&2
    return 1
  fi

  local base_url archive_name archive_url sums_url
  base_url="$(release_base_url "$tag")"
  archive_name="agy-statusline-${target}.tar.gz"
  archive_url="${base_url}/${archive_name}"
  sums_url="${base_url}/SHA256SUMS.txt"

  TMP_DIR="$(mktemp -d)"
  local archive_path="${TMP_DIR}/${archive_name}"
  local sums_path="${TMP_DIR}/SHA256SUMS.txt"
  local extract_dir="${TMP_DIR}/extract"
  mkdir -p "$extract_dir"

  echo "Downloading prebuilt binary (${target}, ${tag}) from ${archive_url}..."
  if ! download_file "$archive_url" "$archive_path"; then
    rm -rf "$TMP_DIR"
    TMP_DIR=""
    return 1
  fi
  if ! download_file "$sums_url" "$sums_path"; then
    rm -rf "$TMP_DIR"
    TMP_DIR=""
    return 1
  fi

  if ! verify_sha256 "$archive_path" "$sums_path" "$archive_name"; then
    rm -rf "$TMP_DIR"
    TMP_DIR=""
    return 1
  fi

  tar -xzf "$archive_path" -C "$extract_dir"
  if [[ ! -f "${extract_dir}/agy-statusline" ]]; then
    echo "Error: extracted archive did not contain agy-statusline." >&2
    rm -rf "$TMP_DIR"
    TMP_DIR=""
    return 1
  fi

  install_binary_atomic "${extract_dir}/agy-statusline"
  rm -rf "$TMP_DIR"
  TMP_DIR=""

  if ! "${BIN_PATH}" --version >/dev/null 2>&1; then
    echo "Error: downloaded binary at ${BIN_PATH} failed smoke test." >&2
    return 1
  fi
  echo "Installed prebuilt binary to ${BIN_PATH} (SHA256 verified)."
}

build_from_source() {
  if ! command -v cargo >/dev/null 2>&1; then
    echo "Error: cargo not found on PATH. Install Rust (https://rustup.rs) and retry." >&2
    exit 1
  fi
  cargo build --release \
    --manifest-path "${PLUGIN_ROOT}/Cargo.toml" \
    --target-dir "${PLUGIN_ROOT}/target"
  install_binary_atomic "${PLUGIN_ROOT}/target/release/agy-statusline"
  echo "Built and installed binary to ${BIN_PATH}."
}

resolve_primary_tag() {
  if [[ -n "$REQUESTED_VERSION" ]]; then
    printf '%s' "$REQUESTED_VERSION"
    return 0
  fi
  local ver
  ver="$(read_plugin_version)"
  if [[ -n "$ver" ]]; then
    printf 'v%s' "$ver"
  else
    printf 'latest'
  fi
}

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
  if [[ -n "$CUSTOM_BINARY" ]]; then
    echo "[dry-run] Would use existing binary: ${BIN_PATH}"
  elif [[ "$SKIP_BUILD" -eq 1 ]]; then
    echo "[dry-run] Would skip download/build and use: ${BIN_PATH}"
  elif [[ "$FROM_SOURCE" -eq 1 ]]; then
    echo "[dry-run] Would build: cargo build --release --manifest-path \"${PLUGIN_ROOT}/Cargo.toml\" --target-dir \"${PLUGIN_ROOT}/target\" -> ${BIN_PATH}"
  else
    primary_tag="$(resolve_primary_tag)"
    if target="$(detect_target)"; then
      base_url="$(release_base_url "$primary_tag")"
      echo "[dry-run] Would download: ${base_url}/agy-statusline-${target}.tar.gz -> ${BIN_PATH}"
    else
      echo "[dry-run] Unsupported platform $(uname -s)/$(uname -m) for prebuilt binary; would fall back to cargo build --release -> ${BIN_PATH}"
    fi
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

if [[ -n "$CUSTOM_BINARY" ]]; then
  if [[ ! -f "$BIN_PATH" || ! -x "$BIN_PATH" ]]; then
    echo "Error: specified binary does not exist or is not executable: ${BIN_PATH}" >&2
    exit 1
  fi
elif [[ "$SKIP_BUILD" -eq 1 ]]; then
  if [[ ! -x "$BIN_PATH" ]]; then
    echo "Error: --skip-build specified but no executable binary found at ${BIN_PATH}" >&2
    exit 1
  fi
elif [[ "$FROM_SOURCE" -eq 1 ]]; then
  build_from_source
else
  primary_tag="$(resolve_primary_tag)"
  downloaded=0
  if download_prebuilt "$primary_tag"; then
    downloaded=1
  elif [[ -z "$REQUESTED_VERSION" && -z "${AGY_STATUSLINE_RELEASE_BASE_URL:-}" && "$primary_tag" != "latest" ]]; then
    echo "Release ${primary_tag} unavailable; trying latest release..." >&2
    if download_prebuilt "latest"; then
      downloaded=1
    fi
  fi

  if [[ "$downloaded" -eq 0 ]]; then
    echo "Warning: failed to download prebuilt binary." >&2
    if command -v cargo >/dev/null 2>&1 && [[ -f "${PLUGIN_ROOT}/Cargo.toml" ]]; then
      echo "Falling back to building from source with cargo..." >&2
      build_from_source
    else
      echo "Error: could not download prebuilt binary and cargo is not available for source build." >&2
      echo "Options:" >&2
      echo "  1. Download a release manually from https://github.com/${REPO}/releases" >&2
      echo "  2. Pass an existing binary via: ./scripts/setup.sh --binary /path/to/agy-statusline" >&2
      echo "  3. Install Rust (https://rustup.rs) and re-run setup." >&2
      exit 1
    fi
  fi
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
  printf '%s\n' "{\"workspace\":{\"current_dir\":\"${PLUGIN_ROOT}\"},\"model\":{\"id\":\"Gemini 4 Neon (High)\",\"display_name\":\"Gemini 4 Neon\",\"effort\":\"high\"},\"context_window\":{\"used_percentage\":24.5,\"context_window_size\":1048576},\"cost\":{\"total_usd\":0.03},\"cycle_mode\":\"auto\",\"quota\":{\"gemini-5h\":{\"remaining_fraction\":0.85,\"reset_in_seconds\":12240},\"gemini-weekly\":{\"remaining_fraction\":0.42,\"reset_in_seconds\":475200}}}" \
    | "$BIN_PATH" "${preview_args[@]}"
fi
