---
name: agy-statusline-setup
description: >-
  Installs (from precompiled GitHub Releases or source) and configures the agy-statusline binary as the active Google Antigravity CLI statusLine.
  Use when the user wants to install, configure options for, preview, or uninstall the agy-statusline plugin in Antigravity CLI.
---

# agy-statusline Setup

Use [setup.sh](./scripts/setup.sh) inside this skill directory to install the `agy-statusline` binary and safely update `~/.gemini/antigravity-cli/settings.json` without overwriting other settings.

By default, `setup.sh` downloads a precompiled binary matching your OS/architecture from GitHub Releases (no Rust toolchain required), verifies its SHA256 checksum, installs it to `~/.gemini/antigravity-cli/bin/agy-statusline` (so it persists across plugin updates), and falls back to building from source with `cargo` if needed.

## Steps

1. **Default setup** (downloads prebuilt binary—or builds from source if unavailable and Cargo is installed—and enables `statusLine` in `~/.gemini/antigravity-cli/settings.json`):
   ```bash
   ./scripts/setup.sh
   ```
   *(Run from the `skills/agy-statusline-setup` directory, or invoke the script using its path relative to the installed plugin directory.)*

2. **Optional flags** (pass any combination to customize the rendered statusline or installation source):
   - `--all-quotas`: show all non-disabled quota buckets instead of model-filtered buckets.
   - `--show-cost`: show estimated session USD cost on Line 1.
   - `--no-box`: disable the rounded dock box border (render plain two-line output).
   - `--no-color`: disable ANSI colors.
   - `--bar-width <N>`: override progress bar character width.
   - `--stack-with-default`: render below the built-in statusline (`stack_with_default: true`).
   - `--from-source`: force building locally via `cargo build --release` instead of downloading a prebuilt binary.
   - `--version <tag>`: pin a specific GitHub Release tag (e.g., `v0.1.0` or `latest`).
   - `--binary <path>`: use an existing local executable binary (skips download and build).
   - `--install-dir <path>`: override the binary install directory (default: `~/.gemini/antigravity-cli/bin`).

   Example:
   ```bash
   ./scripts/setup.sh --all-quotas --show-cost
   ```

3. **Dry-run preview** (inspect planned download/build and `statusLine` JSON without modifying files):
   ```bash
   ./scripts/setup.sh --dry-run
   ```

4. **Uninstall** (removes only the `statusLine` key from `settings.json`, preserving all other keys):
   ```bash
   ./scripts/setup.sh --uninstall
   ```

5. **Activate in Antigravity CLI**:
   - Check the preview output printed by [setup.sh](./scripts/setup.sh) to verify the binary runs cleanly.
   - Restart `agy` (or run `/statusline on` in the TUI) for the updated `statusLine` configuration to take effect.
