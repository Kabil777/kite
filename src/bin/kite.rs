use kite_shell::{catalog, clipboard, commands, config, sdk, skill};
use std::env;
use std::io::{self, IsTerminal, Write};
use std::process::{Command, Stdio};

fn print_help() {
    println!(
        r#"kite — KITE launcher & plugin manager

USAGE:
  kite                        Launch kite-shell
  kite launch                 Launch kite-shell
  kite dmenu [options]        Run kite-shell in dmenu mode (reads stdin, prints selection)
                              Options: -p/--prompt <text>, -l/--lines <n>, -i, --index, --only-match, --password
  kite pinentry               Run Assuan pinentry loop using kite-shell (also via pinentry-kite)
  kite clipboard-watch        Run built-in Wayland clipboard watcher (wl-paste --watch)
  kite clipboard [cmd]        Manage built-in clipboard history (list, pin, delete, clear)
  kite config [subcmd]        Print full config with all defaults & plugin values (effective|defaults|path) [--json]
  kite theme list             List built-in theme presets and active palette

  kite source list            List configured catalog sources
  kite source add <name> <url-or-path>
                              Add or update a catalog source (catalogue.json)
  kite source remove <name>   Remove a catalog source
  kite source refresh [name]  Refresh cached catalog indexes

  kite catalog list [--source <name>] [--type <command|inline>]
                              List available plugins from catalogs
  kite catalog search <query> [--source <name>] [--type <command|inline>]
                              Search plugins across catalogs

  kite plugin list [--type <command|inline>] [--enabled | --disabled]
                              List locally installed plugins
  kite plugin info <id>       Show plugin details and dependency status
  kite plugin config <id>     Print plugin's default config.yaml
  kite plugin install <id|git-url|gh:owner/repo|path> [--build] [--install-deps | --no-deps] [-y|--yes]
                              Install plugin from catalog, Git/GitHub repo, or dir (compiles source plugins)
  kite plugin update [id] [--build] [--install-deps | --no-deps] [-y|--yes]
                              Update installed plugins by comparing plugin.json versions (recompiles)
  kite plugin deps <id> [--install] [-y|--yes]
                              Check or interactively install plugin dependencies
  kite plugin uninstall <id>  Remove an installed plugin

  kite sdk list               List supported language SDKs and install status
  kite sdk install <lang|all> [--source <dir|url>] [--version <tag>] [--remote]
                              Install one or all plugin SDKs locally or from GitHub Releases
  kite sdk uninstall <lang|all>
                              Remove an installed plugin SDK
  kite sdk path <lang>        Print the installed path for an SDK
  kite sdk new <id> --lang <lang> [--type <command|inline>] [--dir <path>] [--with-catalog] [--with-git]
                              Scaffold a new plugin using the installed SDK

  kite skill list [--local] [--dir <path>]
                              List installed AI agent skills
  kite skill install <name|path|gh:owner/repo[#subpath]> [--local] [--dir <path>] [--remote]
                              Install an Agent Skill (defaults to ~/.agents/skills)
  kite skill uninstall <name> [--local] [--dir <path>]
                              Remove an installed Agent Skill
  kite skill path [name] [--local] [--dir <path>]
                              Print skills directory or installed skill path
"#
    );
}

fn resolve_kite_shell_path() -> String {
    env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("kite-shell")))
        .filter(|p| p.is_file())
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|| "kite-shell".to_string())
}

fn run_launch(extra_args: &[String]) -> i32 {
    let cmd_path = resolve_kite_shell_path();

    match Command::new(cmd_path)
        .args(extra_args)
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .status()
    {
        Ok(st) => st.code().unwrap_or(0),
        Err(e) => {
            eprintln!("kite: failed to launch kite-shell: {}", e);
            1
        }
    }
}

fn assuan_unescape(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (
                (bytes[i + 1] as char).to_digit(16),
                (bytes[i + 2] as char).to_digit(16),
            ) {
                out.push(((hi << 4) | lo) as u8);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn assuan_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '%' => out.push_str("%25"),
            '\r' => out.push_str("%0D"),
            '\n' => out.push_str("%0A"),
            _ => out.push(ch),
        }
    }
    out
}

fn format_pinentry_prompt(desc: &str, prompt: &str, error: &str) -> String {
    let clean_prompt = prompt.trim().trim_end_matches(':').trim();
    let base_label = if clean_prompt.is_empty() {
        "Passphrase"
    } else {
        clean_prompt
    };

    let summary = if !desc.trim().is_empty() {
        let mut quoted = None;
        if let Some(q1) = desc.find('"') {
            if let Some(q2_rel) = desc[q1 + 1..].find('"') {
                let inner = desc[q1 + 1..q1 + 1 + q2_rel].trim();
                if !inner.is_empty() {
                    quoted = Some(inner);
                }
            }
        }
        let key_id = desc.find(", ID ").and_then(|pos| {
            let tail = &desc[pos + 5..];
            let end = tail.find(|c: char| c == ',' || c.is_whitespace()).unwrap_or(tail.len());
            let id = tail[..end].trim();
            (!id.is_empty()).then_some(id)
        });
        if let Some(who) = quoted {
            let who_short = who.split(" (").next().unwrap_or(who).trim();
            if let Some(id) = key_id {
                format!("{}: {} ({})", base_label, who_short, id)
            } else {
                format!("{}: {}", base_label, who_short)
            }
        } else {
            let single: String = desc
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .collect::<Vec<_>>()
                .join(" · ");
            if single.chars().count() > 80 {
                let truncated: String = single.chars().take(77).collect();
                format!("{}...", truncated)
            } else {
                single
            }
        }
    } else {
        base_label.to_string()
    };

    if error.trim().is_empty() {
        summary
    } else {
        format!("{} — {}", error.trim(), summary)
    }
}

fn apply_gui_env(cmd: &mut Command, display_override: Option<&str>) {
    if let Some(d) = display_override.filter(|s| !s.is_empty()) {
        if env::var_os("DISPLAY").is_none() {
            cmd.env("DISPLAY", d);
        }
    }
    if env::var_os("WAYLAND_DISPLAY").is_none() {
        if let Ok(rt) = env::var("XDG_RUNTIME_DIR") {
            if let Ok(entries) = std::fs::read_dir(&rt) {
                let mut socks: Vec<String> = entries
                    .flatten()
                    .filter_map(|e| {
                        let name = e.file_name().to_string_lossy().to_string();
                        (name.starts_with("wayland-") && !name.ends_with(".lock")).then_some(name)
                    })
                    .collect();
                socks.sort();
                if let Some(sock) = socks.first() {
                    cmd.env("WAYLAND_DISPLAY", sock);
                }
            }
        }
    }
}

fn prompt_gui_pin(prompt_text: &str, display_override: Option<&str>) -> Result<Option<String>, String> {
    let mut cmd = Command::new(resolve_kite_shell_path());
    cmd.args(["--dmenu", "--password", "-p", prompt_text])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    apply_gui_env(&mut cmd, display_override);

    let out = cmd.output().map_err(|e| format!("spawn kite-shell failed: {}", e))?;
    if !out.status.success() {
        return Ok(None);
    }
    let s = String::from_utf8_lossy(&out.stdout)
        .trim_end_matches(&['\r', '\n'][..])
        .to_string();
    Ok(Some(s))
}

fn prompt_gui_confirm(
    prompt_text: &str,
    ok_label: &str,
    cancel_label: Option<&str>,
    display_override: Option<&str>,
) -> Result<bool, String> {
    let ok_txt = if ok_label.trim().is_empty() { "Confirm" } else { ok_label.trim() };
    let mut input = format!("{}\n", ok_txt);
    let mut lines = "1";
    if let Some(cancel) = cancel_label {
        let c_txt = if cancel.trim().is_empty() { "Cancel" } else { cancel.trim() };
        input.push_str(c_txt);
        input.push('\n');
        lines = "2";
    }
    let mut cmd = Command::new(resolve_kite_shell_path());
    cmd.args(["--dmenu", "--only-match", "-l", lines, "-p", prompt_text])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    apply_gui_env(&mut cmd, display_override);

    let mut child = cmd.spawn().map_err(|e| format!("spawn kite-shell failed: {}", e))?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(input.as_bytes());
    }
    let out = child
        .wait_with_output()
        .map_err(|e| format!("wait kite-shell failed: {}", e))?;
    if !out.status.success() {
        return Ok(false);
    }
    let chosen = String::from_utf8_lossy(&out.stdout);
    Ok(chosen.trim() == ok_txt)
}

#[derive(Default)]
struct PinentryState {
    desc: String,
    prompt: String,
    error: String,
    ok_label: String,
    cancel_label: String,
    repeat_prompt: Option<String>,
    repeat_error: String,
    display_override: Option<String>,
}

fn write_assuan_line(stdout: &mut io::StdoutLock<'_>, line: &str) -> io::Result<()> {
    stdout.write_all(line.as_bytes())?;
    stdout.write_all(b"\n")?;
    stdout.flush()
}

fn run_pinentry() -> i32 {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = stdout.lock();
    if write_assuan_line(&mut out, "OK Pleased to meet you").is_err() {
        return 1;
    }

    let mut state = PinentryState::default();
    let mut buf = String::new();
    let mut reader = io::BufReader::new(stdin.lock());
    loop {
        buf.clear();
        match io::BufRead::read_line(&mut reader, &mut buf) {
            Ok(0) => break,
            Ok(_) => {}
            Err(_) => break,
        }
        let line = buf.trim_end_matches(&['\r', '\n'][..]).trim_start();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (cmd_raw, arg_raw) = match line.find(|c: char| c.is_ascii_whitespace()) {
            Some(pos) => (&line[..pos], line[pos..].trim_start()),
            None => (line, ""),
        };
        let cmd = cmd_raw.to_ascii_uppercase();
        let res = match cmd.as_str() {
            "NOP" => write_assuan_line(&mut out, "OK"),
            "RESET" => {
                state = PinentryState {
                    display_override: state.display_override.take(),
                    ..Default::default()
                };
                write_assuan_line(&mut out, "OK")
            }
            "BYE" => {
                let _ = write_assuan_line(&mut out, "OK closing connection");
                break;
            }
            "OPTION" => {
                if let Some((k, v)) = arg_raw.split_once('=') {
                    if k.trim().eq_ignore_ascii_case("display") {
                        state.display_override = Some(v.trim().to_string());
                    }
                }
                write_assuan_line(&mut out, "OK")
            }
            "SETDESC" => {
                state.desc = assuan_unescape(arg_raw);
                write_assuan_line(&mut out, "OK")
            }
            "SETPROMPT" => {
                state.prompt = assuan_unescape(arg_raw);
                write_assuan_line(&mut out, "OK")
            }
            "SETERROR" => {
                state.error = assuan_unescape(arg_raw);
                write_assuan_line(&mut out, "OK")
            }
            "SETOK" => {
                state.ok_label = assuan_unescape(arg_raw);
                write_assuan_line(&mut out, "OK")
            }
            "SETCANCEL" => {
                state.cancel_label = assuan_unescape(arg_raw);
                write_assuan_line(&mut out, "OK")
            }
            "SETREPEAT" => {
                state.repeat_prompt = Some(assuan_unescape(arg_raw));
                write_assuan_line(&mut out, "OK")
            }
            "SETREPEATERROR" => {
                state.repeat_error = assuan_unescape(arg_raw);
                write_assuan_line(&mut out, "OK")
            }
            "SETTITLE" | "SETNOTOK" | "SETQUALITYBAR" | "SETQUALITYBAR_TT" | "SETGENPIN"
            | "SETGENPIN_TT" | "SETKEYINFO" | "SETTIMEOUT" => {
                write_assuan_line(&mut out, "OK")
            }
            "GETINFO" => {
                let info_key = arg_raw.trim().to_ascii_lowercase();
                match info_key.as_str() {
                    "pid" => {
                        let _ = write_assuan_line(&mut out, &format!("D {}", std::process::id()));
                        write_assuan_line(&mut out, "OK")
                    }
                    "version" => {
                        let _ = write_assuan_line(&mut out, "D 1.0.0");
                        write_assuan_line(&mut out, "OK")
                    }
                    "flavor" => {
                        let _ = write_assuan_line(&mut out, "D kite");
                        write_assuan_line(&mut out, "OK")
                    }
                    _ => write_assuan_line(&mut out, "OK"),
                }
            }
            "GETPIN" => {
                let mut err_msg = std::mem::take(&mut state.error);
                let mut cancelled = false;
                let mut final_pin: Option<String> = None;

                loop {
                    let ptext = format_pinentry_prompt(&state.desc, &state.prompt, &err_msg);
                    match prompt_gui_pin(&ptext, state.display_override.as_deref()) {
                        Ok(Some(mut pin)) => {
                            if let Some(ref rep_label) = state.repeat_prompt {
                                let rep_prompt = format_pinentry_prompt("", rep_label, "");
                                match prompt_gui_pin(&rep_prompt, state.display_override.as_deref()) {
                                    Ok(Some(rep)) if rep == pin => {
                                        final_pin = Some(pin);
                                        break;
                                    }
                                    Ok(Some(_)) => {
                                        err_msg = if state.repeat_error.trim().is_empty() {
                                            "Passphrases do not match".to_string()
                                        } else {
                                            state.repeat_error.clone()
                                        };
                                        pin.clear();
                                        continue;
                                    }
                                    _ => {
                                        pin.clear();
                                        cancelled = true;
                                        break;
                                    }
                                }
                            } else {
                                final_pin = Some(pin);
                                break;
                            }
                        }
                        Ok(None) | Err(_) => {
                            cancelled = true;
                            break;
                        }
                    }
                }

                if cancelled {
                    write_assuan_line(&mut out, "ERR 83886179 Operation cancelled <Pinentry>")
                } else {
                    if let Some(mut pin) = final_pin {
                        if !pin.is_empty() {
                            let mut escaped = assuan_escape(&pin);
                            let line_out = format!("D {}", escaped);
                            let _ = write_assuan_line(&mut out, &line_out);
                            escaped.clear();
                        }
                        pin.clear();
                    }
                    if state.repeat_prompt.is_some() {
                        let _ = write_assuan_line(&mut out, "S PIN_REPEATED");
                    }
                    write_assuan_line(&mut out, "OK")
                }
            }
            "CONFIRM" | "MESSAGE" => {
                let err_msg = std::mem::take(&mut state.error);
                let ptext = format_pinentry_prompt(&state.desc, &state.prompt, &err_msg);
                let one_btn = cmd == "MESSAGE" || arg_raw.contains("--one-button");
                let cancel_opt = if one_btn {
                    None
                } else {
                    Some(state.cancel_label.as_str())
                };
                match prompt_gui_confirm(
                    &ptext,
                    &state.ok_label,
                    cancel_opt,
                    state.display_override.as_deref(),
                ) {
                    Ok(true) => write_assuan_line(&mut out, "OK"),
                    _ => write_assuan_line(&mut out, "ERR 83886179 Operation cancelled <Pinentry>"),
                }
            }
            _ => write_assuan_line(&mut out, "ERR 536871187 Unknown IPC command <Pinentry>"),
        };
        if res.is_err() {
            break;
        }
    }
    0
}

fn handle_source(args: &[String]) -> Result<(), String> {
    let sub = args.first().map(|s| s.as_str()).unwrap_or("list");
    match sub {
        "list" => {
            let sources = catalog::configured_sources();
            println!("{:<16} {:<8} {}", "SOURCE", "ENABLED", "URL / PATH");
            for s in sources {
                println!("{:<16} {:<8} {}", s.name, s.enabled, s.url);
            }
            Ok(())
        }
        "add" => {
            if args.len() < 3 {
                return Err("Usage: kite source add <name> <url-or-path>".to_string());
            }
            let count = catalog::add_source(&args[1], &args[2])?;
            println!(
                "Added catalog source '{}' ({} plugin(s) indexed)",
                args[1], count
            );
            Ok(())
        }
        "remove" => {
            if args.len() < 2 {
                return Err("Usage: kite source remove <name>".to_string());
            }
            catalog::remove_source(&args[1])?;
            println!("Removed catalog source '{}'", args[1]);
            Ok(())
        }
        "refresh" => {
            let target = args.get(1).map(|s| s.as_str());
            let summary = catalog::refresh_sources(target)?;
            for (name, count) in summary {
                println!("Refreshed '{}' ({} plugin(s))", name, count);
            }
            Ok(())
        }
        _ => Err(format!("Unknown source command '{}'", sub)),
    }
}

fn parse_type_filter(raw: &str) -> Result<Option<&'static str>, String> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "" | "all" => Ok(None),
        "command" | "cmd" | "standard" => Ok(Some("command")),
        "inline" | "command+inline" | "both" => Ok(Some("command+inline")),
        other => Err(format!(
            "Unknown plugin type '{}'. Expected: command, inline, all",
            other
        )),
    }
}

fn installed_plugin_type(path: &std::path::Path) -> String {
    std::fs::read_to_string(path.join("plugin.json"))
        .ok()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        .map(|val| catalog::plugin_type_from_manifest_json(&val))
        .unwrap_or_else(|| "command".to_string())
}

fn handle_catalog(args: &[String]) -> Result<(), String> {
    let sub = args.first().map(|s| s.as_str()).unwrap_or("list");
    match sub {
        "list" | "search" => {
            let mut src_filter: Option<String> = None;
            let mut type_filter: Option<&'static str> = None;
            let mut query: Option<String> = None;
            let mut i = 1usize;
            while i < args.len() {
                if let Some(v) = parse_flag_value(args, &mut i, "--source")? {
                    src_filter = Some(v);
                } else if let Some(v) = parse_flag_value(args, &mut i, "--type")? {
                    type_filter = parse_type_filter(&v)?;
                } else if let Some(v) = parse_flag_value(args, &mut i, "-t")? {
                    type_filter = parse_type_filter(&v)?;
                } else if args[i].starts_with('-') {
                    return Err(format!("Unknown flag '{}'", args[i]));
                } else if sub == "search" && query.is_none() {
                    query = Some(args[i].clone());
                    i += 1;
                } else {
                    return Err(format!("Unexpected argument '{}'", args[i]));
                }
            }

            let mut entries = catalog::query_catalog(query.as_deref(), src_filter.as_deref())?;
            if let Some(tf) = type_filter {
                entries.retain(|item| item.entry.plugin_type == tf);
            }
            let installed: std::collections::HashSet<String> = catalog::list_installed_plugins()
                .into_iter()
                .map(|p| p.id)
                .collect();
            if entries.is_empty() {
                if let Some(q) = query {
                    println!("No matching plugins for '{}'.", q);
                } else {
                    println!("No plugins found in catalogs.");
                }
                return Ok(());
            }
            println!(
                "{:<22} {:<10} {:<18} {:<12} {:<10} {}",
                "ID", "VERSION", "TYPE", "SOURCE", "STATUS", "DESCRIPTION"
            );
            for item in entries {
                let status = if installed.contains(&item.entry.id) {
                    "installed"
                } else {
                    "available"
                };
                println!(
                    "{:<22} {:<10} {:<18} {:<12} {:<10} {}",
                    item.entry.id,
                    if item.entry.version.is_empty() {
                        "-"
                    } else {
                        &item.entry.version
                    },
                    catalog::plugin_type_display(&item.entry.plugin_type),
                    item.source_name,
                    status,
                    item.entry.description
                );
            }
            Ok(())
        }
        _ => Err(format!("Unknown catalog command '{}'", sub)),
    }
}

fn handle_plugin(args: &[String]) -> Result<(), String> {
    let sub = args.first().map(|s| s.as_str()).unwrap_or("list");
    match sub {
        "list" => {
            let mut type_filter: Option<&'static str> = None;
            let mut enabled_filter: Option<bool> = None;
            let mut i = 1usize;
            while i < args.len() {
                if let Some(v) = parse_flag_value(args, &mut i, "--type")? {
                    type_filter = parse_type_filter(&v)?;
                } else if let Some(v) = parse_flag_value(args, &mut i, "-t")? {
                    type_filter = parse_type_filter(&v)?;
                } else if args[i] == "--enabled" {
                    enabled_filter = Some(true);
                    i += 1;
                } else if args[i] == "--disabled" {
                    enabled_filter = Some(false);
                    i += 1;
                } else if args[i].starts_with('-') {
                    return Err(format!("Unknown flag '{}'", args[i]));
                } else {
                    return Err(format!("Unexpected argument '{}'", args[i]));
                }
            }

            let items = catalog::list_installed_plugins();
            if items.is_empty() {
                println!("No plugins installed.");
                return Ok(());
            }
            let cfg = config::load_config();
            let shortcuts = commands::discover_plugin_shortcuts(Some(&cfg));
            let inlines = commands::discover_inline_providers(Some(&cfg));
            let pinned_inline = cfg.search.inline.provider.trim();
            let mut shown = 0usize;
            let mut inline_cap_ids = Vec::new();
            for p in &items {
                let ptype = installed_plugin_type(&p.path);
                if ptype == "command+inline" && p.enabled {
                    inline_cap_ids.push(p.id.clone());
                }
                if let Some(tf) = type_filter {
                    if ptype != tf {
                        continue;
                    }
                }
                if let Some(ef) = enabled_filter {
                    if p.enabled != ef {
                        continue;
                    }
                }
                if shown == 0 {
                    println!(
                        "{:<22} {:<10} {:<18} {:<9} {:<10} {:<14} {:<13} {}",
                        "ID", "VERSION", "TYPE", "ENABLED", "ORIGIN", "SHORTCUT", "INLINE", "PATH"
                    );
                }
                shown += 1;
                let origin = if p.is_symlink {
                    "linked"
                } else if let Some(m) = &p.meta {
                    &m.source_name
                } else {
                    "local"
                };
                let sc_label = shortcuts
                    .iter()
                    .find(|s| s.plugin_id == p.id)
                    .map(|s| {
                        let mut parts = Vec::new();
                        if !s.prefix.is_empty() {
                            parts.push(s.prefix.clone());
                        }
                        if !s.shortcut.is_empty() {
                            parts.push(s.shortcut.clone());
                        }
                        if parts.is_empty() {
                            "-".to_string()
                        } else {
                            parts.join(" / ")
                        }
                    })
                    .unwrap_or_else(|| "-".to_string());
                let inline_label = if ptype != "command+inline" {
                    "-".to_string()
                } else if !cfg.search.inline.enabled {
                    "global:off".to_string()
                } else if let Some(ip) = inlines.iter().find(|ip| ip.plugin_id == p.id) {
                    if !pinned_inline.is_empty() && pinned_inline == p.id {
                        format!("pinned:p{}", ip.priority)
                    } else {
                        format!("yes:p{}", ip.priority)
                    }
                } else if !pinned_inline.is_empty() {
                    "masked".to_string()
                } else {
                    "off".to_string()
                };
                println!(
                    "{:<22} {:<10} {:<18} {:<9} {:<10} {:<14} {:<13} {}",
                    p.id,
                    p.version,
                    catalog::plugin_type_display(&ptype),
                    if p.enabled { "yes" } else { "no" },
                    origin,
                    sc_label,
                    inline_label,
                    p.path.display()
                );
            }
            if shown == 0 {
                println!("No installed plugins match the requested filter.");
                return Ok(());
            }
            if inline_cap_ids.len() > 1 {
                println!("\nInline configuration (search.inline):");
                if !cfg.search.inline.enabled {
                    println!("  Inline search disabled globally (search.inline.enabled: false).");
                } else if !pinned_inline.is_empty() {
                    println!(
                        "  Pinned provider: '{}' (active out of: {})",
                        pinned_inline,
                        inline_cap_ids.join(", ")
                    );
                } else if !cfg.search.inline.priority.is_empty() {
                    println!(
                        "  Ordered priority: [{}] (plugins: {})",
                        cfg.search.inline.priority.join(", "),
                        inline_cap_ids.join(", ")
                    );
                } else {
                    let ordered: Vec<&str> = inlines.iter().map(|ip| ip.plugin_id.as_str()).collect();
                    println!(
                        "  Multiple Command + Inline plugins ({}) — current fallback order: [{}] (pin via search.inline.provider or search.inline.priority in config.yaml)",
                        inline_cap_ids.join(", "),
                        ordered.join(", ")
                    );
                }
            }
            let conflicts = commands::detect_plugin_shortcut_conflicts(&shortcuts);
            if !conflicts.is_empty() {
                println!("\nShortcut conflicts:");
                for c in conflicts {
                    if let Some(winner) = c.resolved_by {
                        println!(
                            "  {} '{}': {} (resolved to '{}' via override)",
                            c.kind,
                            c.trigger,
                            c.all_plugins.join(", "),
                            winner
                        );
                    } else {
                        println!(
                            "  {} '{}': {} (ambiguous — shows chooser; pin via plugins.<id>.{} in config.yaml)",
                            c.kind,
                            c.trigger,
                            c.tied_plugins.join(", "),
                            c.kind
                        );
                    }
                }
            }
            Ok(())
        }
        "info" => {
            let target = args
                .get(1)
                .ok_or_else(|| "Usage: kite plugin info <id>".to_string())?;
            let id = target.split('/').last().unwrap_or(target);
            let installed = catalog::list_installed_plugins().into_iter().find(|p| p.id == id);
            let cat = catalog::find_catalog_entry(target).ok();
            if installed.is_none() && cat.is_none() {
                return Err(format!("Plugin '{}' not found locally or in catalogs", target));
            }
            if let Some(ref c) = cat {
                println!("ID:          {}", c.entry.id);
                println!("Name:        {}", c.entry.name);
                println!("Version:     {}", c.entry.version);
                println!("Type:        {}", catalog::plugin_type_display(&c.entry.plugin_type));
                println!("Source:      {} ({})", c.source_name, c.source_url);
                if !c.entry.author.is_empty() {
                    println!("Author:      {}", c.entry.author);
                }
                if !c.entry.requires.is_empty() {
                    println!("Requires:    {}", c.entry.requires.join(", "));
                }
                if !c.entry.description.is_empty() {
                    println!("Description: {}", c.entry.description);
                }
                if !c.entry.archive_url.is_empty() {
                    println!("Archive:     {}", c.entry.archive_url);
                }
            }
            if let Some(ref ins) = installed {
                let cfg = config::load_config();
                let (enabled, merged) = config::effective_plugin_config(&ins.id, &ins.path, Some(&cfg));
                let ptype = installed_plugin_type(&ins.path);
                println!("Installed:   yes ({})", ins.path.display());
                if cat.is_none() {
                    println!("Type:        {}", catalog::plugin_type_display(&ptype));
                }
                println!("Enabled:     {}", enabled);
                if ptype == "command+inline" {
                    if !cfg.search.inline.enabled {
                        println!("Inline:      disabled globally (search.inline.enabled: false)");
                    } else if let Some(ip) = commands::discover_inline_providers(Some(&cfg))
                        .into_iter()
                        .find(|ip| ip.plugin_id == ins.id)
                    {
                        println!(
                            "Inline:      yes (priority {}, min_chars {}, debounce {}ms)",
                            ip.priority, ip.min_chars, ip.debounce_ms
                        );
                    } else if cfg.plugins.get(&ins.id).and_then(|e| e.inline) == Some(false) {
                        println!("Inline:      disabled via config (plugins.{}.inline: false)", ins.id);
                    } else if !cfg.search.inline.provider.trim().is_empty() {
                        println!(
                            "Inline:      masked by search.inline.provider: '{}'",
                            cfg.search.inline.provider.trim()
                        );
                    }
                }
                println!("Effective:   {}", merged);
            } else {
                println!("Installed:   no");
            }
            if let Ok(rep) = catalog::check_plugin_dependencies(target) {
                if rep.is_satisfied() {
                    if !rep.cli_requires.is_empty() || !rep.pip_requires.is_empty() {
                        println!("Deps status: all satisfied");
                    }
                } else {
                    println!("Missing deps: {}", rep.missing_summary());
                    println!("             Run 'kite plugin deps {} --install' to install.", rep.plugin_id);
                }
            }
            Ok(())
        }
        "config" | "default-config" => {
            let target = args
                .get(1)
                .ok_or_else(|| "Usage: kite plugin config <id>".to_string())?;
            let yaml = catalog::get_plugin_default_config_yaml(target)?;
            print!("{}", yaml);
            if !yaml.ends_with('\n') {
                println!();
            }
            Ok(())
        }
        "deps" => {
            let (target_opt, do_install, auto_yes) = parse_deps_flags(&args[1..])?;
            let target = target_opt
                .ok_or_else(|| "Usage: kite plugin deps <id> [--install] [-y|--yes]".to_string())?;
            let report = catalog::check_plugin_dependencies(&target)?;
            print_dependency_report(&report);
            if report.is_satisfied() {
                println!("All dependencies for '{}' are satisfied.", report.plugin_id);
                return Ok(());
            }
            let should_install = if do_install {
                true
            } else if io::stdin().is_terminal() {
                prompt_install_deps(&report, false)
            } else {
                false
            };
            if should_install {
                catalog::install_missing_dependencies_cli(&report, auto_yes)?;
                let after = catalog::check_plugin_dependencies(&report.plugin_id)?;
                if after.is_satisfied() {
                    println!("All dependencies for '{}' are now installed.", after.plugin_id);
                } else {
                    println!("Remaining missing dependencies: {}", after.missing_summary());
                }
            }
            Ok(())
        }
        "install" => {
            let (target_opt, dep_mode, auto_yes, force_build) = parse_install_flags(&args[1..])?;
            let target = target_opt.ok_or_else(|| {
                "Usage: kite plugin install <id|git-url|gh:owner/repo|path> [--build] [--install-deps | --no-deps] [-y|--yes]".to_string()
            })?;
            let meta = catalog::install_plugin_with_options(&target, force_build)?;
            println!(
                "Installed '{}' v{} from '{}'",
                meta.id, meta.version, meta.source_name
            );
            handle_post_install_deps(&meta.id, dep_mode, auto_yes)?;
            Ok(())
        }
        "update" => {
            let (target_opt, dep_mode, auto_yes, force_build) = parse_install_flags(&args[1..])?;
            let updated = catalog::update_plugins_with_options(target_opt.as_deref(), force_build)?;
            if updated.is_empty() {
                println!("All installed plugins are up to date.");
            } else {
                for m in updated {
                    println!("Updated '{}' to v{} ({})", m.id, m.version, m.source_name);
                    handle_post_install_deps(&m.id, dep_mode, auto_yes)?;
                }
            }
            Ok(())
        }
        "uninstall" | "remove" => {
            let target = args
                .get(1)
                .ok_or_else(|| "Usage: kite plugin uninstall <id>".to_string())?;
            let msg = catalog::uninstall_plugin(target)?;
            println!("{}", msg);
            Ok(())
        }
        _ => Err(format!("Unknown plugin command '{}'", sub)),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DepInstallMode {
    Prompt,
    Install,
    Skip,
}

fn parse_install_flags(args: &[String]) -> Result<(Option<String>, DepInstallMode, bool, bool), String> {
    let mut target: Option<String> = None;
    let mut mode = DepInstallMode::Prompt;
    let mut auto_yes = false;
    let mut force_build = false;
    for arg in args {
        match arg.as_str() {
            "--install-deps" | "--deps" => mode = DepInstallMode::Install,
            "--no-deps" | "--skip-deps" => mode = DepInstallMode::Skip,
            "-y" | "--yes" => auto_yes = true,
            "--build" | "--rebuild" => force_build = true,
            flag if flag.starts_with('-') => {
                return Err(format!("Unknown flag '{}'", flag));
            }
            val => {
                if target.is_none() {
                    target = Some(val.to_string());
                } else {
                    return Err(format!("Unexpected argument '{}'", val));
                }
            }
        }
    }
    Ok((target, mode, auto_yes, force_build))
}

fn parse_deps_flags(args: &[String]) -> Result<(Option<String>, bool, bool), String> {
    let mut target: Option<String> = None;
    let mut install = false;
    let mut auto_yes = false;
    for arg in args {
        match arg.as_str() {
            "--install" | "--install-deps" => install = true,
            "-y" | "--yes" => auto_yes = true,
            flag if flag.starts_with('-') => {
                return Err(format!("Unknown flag '{}'", flag));
            }
            val => {
                if target.is_none() {
                    target = Some(val.to_string());
                } else {
                    return Err(format!("Unexpected argument '{}'", val));
                }
            }
        }
    }
    Ok((target, install, auto_yes))
}

fn print_dependency_report(report: &catalog::DependencyReport) {
    if !report.cli_requires.is_empty() {
        println!("CLI dependencies for '{}':", report.plugin_id);
        for cmd in &report.cli_requires {
            let status = if report.missing_cli.iter().any(|m| m == cmd) {
                "MISSING"
            } else {
                "OK"
            };
            println!("  [{:<7}] {}", status, cmd);
        }
    }
    if !report.pip_requires.is_empty() {
        println!("Python dependencies for '{}':", report.plugin_id);
        for pkg in &report.pip_requires {
            let status = if report.missing_pip.iter().any(|m| m == pkg) {
                "MISSING"
            } else {
                "OK"
            };
            println!("  [{:<7}] {}", status, pkg);
        }
    }
    if !report.missing_cli.is_empty() {
        if let Some(distro) = catalog::detect_distro_family() {
            let pkgs = catalog::resolve_system_packages_for_missing(report, distro);
            if !pkgs.is_empty() {
                println!("System packages to install: {}", pkgs.join(" "));
            }
        }
    }
}

fn prompt_install_deps(report: &catalog::DependencyReport, default_yes: bool) -> bool {
    let needs_sudo = !report.missing_cli.is_empty();
    let suffix = if default_yes { "[Y/n]" } else { "[y/N]" };
    if needs_sudo {
        print!(
            "Install missing dependencies now? (You may be prompted for your sudo password) {}: ",
            suffix
        );
    } else {
        print!("Install missing Python dependencies into KITE .venv now? {}: ", suffix);
    }
    let _ = io::stdout().flush();
    let mut line = String::new();
    if io::stdin().read_line(&mut line).is_err() {
        return false;
    }
    let trimmed = line.trim().to_lowercase();
    if trimmed.is_empty() {
        return default_yes;
    }
    matches!(trimmed.as_str(), "y" | "yes")
}

fn handle_post_install_deps(
    plugin_id: &str,
    mode: DepInstallMode,
    auto_yes: bool,
) -> Result<(), String> {
    let report = catalog::check_plugin_dependencies(plugin_id)?;
    if report.is_satisfied() {
        return Ok(());
    }
    println!("\nMissing dependencies detected for '{}':", report.plugin_id);
    print_dependency_report(&report);

    match mode {
        DepInstallMode::Skip => {
            println!(
                "Skipped dependency installation (--no-deps). Run 'kite plugin deps {} --install' anytime.",
                report.plugin_id
            );
            Ok(())
        }
        DepInstallMode::Install => {
            catalog::install_missing_dependencies_cli(&report, auto_yes)?;
            let after = catalog::check_plugin_dependencies(plugin_id)?;
            if after.is_satisfied() {
                println!("All dependencies for '{}' are now satisfied.", plugin_id);
            } else {
                println!("Remaining missing dependencies: {}", after.missing_summary());
            }
            Ok(())
        }
        DepInstallMode::Prompt => {
            if !io::stdin().is_terminal() {
                println!(
                    "Non-interactive session; run 'kite plugin deps {} --install' in a terminal to install them.",
                    report.plugin_id
                );
                return Ok(());
            }
            if prompt_install_deps(&report, auto_yes) {
                catalog::install_missing_dependencies_cli(&report, auto_yes)?;
                let after = catalog::check_plugin_dependencies(plugin_id)?;
                if after.is_satisfied() {
                    println!("All dependencies for '{}' are now satisfied.", plugin_id);
                } else {
                    println!("Remaining missing dependencies: {}", after.missing_summary());
                }
            } else {
                println!(
                    "Skipped. Run 'kite plugin deps {} --install' later to install missing dependencies.",
                    report.plugin_id
                );
            }
            Ok(())
        }
    }
}

fn handle_config_cli(args: &[String]) -> Result<(), String> {
    let as_json = args.iter().any(|a| a == "--json");
    let sub = args
        .iter()
        .find(|a| !a.starts_with('-'))
        .map(|s| s.as_str())
        .unwrap_or("effective");
    match sub {
        "effective" | "current" | "all" => {
            let out = config::export_full_config(false, as_json)?;
            print!("{}", out);
            if !out.ends_with('\n') {
                println!();
            }
            Ok(())
        }
        "defaults" | "default" => {
            let out = config::export_full_config(true, as_json)?;
            print!("{}", out);
            if !out.ends_with('\n') {
                println!();
            }
            Ok(())
        }
        "path" => {
            println!("{}", config::get_config_path().display());
            Ok(())
        }
        other => Err(format!(
            "Unknown config command '{}'. Expected: effective, defaults, path",
            other
        )),
    }
}

fn handle_theme_cli(args: &[String]) -> Result<(), String> {
    let sub = args.first().map(|s| s.as_str()).unwrap_or("list");
    match sub {
        "list" => {
            let cfg = config::load_config();
            let active = cfg.theme.trim().to_lowercase().replace(['_', ' '], "-");
            println!("{:<2} {:<18} {:<10} {:<10} {}", "", "THEME", "BG", "ACCENT", "TEXT");
            for (name, cols) in config::builtin_themes() {
                let mark = if active == name { "*" } else { "" };
                println!(
                    "{:<2} {:<18} {:<10} {:<10} {}",
                    mark, name, cols.background, cols.accent, cols.text
                );
            }
            Ok(())
        }
        other => Err(format!("Unknown theme command '{}'. Expected: list", other)),
    }
}

fn handle_clipboard_cli(args: &[String]) -> Result<(), String> {
    let cfg = config::load_config();
    let sub = args.first().map(|s| s.as_str()).unwrap_or("list");
    match sub {
        "list" => {
            let query = args.get(1).map(|s| s.as_str()).unwrap_or("");
            let items = clipboard::list_items(query, &cfg.clipboard)?;
            if items.is_empty() {
                println!("No clipboard history entries.");
                return Ok(());
            }
            println!("{:<6} {:<18} {}", "ID", "TYPE", "PREVIEW");
            for it in items {
                println!("{:<6} {:<18} {}", it.action_value, it.subtitle, it.title);
            }
            Ok(())
        }
        "pin" => {
            let id = args
                .get(1)
                .ok_or_else(|| "Usage: kite clipboard pin <id>".to_string())?;
            let pinned = clipboard::toggle_pin(id)?;
            println!(
                "{} clipboard item {}",
                if pinned { "Pinned" } else { "Unpinned" },
                id
            );
            Ok(())
        }
        "delete" | "rm" => {
            let id = args
                .get(1)
                .ok_or_else(|| "Usage: kite clipboard delete <id>".to_string())?;
            clipboard::delete_item(id)?;
            println!("Deleted clipboard item {}", id);
            Ok(())
        }
        "clear" => {
            let all = args.iter().any(|a| a == "--all" || a == "-a");
            let n = clipboard::clear_history(all)?;
            println!("Cleared {} clipboard item(s)", n);
            Ok(())
        }
        _ => Err(format!(
            "Unknown clipboard command '{}'. Expected: list, pin, delete, clear",
            sub
        )),
    }
}

fn handle_clipboard_store(args: &[String]) -> Result<(), String> {
    let cfg = config::load_config();
    let mut kind = "text";
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--kind" && i + 1 < args.len() {
            kind = args[i + 1].as_str();
            i += 2;
        } else {
            i += 1;
        }
    }
    clipboard::handle_watch_event(kind, &cfg.clipboard)
}

fn parse_flag_value(args: &[String], idx: &mut usize, name: &str) -> Result<Option<String>, String> {
    let cur = args[*idx].as_str();
    if let Some(rest) = cur.strip_prefix(&format!("{}=", name)) {
        *idx += 1;
        return Ok(Some(rest.to_string()));
    }
    if cur == name {
        let val = args
            .get(*idx + 1)
            .ok_or_else(|| format!("Missing value for {}", name))?
            .clone();
        *idx += 2;
        return Ok(Some(val));
    }
    Ok(None)
}

fn handle_sdk(args: &[String]) -> Result<(), String> {
    let sub = args.first().map(|s| s.as_str()).unwrap_or("list");
    match sub {
        "list" | "ls" => {
            let sdks = sdk::list_sdks();
            println!("{:<10} {:<13} {:<10} {}", "LANGUAGE", "STATUS", "VERSION", "PATH");
            for info in sdks {
                let status = if info.installed { "installed" } else { "available" };
                let ver = info.version.as_deref().unwrap_or("-");
                println!(
                    "{:<10} {:<13} {:<10} {}",
                    info.lang,
                    status,
                    ver,
                    info.path.display()
                );
            }
            Ok(())
        }
        "install" => {
            let mut target: Option<String> = None;
            let mut source: Option<String> = None;
            let mut version: Option<String> = None;
            let mut remote_only = false;
            let mut i = 1usize;
            while i < args.len() {
                if let Some(v) = parse_flag_value(args, &mut i, "--source")? {
                    source = Some(v);
                } else if let Some(v) = parse_flag_value(args, &mut i, "--version")? {
                    version = Some(v);
                } else if args[i] == "--remote" {
                    remote_only = true;
                    i += 1;
                } else if args[i].starts_with('-') {
                    return Err(format!("Unknown flag '{}'", args[i]));
                } else if target.is_none() {
                    target = Some(args[i].clone());
                    i += 1;
                } else {
                    return Err(format!("Unexpected argument '{}'", args[i]));
                }
            }
            let lang = target.ok_or_else(|| {
                "Usage: kite sdk install <lang|all> [--source <dir|url>] [--version <tag>] [--remote]".to_string()
            })?;
            if lang.eq_ignore_ascii_case("all") {
                for &item in sdk::SUPPORTED_SDKS {
                    let info = sdk::install_sdk(
                        item,
                        source.as_deref(),
                        version.as_deref(),
                        remote_only,
                    )?;
                    let ver = info.version.as_deref().unwrap_or("local");
                    println!("Installed '{}' SDK ({}) -> {}", info.lang, ver, info.path.display());
                }
            } else {
                let info = sdk::install_sdk(
                    &lang,
                    source.as_deref(),
                    version.as_deref(),
                    remote_only,
                )?;
                let ver = info.version.as_deref().unwrap_or("local");
                println!("Installed '{}' SDK ({}) -> {}", info.lang, ver, info.path.display());
            }
            Ok(())
        }
        "uninstall" | "remove" | "rm" => {
            let lang = args
                .get(1)
                .ok_or_else(|| "Usage: kite sdk uninstall <lang|all>".to_string())?;
            if lang.eq_ignore_ascii_case("all") {
                let mut removed = 0usize;
                for &item in sdk::SUPPORTED_SDKS {
                    if let Ok(path) = sdk::uninstall_sdk(item) {
                        println!("Removed '{}' SDK from {}", item, path.display());
                        removed += 1;
                    }
                }
                if removed == 0 {
                    println!("No installed SDKs found.");
                }
            } else {
                let path = sdk::uninstall_sdk(lang)?;
                println!("Removed '{}' SDK from {}", lang, path.display());
            }
            Ok(())
        }
        "path" => {
            let lang = args
                .get(1)
                .ok_or_else(|| "Usage: kite sdk path <lang>".to_string())?;
            let dir = sdk::sdk_dir(lang)?;
            println!("{}", dir.display());
            Ok(())
        }
        "new" | "init" => {
            let mut plugin_id: Option<String> = None;
            let mut lang: Option<String> = None;
            let mut plugin_type = sdk::ScaffoldPluginType::Command;
            let mut out_dir: Option<String> = None;
            let mut with_catalog = false;
            let mut with_git = false;
            let mut i = 1usize;
            while i < args.len() {
                if let Some(v) = parse_flag_value(args, &mut i, "--lang")? {
                    lang = Some(v);
                } else if let Some(v) = parse_flag_value(args, &mut i, "-l")? {
                    lang = Some(v);
                } else if let Some(v) = parse_flag_value(args, &mut i, "--type")? {
                    plugin_type = sdk::normalize_plugin_type(&v)?;
                } else if let Some(v) = parse_flag_value(args, &mut i, "--plugin-type")? {
                    plugin_type = sdk::normalize_plugin_type(&v)?;
                } else if let Some(v) = parse_flag_value(args, &mut i, "-t")? {
                    plugin_type = sdk::normalize_plugin_type(&v)?;
                } else if let Some(v) = parse_flag_value(args, &mut i, "--dir")? {
                    out_dir = Some(v);
                } else if args[i] == "--with-catalog" || args[i] == "--with-catalogue" {
                    with_catalog = true;
                    i += 1;
                } else if args[i] == "--with-git" {
                    with_git = true;
                    i += 1;
                } else if args[i].starts_with('-') {
                    return Err(format!("Unknown flag '{}'", args[i]));
                } else if plugin_id.is_none() {
                    plugin_id = Some(args[i].clone());
                    i += 1;
                } else {
                    return Err(format!("Unexpected argument '{}'", args[i]));
                }
            }
            let id = plugin_id.ok_or_else(|| {
                "Usage: kite sdk new <plugin-id> --lang <lang> [--type <command|inline>] [--dir <path>] [--with-catalog] [--with-git]"
                    .to_string()
            })?;
            let chosen_lang = lang.ok_or_else(|| {
                format!(
                    "Missing --lang <lang>. Supported: {}",
                    sdk::SUPPORTED_SDKS.join(", ")
                )
            })?;
            let dest = sdk::scaffold_plugin_with_options(
                &id,
                &chosen_lang,
                out_dir.as_deref().map(std::path::Path::new),
                sdk::ScaffoldOptions {
                    with_catalog,
                    with_git,
                    plugin_type,
                },
            )?;
            println!(
                "Scaffolded '{}' ({}, {}) plugin in {}",
                id,
                chosen_lang,
                plugin_type.label(),
                dest.display()
            );
            Ok(())
        }
        other => Err(format!(
            "Unknown sdk command '{}'. Expected: list, install, uninstall, path, new",
            other
        )),
    }
}

fn handle_skill(args: &[String]) -> Result<(), String> {
    let first = args.first().map(|s| s.as_str()).unwrap_or("list");
    let (effective_sub, mut i) = if args.is_empty() || first.starts_with('-') {
        ("list", 0usize)
    } else {
        (first, 1usize)
    };
    let mut local = false;
    let mut remote_only = false;
    let mut custom_dir: Option<String> = None;
    let mut pos: Option<String> = None;

    while i < args.len() {
        if args[i] == "--local" {
            local = true;
            i += 1;
        } else if args[i] == "--remote" {
            remote_only = true;
            i += 1;
        } else if let Some(v) = parse_flag_value(args, &mut i, "--dir")? {
            custom_dir = Some(v);
        } else if args[i].starts_with('-') {
            return Err(format!("Unknown flag '{}'", args[i]));
        } else if pos.is_none() {
            pos = Some(args[i].clone());
            i += 1;
        } else {
            return Err(format!("Unexpected argument '{}'", args[i]));
        }
    }

    let custom_path = custom_dir.as_deref().map(std::path::Path::new);
    match effective_sub {
        "list" | "ls" => {
            if pos.is_some() {
                return Err("Usage: kite skill list [--local] [--dir <path>]".to_string());
            }
            let items = skill::list_skills(local, custom_path)?;
            if items.is_empty() {
                println!(
                    "No skills installed in {}.",
                    skill::resolve_skills_root(local, custom_path)?.display()
                );
                return Ok(());
            }
            println!("{:<20} {:<8} {}", "SKILL", "SCOPE", "PATH");
            for it in items {
                println!("{:<20} {:<8} {}", it.name, it.scope, it.path.display());
            }
            Ok(())
        }
        "install" | "add" => {
            let target = pos.ok_or_else(|| {
                "Usage: kite skill install <name|path|gh:owner/repo[#subpath]> [--local] [--dir <path>] [--remote]"
                    .to_string()
            })?;
            let info = skill::install_skill(&target, local, custom_path, remote_only)?;
            println!("Installed skill '{}' ({}) -> {}", info.name, info.scope, info.path.display());
            Ok(())
        }
        "uninstall" | "remove" | "rm" => {
            let name = pos.ok_or_else(|| {
                "Usage: kite skill uninstall <name> [--local] [--dir <path>]".to_string()
            })?;
            let removed = skill::uninstall_skill(&name, local, custom_path)?;
            println!("Removed skill '{}' from {}", name, removed.display());
            Ok(())
        }
        "path" => {
            let root = skill::resolve_skills_root(local, custom_path)?;
            match pos {
                Some(name) => println!("{}", root.join(skill::validate_skill_name(&name)?).display()),
                None => println!("{}", root.display()),
            }
            Ok(())
        }
        other => Err(format!(
            "Unknown skill command '{}'. Expected: list, install, uninstall, path",
            other
        )),
    }
}

fn main() {
    let argv0 = env::args().next().unwrap_or_default();
    let invoked_name = std::path::Path::new(&argv0)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("");
    if invoked_name == "pinentry-kite" {
        std::process::exit(run_pinentry());
    }

    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() {
        std::process::exit(run_launch(&[]));
    }

    let result = match args[0].as_str() {
        "-h" | "--help" | "help" => {
            print_help();
            Ok(())
        }
        "launch" => std::process::exit(run_launch(&args[1..])),
        "dmenu" => {
            let mut forward = vec!["--dmenu".to_string()];
            forward.extend_from_slice(&args[1..]);
            std::process::exit(run_launch(&forward));
        }
        "-d" | "--dmenu" => std::process::exit(run_launch(&args)),
        "pinentry" => std::process::exit(run_pinentry()),
        "clipboard-watch" => clipboard::run_watch_daemon(),
        "clipboard-store" => handle_clipboard_store(&args[1..]),
        "clipboard" => handle_clipboard_cli(&args[1..]),
        "config" => handle_config_cli(&args[1..]),
        "theme" | "themes" => handle_theme_cli(&args[1..]),
        "source" => handle_source(&args[1..]),
        "catalog" => handle_catalog(&args[1..]),
        "plugin" | "plugins" => handle_plugin(&args[1..]),
        "sdk" | "sdks" => handle_sdk(&args[1..]),
        "skill" | "skills" => handle_skill(&args[1..]),
        other => Err(format!("Unknown command '{}'. Run 'kite --help'.", other)),
    };

    if let Err(err) = result {
        eprintln!("Error: {}", err);
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_assuan_escaping_and_prompt_formatting() {
        assert_eq!(
            assuan_unescape("Passphrase%0A%22Alice%22%25ok"),
            "Passphrase\n\"Alice\"%ok"
        );
        assert_eq!(assuan_escape("ab%cd\nef\r"), "ab%25cd%0Aef%0D");

        let desc = "Please enter the passphrase to unlock the OpenPGP secret key:\n\"Kabil (Personal Key) <kabil@example.com>\"\n255-bit EDDSA key, ID 1234ABCD5678EF90,\ncreated 2025-06-05.\n";
        let formatted = format_pinentry_prompt(desc, "Passphrase:", "");
        assert_eq!(formatted, "Passphrase: Kabil (1234ABCD5678EF90)");

        let with_err = format_pinentry_prompt(desc, "Passphrase:", "Bad Passphrase (try 2 of 3)");
        assert_eq!(
            with_err,
            "Bad Passphrase (try 2 of 3) — Passphrase: Kabil (1234ABCD5678EF90)"
        );
    }
}
