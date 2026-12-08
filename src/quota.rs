use crate::payload::{QuotaBucket, StatusPayload};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelFamily {
    Gemini,
    Argon,
    ThirdParty,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BucketKind {
    Gemini5h,
    GeminiWeekly,
    ArgonWeekly,
    ThirdParty5h,
    ThirdPartyWeekly,
    Generic5h,
    GenericWeekly,
    Unknown,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DisplayQuota {
    pub label: String,
    pub bucket: Option<QuotaBucket>,
}

pub fn detect_model_family(payload: &StatusPayload) -> ModelFamily {
    let combined = format!(
        "{} {}",
        payload.model_id.as_deref().unwrap_or(""),
        payload.model_name.as_deref().unwrap_or("")
    )
    .to_ascii_lowercase();

    const THIRD_PARTY_KEYWORDS: [&str; 7] = [
        "claude",
        "sonnet",
        "opus",
        "haiku",
        "gpt",
        "openai",
        "anthropic",
    ];
    if THIRD_PARTY_KEYWORDS.iter().any(|kw| combined.contains(kw)) {
        ModelFamily::ThirdParty
    } else if combined.contains("argon") {
        ModelFamily::Argon
    } else {
        ModelFamily::Gemini
    }
}

fn classify_bucket(bucket: &QuotaBucket) -> BucketKind {
    let id = bucket.id.to_ascii_lowercase().replace('_', "-");
    let win = bucket
        .window
        .as_deref()
        .unwrap_or("")
        .to_ascii_lowercase();

    if id == "gemini-argon-wtu-weekly" || (id.contains("argon") && is_weekly_hint(&id, &win)) {
        return BucketKind::ArgonWeekly;
    }
    if id == "3p-5h" || (is_3p_id(&id) && is_5h_hint(&id, &win)) {
        return BucketKind::ThirdParty5h;
    }
    if id == "3p-weekly" || (is_3p_id(&id) && is_weekly_hint(&id, &win)) {
        return BucketKind::ThirdPartyWeekly;
    }
    if id == "gemini-5h" || (id.contains("gemini") && is_5h_hint(&id, &win)) {
        return BucketKind::Gemini5h;
    }
    if id == "gemini-weekly" || (id.contains("gemini") && is_weekly_hint(&id, &win)) {
        return BucketKind::GeminiWeekly;
    }
    if is_5h_hint(&id, &win) {
        return BucketKind::Generic5h;
    }
    if is_weekly_hint(&id, &win) {
        return BucketKind::GenericWeekly;
    }
    BucketKind::Unknown
}

fn is_3p_id(id: &str) -> bool {
    id.starts_with("3p") || id.contains("claude") || id.contains("gpt") || id.contains("third-party")
}

fn is_5h_hint(id: &str, win: &str) -> bool {
    id.contains("5h")
        || id.contains("five-hour")
        || win.contains("5 hour")
        || win.contains("5h")
}

fn is_weekly_hint(id: &str, win: &str) -> bool {
    id.contains("weekly")
        || id.contains("7d")
        || id.contains("week")
        || win.contains("7 day")
        || win.contains("weekly")
}

fn label_for_kind(kind: BucketKind, raw_id: &str) -> String {
    match kind {
        BucketKind::Gemini5h | BucketKind::Generic5h => "5h".to_string(),
        BucketKind::GeminiWeekly | BucketKind::GenericWeekly => "7d".to_string(),
        BucketKind::ArgonWeekly => "Argon 7d".to_string(),
        BucketKind::ThirdParty5h => "3P 5h".to_string(),
        BucketKind::ThirdPartyWeekly => "3P 7d".to_string(),
        BucketKind::Unknown => raw_id.to_string(),
    }
}

pub fn select_quotas(payload: &StatusPayload, all_quotas: bool) -> Vec<DisplayQuota> {
    let active: Vec<&QuotaBucket> = payload.quotas.iter().filter(|b| !b.disabled).collect();

    if all_quotas {
        if active.is_empty() {
            return vec![
                DisplayQuota {
                    label: "5h".to_string(),
                    bucket: None,
                },
                DisplayQuota {
                    label: "7d".to_string(),
                    bucket: None,
                },
            ];
        }
        return active
            .into_iter()
            .map(|b| {
                let kind = classify_bucket(b);
                DisplayQuota {
                    label: label_for_kind(kind, &b.id),
                    bucket: Some(b.clone()),
                }
            })
            .collect();
    }

    let family = detect_model_family(payload);
    let find_kind = |target: BucketKind| -> Option<QuotaBucket> {
        active
            .iter()
            .find(|b| classify_bucket(b) == target)
            .map(|b| (*b).clone())
    };

    let has_3p = active.iter().any(|b| {
        matches!(
            classify_bucket(b),
            BucketKind::ThirdParty5h | BucketKind::ThirdPartyWeekly
        )
    });

    if family == ModelFamily::ThirdParty && has_3p {
        let b5h = find_kind(BucketKind::ThirdParty5h).or_else(|| find_kind(BucketKind::Generic5h));
        let b7d =
            find_kind(BucketKind::ThirdPartyWeekly).or_else(|| find_kind(BucketKind::GenericWeekly));
        return vec![
            DisplayQuota {
                label: "3P 5h".to_string(),
                bucket: b5h,
            },
            DisplayQuota {
                label: "3P 7d".to_string(),
                bucket: b7d,
            },
        ];
    }

    let b5h = find_kind(BucketKind::Gemini5h).or_else(|| find_kind(BucketKind::Generic5h));
    let b7d = find_kind(BucketKind::GeminiWeekly).or_else(|| find_kind(BucketKind::GenericWeekly));

    let mut result = vec![
        DisplayQuota {
            label: "5h".to_string(),
            bucket: b5h,
        },
        DisplayQuota {
            label: "7d".to_string(),
            bucket: b7d,
        },
    ];

    if family == ModelFamily::Argon {
        if let Some(argon) = find_kind(BucketKind::ArgonWeekly) {
            result.push(DisplayQuota {
                label: "Argon 7d".to_string(),
                bucket: Some(argon),
            });
        }
    }

    result
}

pub fn resolve_reset_seconds(bucket: &QuotaBucket, now_unix: i64) -> Option<i64> {
    if let Some(secs) = bucket.reset_in_seconds {
        return Some(secs.max(0));
    }
    let ts = bucket.reset_time.as_deref()?;
    let reset_unix = parse_iso8601_unix(ts)?;
    Some((reset_unix - now_unix).max(0))
}

pub fn resolve_window_seconds(bucket: &QuotaBucket) -> Option<i64> {
    match classify_bucket(bucket) {
        BucketKind::Gemini5h | BucketKind::ThirdParty5h | BucketKind::Generic5h => Some(5 * 3600),
        BucketKind::GeminiWeekly
        | BucketKind::ArgonWeekly
        | BucketKind::ThirdPartyWeekly
        | BucketKind::GenericWeekly => Some(7 * 86400),
        BucketKind::Unknown => bucket
            .window
            .as_deref()
            .and_then(parse_window_seconds)
            .or_else(|| parse_window_seconds(&bucket.id)),
    }
}

fn parse_window_seconds(raw: &str) -> Option<i64> {
    let lower = raw.to_ascii_lowercase();
    let tokens: Vec<&str> = lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|t| !t.is_empty())
        .collect();

    let unit_multiplier = |unit: &str| -> Option<i64> {
        match unit {
            "d" | "day" | "days" => Some(86400),
            "h" | "hr" | "hrs" | "hour" | "hours" => Some(3600),
            "m" | "min" | "mins" | "minute" | "minutes" => Some(60),
            _ => None,
        }
    };

    for (idx, token) in tokens.iter().enumerate() {
        let digits_len = token.bytes().take_while(|b| b.is_ascii_digit()).count();
        if digits_len > 0 && digits_len < token.len() {
            if let Ok(n) = token[..digits_len].parse::<i64>() {
                if n > 0 {
                    if let Some(mult) = unit_multiplier(&token[digits_len..]) {
                        return n.checked_mul(mult);
                    }
                }
            }
        } else if digits_len == token.len() {
            if let (Ok(n), Some(&next)) = (token.parse::<i64>(), tokens.get(idx + 1)) {
                if n > 0 {
                    if let Some(mult) = unit_multiplier(next) {
                        return n.checked_mul(mult);
                    }
                }
            }
        }
    }

    for token in &tokens {
        match *token {
            "monthly" | "month" => return Some(30 * 86400),
            "daily" => return Some(86400),
            "hourly" => return Some(3600),
            _ => {}
        }
    }

    None
}

pub fn countdown_ring_glyph(reset_secs: i64, window_secs: i64) -> Option<char> {
    if window_secs <= 0 {
        return None;
    }
    let remaining = (reset_secs.max(0) as f64 / window_secs as f64).clamp(0.0, 1.0);
    let glyph = if remaining < 0.125 {
        '○'
    } else if remaining < 0.375 {
        '◔'
    } else if remaining < 0.625 {
        '◑'
    } else if remaining < 0.875 {
        '◕'
    } else {
        '●'
    };
    Some(glyph)
}

pub fn format_duration(secs: i64) -> String {
    if secs <= 0 {
        return "now".to_string();
    }
    if secs < 60 {
        return "<1m".to_string();
    }
    let total_mins = secs / 60;
    if secs < 3600 {
        return format!("{total_mins}m");
    }
    let total_hours = secs / 3600;
    let rem_mins = (secs % 3600) / 60;
    if secs < 86400 {
        if rem_mins == 0 {
            return format!("{total_hours}h");
        }
        return format!("{total_hours}h{rem_mins}m");
    }
    let days = secs / 86400;
    let rem_hours = (secs % 86400) / 3600;
    if rem_hours == 0 {
        format!("{days}d")
    } else {
        format!("{days}d{rem_hours}h")
    }
}

/// Parses RFC 3339 / ISO 8601 timestamps such as `2026-12-07T21:22:00Z`,
/// `2026-12-07T21:22:00.123456Z`, or `2026-12-08T05:22:00+08:00` into Unix seconds.
pub fn parse_iso8601_unix(ts: &str) -> Option<i64> {
    let s = ts.trim();
    if s.len() < 20 {
        return None;
    }
    let b = s.as_bytes();
    if b[4] != b'-' || b[7] != b'-' || (b[10] != b'T' && b[10] != b't' && b[10] != b' ') {
        return None;
    }
    if b[13] != b':' || b[16] != b':' {
        return None;
    }

    let year: i64 = s[0..4].parse().ok()?;
    let month: u32 = s[5..7].parse().ok()?;
    let day: u32 = s[8..10].parse().ok()?;
    let hour: i64 = s[11..13].parse().ok()?;
    let min: i64 = s[14..16].parse().ok()?;
    let sec: i64 = s[17..19].parse().ok()?;

    if !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || !(0..=23).contains(&hour)
        || !(0..=59).contains(&min)
        || !(0..=60).contains(&sec)
    {
        return None;
    }

    let mut rest = &s[19..];
    if let Some(stripped) = rest.strip_prefix('.') {
        let digits = stripped
            .bytes()
            .take_while(|c| c.is_ascii_digit())
            .count();
        if digits == 0 {
            return None;
        }
        rest = &stripped[digits..];
    }

    let offset_secs: i64 = if rest.eq_ignore_ascii_case("z") {
        0
    } else if rest.starts_with('+') || rest.starts_with('-') {
        let sign = if rest.starts_with('-') { -1 } else { 1 };
        let tz = &rest[1..];
        let (hh_str, mm_str) = if let Some((h, m)) = tz.split_once(':') {
            (h, m)
        } else if tz.len() == 4 {
            (&tz[0..2], &tz[2..4])
        } else {
            return None;
        };
        let hh: i64 = hh_str.parse().ok()?;
        let mm: i64 = mm_str.parse().ok()?;
        if !(0..=23).contains(&hh) || !(0..=59).contains(&mm) {
            return None;
        }
        sign * (hh * 3600 + mm * 60)
    } else {
        return None;
    };

    let days = days_from_civil(year, month, day);
    let utc_secs = days * 86400 + hour * 3600 + min * 60 + sec - offset_secs;
    Some(utc_secs)
}

/// Howard Hinnant's civil-from/to-days algorithm (days since 1970-01-01).
fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let y = year - if month <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let m = month as i64;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + (day as i64) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bucket(id: &str, frac: f64) -> QuotaBucket {
        QuotaBucket {
            id: id.to_string(),
            remaining_fraction: Some(frac),
            ..Default::default()
        }
    }

    #[test]
    fn detects_model_families() {
        let g = StatusPayload {
            model_name: Some("Gemini 4 Neon".into()),
            ..Default::default()
        };
        assert_eq!(detect_model_family(&g), ModelFamily::Gemini);

        let a = StatusPayload {
            model_id: Some("Gemini 4 Argon (High)".into()),
            ..Default::default()
        };
        assert_eq!(detect_model_family(&a), ModelFamily::Argon);

        let c = StatusPayload {
            model_name: Some("Claude Sonnet 4.6".into()),
            ..Default::default()
        };
        assert_eq!(detect_model_family(&c), ModelFamily::ThirdParty);
    }

    #[test]
    fn selects_gemini_argon_and_3p_buckets_with_disabled_filtering() {
        let mut p = StatusPayload {
            model_id: Some("Gemini 4 Argon".into()),
            quotas: vec![
                QuotaBucket {
                    disabled: true,
                    ..bucket("gemini-5h", 0.1)
                },
                bucket("gemini-weekly", 0.72),
                bucket("gemini-argon-wtu-weekly", 0.55),
                bucket("3p-5h", 0.90),
                bucket("3p-weekly", 0.80),
            ],
            ..Default::default()
        };

        let sel = select_quotas(&p, false);
        assert_eq!(sel.len(), 3);
        assert_eq!(sel[0].label, "5h");
        assert!(sel[0].bucket.is_none()); // disabled gemini-5h filtered out
        assert_eq!(sel[1].label, "7d");
        assert_eq!(sel[1].bucket.as_ref().unwrap().remaining_fraction, Some(0.72));
        assert_eq!(sel[2].label, "Argon 7d");
        assert_eq!(sel[2].bucket.as_ref().unwrap().remaining_fraction, Some(0.55));

        p.model_id = Some("Claude Opus 4.6".into());
        let sel_3p = select_quotas(&p, false);
        assert_eq!(sel_3p.len(), 2);
        assert_eq!(sel_3p[0].label, "3P 5h");
        assert_eq!(sel_3p[0].bucket.as_ref().unwrap().remaining_fraction, Some(0.90));
        assert_eq!(sel_3p[1].label, "3P 7d");
        assert_eq!(sel_3p[1].bucket.as_ref().unwrap().remaining_fraction, Some(0.80));

        let sel_all = select_quotas(&p, true);
        assert_eq!(sel_all.len(), 4);
    }

    #[test]
    fn parses_iso8601_and_resolves_countdown() {
        assert_eq!(parse_iso8601_unix("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(
            parse_iso8601_unix("2026-12-07T21:22:00.500Z"),
            parse_iso8601_unix("2026-12-08T05:22:00+08:00")
        );

        let now = parse_iso8601_unix("2026-12-07T18:00:00Z").unwrap();
        let b = QuotaBucket {
            id: "gemini-5h".into(),
            reset_time: Some("2026-12-07T21:24:00Z".into()),
            ..Default::default()
        };
        assert_eq!(resolve_reset_seconds(&b, now), Some(3 * 3600 + 24 * 60));

        let b2 = QuotaBucket {
            id: "gemini-5h".into(),
            reset_in_seconds: Some(-5),
            reset_time: Some("2026-12-07T21:24:00Z".into()),
            ..Default::default()
        };
        assert_eq!(resolve_reset_seconds(&b2, now), Some(0));
    }

    #[test]
    fn formats_durations() {
        assert_eq!(format_duration(0), "now");
        assert_eq!(format_duration(45), "<1m");
        assert_eq!(format_duration(60), "1m");
        assert_eq!(format_duration(3600), "1h");
        assert_eq!(format_duration(3 * 3600 + 24 * 60), "3h24m");
        assert_eq!(format_duration(5 * 86400), "5d");
        assert_eq!(format_duration(5 * 86400 + 12 * 3600), "5d12h");
    }

    #[test]
    fn resolves_window_seconds_for_known_and_custom_buckets() {
        assert_eq!(resolve_window_seconds(&bucket("gemini-5h", 0.5)), Some(5 * 3600));
        assert_eq!(resolve_window_seconds(&bucket("gemini-weekly", 0.5)), Some(7 * 86400));
        assert_eq!(
            resolve_window_seconds(&bucket("gemini-argon-wtu-weekly", 0.5)),
            Some(7 * 86400)
        );
        assert_eq!(resolve_window_seconds(&bucket("3p-5h", 0.5)), Some(5 * 3600));
        assert_eq!(resolve_window_seconds(&bucket("3p-weekly", 0.5)), Some(7 * 86400));

        let custom_win_hours = QuotaBucket {
            id: "custom-a".into(),
            window: Some("24 hours".into()),
            ..Default::default()
        };
        assert_eq!(resolve_window_seconds(&custom_win_hours), Some(24 * 3600));

        let custom_win_days = QuotaBucket {
            id: "custom-b".into(),
            window: Some("30d".into()),
            ..Default::default()
        };
        assert_eq!(resolve_window_seconds(&custom_win_days), Some(30 * 86400));

        assert_eq!(resolve_window_seconds(&bucket("quota-12h", 0.5)), Some(12 * 3600));
        assert_eq!(resolve_window_seconds(&bucket("daily-limit", 0.5)), Some(86400));
        assert_eq!(resolve_window_seconds(&bucket("custom", 0.5)), None);
    }

    #[test]
    fn maps_countdown_ring_glyphs_from_full_to_empty() {
        let w = 1000;
        assert_eq!(countdown_ring_glyph(1000, w), Some('●'));
        assert_eq!(countdown_ring_glyph(875, w), Some('●'));
        assert_eq!(countdown_ring_glyph(874, w), Some('◕'));
        assert_eq!(countdown_ring_glyph(625, w), Some('◕'));
        assert_eq!(countdown_ring_glyph(624, w), Some('◑'));
        assert_eq!(countdown_ring_glyph(375, w), Some('◑'));
        assert_eq!(countdown_ring_glyph(374, w), Some('◔'));
        assert_eq!(countdown_ring_glyph(125, w), Some('◔'));
        assert_eq!(countdown_ring_glyph(124, w), Some('○'));
        assert_eq!(countdown_ring_glyph(0, w), Some('○'));

        assert_eq!(countdown_ring_glyph(3 * 3600 + 24 * 60, 5 * 3600), Some('◕'));
        assert_eq!(countdown_ring_glyph(5 * 86400 + 12 * 3600, 7 * 86400), Some('◕'));
        assert_eq!(countdown_ring_glyph(2000, w), Some('●'));
        assert_eq!(countdown_ring_glyph(100, 0), None);
        assert_eq!(countdown_ring_glyph(100, -10), None);
    }
}
