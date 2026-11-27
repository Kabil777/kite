use kite_shell::{catalog, config};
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

  kite source list            List configured catalog sources
  kite source add <name> <url-or-path>
                              Add or update a catalog source (catalogue.json)
  kite source remove <name>   Remove a catalog source
  kite source refresh [name]  Refresh cached catalog indexes

  kite catalog list [--source <name>]
                              List available plugins from catalogs
  kite catalog search <query> Search plugins across catalogs

  kite plugin list            List locally installed plugins
  kite plugin info <id>       Show plugin details and dependency status
  kite plugin config <id>     Print plugin's default config.yaml
  kite plugin install <id> [--install-deps | --no-deps] [-y|--yes]
                              Install plugin from catalog and check dependencies
  kite plugin update [id] [--install-deps | --no-deps] [-y|--yes]
                              Update installed catalog plugins
  kite plugin deps <id> [--install] [-y|--yes]
                              Check or interactively install plugin dependencies
  kite plugin uninstall <id>  Remove an installed plugin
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

fn handle_catalog(args: &[String]) -> Result<(), String> {
    let sub = args.first().map(|s| s.as_str()).unwrap_or("list");
    match sub {
        "list" => {
            let mut src_filter: Option<&str> = None;
            if let Some(pos) = args.iter().position(|a| a == "--source") {
                src_filter = args.get(pos + 1).map(|s| s.as_str());
            }
            let entries = catalog::query_catalog(None, src_filter)?;
            let installed: std::collections::HashSet<String> = catalog::list_installed_plugins()
                .into_iter()
                .map(|p| p.id)
                .collect();
            if entries.is_empty() {
                println!("No plugins found in catalogs.");
                return Ok(());
            }
            println!(
                "{:<22} {:<10} {:<12} {:<10} {}",
                "ID", "VERSION", "SOURCE", "STATUS", "DESCRIPTION"
            );
            for item in entries {
                let status = if installed.contains(&item.entry.id) {
                    "installed"
                } else {
                    "available"
                };
                println!(
                    "{:<22} {:<10} {:<12} {:<10} {}",
                    item.entry.id,
                    if item.entry.version.is_empty() {
                        "-"
                    } else {
                        &item.entry.version
                    },
                    item.source_name,
                    status,
                    item.entry.description
                );
            }
            Ok(())
        }
        "search" => {
            let query = args.get(1).map(|s| s.as_str()).unwrap_or("");
            let entries = catalog::query_catalog(Some(query), None)?;
            if entries.is_empty() {
                println!("No matching plugins for '{}'.", query);
                return Ok(());
            }
            println!("{:<22} {:<10} {:<12} {}", "ID", "VERSION", "SOURCE", "DESCRIPTION");
            for item in entries {
                println!(
                    "{:<22} {:<10} {:<12} {}",
                    item.entry.id,
                    if item.entry.version.is_empty() {
                        "-"
                    } else {
                        &item.entry.version
                    },
                    item.source_name,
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
            let items = catalog::list_installed_plugins();
            if items.is_empty() {
                println!("No plugins installed.");
                return Ok(());
            }
            println!(
                "{:<22} {:<10} {:<9} {:<12} {}",
                "ID", "VERSION", "ENABLED", "ORIGIN", "PATH"
            );
            for p in items {
                let origin = if p.is_symlink {
                    "linked"
                } else if let Some(m) = &p.meta {
                    &m.source_name
                } else {
                    "local"
                };
                println!(
                    "{:<22} {:<10} {:<9} {:<12} {}",
                    p.id,
                    p.version,
                    if p.enabled { "yes" } else { "no" },
                    origin,
                    p.path.display()
                );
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
                println!("Installed:   yes ({})", ins.path.display());
                println!("Enabled:     {}", enabled);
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
            let (target_opt, dep_mode, auto_yes) = parse_install_flags(&args[1..])?;
            let target = target_opt.ok_or_else(|| {
                "Usage: kite plugin install <id> [--install-deps | --no-deps] [-y|--yes]".to_string()
            })?;
            let meta = catalog::install_plugin(&target)?;
            println!(
                "Installed '{}' v{} from '{}'",
                meta.id, meta.version, meta.source_name
            );
            handle_post_install_deps(&meta.id, dep_mode, auto_yes)?;
            Ok(())
        }
        "update" => {
            let (target_opt, dep_mode, auto_yes) = parse_install_flags(&args[1..])?;
            let updated = catalog::update_plugins(target_opt.as_deref())?;
            if updated.is_empty() {
                println!("All catalog plugins are up to date.");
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

fn parse_install_flags(args: &[String]) -> Result<(Option<String>, DepInstallMode, bool), String> {
    let mut target: Option<String> = None;
    let mut mode = DepInstallMode::Prompt;
    let mut auto_yes = false;
    for arg in args {
        match arg.as_str() {
            "--install-deps" | "--deps" => mode = DepInstallMode::Install,
            "--no-deps" | "--skip-deps" => mode = DepInstallMode::Skip,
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
    Ok((target, mode, auto_yes))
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
        "source" => handle_source(&args[1..]),
        "catalog" => handle_catalog(&args[1..]),
        "plugin" | "plugins" => handle_plugin(&args[1..]),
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
