use crate::json::JsonValue;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct QuotaBucket {
    pub id: String,
    pub window: Option<String>,
    pub remaining_fraction: Option<f64>,
    pub remaining_amount: Option<f64>,
    pub reset_time: Option<String>,
    pub reset_in_seconds: Option<i64>,
    pub disabled: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct StatusPayload {
    pub cwd: Option<String>,
    pub terminal_width: Option<usize>,
    pub model_id: Option<String>,
    pub model_name: Option<String>,
    pub model_effort: Option<String>,
    pub context_used_pct: Option<f64>,
    pub context_window_size: Option<u64>,
    pub cost_total_usd: Option<f64>,
    pub vcs_branch: Option<String>,
    pub vcs_dirty: bool,
    pub mode: Option<String>,
    pub quotas: Vec<QuotaBucket>,
}

impl StatusPayload {
    pub fn from_json(root: &JsonValue) -> Self {
        let mut payload = Self::default();
        if root.as_object().is_none() {
            return payload;
        }

        payload.cwd = non_empty_str(
            root.get("workspace")
                .and_then(|w| w.get("current_dir"))
                .and_then(|v| v.as_str()),
        )
        .or_else(|| non_empty_str(root.get("cwd").and_then(|v| v.as_str())))
        .or_else(|| {
            non_empty_str(
                root.get("workspace")
                    .and_then(|w| w.get("project_dir"))
                    .and_then(|v| v.as_str()),
            )
        });

        payload.terminal_width = root
            .get("terminal_width")
            .and_then(|v| v.as_u64())
            .and_then(|w| usize::try_from(w).ok())
            .filter(|&w| w > 0);

        if let Some(model_val) = root.get("model") {
            if let Some(s) = non_empty_str(model_val.as_str()) {
                payload.model_id = Some(s.clone());
                payload.model_name = Some(s);
            } else if model_val.as_object().is_some() {
                let id = non_empty_str(model_val.get("id").and_then(|v| v.as_str()));
                let display = non_empty_str(model_val.get("display_name").and_then(|v| v.as_str()));
                payload.model_id = id.clone();
                payload.model_name = display.or(id);
                payload.model_effort =
                    non_empty_str(model_val.get("effort").and_then(|v| v.as_str()));
            }
        }

        if let Some(cw) = root.get("context_window") {
            payload.context_window_size = cw
                .get("context_window_size")
                .and_then(|v| v.as_u64())
                .filter(|&n| n > 0);

            let used_pct = cw
                .get("used_percentage")
                .and_then(|v| v.as_f64())
                .or_else(|| {
                    cw.get("remaining_percentage")
                        .and_then(|v| v.as_f64())
                        .map(|rem| 100.0 - rem)
                })
                .or_else(|| {
                    let size = payload.context_window_size? as f64;
                    let input_tok = cw
                        .get("total_input_tokens")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.0);
                    let output_tok = cw
                        .get("total_output_tokens")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.0);
                    let has_toks = cw.get("total_input_tokens").is_some()
                        || cw.get("total_output_tokens").is_some();
                    if has_toks && size > 0.0 {
                        Some((input_tok + output_tok) / size * 100.0)
                    } else {
                        None
                    }
                });

            payload.context_used_pct = used_pct.map(|p| p.clamp(0.0, 100.0));
        }

        payload.cost_total_usd = root
            .get("cost")
            .and_then(|c| c.get("total_usd"))
            .and_then(|v| v.as_f64())
            .filter(|&c| c >= 0.0);

        if let Some(vcs) = root.get("vcs") {
            payload.vcs_branch = non_empty_str(vcs.get("branch").and_then(|v| v.as_str()));
            payload.vcs_dirty = vcs
                .get("dirty")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
        }

        payload.mode = parse_mode(root);
        payload.quotas = parse_quotas(root);
        payload
    }
}

fn extract_mode_value(val: &JsonValue) -> Option<String> {
    if let Some(s) = non_empty_str(val.as_str()) {
        return Some(s);
    }
    if val.as_object().is_some() {
        for key in ["id", "mode", "name", "display_name", "label"] {
            if let Some(s) = non_empty_str(val.get(key).and_then(|v| v.as_str())) {
                return Some(s);
            }
        }
    }
    None
}

fn parse_mode(root: &JsonValue) -> Option<String> {
    for key in [
        "cycle_mode",
        "cycleMode",
        "agent_mode",
        "agentMode",
        "permission_mode",
        "permissionMode",
        "approval_mode",
        "approvalMode",
        "execution_mode",
        "executionMode",
        "mode",
    ] {
        if let Some(mode) = root.get(key).and_then(extract_mode_value) {
            return Some(mode);
        }
    }

    for (parent_key, child_keys) in [
        ("agent", &["mode", "agent_mode", "agentMode"][..]),
        ("session", &["agent_mode", "permission_mode", "mode"][..]),
        ("permissions", &["mode", "permission_mode", ""][..]),
    ] {
        if let Some(parent) = root.get(parent_key) {
            for &child_key in child_keys {
                if child_key.is_empty() {
                    continue;
                }
                if let Some(mode) = parent.get(child_key).and_then(extract_mode_value) {
                    return Some(mode);
                }
            }
        }
    }

    for (keys, mapped) in [
        (["plan_mode", "planMode"], "plan"),
        (["auto_mode", "autoMode"], "auto"),
        (["accept_edits", "acceptEdits"], "accept-edits"),
    ] {
        for key in keys {
            if root.get(key).and_then(|v| v.as_bool()) == Some(true) {
                return Some(mapped.to_string());
            }
        }
    }

    None
}

fn non_empty_str(opt: Option<&str>) -> Option<String> {
    opt.map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
}

fn parse_quotas(root: &JsonValue) -> Vec<QuotaBucket> {
    let mut out = Vec::new();

    for key in ["quota", "quotas"] {
        if let Some(q) = root.get(key) {
            if let Some(entries) = q.as_object() {
                for (id, val) in entries {
                    if id == "buckets" {
                        if let Some(arr) = val.as_array() {
                            extend_from_buckets_array(&mut out, arr);
                            continue;
                        }
                    }
                    if val.as_object().is_some() {
                        out.push(parse_bucket_object(id, val));
                    }
                }
            } else if let Some(arr) = q.as_array() {
                extend_from_buckets_array(&mut out, arr);
            }
        }
    }

    if let Some(arr) = root.get("buckets").and_then(|v| v.as_array()) {
        extend_from_buckets_array(&mut out, arr);
    }

    out
}

fn extend_from_buckets_array(out: &mut Vec<QuotaBucket>, arr: &[JsonValue]) {
    for item in arr {
        if let Some(id) = non_empty_str(item.get("id").and_then(|v| v.as_str())) {
            if !out.iter().any(|existing| existing.id == id) {
                out.push(parse_bucket_object(&id, item));
            }
        }
    }
}

fn parse_bucket_object(id: &str, obj: &JsonValue) -> QuotaBucket {
    QuotaBucket {
        id: id.to_string(),
        window: non_empty_str(obj.get("window").and_then(|v| v.as_str())),
        remaining_fraction: obj
            .get("remaining_fraction")
            .and_then(|v| v.as_f64())
            .map(|f| f.clamp(0.0, 1.0)),
        remaining_amount: obj.get("remaining_amount").and_then(|v| v.as_f64()),
        reset_time: non_empty_str(obj.get("reset_time").and_then(|v| v.as_str())),
        reset_in_seconds: obj.get("reset_in_seconds").and_then(|v| v.as_i64()),
        disabled: obj
            .get("disabled")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json::parse;

    #[test]
    fn parses_official_quota_map_and_workspace() {
        let raw = r#"{
            "cwd": "/tmp/fallback",
            "terminal_width": 110,
            "workspace": {
                "current_dir": "/Users/dev/project",
                "project_dir": "/Users/dev/root"
            },
            "model": {
                "id": "Gemini 4 Neon (High)",
                "display_name": "Gemini 4 Neon",
                "effort": "high"
            },
            "context_window": {
                "used_percentage": 23.4,
                "context_window_size": 1048576
            },
            "cost": {
                "total_usd": 0.125
            },
            "quota": {
                "gemini-5h": {
                    "remaining_fraction": 0.85,
                    "reset_in_seconds": 12240,
                    "reset_time": "2026-12-07T23:00:00Z",
                    "disabled": false
                },
                "gemini-weekly": {
                    "remaining_fraction": 0.42,
                    "reset_in_seconds": 475200
                }
            }
        }"#;

        let payload = StatusPayload::from_json(&parse(raw).unwrap());
        assert_eq!(payload.cwd.as_deref(), Some("/Users/dev/project"));
        assert_eq!(payload.terminal_width, Some(110));
        assert_eq!(payload.model_id.as_deref(), Some("Gemini 4 Neon (High)"));
        assert_eq!(payload.model_name.as_deref(), Some("Gemini 4 Neon"));
        assert_eq!(payload.model_effort.as_deref(), Some("high"));
        assert_eq!(payload.context_used_pct, Some(23.4));
        assert_eq!(payload.context_window_size, Some(1_048_576));
        assert_eq!(payload.cost_total_usd, Some(0.125));
        assert_eq!(payload.quotas.len(), 2);
        assert_eq!(payload.quotas[0].id, "gemini-5h");
        assert_eq!(payload.quotas[0].remaining_fraction, Some(0.85));
        assert_eq!(payload.quotas[0].reset_in_seconds, Some(12240));
        assert_eq!(payload.quotas[1].id, "gemini-weekly");
    }

    #[test]
    fn parses_buckets_array_and_context_fallbacks() {
        let raw = r#"{
            "workspace": {"project_dir": "/repo"},
            "model": "Claude Sonnet 4.6",
            "context_window": {
                "remaining_percentage": 72.5,
                "context_window_size": 200000
            },
            "buckets": [
                {
                    "id": "3p-5h",
                    "window": "5 hours",
                    "remaining_fraction": 0.60,
                    "reset_time": "2026-12-07T21:30:00Z"
                },
                {
                    "id": "3p-weekly",
                    "window": "7 days",
                    "remaining_amount": 320.0
                }
            ]
        }"#;

        let payload = StatusPayload::from_json(&parse(raw).unwrap());
        assert_eq!(payload.cwd.as_deref(), Some("/repo"));
        assert_eq!(payload.model_name.as_deref(), Some("Claude Sonnet 4.6"));
        assert!((payload.context_used_pct.unwrap() - 27.5).abs() < 1e-6);
        assert_eq!(payload.quotas.len(), 2);
        assert_eq!(payload.quotas[0].window.as_deref(), Some("5 hours"));
        assert_eq!(payload.quotas[1].remaining_amount, Some(320.0));
    }

    #[test]
    fn parses_token_based_context_fallback_and_nested_quota_buckets() {
        let raw = r#"{
            "context_window": {
                "context_window_size": 1000,
                "total_input_tokens": 250,
                "total_output_tokens": 150
            },
            "quota": {
                "buckets": [
                    {"id": "gemini-5h", "remaining_fraction": 1.2}
                ]
            }
        }"#;

        let payload = StatusPayload::from_json(&parse(raw).unwrap());
        assert!((payload.context_used_pct.unwrap() - 40.0).abs() < 1e-6);
        assert_eq!(payload.quotas.len(), 1);
        assert_eq!(payload.quotas[0].remaining_fraction, Some(1.0));
    }

    #[test]
    fn parses_vcs_branch_and_dirty_flag() {
        let raw = r#"{
            "vcs": {
                "type": "git",
                "branch": "feat/statusline",
                "dirty": true
            }
        }"#;
        let payload = StatusPayload::from_json(&parse(raw).unwrap());
        assert_eq!(payload.vcs_branch.as_deref(), Some("feat/statusline"));
        assert!(payload.vcs_dirty);
    }

    #[test]
    fn parses_mode_from_top_level_keys_and_priority() {
        let p_mode = StatusPayload::from_json(&parse(r#"{"mode": "auto"}"#).unwrap());
        assert_eq!(p_mode.mode.as_deref(), Some("auto"));

        let p_agent_mode =
            StatusPayload::from_json(&parse(r#"{"agent_mode": "accept-edits"}"#).unwrap());
        assert_eq!(p_agent_mode.mode.as_deref(), Some("accept-edits"));

        let p_perm =
            StatusPayload::from_json(&parse(r#"{"permission_mode": "plan"}"#).unwrap());
        assert_eq!(p_perm.mode.as_deref(), Some("plan"));

        let p_camel = StatusPayload::from_json(&parse(r#"{"agentMode": "auto"}"#).unwrap());
        assert_eq!(p_camel.mode.as_deref(), Some("auto"));

        let p_approval =
            StatusPayload::from_json(&parse(r#"{"approval_mode": "bypassPermissions"}"#).unwrap());
        assert_eq!(p_approval.mode.as_deref(), Some("bypassPermissions"));

        let p_priority = StatusPayload::from_json(
            &parse(r#"{"mode": "default", "agent_mode": "auto"}"#).unwrap(),
        );
        assert_eq!(p_priority.mode.as_deref(), Some("auto"));

        let p_cycle_auto = StatusPayload::from_json(&parse(r#"{"cycle_mode": "auto"}"#).unwrap());
        assert_eq!(p_cycle_auto.mode.as_deref(), Some("auto"));

        let p_cycle_accept =
            StatusPayload::from_json(&parse(r#"{"cycle_mode": "accept-edits"}"#).unwrap());
        assert_eq!(p_cycle_accept.mode.as_deref(), Some("accept-edits"));

        let p_cycle_plan = StatusPayload::from_json(&parse(r#"{"cycle_mode": "plan"}"#).unwrap());
        assert_eq!(p_cycle_plan.mode.as_deref(), Some("plan"));

        let p_cycle_camel = StatusPayload::from_json(&parse(r#"{"cycleMode": "auto"}"#).unwrap());
        assert_eq!(p_cycle_camel.mode.as_deref(), Some("auto"));

        let p_cycle_null = StatusPayload::from_json(&parse(r#"{"cycle_mode": null}"#).unwrap());
        assert_eq!(p_cycle_null.mode, None);

        let p_cycle_priority = StatusPayload::from_json(
            &parse(r#"{"mode": "default", "agent_mode": "plan", "cycle_mode": "auto"}"#).unwrap(),
        );
        assert_eq!(p_cycle_priority.mode.as_deref(), Some("auto"));
    }

    #[test]
    fn parses_official_agy_schema_with_cycle_mode() {
        let raw = r#"{
            "cwd": "/home/user/my-project",
            "model": {
                "id": "Gemini 4 Argon (Medium)",
                "display_name": "Gemini 4 Argon (Medium)",
                "effort": "medium"
            },
            "workspace": {
                "current_dir": "/home/user/my-project",
                "project_dir": "/home/user/my-project"
            },
            "context_window": {
                "total_input_tokens": 88244,
                "total_output_tokens": 61074,
                "context_window_size": 1048576,
                "used_percentage": 14.24,
                "remaining_percentage": 85.76
            },
            "quota": {
                "gemini-weekly": {
                    "remaining_fraction": 0.9378,
                    "reset_time": "2026-07-06T07:50:32Z",
                    "reset_in_seconds": 560580
                }
            },
            "vcs": {"type": "git"},
            "cycle_mode": "plan",
            "terminal_width": 111,
            "cost": {"total_usd": 0.4213}
        }"#;

        let payload = StatusPayload::from_json(&parse(raw).unwrap());
        assert_eq!(payload.cwd.as_deref(), Some("/home/user/my-project"));
        assert_eq!(payload.terminal_width, Some(111));
        assert_eq!(payload.model_name.as_deref(), Some("Gemini 4 Argon (Medium)"));
        assert_eq!(payload.model_effort.as_deref(), Some("medium"));
        assert_eq!(payload.context_used_pct, Some(14.24));
        assert_eq!(payload.cost_total_usd, Some(0.4213));
        assert_eq!(payload.mode.as_deref(), Some("plan"));
        assert_eq!(payload.vcs_branch, None);
        assert_eq!(payload.quotas.len(), 1);
        assert_eq!(payload.quotas[0].id, "gemini-weekly");
    }

    #[test]
    fn parses_mode_from_object_nested_and_boolean_fallbacks() {
        let p_obj = StatusPayload::from_json(
            &parse(r#"{"agent_mode": {"id": "accept-edits", "display_name": "Accept Edits"}}"#)
                .unwrap(),
        );
        assert_eq!(p_obj.mode.as_deref(), Some("accept-edits"));

        let p_session =
            StatusPayload::from_json(&parse(r#"{"session": {"mode": "plan"}}"#).unwrap());
        assert_eq!(p_session.mode.as_deref(), Some("plan"));

        let p_agent =
            StatusPayload::from_json(&parse(r#"{"agent": {"mode": "auto"}}"#).unwrap());
        assert_eq!(p_agent.mode.as_deref(), Some("auto"));

        let p_bool = StatusPayload::from_json(&parse(r#"{"plan_mode": true}"#).unwrap());
        assert_eq!(p_bool.mode.as_deref(), Some("plan"));

        let p_empty = StatusPayload::from_json(
            &parse(r#"{"mode": "   ", "agent_mode": "", "plan_mode": false}"#).unwrap(),
        );
        assert_eq!(p_empty.mode, None);
    }

    #[test]
    fn handles_empty_object() {
        let payload = StatusPayload::from_json(&parse("{}").unwrap());
        assert_eq!(payload, StatusPayload::default());
    }
}
