use std::env;
use std::path::Path;

use crate::git::GitInfo;
use crate::payload::StatusPayload;
use crate::quota::{format_duration, resolve_reset_seconds, select_quotas, DisplayQuota};

#[derive(Debug, Clone, Copy)]
pub struct RenderConfig {
    pub color: bool,
    pub all_quotas: bool,
    pub show_cost: bool,
    pub bar_width: Option<usize>,
    pub now_unix: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tone {
    Normal,
    Dim,
    Bold,
    Cyan,
    Magenta,
    Blue,
    Green,
    Yellow,
    Red,
}

pub fn render_statusline(
    payload: &StatusPayload,
    git: Option<&GitInfo>,
    config: &RenderConfig,
) -> String {
    let width = effective_width(payload);
    let narrow = width < 72;
    let sep = if narrow { " │ " } else { "  │  " };
    let bar_width = config
        .bar_width
        .unwrap_or(if narrow { 6 } else { 10 })
        .clamp(1, 40);

    let line1 = render_line1(payload, git, config, narrow, sep);
    let line2 = render_line2(payload, config, bar_width, sep);
    format!("{line1}\n{line2}")
}

fn effective_width(payload: &StatusPayload) -> usize {
    if let Some(w) = payload.terminal_width {
        return w;
    }
    if let Ok(cols) = env::var("COLUMNS") {
        if let Ok(w) = cols.trim().parse::<usize>() {
            if w > 0 {
                return w;
            }
        }
    }
    120
}

fn render_line1(
    payload: &StatusPayload,
    git: Option<&GitInfo>,
    config: &RenderConfig,
    narrow: bool,
    sep: &str,
) -> String {
    let mut parts = Vec::new();

    // Directory + optional Git branch
    let home = env::var("HOME").ok();
    let dir_str = format_dir(payload.cwd.as_deref(), home.as_deref(), narrow);
    let mut loc = paint(&dir_str, Tone::Cyan, config.color);
    if let Some(g) = git {
        let dirty_mark = if g.dirty { "*" } else { "" };
        let git_text = format!(" ({}{})", g.branch, dirty_mark);
        loc.push_str(&paint(&git_text, Tone::Magenta, config.color));
    }
    parts.push(loc);

    // Model + deduplicated effort
    let model_name = payload
        .model_name
        .as_deref()
        .or(payload.model_id.as_deref())
        .unwrap_or("No Model");
    let mut model_part = paint(model_name, Tone::Blue, config.color);
    if let Some(effort) = payload.model_effort.as_deref() {
        if !contains_effort_tag(model_name, effort) {
            let suffix = format!(" · {effort}");
            model_part.push_str(&paint(&suffix, Tone::Dim, config.color));
        }
    }
    parts.push(model_part);

    // Context window usage
    let ctx_part = match payload.context_used_pct {
        Some(pct) => {
            let rounded = pct.round() as u64;
            let tone = if pct >= 80.0 {
                Tone::Red
            } else if pct >= 60.0 {
                Tone::Yellow
            } else {
                Tone::Green
            };
            paint(&format!("Ctx {rounded}%"), tone, config.color)
        }
        None => paint("Ctx --", Tone::Dim, config.color),
    };
    parts.push(ctx_part);

    // Optional estimated session cost
    if config.show_cost {
        if let Some(usd) = payload.cost_total_usd {
            let cost_str = if usd > 0.0 && usd < 0.01 {
                format!("${usd:.4}")
            } else {
                format!("${usd:.2}")
            };
            parts.push(paint(&cost_str, Tone::Dim, config.color));
        }
    }

    let sep_styled = paint(sep, Tone::Dim, config.color);
    parts.join(&sep_styled)
}

fn render_line2(
    payload: &StatusPayload,
    config: &RenderConfig,
    bar_width: usize,
    sep: &str,
) -> String {
    let quotas = select_quotas(payload, config.all_quotas);
    let rendered: Vec<String> = quotas
        .iter()
        .map(|dq| render_quota_item(dq, config, bar_width))
        .collect();
    let sep_styled = paint(sep, Tone::Dim, config.color);
    rendered.join(&sep_styled)
}

fn render_quota_item(dq: &DisplayQuota, config: &RenderConfig, bar_width: usize) -> String {
    let Some(bucket) = dq.bucket.as_ref() else {
        let empty_bar = "░".repeat(bar_width);
        return paint(
            &format!("{} {} --", dq.label, empty_bar),
            Tone::Dim,
            config.color,
        );
    };

    let reset_suffix = resolve_reset_seconds(bucket, config.now_unix)
        .map(|s| format!(" ↻{}", format_duration(s)))
        .unwrap_or_default();

    if let Some(frac) = bucket.remaining_fraction {
        let clamped = frac.clamp(0.0, 1.0);
        let pct = (clamped * 100.0).round() as u64;
        let filled = if clamped >= 1.0 {
            bar_width
        } else {
            ((clamped * bar_width as f64).floor() as usize).min(bar_width)
        };
        let empty = bar_width - filled;
        let bar = format!("{}{}", "█".repeat(filled), "░".repeat(empty));

        let tone = if clamped < 0.20 {
            Tone::Red
        } else if clamped < 0.50 {
            Tone::Yellow
        } else {
            Tone::Green
        };

        let label = paint(&dq.label, Tone::Bold, config.color);
        let meter = paint(&format!("{bar} {pct}%"), tone, config.color);
        let reset = paint(&reset_suffix, Tone::Dim, config.color);
        format!("{label} {meter}{reset}")
    } else if let Some(amount) = bucket.remaining_amount {
        let amt_str = if (amount.fract()).abs() < 1e-6 {
            format!("{}", amount.round() as i64)
        } else {
            format!("{amount:.1}")
        };
        let label = paint(&dq.label, Tone::Bold, config.color);
        let val = paint(&amt_str, Tone::Normal, config.color);
        let reset = paint(&reset_suffix, Tone::Dim, config.color);
        format!("{label} {val}{reset}")
    } else {
        let empty_bar = "░".repeat(bar_width);
        let label_bar = paint(&format!("{} {} --", dq.label, empty_bar), Tone::Dim, config.color);
        let reset = paint(&reset_suffix, Tone::Dim, config.color);
        format!("{label_bar}{reset}")
    }
}

fn contains_effort_tag(model_name: &str, effort: &str) -> bool {
    let needle = format!("({})", effort.trim().to_ascii_lowercase());
    model_name.to_ascii_lowercase().contains(&needle)
}

fn format_dir(cwd: Option<&str>, home: Option<&str>, narrow: bool) -> String {
    let Some(raw) = cwd.map(str::trim).filter(|s| !s.is_empty()) else {
        return "~".to_string();
    };

    if let Some(h) = home.map(|s| s.trim_end_matches('/')).filter(|s| !s.is_empty()) {
        if raw.trim_end_matches('/') == h {
            return "~".to_string();
        }
    }

    if narrow {
        return Path::new(raw)
            .file_name()
            .and_then(|n| n.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or(raw)
            .to_string();
    }

    if let Some(h) = home.map(|s| s.trim_end_matches('/')).filter(|s| !s.is_empty()) {
        if let Some(rest) = raw.strip_prefix(&format!("{h}/")) {
            let comps: Vec<&str> = rest.split('/').filter(|s| !s.is_empty()).collect();
            return if comps.len() <= 2 {
                format!("~/{}", comps.join("/"))
            } else {
                format!("~/.../{}/{}", comps[comps.len() - 2], comps[comps.len() - 1])
            };
        }
    }

    let comps: Vec<&str> = raw.split('/').filter(|s| !s.is_empty()).collect();
    if comps.len() <= 2 {
        raw.to_string()
    } else {
        format!(".../{}/{}", comps[comps.len() - 2], comps[comps.len() - 1])
    }
}

fn paint(text: &str, tone: Tone, color: bool) -> String {
    if !color || text.is_empty() || tone == Tone::Normal {
        return text.to_string();
    }
    let code = match tone {
        Tone::Normal => return text.to_string(),
        Tone::Bold => "1",
        Tone::Dim => "2",
        Tone::Red => "31",
        Tone::Green => "32",
        Tone::Yellow => "33",
        Tone::Blue => "34",
        Tone::Magenta => "35",
        Tone::Cyan => "36",
    };
    format!("\x1b[{code}m{text}\x1b[0m")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::payload::QuotaBucket;

    fn sample_payload() -> StatusPayload {
        StatusPayload {
            cwd: Some("/tmp/demo/agy-statusline".into()),
            terminal_width: Some(120),
            model_id: Some("Gemini 4 Neon (High)".into()),
            model_name: Some("Gemini 4 Neon".into()),
            model_effort: Some("high".into()),
            context_used_pct: Some(24.5),
            context_window_size: Some(1_048_576),
            cost_total_usd: Some(0.0342),
            quotas: vec![
                QuotaBucket {
                    id: "gemini-5h".into(),
                    remaining_fraction: Some(0.85),
                    reset_in_seconds: Some(3 * 3600 + 24 * 60),
                    ..Default::default()
                },
                QuotaBucket {
                    id: "gemini-weekly".into(),
                    remaining_fraction: Some(0.42),
                    reset_in_seconds: Some(5 * 86400 + 12 * 3600),
                    ..Default::default()
                },
            ],
        }
    }

    #[test]
    fn renders_two_lines_without_color() {
        let p = sample_payload();
        let git = GitInfo {
            branch: "main".into(),
            dirty: true,
        };
        let cfg = RenderConfig {
            color: false,
            all_quotas: false,
            show_cost: true,
            bar_width: None,
            now_unix: 0,
        };

        let out = render_statusline(&p, Some(&git), &cfg);
        assert!(!out.contains('\x1b'));
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines.len(), 2);
        assert_eq!(
            lines[0],
            ".../demo/agy-statusline (main*)  │  Gemini 4 Neon · high  │  Ctx 25%  │  $0.03"
        );
        assert_eq!(
            lines[1],
            "5h ████████░░ 85% ↻3h24m  │  7d ████░░░░░░ 42% ↻5d12h"
        );
    }

    #[test]
    fn deduplicates_effort_when_already_in_model_name() {
        let mut p = sample_payload();
        p.model_name = Some("Gemini 4 Neon (High)".into());
        p.model_effort = Some("high".into());

        let cfg = RenderConfig {
            color: false,
            all_quotas: false,
            show_cost: false,
            bar_width: None,
            now_unix: 0,
        };
        let out = render_statusline(&p, None, &cfg);
        let line1 = out.lines().next().unwrap();
        assert!(line1.contains("Gemini 4 Neon (High)"));
        assert!(!line1.contains("· high"));
    }

    #[test]
    fn applies_ansi_color_thresholds_for_context_and_quotas() {
        let mut p = sample_payload();
        p.context_used_pct = Some(85.0);
        p.quotas[0].remaining_fraction = Some(0.15); // red
        p.quotas[1].remaining_fraction = Some(0.35); // yellow

        let cfg = RenderConfig {
            color: true,
            all_quotas: false,
            show_cost: false,
            bar_width: None,
            now_unix: 0,
        };
        let out = render_statusline(&p, None, &cfg);
        assert!(out.contains("\x1b[31mCtx 85%\x1b[0m"));
        assert!(out.contains("\x1b[31m█░░░░░░░░░ 15%\x1b[0m"));
        assert!(out.contains("\x1b[33m███░░░░░░░ 35%\x1b[0m"));
    }

    #[test]
    fn renders_narrow_layout_under_72_columns() {
        let mut p = sample_payload();
        p.terminal_width = Some(60);
        let cfg = RenderConfig {
            color: false,
            all_quotas: false,
            show_cost: false,
            bar_width: None,
            now_unix: 0,
        };
        let out = render_statusline(&p, None, &cfg);
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines[0], "agy-statusline │ Gemini 4 Neon · high │ Ctx 25%");
        assert_eq!(lines[1], "5h █████░ 85% ↻3h24m │ 7d ██░░░░ 42% ↻5d12h");
    }

    #[test]
    fn renders_empty_payload_gracefully() {
        let p = StatusPayload::default();
        let cfg = RenderConfig {
            color: false,
            all_quotas: false,
            show_cost: false,
            bar_width: None,
            now_unix: 0,
        };
        let out = render_statusline(&p, None, &cfg);
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0], "~  │  No Model  │  Ctx --");
        assert_eq!(lines[1], "5h ░░░░░░░░░░ --  │  7d ░░░░░░░░░░ --");
    }
}
