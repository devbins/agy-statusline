# agy-statusline

Zero-dependency Rust statusline renderer and Antigravity plugin for Google Antigravity CLI (`agy`).

![agy-statusline](assets/banner.svg)

Renders a compact two-line ANSI terminal status bar showing workspace & Git status, active model, context window usage, and **5-hour + weekly (7d) quota** progress bars with remaining percentages and reset countdowns.

## Example Output

```text
╭──────────────────────────────────────────────────────────────────╮
│  ~/projects/my-app (main*)  │  Gemini 4 Neon · high  │  Ctx 25%  │
│  5h ▮▮▮▮▮▮▮▮▯▯  85% · 3h24m  │  7d ▮▮▮▮▯▯▯▯▯▯  42% · 5d12h       │
╰──────────────────────────────────────────────────────────────────╯
```

## Features

- **5-hour & Weekly Quota Tracking**: Displays progress bars, remaining percentages, and reset countdowns (`· 3h24m`, `· 5d12h`) parsed from `quota` maps or `buckets` arrays.
- **Model-Aware Quota Selection**:
  - Gemini models show `5h` (`gemini-5h`) and `7d` (`gemini-weekly`).
  - Argon models additionally show `Argon 7d` (`gemini-argon-wtu-weekly`) when present.
  - Third-party models (Claude / GPT) automatically switch to `3P 5h` (`3p-5h`) and `3P 7d` (`3p-weekly`) when available.
  - Disabled buckets (`disabled: true`) are filtered out; missing buckets fall back gracefully to `--`.
- **Workspace, Git & Context**: Line 1 shows shortened directory path, Git branch + dirty `*` indicator, model name + effort (deduplicated), and color-coded context usage (`Ctx <pct>%`).
- **Responsive Width**: Automatically switches to a compact layout when terminal width is below 72 columns.
- **Zero Dependencies**: Pure Rust standard library (`[dependencies]` is empty) — builds offline in seconds and executes in milliseconds.

## Installation & Setup

### Option 1: Antigravity Plugin (Recommended)

Install directly via `agy plugin install`:

```bash
agy plugin install https://github.com/devbins/agy-statusline.git
```

*(You can also install from a local clone with `agy plugin install /path/to/agy-statusline`.)*

Then inside an `agy` session, run the bundled setup skill to build the release binary and configure `~/.gemini/antigravity-cli/settings.json` automatically:

```text
/agy-statusline-setup
```

Optional setup flags you can pass when invoking `/agy-statusline-setup` or running `./skills/agy-statusline-setup/scripts/setup.sh`:
- `--all-quotas`: display all active quota buckets
- `--show-cost`: display estimated session USD cost on Line 1
- `--no-box`: disable the rounded dock box border (plain two-line output)
- `--stack-with-default`: render below the default statusline
- `--bar-width <N>`: override progress bar width
- `--uninstall`: cleanly remove `statusLine` from `settings.json`

Restart `agy` (or run `/statusline on`) after setup for changes to take effect.

### Option 2: `cargo install` + `/statusline`

Install the binary onto `PATH`:

```bash
cargo install --git https://github.com/devbins/agy-statusline.git
```

*(Or from a local clone: `cargo install --path .`)*

Then enable it inside an `agy` session without specifying a path:

```text
/statusline agy-statusline
```

### Option 3: Manual Build & `settings.json`

```bash
git clone https://github.com/devbins/agy-statusline.git
cd agy-statusline
cargo build --release --target-dir target
```

The compiled binary will be at `./target/release/agy-statusline`.

Enable via `/statusline /path/to/agy-statusline/target/release/agy-statusline`, or add the `statusLine` block (camelCase) to `~/.gemini/antigravity-cli/settings.json`:

```json
{
  "statusLine": {
    "type": "command",
    "command": "/path/to/agy-statusline/target/release/agy-statusline",
    "enabled": true,
    "padding": 0,
    "stack_with_default": false
  }
}
```

## CLI Options

| Flag | Description |
| --- | --- |
| `--all-quotas` | Show all non-disabled quota buckets instead of model-filtered buckets |
| `--show-cost` | Show estimated session USD cost (`$0.03`) on Line 1 |
| `--no-box` | Disable the rounded dock box border (plain two-line output) |
| `--no-color` | Disable ANSI colors (also honors `NO_COLOR` environment variable) |
| `--bar-width <N>` | Override progress bar width in characters |
| `-h`, `--help` | Print help information |
| `-V`, `--version` | Print version information |

## Quick Local Test

```bash
printf '%s\n' '{
  "workspace": {"current_dir": "/path/to/my-app"},
  "model": {"id": "Gemini 4 Neon (High)", "display_name": "Gemini 4 Neon", "effort": "high"},
  "context_window": {"used_percentage": 24.5, "context_window_size": 1048576},
  "quota": {
    "gemini-5h": {"remaining_fraction": 0.85, "reset_in_seconds": 12240},
    "gemini-weekly": {"remaining_fraction": 0.42, "reset_in_seconds": 475200}
  }
}' | ./target/release/agy-statusline
```
