mod git;
mod json;
mod payload;
mod quota;
mod render;

use std::env;
use std::io::{self, Read};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::payload::StatusPayload;
use crate::render::RenderConfig;

struct CliOptions {
    no_color: bool,
    all_quotas: bool,
    show_cost: bool,
    no_box: bool,
    bar_width: Option<usize>,
    show_help: bool,
    show_version: bool,
}

impl CliOptions {
    fn from_args<I: IntoIterator<Item = String>>(args: I) -> Self {
        let mut opts = Self {
            no_color: env::var_os("NO_COLOR")
                .map(|v| !v.is_empty())
                .unwrap_or(false),
            all_quotas: false,
            show_cost: false,
            no_box: false,
            bar_width: None,
            show_help: false,
            show_version: false,
        };

        let mut iter = args.into_iter().skip(1);
        while let Some(arg) = iter.next() {
            match arg.as_str() {
                "--no-color" => opts.no_color = true,
                "--all-quotas" => opts.all_quotas = true,
                "--show-cost" => opts.show_cost = true,
                "--no-box" => opts.no_box = true,
                "-h" | "--help" => opts.show_help = true,
                "-V" | "--version" => opts.show_version = true,
                "--bar-width" => {
                    if let Some(val) = iter.next() {
                        if let Ok(n) = val.parse::<usize>() {
                            if n > 0 {
                                opts.bar_width = Some(n);
                            }
                        }
                    }
                }
                _ => {
                    if let Some(val) = arg.strip_prefix("--bar-width=") {
                        if let Ok(n) = val.parse::<usize>() {
                            if n > 0 {
                                opts.bar_width = Some(n);
                            }
                        }
                    }
                }
            }
        }

        opts
    }
}

fn current_unix_seconds() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn print_help() {
    println!(
        "agy-statusline {}\n\
         Two-line statusline renderer for Google Antigravity CLI (agy).\n\n\
         USAGE:\n  \
           agy-statusline [OPTIONS]\n\n\
         OPTIONS:\n  \
           --all-quotas       Show all non-disabled quota buckets instead of model-filtered buckets\n  \
           --show-cost        Show estimated session USD cost on line 1\n  \
           --no-box           Disable the rounded dock box border (plain two-line output)\n  \
           --no-color         Disable ANSI colors (also honors NO_COLOR env var)\n  \
           --bar-width <N>    Override progress bar width in characters\n  \
           -h, --help         Print help information\n  \
           -V, --version      Print version information",
        env!("CARGO_PKG_VERSION")
    );
}

fn main() {
    let opts = CliOptions::from_args(env::args());

    if opts.show_help {
        print_help();
        return;
    }
    if opts.show_version {
        println!("agy-statusline {}", env!("CARGO_PKG_VERSION"));
        return;
    }

    let mut raw_bytes = Vec::new();
    let _ = io::stdin().read_to_end(&mut raw_bytes);
    let raw_str = String::from_utf8_lossy(&raw_bytes);

    let payload = if raw_str.trim().is_empty() {
        StatusPayload::default()
    } else {
        match json::parse(&raw_str) {
            Ok(val) => StatusPayload::from_json(&val),
            Err(_) => StatusPayload::default(),
        }
    };

    let git_info = payload
        .vcs_branch
        .as_ref()
        .map(|branch| git::GitInfo {
            branch: branch.clone(),
            dirty: payload.vcs_dirty,
        })
        .or_else(|| payload.cwd.as_deref().and_then(git::detect_git_info));

    let config = RenderConfig {
        color: !opts.no_color,
        all_quotas: opts.all_quotas,
        show_cost: opts.show_cost,
        no_box: opts.no_box,
        bar_width: opts.bar_width,
        now_unix: current_unix_seconds(),
    };

    let output = render::render_statusline(&payload, git_info.as_ref(), &config);
    println!("{output}");
}
