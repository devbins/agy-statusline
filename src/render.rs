use std::env;
use std::path::Path;

use crate::git::GitInfo;
use crate::payload::StatusPayload;
use crate::quota::{
    countdown_ring_glyph, format_duration, resolve_reset_seconds, resolve_window_seconds,
    select_quotas, DisplayQuota,
};

#[derive(Debug, Clone, Copy)]
pub struct RenderConfig {
    pub color: bool,
    pub all_quotas: bool,
    pub show_cost: bool,
    pub no_box: bool,
    pub bar_width: Option<usize>,
    pub now_unix: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tone {
    Normal,
    Border,      // #334155
    PathCyan,    // #38BDF8
    BranchPurp,  // #C084FC
    Divider,     // #475569
    ModelBlue,   // #60A5FA
    Muted,       // #94A3B8
    MutedBold,   // bold #94A3B8
    LabelBold,   // bold #F8FAFC
    BarGreen,    // #22C55E
    BarAmber,    // #F59E0B
    BarRed,      // #EF4444
    BarTrack,    // #334155
    PctGreen,    // #34D399
    PctGreenB,   // bold #34D399
    PctAmber,    // #FBBF24
    PctAmberB,   // bold #FBBF24
    PctRed,      // #F87171
    PctRedB,     // bold #F87171
    ModeCyanB,   // bold #38BDF8
    TimeRing,    // #38BDF8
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
    let line2 = render_line2(payload, config, bar_width, narrow, sep);

    let w1 = visible_width(&line1);
    let w2 = visible_width(&line2);
    let content_w = w1.max(w2);

    if !config.no_box && content_w + 6 <= width {
        let inner_w = content_w + 4;
        let horizontal = "─".repeat(inner_w);
        let top = paint(&format!("╭{horizontal}╮"), Tone::Border, config.color);
        let bottom = paint(&format!("╰{horizontal}╯"), Tone::Border, config.color);
        let border_v = paint("│", Tone::Border, config.color);
        let pad1 = " ".repeat(content_w - w1 + 2);
        let pad2 = " ".repeat(content_w - w2 + 2);
        format!(
            "{top}\n{border_v}  {line1}{pad1}{border_v}\n{border_v}  {line2}{pad2}{border_v}\n{bottom}"
        )
    } else {
        format!("{line1}\n{line2}")
    }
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
    let home = env::var("HOME").or_else(|_| env::var("USERPROFILE")).ok();
    let dir_str = format_dir(payload.cwd.as_deref(), home.as_deref(), narrow);
    let mut loc = paint(&dir_str, Tone::PathCyan, config.color);
    if let Some(g) = git {
        let dirty_mark = if g.dirty { "*" } else { "" };
        let git_text = format!(" ({}{})", g.branch, dirty_mark);
        loc.push_str(&paint(&git_text, Tone::BranchPurp, config.color));
    }
    parts.push(loc);

    // Model + deduplicated effort
    let model_name = payload
        .model_name
        .as_deref()
        .or(payload.model_id.as_deref())
        .unwrap_or("No Model");
    let mut model_part = paint(model_name, Tone::ModelBlue, config.color);
    if let Some(effort) = payload.model_effort.as_deref() {
        if !contains_effort_tag(model_name, effort) {
            model_part.push_str(&paint(" · ", Tone::Divider, config.color));
            model_part.push_str(&paint(effort, Tone::Muted, config.color));
        }
    }
    parts.push(model_part);

    // Context window usage
    let ctx_part = match payload.context_used_pct {
        Some(pct) => {
            let rounded = pct.round() as u64;
            let tone = if pct >= 80.0 {
                Tone::PctRed
            } else if pct >= 60.0 {
                Tone::PctAmber
            } else {
                Tone::PctGreen
            };
            paint(&format!("Ctx {rounded}%"), tone, config.color)
        }
        None => paint("Ctx --", Tone::Muted, config.color),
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
            parts.push(paint(&cost_str, Tone::Muted, config.color));
        }
    }

    // Optional execution / permission mode badge
    if let Some(raw_mode) = payload.mode.as_deref() {
        if let Some((label, tone)) = format_mode(raw_mode, narrow) {
            parts.push(paint(&label, tone, config.color));
        }
    }

    let sep_styled = paint(sep, Tone::Divider, config.color);
    parts.join(&sep_styled)
}

fn render_line2(
    payload: &StatusPayload,
    config: &RenderConfig,
    bar_width: usize,
    narrow: bool,
    sep: &str,
) -> String {
    let quotas = select_quotas(payload, config.all_quotas);
    let rendered: Vec<String> = quotas
        .iter()
        .map(|dq| render_quota_item(dq, config, bar_width, narrow))
        .collect();
    let sep_styled = paint(sep, Tone::Divider, config.color);
    rendered.join(&sep_styled)
}

fn render_quota_item(
    dq: &DisplayQuota,
    config: &RenderConfig,
    bar_width: usize,
    narrow: bool,
) -> String {
    let empty_glyph = if config.color { "▮" } else { "▯" };
    let val_gap = if narrow { " " } else { "  " };

    let Some(bucket) = dq.bucket.as_ref() else {
        let label = paint(&dq.label, Tone::MutedBold, config.color);
        let track = paint(&empty_glyph.repeat(bar_width), Tone::BarTrack, config.color);
        let dash = paint(&format!("{val_gap}--"), Tone::Muted, config.color);
        return format!("{label} {track}{dash}");
    };

    let reset_part = resolve_reset_seconds(bucket, config.now_unix)
        .map(|s| {
            let divider = paint(" · ", Tone::Divider, config.color);
            let dur_str = paint(&format_duration(s), Tone::Muted, config.color);
            match resolve_window_seconds(bucket).and_then(|w| countdown_ring_glyph(s, w)) {
                Some(glyph) => {
                    let ring_str = paint(&glyph.to_string(), Tone::TimeRing, config.color);
                    format!("{divider}{ring_str} {dur_str}")
                }
                None => format!("{divider}{dur_str}"),
            }
        })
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

        let (bar_tone, pct_tone) = if clamped < 0.20 {
            (Tone::BarRed, Tone::PctRedB)
        } else if clamped < 0.50 {
            (Tone::BarAmber, Tone::PctAmberB)
        } else {
            (Tone::BarGreen, Tone::PctGreenB)
        };

        let label = paint(&dq.label, Tone::LabelBold, config.color);
        let filled_str = if filled > 0 {
            paint(&"▮".repeat(filled), bar_tone, config.color)
        } else {
            String::new()
        };
        let empty_str = if empty > 0 {
            paint(&empty_glyph.repeat(empty), Tone::BarTrack, config.color)
        } else {
            String::new()
        };
        let pct_str = paint(&format!("{val_gap}{pct}%"), pct_tone, config.color);
        format!("{label} {filled_str}{empty_str}{pct_str}{reset_part}")
    } else if let Some(amount) = bucket.remaining_amount {
        let amt_str = if amount.fract().abs() < 1e-6 {
            format!("{}", amount.round() as i64)
        } else {
            format!("{amount:.1}")
        };
        let label = paint(&dq.label, Tone::LabelBold, config.color);
        let val = paint(&amt_str, Tone::Normal, config.color);
        format!("{label} {val}{reset_part}")
    } else {
        let label = paint(&dq.label, Tone::MutedBold, config.color);
        let track = paint(&empty_glyph.repeat(bar_width), Tone::BarTrack, config.color);
        let dash = paint(&format!("{val_gap}--"), Tone::Muted, config.color);
        format!("{label} {track}{dash}{reset_part}")
    }
}

pub fn visible_width(s: &str) -> usize {
    let mut width = 0usize;
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            if chars.peek() == Some(&'[') {
                chars.next();
                for seq_ch in chars.by_ref() {
                    if ('\x40'..='\x7e').contains(&seq_ch) {
                        break;
                    }
                }
            }
            continue;
        }
        width += char_display_width(c);
    }
    width
}

fn char_display_width(c: char) -> usize {
    let cp = c as u32;
    if cp < 0x20 || (0x7F..=0x9F).contains(&cp) {
        return 0;
    }
    if matches!(
        cp,
        0x0300..=0x036F
            | 0x200B..=0x200D
            | 0xFE00..=0xFE0F
    ) {
        return 0;
    }
    if matches!(
        cp,
        0x1100..=0x115F
            | 0x2E80..=0x303E
            | 0x3040..=0x33FF
            | 0x3400..=0x4DBF
            | 0x4E00..=0x9FFF
            | 0xA960..=0xA97F
            | 0xAC00..=0xD7AF
            | 0xF900..=0xFAFF
            | 0xFE10..=0xFE1F
            | 0xFE30..=0xFE6F
            | 0xFF01..=0xFF60
            | 0xFFE0..=0xFFE6
            | 0x1F300..=0x1FAFF
            | 0x20000..=0x3FFFF
    ) {
        2
    } else {
        1
    }
}

fn contains_effort_tag(model_name: &str, effort: &str) -> bool {
    let needle = format!("({})", effort.trim().to_ascii_lowercase());
    model_name.to_ascii_lowercase().contains(&needle)
}

fn format_mode(raw: &str, narrow: bool) -> Option<(String, Tone)> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }

    let canonical: String = trimmed
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect();

    let (label, tone) = match canonical.as_str() {
        "auto" | "automode" => (
            if narrow { "Auto" } else { "Auto Mode" }.to_string(),
            Tone::PctGreenB,
        ),
        "acceptedits" | "acceptedit" | "autoedit" | "autoedits" | "edit" | "edits" => (
            if narrow { "Accept" } else { "Accept Edits" }.to_string(),
            Tone::PctAmberB,
        ),
        "plan" | "planmode" => (
            if narrow { "Plan" } else { "Plan Mode" }.to_string(),
            Tone::ModeCyanB,
        ),
        "default" | "normal" | "ask" | "review" | "requestreview" | "manual" => {
            ("Default".to_string(), Tone::Muted)
        }
        "dontask" => (
            if narrow { "NoAsk" } else { "Don't Ask" }.to_string(),
            Tone::PctRedB,
        ),
        "bypasspermissions" | "bypass" | "alwaysproceed" | "yolo" => {
            ("Bypass".to_string(), Tone::PctRedB)
        }
        "turbo" | "turbomode" => ("Turbo".to_string(), Tone::PctRedB),
        _ => (trimmed.to_string(), Tone::LabelBold),
    };

    Some((label, tone))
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
        Tone::Border => "38;2;51;65;85",
        Tone::PathCyan => "38;2;56;189;248",
        Tone::BranchPurp => "38;2;192;132;252",
        Tone::Divider => "38;2;71;85;105",
        Tone::ModelBlue => "38;2;96;165;250",
        Tone::Muted => "38;2;148;163;184",
        Tone::MutedBold => "1;38;2;148;163;184",
        Tone::LabelBold => "1;38;2;248;250;252",
        Tone::BarGreen => "38;2;34;197;94",
        Tone::BarAmber => "38;2;245;158;11",
        Tone::BarRed => "38;2;239;68;68",
        Tone::BarTrack => "38;2;51;65;85",
        Tone::PctGreen => "38;2;52;211;153",
        Tone::PctGreenB => "1;38;2;52;211;153",
        Tone::PctAmber => "38;2;251;191;36",
        Tone::PctAmberB => "1;38;2;251;191;36",
        Tone::PctRed => "38;2;248;113;113",
        Tone::PctRedB => "1;38;2;248;113;113",
        Tone::ModeCyanB => "1;38;2;56;189;248",
        Tone::TimeRing => "38;2;56;189;248",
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
            vcs_branch: None,
            vcs_dirty: false,
            mode: None,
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
    fn renders_rounded_four_line_box_without_color() {
        let p = sample_payload();
        let git = GitInfo {
            branch: "main".into(),
            dirty: true,
        };
        let cfg = RenderConfig {
            color: false,
            all_quotas: false,
            show_cost: true,
            no_box: false,
            bar_width: None,
            now_unix: 0,
        };

        let out = render_statusline(&p, Some(&git), &cfg);
        assert!(!out.contains('\x1b'));
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines.len(), 4);

        let w0 = visible_width(lines[0]);
        assert!(lines.iter().all(|l| visible_width(l) == w0));
        assert!(lines[0].starts_with('╭') && lines[0].ends_with('╮'));
        assert!(lines[1].contains(".../demo/agy-statusline (main*)  │  Gemini 4 Neon · high  │  Ctx 25%  │  $0.03"));
        assert!(lines[2].contains("5h ▮▮▮▮▮▮▮▮▯▯  85% · ◕ 3h24m  │  7d ▮▮▮▮▯▯▯▯▯▯  42% · ◕ 5d12h"));
        assert!(lines[3].starts_with('╰') && lines[3].ends_with('╯'));
    }

    #[test]
    fn aligns_cjk_directory_names_inside_box() {
        let mut p = sample_payload();
        p.cwd = Some("/tmp/工作区/状态栏".into());
        let cfg = RenderConfig {
            color: true,
            all_quotas: false,
            show_cost: false,
            no_box: false,
            bar_width: None,
            now_unix: 0,
        };
        let out = render_statusline(&p, None, &cfg);
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines.len(), 4);
        let w0 = visible_width(lines[0]);
        assert!(lines.iter().all(|l| visible_width(l) == w0));
    }

    #[test]
    fn no_box_renders_two_lines() {
        let p = sample_payload();
        let cfg = RenderConfig {
            color: false,
            all_quotas: false,
            show_cost: false,
            no_box: true,
            bar_width: None,
            now_unix: 0,
        };
        let out = render_statusline(&p, None, &cfg);
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines.len(), 2);
        assert_eq!(
            lines[0],
            ".../demo/agy-statusline  │  Gemini 4 Neon · high  │  Ctx 25%"
        );
        assert_eq!(
            lines[1],
            "5h ▮▮▮▮▮▮▮▮▯▯  85% · ◕ 3h24m  │  7d ▮▮▮▮▯▯▯▯▯▯  42% · ◕ 5d12h"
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
            no_box: true,
            bar_width: None,
            now_unix: 0,
        };
        let out = render_statusline(&p, None, &cfg);
        let line1 = out.lines().next().unwrap();
        assert!(line1.contains("Gemini 4 Neon (High)"));
        assert!(!line1.contains("· high"));
    }

    #[test]
    fn applies_truecolor_rgb_codes_and_separate_track() {
        let mut p = sample_payload();
        p.context_used_pct = Some(85.0);
        p.quotas[0].remaining_fraction = Some(0.15); // red
        p.quotas[1].remaining_fraction = Some(0.35); // amber

        let cfg = RenderConfig {
            color: true,
            all_quotas: false,
            show_cost: false,
            no_box: false,
            bar_width: None,
            now_unix: 0,
        };
        let out = render_statusline(&p, None, &cfg);
        // Border #334155
        assert!(out.contains("\x1b[38;2;51;65;85m╭"));
        // Red context #F87171
        assert!(out.contains("\x1b[38;2;248;113;113mCtx 85%\x1b[0m"));
        // Red filled bar #EF4444 + separate empty track #334155 + bold pct #F87171 + divider dot + muted duration
        assert!(out.contains("\x1b[38;2;239;68;68m▮\x1b[0m"));
        assert!(out.contains("\x1b[38;2;51;65;85m▮▮▮▮▮▮▮▮▮\x1b[0m"));
        assert!(out.contains("\x1b[1;38;2;248;113;113m  15%\x1b[0m"));
        assert!(out.contains(
            "\x1b[38;2;71;85;105m · \x1b[0m\x1b[38;2;56;189;248m◕\x1b[0m \x1b[38;2;148;163;184m3h24m\x1b[0m"
        ));
        // Amber filled bar #F59E0B + bold pct #FBBF24
        assert!(out.contains("\x1b[38;2;245;158;11m▮▮▮\x1b[0m"));
        assert!(out.contains("\x1b[1;38;2;251;191;36m  35%\x1b[0m"));
    }

    #[test]
    fn omits_box_automatically_when_narrow_width_is_tight() {
        let mut p = sample_payload();
        p.terminal_width = Some(52);
        let cfg = RenderConfig {
            color: false,
            all_quotas: false,
            show_cost: false,
            no_box: false,
            bar_width: None,
            now_unix: 0,
        };
        let out = render_statusline(&p, None, &cfg);
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0], "agy-statusline │ Gemini 4 Neon · high │ Ctx 25%");
        assert_eq!(lines[1], "5h ▮▮▮▮▮▯ 85% · ◕ 3h24m │ 7d ▮▮▯▯▯▯ 42% · ◕ 5d12h");
    }

    #[test]
    fn renders_empty_payload_gracefully() {
        let p = StatusPayload::default();
        let cfg = RenderConfig {
            color: false,
            all_quotas: false,
            show_cost: false,
            no_box: true,
            bar_width: None,
            now_unix: 0,
        };
        let out = render_statusline(&p, None, &cfg);
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0], "~  │  No Model  │  Ctx --");
        assert_eq!(lines[1], "5h ▯▯▯▯▯▯▯▯▯▯  --  │  7d ▯▯▯▯▯▯▯▯▯▯  --");
    }

    #[test]
    fn renders_execution_modes_with_colors_and_box_alignment() {
        let cases = [
            ("auto", "Auto Mode", "\x1b[1;38;2;52;211;153mAuto Mode\x1b[0m"),
            (
                "accept-edits",
                "Accept Edits",
                "\x1b[1;38;2;251;191;36mAccept Edits\x1b[0m",
            ),
            (
                "acceptEdits",
                "Accept Edits",
                "\x1b[1;38;2;251;191;36mAccept Edits\x1b[0m",
            ),
            ("plan", "Plan Mode", "\x1b[1;38;2;56;189;248mPlan Mode\x1b[0m"),
            ("default", "Default", "\x1b[38;2;148;163;184mDefault\x1b[0m"),
            (
                "bypassPermissions",
                "Bypass",
                "\x1b[1;38;2;248;113;113mBypass\x1b[0m",
            ),
        ];

        for (raw, expected_plain, expected_colored) in cases {
            let mut p = sample_payload();
            p.mode = Some(raw.to_string());

            let cfg_plain = RenderConfig {
                color: false,
                all_quotas: false,
                show_cost: false,
                no_box: false,
                bar_width: None,
                now_unix: 0,
            };
            let out_plain = render_statusline(&p, None, &cfg_plain);
            let lines: Vec<&str> = out_plain.lines().collect();
            assert_eq!(lines.len(), 4);
            let w0 = visible_width(lines[0]);
            assert!(lines.iter().all(|l| visible_width(l) == w0));
            assert!(lines[1].contains(&format!("Ctx 25%  │  {expected_plain}")));

            let cfg_color = RenderConfig {
                color: true,
                ..cfg_plain
            };
            let out_color = render_statusline(&p, None, &cfg_color);
            assert!(out_color.contains(expected_colored));
        }
    }

    #[test]
    fn renders_compact_mode_labels_in_narrow_width() {
        for (raw, expected) in [("auto", "Auto"), ("accept-edits", "Accept"), ("plan", "Plan")] {
            let mut p = sample_payload();
            p.terminal_width = Some(60);
            p.mode = Some(raw.to_string());
            let cfg = RenderConfig {
                color: false,
                all_quotas: false,
                show_cost: false,
                no_box: true,
                bar_width: None,
                now_unix: 0,
            };
            let out = render_statusline(&p, None, &cfg);
            let line1 = out.lines().next().unwrap();
            assert!(line1.ends_with(&format!("Ctx 25% │ {expected}")));
        }
    }

    #[test]
    fn renders_cycle_mode_from_json_payload() {
        let cfg = RenderConfig {
            color: false,
            all_quotas: false,
            show_cost: false,
            no_box: true,
            bar_width: None,
            now_unix: 0,
        };

        for (mode_val, expected_label) in [
            ("auto", "Auto Mode"),
            ("accept-edits", "Accept Edits"),
            ("plan", "Plan Mode"),
        ] {
            let raw = format!(
                r#"{{"workspace":{{"current_dir":"/tmp/app"}},"model":{{"display_name":"Gemini 4 Neon"}},"context_window":{{"used_percentage":25}},"cycle_mode":"{mode_val}"}}"#
            );
            let payload = StatusPayload::from_json(&crate::json::parse(&raw).unwrap());
            let out = render_statusline(&payload, None, &cfg);
            let line1 = out.lines().next().unwrap();
            assert!(line1.ends_with(&format!("Ctx 25%  │  {expected_label}")));
        }

        let raw_omitted = r#"{"workspace":{"current_dir":"/tmp/app"},"model":{"display_name":"Gemini 4 Neon"},"context_window":{"used_percentage":25}}"#;
        let payload_omitted = StatusPayload::from_json(&crate::json::parse(raw_omitted).unwrap());
        let out_omitted = render_statusline(&payload_omitted, None, &cfg);
        let line1_omitted = out_omitted.lines().next().unwrap();
        assert!(line1_omitted.ends_with("Ctx 25%"));
    }

    #[test]
    fn renders_countdown_ring_progression_and_box_alignment() {
        let cases = [
            (5 * 3600, '●', "5h"),
            (3 * 3600 + 24 * 60, '◕', "3h24m"),
            (2 * 3600 + 30 * 60, '◑', "2h30m"),
            (3600 + 30 * 60, '◔', "1h30m"),
            (0, '○', "now"),
        ];

        for (secs, expected_glyph, expected_dur) in cases {
            let mut p = sample_payload();
            p.quotas[0].reset_in_seconds = Some(secs);
            let cfg = RenderConfig {
                color: false,
                all_quotas: false,
                show_cost: false,
                no_box: false,
                bar_width: None,
                now_unix: 0,
            };
            let out = render_statusline(&p, None, &cfg);
            let lines: Vec<&str> = out.lines().collect();
            assert_eq!(lines.len(), 4);
            let w0 = visible_width(lines[0]);
            assert!(lines.iter().all(|l| visible_width(l) == w0));
            assert!(lines[2].contains(&format!("· {expected_glyph} {expected_dur}")));
        }
    }

    #[test]
    fn omits_ring_when_window_duration_is_unknown() {
        let mut p = sample_payload();
        p.quotas = vec![QuotaBucket {
            id: "custom-bucket".into(),
            remaining_fraction: Some(0.5),
            reset_in_seconds: Some(3600),
            ..Default::default()
        }];
        let cfg = RenderConfig {
            color: false,
            all_quotas: true,
            show_cost: false,
            no_box: true,
            bar_width: None,
            now_unix: 0,
        };
        let out = render_statusline(&p, None, &cfg);
        let line2 = out.lines().nth(1).unwrap();
        assert_eq!(line2, "custom-bucket ▮▮▮▮▮▯▯▯▯▯  50% · 1h");
        assert!(!['○', '◔', '◑', '◕', '●'].iter().any(|g| line2.contains(*g)));
    }
}
