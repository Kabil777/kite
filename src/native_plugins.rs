use crate::backend::ClipPreview;
use crate::model::ResultItem;
#[cfg(feature = "gtk-ui")]
use gtk4::gdk_pixbuf::{InterpType, PixbufLoader};
#[cfg(feature = "gtk-ui")]
use gtk4::prelude::*;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

const MAX_CLIPBOARD_BYTES: usize = 32 * 1024 * 1024;
const MAX_CLIPBOARD_ROWS: usize = 500;
const MAX_VIEW_ROWS: usize = 240;

#[derive(Clone)]
struct EmojiEntry {
    glyph: String,
    name: String,
    lower_name: String,
}

static EMOJI_CACHE: OnceLock<Vec<EmojiEntry>> = OnceLock::new();

fn find_emoji_dataset() -> Option<PathBuf> {
    let mut candidates = vec![];
    if let Some(data_dir) = dirs::data_dir() {
        // Primary install location (kite-shell data dir)
        candidates.push(data_dir.join("kite-shell/emoji-test.txt"));
        // Legacy / alternate locations
        candidates.push(data_dir.join("kite/emoji-test.txt"));
        candidates.push(data_dir.join("kite/main/emoji-test.txt"));
    }
    // Fallback: assets bundled next to the binary
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("assets/emoji-test.txt"));
            candidates.push(dir.join("../share/kite-shell/emoji-test.txt"));
        }
    }
    candidates.into_iter().find(|p| p.is_file())
}

fn load_emoji_entries() -> &'static Vec<EmojiEntry> {
    EMOJI_CACHE.get_or_init(|| {
        let mut out = Vec::with_capacity(4000);
        let Some(path) = find_emoji_dataset() else {
            return out;
        };
        let Ok(content) = fs::read_to_string(path) else {
            return out;
        };
        for line in content.lines() {
            if !line.contains("; fully-qualified") {
                continue;
            }
            let Some((_, comment)) = line.split_once('#') else {
                continue;
            };
            let trimmed = comment.trim();
            let mut parts = trimmed.splitn(3, ' ');
            let Some(glyph) = parts.next() else {
                continue;
            };
            let Some(_version) = parts.next() else {
                continue;
            };
            let Some(name) = parts.next() else {
                continue;
            };
            let name_clean = name.trim().to_string();
            let lower_name = name_clean.to_lowercase();
            out.push(EmojiEntry {
                glyph: glyph.to_string(),
                name: name_clean,
                lower_name,
            });
        }
        out
    })
}

pub fn query_emoji(subquery: &str) -> Vec<ResultItem> {
    let entries = load_emoji_entries();
    let q_low = subquery.trim().to_lowercase();
    entries
        .iter()
        .filter(|e| q_low.is_empty() || e.lower_name.contains(&q_low))
        .take(MAX_VIEW_ROWS)
        .map(|e| ResultItem {
            id: format!("emoji:{}", e.glyph),
            title: e.name.clone(),
            subtitle: "Copy emoji".to_string(),
            icon: String::new(),
            glyph: String::new(),
            keywords: String::new(),
            expression: String::new(),
            type_label: "Copy".to_string(),
            action_type: "copy".to_string(),
            action_value: e.glyph.clone(),
            is_favorite: false,
            is_header: false,
            push: false,
            preview: None,
        })
        .collect()
}

pub fn query_files(subquery: &str, dir_arg: &str) -> Result<Vec<ResultItem>, String> {
    let dir_path = if dir_arg == "~" || dir_arg.starts_with("~/") {
        if let Some(home) = dirs::home_dir() {
            if dir_arg == "~" {
                home
            } else {
                home.join(dir_arg.trim_start_matches("~/"))
            }
        } else {
            PathBuf::from(dir_arg)
        }
    } else {
        PathBuf::from(dir_arg)
    };

    let read = fs::read_dir(&dir_path)
        .map_err(|e| format!("Failed to read {}: {}", dir_path.display(), e))?;
    let dir_str = dir_path.to_string_lossy().to_string();
    let q_low = subquery.trim().to_lowercase();

    let mut entries: Vec<(bool, String, String)> = Vec::new();
    for entry in read.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        if !q_low.is_empty() && !name.to_lowercase().contains(&q_low) {
            continue;
        }
        let path = entry.path();
        let is_dir = path.is_dir();
        entries.push((is_dir, name, path.to_string_lossy().to_string()));
    }

    entries.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| a.1.to_lowercase().cmp(&b.1.to_lowercase()))
    });
    entries.truncate(MAX_VIEW_ROWS);

    Ok(entries
        .into_iter()
        .map(|(is_dir, name, full)| ResultItem {
            id: full.clone(),
            title: name,
            subtitle: dir_str.clone(),
            icon: if is_dir {
                "folder".to_string()
            } else {
                "text-x-generic".to_string()
            },
            glyph: String::new(),
            keywords: String::new(),
            expression: String::new(),
            type_label: if is_dir {
                "Folder".to_string()
            } else {
                "Open".to_string()
            },
            action_type: if is_dir {
                "directory".to_string()
            } else {
                "open".to_string()
            },
            action_value: full,
            is_favorite: false,
            is_header: false,
            push: false,
            preview: None,
        })
        .collect())
}

fn is_hex_color(s: &str) -> bool {
    let Some(hex) = s.strip_prefix('#') else {
        return false;
    };
    matches!(hex.len(), 3 | 6 | 8) && hex.bytes().all(|b| b.is_ascii_hexdigit())
}

fn expand_tilde_path(raw: &str) -> Option<PathBuf> {
    let t = raw.trim();
    if t == "~" {
        return dirs::home_dir();
    }
    if let Some(rest) = t.strip_prefix("~/") {
        return dirs::home_dir().map(|h| h.join(rest));
    }
    if t.starts_with('/') || t.starts_with("./") || t.starts_with("../") {
        return Some(PathBuf::from(t));
    }
    None
}

fn is_file_path_line(line: &str) -> bool {
    let t = line.trim();
    if t.is_empty() || t.starts_with("//") || t.starts_with("/*") {
        return false;
    }
    if t.starts_with("file://") {
        return true;
    }
    if let Some(expanded) = expand_tilde_path(t) {
        if expanded.exists() {
            return true;
        }
        return !t.contains(char::is_whitespace);
    }
    false
}

pub fn classify_clipboard_text(text: &str) -> &'static str {
    let t = text.trim();
    if t.starts_with("[[ binary data") {
        let low = t.to_lowercase();
        let is_img = ["png", "jpg", "jpeg", "gif", "webp", "bmp", "tiff", "avif", "svg"]
            .iter()
            .any(|ext| {
                low.match_indices(ext).any(|(idx, _)| {
                    let before_ok = idx == 0 || !low.as_bytes()[idx - 1].is_ascii_alphanumeric();
                    let after_idx = idx + ext.len();
                    let after_ok = after_idx >= low.len()
                        || !low.as_bytes()[after_idx].is_ascii_alphanumeric();
                    before_ok && after_ok
                })
            });
        return if is_img { "Image" } else { "Binary" };
    }
    let low = t.to_lowercase();
    if low.starts_with("http://") || low.starts_with("https://") || low.starts_with("www.") {
        return "Link";
    }
    if is_hex_color(t) {
        return "Color";
    }
    let lines: Vec<&str> = t.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    if !lines.is_empty() && lines.iter().all(|l| is_file_path_line(l)) {
        return "File Path";
    }
    "Text"
}

fn extract_dimensions(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_digit() {
            let start_w = i;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            if i < bytes.len() && bytes[i] == b'x' {
                let x_pos = i;
                i += 1;
                if i < bytes.len() && bytes[i].is_ascii_digit() {
                    let start_h = i;
                    while i < bytes.len() && bytes[i].is_ascii_digit() {
                        i += 1;
                    }
                    let w = &text[start_w..x_pos];
                    let h = &text[start_h..i];
                    return Some(format!("{} × {}", w, h));
                }
            }
        } else {
            i += 1;
        }
    }
    None
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    match s.char_indices().nth(max_chars) {
        Some((idx, _)) => s[..idx].to_string(),
        None => s.to_string(),
    }
}

pub fn query_clipboard(subquery: &str) -> Result<Vec<ResultItem>, String> {
    let output = Command::new("cliphist")
        .arg("list")
        .output()
        .map_err(|e| {
            format!(
                "Clipboard history requires cliphist ({}); configure a clipboard watcher.",
                e
            )
        })?;
    if !output.status.success() {
        return Err("cliphist list failed; check clipboard watcher.".to_string());
    }

    let raw = String::from_utf8_lossy(&output.stdout);
    let q_low = subquery.trim().to_lowercase();
    let mut results = Vec::new();

    for line in raw.lines().take(MAX_CLIPBOARD_ROWS) {
        let Some((identifier, text)) = line.split_once('\t') else {
            continue;
        };
        if !q_low.is_empty() && !text.to_lowercase().contains(&q_low) {
            continue;
        }
        let kind = classify_clipboard_text(text);
        let title = if kind == "Image" {
            if let Some(dims) = extract_dimensions(text) {
                format!("Image ({})", dims)
            } else {
                truncate_chars(text, 300)
            }
        } else {
            truncate_chars(text, 300)
        };
        let icon = String::new();
        let glyph = match kind {
            "Image" => "\u{f03e}",
            "Link" => "\u{f0c1}",
            "File Path" => "\u{f07b}",
            "Color" => "\u{f1fc}",
            "Binary" => "\u{f471}",
            _ => "\u{f15c}",
        }
        .to_string();

        results.push(ResultItem {
            id: format!("clip:{}", identifier),
            title,
            subtitle: kind.to_string(),
            icon,
            glyph,
            keywords: text.to_string(),
            expression: String::new(),
            type_label: "Clipboard".to_string(),
            action_type: "clip".to_string(),
            action_value: identifier.to_string(),
            is_favorite: false,
            is_header: false,
            push: false,
            preview: None,
        });
        if results.len() >= MAX_VIEW_ROWS {
            break;
        }
    }

    Ok(results)
}

fn decode_cliphist_bytes(clip_id: &str) -> Result<Vec<u8>, String> {
    let mut child = Command::new("cliphist")
        .arg("decode")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Clipboard history requires cliphist ({})", e))?;

    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(clip_id.as_bytes());
    }

    let output = child.wait_with_output().map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err(
            "This history entry is unavailable; it may have changed or been removed.".to_string(),
        );
    }
    if output.stdout.len() > MAX_CLIPBOARD_BYTES {
        return Err("Clipboard entry exceeds 32 MiB limit.".to_string());
    }
    Ok(output.stdout)
}

pub fn sniff_image_mime(data: &[u8]) -> Option<&'static str> {
    if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if data.starts_with(b"\xff\xd8\xff") {
        Some("image/jpeg")
    } else if data.starts_with(b"GIF87a") || data.starts_with(b"GIF89a") {
        Some("image/gif")
    } else if data.len() >= 12 && &data[0..4] == b"RIFF" && &data[8..12] == b"WEBP" {
        Some("image/webp")
    } else if data.starts_with(b"BM") {
        Some("image/bmp")
    } else if data.starts_with(b"II*\x00") || data.starts_with(b"MM\x00*") {
        Some("image/tiff")
    } else {
        None
    }
}

pub fn query_clip_preview(clip_id: &str) -> Result<ClipPreview, String> {
    let data = decode_cliphist_bytes(clip_id)?;
    let size = data.len();

    if sniff_image_mime(&data).is_some() {
        #[cfg(feature = "gtk-ui")]
        {
            let loader = PixbufLoader::new();
            if loader.write(&data).is_ok() && loader.close().is_ok() {
                if let Some(pb) = loader.pixbuf() {
                    let w = pb.width();
                    let h = pb.height();
                    let dimensions = Some(format!("{} × {}", w, h));
                    let image_bytes = if w > 720 || h > 420 {
                        let scale = (720.0 / w as f64).min(420.0 / h as f64);
                        let nw = ((w as f64 * scale).round() as i32).max(1);
                        let nh = ((h as f64 * scale).round() as i32).max(1);
                        pb.scale_simple(nw, nh, InterpType::Bilinear)
                            .and_then(|scaled| scaled.save_to_bufferv("png", &[]).ok())
                            .unwrap_or(data)
                    } else {
                        data
                    };
                    return Ok(ClipPreview {
                        content_type: "Image".to_string(),
                        preview_text: String::new(),
                        image_png: Some(image_bytes),
                        dimensions,
                        size,
                    });
                }
            }
        }
        #[cfg(not(feature = "gtk-ui"))]
        {
            return Ok(ClipPreview {
                content_type: "Image".to_string(),
                preview_text: String::new(),
                image_png: Some(data),
                dimensions: None,
                size,
            });
        }
    }

    match std::str::from_utf8(&data) {
        Ok(text) => {
            let content_type = classify_clipboard_text(text).to_string();
            let preview_text = truncate_chars(text, 12_000);
            Ok(ClipPreview {
                content_type,
                preview_text,
                image_png: None,
                dimensions: None,
                size,
            })
        }
        Err(_) => Ok(ClipPreview {
            content_type: "Binary".to_string(),
            preview_text: "Binary content — no preview available".to_string(),
            image_png: None,
            dimensions: None,
            size,
        }),
    }
}

pub fn copy_clip_entry(clip_id: &str) -> Result<(), String> {
    let data = decode_cliphist_bytes(clip_id)?;
    let mime = sniff_image_mime(&data).unwrap_or_else(|| {
        if std::str::from_utf8(&data).is_ok() {
            "text/plain;charset=utf-8"
        } else {
            "application/octet-stream"
        }
    });

    if let Ok(mut child) = Command::new("wl-copy")
        .args(["--type", mime])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(&data);
        }
        let status = child.wait().map_err(|e| e.to_string())?;
        if status.success() {
            return Ok(());
        }
        return Err("wl-copy failed to restore clipboard entry".to_string());
    }

    if let Ok(mut child) = Command::new("xclip")
        .args(["-selection", "clipboard", "-in", "-target", mime])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(&data);
        }
        let status = child.wait().map_err(|e| e.to_string())?;
        if status.success() {
            return Ok(());
        }
    }

    Err("Wayland copying requires wl-copy (or xclip on X11).".to_string())
}

fn make_window_item(
    backend: &str,
    target_id: &str,
    title: &str,
    app: &str,
    initial_app: &str,
    workspace: &str,
) -> ResultItem {
    let display_app = if !app.is_empty() { app } else { initial_app };
    let subtitle = if workspace.is_empty() {
        display_app.to_string()
    } else if display_app.is_empty() {
        format!("workspace {}", workspace)
    } else {
        format!("{} · workspace {}", display_app, workspace)
    };
    let icon = crate::apps::resolve_icon_for_app_class(&[app, initial_app]).unwrap_or_else(|| {
        if display_app.is_empty() {
            "preferences-system-windows".to_string()
        } else {
            display_app.to_lowercase()
        }
    });
    let target = format!("{}:{}", backend, target_id);
    ResultItem {
        id: target.clone(),
        title: if title.is_empty() {
            if display_app.is_empty() {
                "Untitled window".to_string()
            } else {
                display_app.to_string()
            }
        } else {
            title.to_string()
        },
        subtitle,
        icon,
        glyph: String::new(),
        keywords: format!("{} {} {}", title, app, initial_app),
        expression: String::new(),
        type_label: "Window".to_string(),
        action_type: "focus".to_string(),
        action_value: target,
        is_favorite: false,
        is_header: false,
        push: false,
        preview: None,
    }
}

pub fn query_windows(subquery: &str) -> Result<Vec<ResultItem>, String> {
    let q_low = subquery.trim().to_lowercase();
    let is_hypr = std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some()
        || std::env::var("XDG_CURRENT_DESKTOP")
            .unwrap_or_default()
            .to_lowercase()
            .contains("hypr");
    let is_sway = std::env::var_os("SWAYSOCK").is_some()
        || std::env::var("XDG_CURRENT_DESKTOP")
            .unwrap_or_default()
            .to_lowercase()
            .contains("sway");
    let is_niri = std::env::var_os("NIRI_SOCKET").is_some()
        || std::env::var("XDG_CURRENT_DESKTOP")
            .unwrap_or_default()
            .to_lowercase()
            .contains("niri");

    let mut rows = if is_hypr || Path::new("/run/user").exists() && which_exists("hyprctl") && !is_sway && !is_niri {
        let out = Command::new("hyprctl")
            .args(["clients", "-j"])
            .output()
            .map_err(|e| format!("hyprctl failed: {}", e))?;
        if !out.status.success() {
            return Err("hyprctl clients failed".to_string());
        }
        let val: serde_json::Value = serde_json::from_slice(&out.stdout)
            .map_err(|e| format!("Invalid hyprctl JSON: {}", e))?;
        let mut items = Vec::new();
        if let Some(arr) = val.as_array() {
            for w in arr {
                if !w.get("mapped").and_then(|v| v.as_bool()).unwrap_or(false) {
                    continue;
                }
                let addr = w.get("address").and_then(|v| v.as_str()).unwrap_or("");
                let title = w.get("title").and_then(|v| v.as_str()).unwrap_or("");
                let class = w.get("class").and_then(|v| v.as_str()).unwrap_or("");
                let initial_class = w.get("initialClass").and_then(|v| v.as_str()).unwrap_or("");
                let ws = w
                    .get("workspace")
                    .and_then(|ws| ws.get("name"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                if !addr.is_empty() {
                    items.push(make_window_item("hyprland", addr, title, class, initial_class, ws));
                }
            }
        }
        items
    } else if is_sway && which_exists("swaymsg") {
        let out = Command::new("swaymsg")
            .args(["-r", "-t", "get_tree"])
            .output()
            .map_err(|e| format!("swaymsg failed: {}", e))?;
        let val: serde_json::Value = serde_json::from_slice(&out.stdout)
            .map_err(|e| format!("Invalid swaymsg JSON: {}", e))?;
        let mut items = Vec::new();
        let mut stack = vec![(val, String::new())];
        while let Some((node, mut ws)) = stack.pop() {
            if node.get("type").and_then(|v| v.as_str()) == Some("workspace") {
                ws = node.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
            }
            if node.get("type").and_then(|v| v.as_str()) == Some("con")
                && (node.get("window").is_some_and(|v| !v.is_null())
                    || node.get("app_id").and_then(|v| v.as_str()).is_some())
            {
                let id = node
                    .get("id")
                    .and_then(|v| v.as_u64())
                    .map(|n| n.to_string())
                    .unwrap_or_default();
                let title = node.get("name").and_then(|v| v.as_str()).unwrap_or("");
                let app = node
                    .get("app_id")
                    .and_then(|v| v.as_str())
                    .or_else(|| {
                        node.get("window_properties")
                            .and_then(|wp| wp.get("class"))
                            .and_then(|v| v.as_str())
                    })
                    .unwrap_or("");
                if !id.is_empty() {
                    items.push(make_window_item("sway", &id, title, app, "", &ws));
                }
            }
            for key in ["nodes", "floating_nodes"] {
                if let Some(arr) = node.get(key).and_then(|v| v.as_array()) {
                    for child in arr {
                        stack.push((child.clone(), ws.clone()));
                    }
                }
            }
        }
        items
    } else if is_niri && which_exists("niri") {
        let out = Command::new("niri")
            .args(["msg", "--json", "windows"])
            .output()
            .map_err(|e| format!("niri failed: {}", e))?;
        let val: serde_json::Value = serde_json::from_slice(&out.stdout)
            .map_err(|e| format!("Invalid niri JSON: {}", e))?;
        let mut items = Vec::new();
        if let Some(arr) = val.as_array() {
            for w in arr {
                let id = w
                    .get("id")
                    .and_then(|v| v.as_u64())
                    .map(|n| n.to_string())
                    .unwrap_or_default();
                let title = w.get("title").and_then(|v| v.as_str()).unwrap_or("");
                let app = w.get("app_id").and_then(|v| v.as_str()).unwrap_or("");
                let ws = w
                    .get("workspace_id")
                    .and_then(|v| v.as_u64())
                    .map(|n| n.to_string())
                    .unwrap_or_default();
                if !id.is_empty() {
                    items.push(make_window_item("niri", &id, title, app, "", &ws));
                }
            }
        }
        items
    } else {
        return Err("FALLBACK_PYTHON".to_string());
    };

    if !q_low.is_empty() {
        rows.retain(|r| {
            r.title.to_lowercase().contains(&q_low) || r.subtitle.to_lowercase().contains(&q_low)
        });
    }
    Ok(rows)
}

fn hyprland_focus_lua_expr(identifier: &str) -> String {
    let escaped = identifier.replace('\\', "\\\\").replace('"', "\\\"");
    format!("hl.dsp.focus({{ window = \"address:{}\" }})", escaped)
}

fn hyprctl_succeeded(out: &std::process::Output) -> bool {
    out.status.success()
        && !String::from_utf8_lossy(&out.stdout)
            .trim_start()
            .starts_with("error:")
}

pub fn focus_window_native(target: &str) -> Result<(), String> {
    let (backend, identifier) = if target.starts_with("0x") {
        ("hyprland", target)
    } else {
        target
            .split_once(':')
            .ok_or_else(|| "Invalid window target".to_string())?
    };

    match backend {
        "hyprland" => {
            // Hyprland >= 0.57 uses Lua dispatchers (`hl.dsp.focus`); fall back to legacy syntax.
            let lua_expr = hyprland_focus_lua_expr(identifier);
            let out = Command::new("hyprctl")
                .args(["dispatch", &lua_expr])
                .output()
                .map_err(|e| e.to_string())?;
            if hyprctl_succeeded(&out) {
                return Ok(());
            }

            let legacy_arg = format!("address:{}", identifier);
            let legacy_out = Command::new("hyprctl")
                .args(["dispatch", "focuswindow", &legacy_arg])
                .output()
                .map_err(|e| e.to_string())?;
            if hyprctl_succeeded(&legacy_out) {
                return Ok(());
            }

            let detail = String::from_utf8_lossy(&out.stdout).trim().to_string();
            Err(if detail.is_empty() {
                "Hyprland focuswindow failed".to_string()
            } else {
                format!("Hyprland focus failed: {}", detail)
            })
        }
        "sway" => {
            let cmd = format!("[con_id={}] focus", identifier);
            let out = Command::new("swaymsg")
                .args(["-r", &cmd])
                .output()
                .map_err(|e| e.to_string())?;
            if out.status.success() {
                Ok(())
            } else {
                Err("Sway focus failed".to_string())
            }
        }
        "niri" => {
            let out = Command::new("niri")
                .args(["msg", "action", "focus-window", "--id", identifier])
                .output()
                .map_err(|e| e.to_string())?;
            if out.status.success() {
                Ok(())
            } else {
                Err("Niri focus failed".to_string())
            }
        }
        _ => Err("FALLBACK_PYTHON".to_string()),
    }
}

fn which_exists(bin: &str) -> bool {
    if let Some(paths) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&paths) {
            if dir.join(bin).is_file() {
                return true;
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn test_native_core_plugins_speed_and_parity() {
        assert_eq!(classify_clipboard_text("https://raycast.com"), "Link");
        assert_eq!(classify_clipboard_text("#8fb9ff"), "Color");
        assert_eq!(classify_clipboard_text("/home/kabil/test.txt"), "File Path");
        assert_eq!(classify_clipboard_text("~/Projects/kite"), "File Path");
        assert_eq!(classify_clipboard_text("./src/main.rs"), "File Path");
        assert_eq!(classify_clipboard_text("../README.md"), "File Path");
        assert_eq!(classify_clipboard_text("file:///home/kabil/a.png"), "File Path");
        assert_eq!(classify_clipboard_text("// a C comment"), "Text");
        assert_eq!(
            classify_clipboard_text("~/.local/bin/tmux -L test new-session"),
            "Text"
        );
        assert_eq!(
            classify_clipboard_text("~/.local/bin/tmux -L test new-session\n# inside it:\ntmux display-message -p '#{pane_program_state}'"),
            "Text"
        );
        assert_eq!(
            classify_clipboard_text("[[ binary data 12 KiB png 1920x1080 ]]"),
            "Image"
        );
        assert_eq!(
            extract_dimensions("[[ binary data 12 KiB png 1920x1080 ]]").as_deref(),
            Some("1920 × 1080")
        );

        let t0 = Instant::now();
        let emojis = query_emoji("smile");
        let e_ms = t0.elapsed().as_secs_f64() * 1000.0;
        assert!(!emojis.is_empty());
        assert!(emojis[0].id.starts_with("emoji:"));

        let t1 = Instant::now();
        let files = query_files("", "~").unwrap();
        let f_ms = t1.elapsed().as_secs_f64() * 1000.0;
        assert!(!files.is_empty());

        let t2 = Instant::now();
        let wins = query_windows("").unwrap();
        let w_ms = t2.elapsed().as_secs_f64() * 1000.0;
        assert!(!wins.is_empty());

        let t3 = Instant::now();
        let clips = query_clipboard("").unwrap();
        let cl_ms = t3.elapsed().as_secs_f64() * 1000.0;
        let mut prev_ms = 0.0;
        if let Some(first) = clips.first() {
            let t4 = Instant::now();
            let prev = query_clip_preview(&first.action_value).unwrap();
            prev_ms = t4.elapsed().as_secs_f64() * 1000.0;
            assert!(!prev.content_type.is_empty());
        }

        println!(
            "Native timings -> emoji: {:.2}ms, files: {:.2}ms, windows: {:.2}ms, clip_list: {:.2}ms, clip_preview: {:.2}ms",
            e_ms, f_ms, w_ms, cl_ms, prev_ms
        );
    }

    #[test]
    fn test_hyprland_focus_lua_expr_and_window_icon() {
        assert_eq!(
            hyprland_focus_lua_expr("0x55682e06caa0"),
            "hl.dsp.focus({ window = \"address:0x55682e06caa0\" })"
        );
        assert_eq!(
            hyprland_focus_lua_expr("0x1\"2\\3"),
            "hl.dsp.focus({ window = \"address:0x1\\\"2\\\\3\" })"
        );
        if let Ok(wins) = query_windows("") {
            for w in wins {
                if w.subtitle.starts_with("zen ") || w.subtitle == "zen" {
                    assert_eq!(w.icon, "zen-browser");
                }
            }
        }
    }
}
