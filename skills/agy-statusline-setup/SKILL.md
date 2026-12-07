---
name: agy-statusline-setup
description: >-
  Builds and configures the agy-statusline Rust binary as the active Google Antigravity CLI statusLine.
  Use when the user wants to install, configure options for, preview, or uninstall the agy-statusline plugin in Antigravity CLI.
---

# agy-statusline Setup

Use [setup.sh](./scripts/setup.sh) inside this skill directory to build the release binary and safely update `~/.gemini/antigravity-cli/settings.json` without overwriting other settings.

## Steps

1. **Default setup** (builds release binary and enables `statusLine` in `~/.gemini/antigravity-cli/settings.json`):
   ```bash
   ./scripts/setup.sh
   ```
   *(Run from the `skills/agy-statusline-setup` directory, or invoke the script using its path relative to the installed plugin directory.)*

2. **Optional flags** (pass any combination to customize the rendered statusline):
   - `--all-quotas`: show all non-disabled quota buckets instead of model-filtered buckets.
   - `--show-cost`: show estimated session USD cost on Line 1.
   - `--no-box`: disable the rounded dock box border (render plain two-line output).
   - `--no-color`: disable ANSI colors.
   - `--bar-width <N>`: override progress bar character width.
   - `--stack-with-default`: render below the built-in statusline (`stack_with_default: true`).

   Example:
   ```bash
   ./scripts/setup.sh --all-quotas --show-cost
   ```

3. **Dry-run preview** (inspect planned build and `statusLine` JSON without modifying files):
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
