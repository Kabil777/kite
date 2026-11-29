use crate::commands::{self, CommandItem};
use crate::config::{AliasEntry, KiteConfig, VimConfig};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::PathBuf;

const BUILTIN_EX_COMMANDS: &[(&str, &[&str], &str, &str, &str)] = &[
    ("q", &["quit"], "Quit / Back", "Pop current stage or close KITE", "pop_or_close"),
    ("set", &["config"], "Edit Settings", "Open ~/.config/kite/config.yaml", "open_settings"),
    ("u", &["undo"], "Undo", "Undo last input bar edit", "undo"),
    ("reg", &["registers"], "Registers", "Browse & paste Vim registers", "show_registers"),
    ("delreg", &[], "Delete Register", "Clear a saved register (:delreg a or *)", "delete_register"),
];

pub fn normalize_key_token(raw: &str) -> String {
    if raw == " " {
        return "space".to_string();
    }
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if trimmed.chars().count() == 1 {
        let ch = trimmed.chars().next().unwrap();
        return ch.to_string();
    }
    let low = trimmed.to_lowercase();
    match low.as_str() {
        "esc" | "escape" => "escape".to_string(),
        "enter" | "return" | "kp_enter" => "return".to_string(),
        "bs" | "backspace" => "backspace".to_string(),
        "del" | "delete" => "delete".to_string(),
        "spc" | "space" => "space".to_string(),
        "tab" => "tab".to_string(),
        "iso_left_tab" | "backtab" | "shift+tab" => "shift+tab".to_string(),
        "up" => "up".to_string(),
        "down" => "down".to_string(),
        "left" => "left".to_string(),
        "right" => "right".to_string(),
        "home" => "home".to_string(),
        "end" => "end".to_string(),
        "page_up" | "pageup" | "pgup" => "page_up".to_string(),
        "page_down" | "pagedown" | "pgdn" => "page_down".to_string(),
        "bracketleft" => "[".to_string(),
        "slash" => "/".to_string(),
        "colon" => ":".to_string(),
        "comma" => ",".to_string(),
        _ => trimmed.to_string(),
    }
}

pub fn normalize_key_spec(spec: &str) -> String {
    let s = spec.trim();
    if s.is_empty() {
        return String::new();
    }
    if !s.contains('+') {
        return normalize_key_token(s);
    }
    let parts: Vec<&str> = s.split('+').collect();
    if parts.len() == 1 {
        return normalize_key_token(parts[0]);
    }
    let mut ctrl = false;
    let mut alt = false;
    let mut shift = false;
    let mut base = "";
    for (i, part) in parts.iter().enumerate() {
        let low = part.trim().to_lowercase();
        if i + 1 < parts.len() {
            match low.as_str() {
                "ctrl" | "control" | "c" => ctrl = true,
                "alt" | "meta" | "m" | "a" => alt = true,
                "shift" | "s" => shift = true,
                _ => base = part.trim(),
            }
        } else {
            base = part.trim();
        }
    }
    let mut norm_base = normalize_key_token(base);
    if ctrl || alt {
        if norm_base.chars().count() == 1 {
            let ch = norm_base.chars().next().unwrap();
            if ch.is_ascii_uppercase() {
                shift = true;
                norm_base = ch.to_ascii_lowercase().to_string();
            }
        }
    }
    format_key_spec(&norm_base, ctrl, alt, shift)
}

pub fn format_key_spec(key_name: &str, ctrl: bool, alt: bool, shift: bool) -> String {
    let base = normalize_key_token(key_name);
    let mut eff_shift = shift;
    let mut eff_base = base.clone();

    if eff_base == "shift+tab" {
        return "shift+tab".to_string();
    }
    if ctrl || alt {
        if eff_base.chars().count() == 1 {
            let ch = eff_base.chars().next().unwrap();
            if ch.is_ascii_uppercase() {
                eff_shift = true;
                eff_base = ch.to_ascii_lowercase().to_string();
            }
        }
    } else if eff_shift && eff_base.chars().count() == 1 {
        // Printable shifted character like 'G', ':', '/' is already encoded in the character itself
        eff_shift = false;
    }

    let mut out = Vec::new();
    if ctrl {
        out.push("ctrl");
    }
    if alt {
        out.push("alt");
    }
    if eff_shift {
        out.push("shift");
    }
    if out.is_empty() {
        eff_base
    } else {
        let mut s = out.join("+");
        s.push('+');
        s.push_str(&eff_base);
        s
    }
}

fn char_len(s: &str) -> usize {
    s.chars().count()
}

fn char_to_byte(s: &str, char_idx: usize) -> usize {
    s.char_indices()
        .nth(char_idx)
        .map(|(b, _)| b)
        .unwrap_or(s.len())
}

fn char_at(s: &str, char_idx: usize) -> Option<char> {
    s.chars().nth(char_idx)
}

fn slice_chars(s: &str, start: usize, end: usize) -> String {
    let b0 = char_to_byte(s, start);
    let b1 = char_to_byte(s, end);
    if b0 >= b1 {
        String::new()
    } else {
        s[b0..b1].to_string()
    }
}

fn replace_char_span(s: &str, start: usize, end: usize, insert: &str) -> String {
    let b0 = char_to_byte(s, start);
    let b1 = char_to_byte(s, end);
    let mut out = String::with_capacity(s.len() + insert.len());
    out.push_str(&s[..b0]);
    out.push_str(insert);
    out.push_str(&s[b1..]);
    out
}

fn clamp_normal_cursor(text: &str, cursor: i32) -> i32 {
    let n = char_len(text) as i32;
    if n <= 0 {
        0
    } else {
        cursor.clamp(0, n - 1)
    }
}

fn clamp_insert_cursor(text: &str, cursor: i32) -> i32 {
    let n = char_len(text) as i32;
    cursor.clamp(0, n)
}

fn char_class(ch: char) -> u8 {
    if ch.is_whitespace() {
        0
    } else if ch.is_alphanumeric() || ch == '_' {
        1
    } else {
        2
    }
}

fn move_word_forward(text: &str, pos: i32, big_word: bool) -> i32 {
    let chars: Vec<char> = text.chars().collect();
    let n = chars.len();
    let mut i = (pos.max(0) as usize).min(n);
    if i >= n {
        return n as i32;
    }
    if big_word {
        if !chars[i].is_whitespace() {
            while i < n && !chars[i].is_whitespace() {
                i += 1;
            }
        }
        while i < n && chars[i].is_whitespace() {
            i += 1;
        }
        return i as i32;
    }
    let cls = char_class(chars[i]);
    if cls != 0 {
        while i < n && char_class(chars[i]) == cls {
            i += 1;
        }
    }
    while i < n && char_class(chars[i]) == 0 {
        i += 1;
    }
    i as i32
}

fn move_word_end(text: &str, pos: i32, big_word: bool) -> i32 {
    let chars: Vec<char> = text.chars().collect();
    let n = chars.len();
    if n == 0 || (pos.max(0) as usize) + 1 >= n {
        return (n.saturating_sub(1)) as i32;
    }
    let mut i = (pos.max(0) as usize) + 1;
    while i < n && chars[i].is_whitespace() {
        i += 1;
    }
    if i >= n {
        return (n - 1) as i32;
    }
    if big_word {
        while i + 1 < n && !chars[i + 1].is_whitespace() {
            i += 1;
        }
        return i as i32;
    }
    let cls = char_class(chars[i]);
    while i + 1 < n && char_class(chars[i + 1]) == cls {
        i += 1;
    }
    i as i32
}

fn move_word_backward(text: &str, pos: i32, big_word: bool) -> i32 {
    let chars: Vec<char> = text.chars().collect();
    let n = chars.len();
    if pos <= 0 || n == 0 {
        return 0;
    }
    let mut i = ((pos - 1) as usize).min(n - 1);
    while i > 0 && chars[i].is_whitespace() {
        i -= 1;
    }
    if big_word {
        while i > 0 && !chars[i - 1].is_whitespace() {
            i -= 1;
        }
        return i as i32;
    }
    let cls = char_class(chars[i]);
    while i > 0 && char_class(chars[i - 1]) == cls {
        i -= 1;
    }
    i as i32
}

fn first_non_blank(text: &str) -> i32 {
    for (idx, ch) in text.chars().enumerate() {
        if !ch.is_whitespace() {
            return idx as i32;
        }
    }
    0
}

fn find_char(
    text: &str,
    pos: i32,
    target: char,
    forward: bool,
    inclusive: bool,
    count: usize,
) -> Option<i32> {
    let chars: Vec<char> = text.chars().collect();
    let n = chars.len() as i32;
    if n == 0 {
        return None;
    }
    let mut cur = pos.clamp(0, n - 1);
    let mut found = None;
    for _ in 0..count {
        if forward {
            let start = (cur + 1) as usize;
            let rel = chars.get(start..)?.iter().position(|&c| c == target)?;
            cur = (start + rel) as i32;
            found = Some(cur);
        } else {
            let end = cur.max(0) as usize;
            let rel = chars.get(..end)?.iter().rposition(|&c| c == target)?;
            cur = rel as i32;
            found = Some(cur);
        }
    }
    let f = found?;
    let adjusted = if inclusive {
        f
    } else if forward {
        f - 1
    } else {
        f + 1
    };
    Some(adjusted.clamp(0, n - 1))
}

fn text_object_range(text: &str, pos: i32, inner: bool, obj: char) -> Option<(usize, usize)> {
    let chars: Vec<char> = text.chars().collect();
    let n = chars.len();
    if n == 0 {
        return None;
    }
    let pos = (pos.max(0) as usize).min(n - 1);

    if obj == 'w' || obj == 'W' {
        let big = obj == 'W';
        if chars[pos].is_whitespace() {
            let mut start = pos;
            while start > 0 && chars[start - 1].is_whitespace() {
                start -= 1;
            }
            let mut end = pos + 1;
            while end < n && chars[end].is_whitespace() {
                end += 1;
            }
            return Some((start, end));
        }
        let cls = char_class(chars[pos]);
        let mut start = pos;
        while start > 0
            && if big {
                !chars[start - 1].is_whitespace()
            } else {
                char_class(chars[start - 1]) == cls
            }
        {
            start -= 1;
        }
        let mut end = pos + 1;
        while end < n
            && if big {
                !chars[end].is_whitespace()
            } else {
                char_class(chars[end]) == cls
            }
        {
            end += 1;
        }
        if !inner {
            if end < n && chars[end].is_whitespace() {
                while end < n && chars[end].is_whitespace() {
                    end += 1;
                }
            } else if start > 0 && chars[start - 1].is_whitespace() {
                while start > 0 && chars[start - 1].is_whitespace() {
                    start -= 1;
                }
            }
        }
        return Some((start, end));
    }

    if matches!(obj, '"' | '\'' | '`') {
        let indices: Vec<usize> = chars
            .iter()
            .enumerate()
            .filter_map(|(i, &c)| (c == obj).then_some(i))
            .collect();
        for pair in indices.chunks_exact(2) {
            let (a, b) = (pair[0], pair[1]);
            if a <= pos && pos <= b {
                return Some(if inner { (a + 1, b) } else { (a, b + 1) });
            }
        }
        for pair in indices.chunks_exact(2) {
            let (a, b) = (pair[0], pair[1]);
            if a > pos {
                return Some(if inner { (a + 1, b) } else { (a, b + 1) });
            }
        }
        return None;
    }

    let (open_c, close_c) = match obj {
        '(' | ')' | 'b' => ('(', ')'),
        '[' | ']' => ('[', ']'),
        '{' | '}' | 'B' => ('{', '}'),
        '<' | '>' => ('<', '>'),
        _ => return None,
    };

    let mut depth = 0usize;
    let mut start = None;
    for i in (0..=pos).rev() {
        let ch = chars[i];
        if ch == close_c && i != pos {
            depth += 1;
        } else if ch == open_c {
            if depth == 0 {
                start = Some(i);
                break;
            }
            depth -= 1;
        }
    }
    let start = start?;
    let mut depth = 0usize;
    let mut end = None;
    for i in (start + 1)..n {
        let ch = chars[i];
        if ch == open_c {
            depth += 1;
        } else if ch == close_c {
            if depth == 0 {
                end = Some(i);
                break;
            }
            depth -= 1;
        }
    }
    let end = end?;
    Some(if inner { (start + 1, end) } else { (start, end + 1) })
}

fn normalize_command_slug(cmd_id: &str) -> String {
    let s = cmd_id.trim();
    for p in ["cmd:", "plugin:", "mode:"] {
        if let Some(rest) = s.strip_prefix(p) {
            return rest.to_lowercase();
        }
    }
    s.to_lowercase()
}

fn score_ex_candidate(token: &str, names: &[String], title: &str, keywords: &str) -> Option<i32> {
    if token.is_empty() {
        return Some(50);
    }
    let t_low = title.to_lowercase();
    let kw_low = keywords.to_lowercase();
    if names.iter().any(|n| n == token) {
        return Some(0);
    }
    if names.iter().any(|n| n.starts_with(token)) {
        return Some(10);
    }
    if t_low.starts_with(token) {
        return Some(20);
    }
    if names.iter().any(|n| n.contains(token)) {
        return Some(30);
    }
    if t_low.contains(token) || kw_low.contains(token) {
        return Some(40);
    }
    None
}

#[derive(Debug, Clone)]
struct ExCandidate {
    cmd: String,
    title: String,
    subtitle: String,
    kind: String,
    op: String,
    action_type: String,
    action_value: String,
}

impl ExCandidate {
    fn to_json(&self) -> Value {
        json!({
            "cmd": self.cmd,
            "title": self.title,
            "subtitle": self.subtitle,
            "kind": self.kind,
            "op": self.op,
            "action_type": self.action_type,
            "action_value": self.action_value,
        })
    }
}

fn match_ex_commands(query: &str, commands: &[CommandItem], aliases: &[AliasEntry]) -> Vec<ExCandidate> {
    let raw = query.trim_start_matches(':').trim();
    let token = raw.split_whitespace().next().unwrap_or("").to_lowercase();

    let mut alias_map: HashMap<String, Vec<String>> = HashMap::new();
    for entry in aliases {
        let cid = entry.id.trim().to_string();
        let al = entry.alias.trim().to_lowercase();
        if !cid.is_empty() && !al.is_empty() {
            alias_map.entry(cid).or_default().push(al);
        }
    }

    let mut scored: Vec<(i32, ExCandidate)> = Vec::new();
    for &(cmd, als, title, sub, op) in BUILTIN_EX_COMMANDS {
        let mut names = vec![cmd.to_string()];
        for a in als {
            names.push((*a).to_string());
        }
        if let Some(sc) = score_ex_candidate(&token, &names, title, "") {
            scored.push((
                sc,
                ExCandidate {
                    cmd: cmd.to_string(),
                    title: format!(":{} — {}", cmd, title),
                    subtitle: sub.to_string(),
                    kind: "host".to_string(),
                    op: op.to_string(),
                    action_type: "host".to_string(),
                    action_value: cmd.to_string(),
                },
            ));
        }
    }

    for c in commands {
        let slug = normalize_command_slug(&c.id);
        let action_val = c.action_value.clone();
        let mut item_aliases = alias_map.get(&c.id).cloned().unwrap_or_default();
        if !action_val.eq_ignore_ascii_case(&slug)
            && !item_aliases.iter().any(|a| a.eq_ignore_ascii_case(&action_val))
        {
            item_aliases.push(action_val.to_lowercase());
        }
        let mut names = vec![slug.clone()];
        names.extend(item_aliases.iter().cloned());
        if let Some(sc) = score_ex_candidate(&token, &names, &c.title, &c.keywords) {
            let alias_hint = if item_aliases.is_empty() {
                String::new()
            } else {
                format!(" (alias: {})", item_aliases.join(", "))
            };
            scored.push((
                sc,
                ExCandidate {
                    cmd: slug.clone(),
                    title: format!(":{} — {}", slug, c.title),
                    subtitle: format!("{}{}", c.subtitle, alias_hint).trim().to_string(),
                    kind: "command".to_string(),
                    op: String::new(),
                    action_type: c.action_type.clone(),
                    action_value: action_val,
                },
            ));
        }
    }

    scored.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmd.cmp(&b.1.cmd)));
    scored.into_iter().map(|(_, item)| item).collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VimMode {
    Insert,
    Normal,
    Visual,
    VisualLine,
    Command,
}

impl VimMode {
    pub fn as_str(self) -> &'static str {
        match self {
            VimMode::Insert => "insert",
            VimMode::Normal => "normal",
            VimMode::Visual => "visual",
            VimMode::VisualLine => "visual_line",
            VimMode::Command => "command",
        }
    }
}

#[derive(Debug, Clone)]
struct StageState {
    mode: VimMode,
    text: String,
    cursor: i32,
    visual_anchor: i32,
    undo_stack: Vec<(String, i32)>,
    redo_stack: Vec<(String, i32)>,
    op: Option<char>,
    count_str: String,
    pending_g: bool,
    pending_find: Option<(bool, bool)>,
    pending_text_obj: Option<bool>,
    pending_reg: bool,
    selected_reg: char,
    chord_buf: String,
    cmd_text: String,
    saved_text: String,
    saved_cursor: i32,
    is_grid: bool,
}

impl StageState {
    fn new(mode: VimMode, text: String) -> Self {
        Self {
            mode,
            text,
            cursor: 0,
            visual_anchor: 0,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            op: None,
            count_str: String::new(),
            pending_g: false,
            pending_find: None,
            pending_text_obj: None,
            pending_reg: false,
            selected_reg: '"',
            chord_buf: String::new(),
            cmd_text: String::new(),
            saved_text: String::new(),
            saved_cursor: 0,
            is_grid: false,
        }
    }

    fn reset_pending(&mut self) {
        self.op = None;
        self.count_str.clear();
        self.pending_g = false;
        self.pending_find = None;
        self.pending_text_obj = None;
        self.pending_reg = false;
    }

    fn has_pending(&self) -> bool {
        self.op.is_some()
            || !self.count_str.is_empty()
            || self.pending_g
            || self.pending_find.is_some()
            || self.pending_text_obj.is_some()
            || self.pending_reg
    }

    fn push_undo(&mut self) {
        let snap = (self.text.clone(), self.cursor);
        if self.undo_stack.last() != Some(&snap) {
            self.undo_stack.push(snap);
            if self.undo_stack.len() > 100 {
                self.undo_stack.remove(0);
            }
        }
        self.redo_stack.clear();
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BadgeDto {
    pub label: String,
    pub style: String,
    pub tooltip: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InputActionResponse {
    pub handled: bool,
    pub passthrough: bool,
    pub mode: String,
    pub cursor_style: String,
    pub badge: Option<BadgeDto>,
    pub text: Option<String>,
    pub cursor: Option<i32>,
    pub selection: Option<Vec<i32>>,
    pub suppress_change: Option<bool>,
    pub actions: Vec<Value>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct PersistedRegisters {
    #[serde(default)]
    unnamed: String,
    #[serde(default)]
    last_yank: String,
    #[serde(default)]
    numbered: Vec<String>,
    #[serde(default)]
    named: BTreeMap<String, String>,
}

pub fn default_registers_path() -> Option<PathBuf> {
    if let Ok(override_path) = std::env::var("KITE_REGISTERS_PATH") {
        let trimmed = override_path.trim();
        if !trimmed.is_empty() {
            return Some(PathBuf::from(trimmed));
        }
    }
    if cfg!(test) {
        return None;
    }
    if let Ok(data) = std::env::var("XDG_DATA_HOME") {
        let trimmed = data.trim();
        if !trimmed.is_empty() {
            return Some(PathBuf::from(trimmed).join("kite/vim_registers.json"));
        }
    }
    dirs::data_dir().map(|d| d.join("kite/vim_registers.json"))
}

pub struct InputController {
    vim_enabled: bool,
    start_mode: VimMode,
    escape_chord: String,
    clipboard_sync: bool,
    show_indicator: bool,
    plugin_modes: HashMap<String, VimMode>,
    std_binds: HashMap<String, String>,
    vim_normal_binds: HashMap<String, String>,
    vim_insert_binds: HashMap<String, String>,
    vim_visual_binds: HashMap<String, String>,
    vim_cmd_binds: HashMap<String, String>,
    menu_binds: HashMap<String, String>,
    plugin_shortcuts: HashMap<String, Vec<commands::PluginShortcut>>,
    stages: HashMap<String, StageState>,
    current_stage_id: String,
    registers: HashMap<char, String>,
    numbered_ring: Vec<String>,
    registers_path: Option<PathBuf>,
    unnamed_is_session: bool,
    last_find: Option<(char, bool, bool)>,
}

fn normalized_map(raw: &HashMap<String, String>) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for (k, v) in raw {
        let nk = normalize_key_spec(k);
        if !nk.is_empty() {
            out.insert(nk, v.trim().to_lowercase());
        }
    }
    out
}

fn default_standard_binds() -> HashMap<String, String> {
    [
        ("escape", "pop_or_close"),
        ("down", "move_down"),
        ("up", "move_up"),
        ("left", "move_left"),
        ("right", "move_right"),
        ("ctrl+n", "move_down"),
        ("ctrl+p", "move_up"),
        ("tab", "move_down"),
        ("shift+tab", "move_up"),
        ("return", "activate"),
        ("ctrl+k", "actions_menu"),
        ("alt+return", "actions_menu"),
        ("ctrl+,", "open_settings"),
        ("ctrl+u", "clear_input"),
        ("ctrl+d", "toggle_favorite"),
        ("ctrl+shift+d", "toggle_favorite"),
        ("ctrl+shift+c", "copy_name"),
        ("ctrl+shift+i", "copy_id"),
        ("ctrl+shift+p", "clip_pin"),
        ("ctrl+shift+x", "clip_delete"),
        ("ctrl+shift+backspace", "clip_clear_unpinned"),
        ("ctrl+alt+backspace", "clip_clear_all"),
        ("ctrl+l", "focus_filter"),
        ("ctrl+f", "focus_filter"),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v.to_string()))
    .collect()
}

fn default_vim_normal_binds() -> HashMap<String, String> {
    [
        ("ctrl+k", "actions_menu"),
        ("alt+return", "actions_menu"),
        ("ctrl+,", "open_settings"),
        ("ctrl+shift+c", "copy_name"),
        ("ctrl+shift+i", "copy_id"),
        ("ctrl+shift+d", "toggle_favorite"),
        ("ctrl+shift+u", "clear_input"),
        ("ctrl+shift+p", "clip_pin"),
        ("ctrl+shift+x", "clip_delete"),
        ("ctrl+shift+backspace", "clip_clear_unpinned"),
        ("ctrl+alt+backspace", "clip_clear_all"),
        ("ctrl+d", "scroll_half_down"),
        ("ctrl+u", "scroll_half_up"),
        ("ctrl+r", "redo"),
        ("ctrl+n", "move_down"),
        ("ctrl+p", "move_up"),
        ("ctrl+l", "focus_filter"),
        ("ctrl+f", "focus_filter"),
        ("down", "move_down"),
        ("up", "move_up"),
        ("left", "move_left"),
        ("right", "move_right"),
        ("tab", "move_down"),
        ("shift+tab", "move_up"),
        ("return", "activate"),
        ("j", "move_down"),
        ("k", "move_up"),
        ("G", "select_last"),
        ("/", "focus_filter"),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v.to_string()))
    .collect()
}

fn default_vim_insert_binds() -> HashMap<String, String> {
    [
        ("escape", "escape_normal"),
        ("ctrl+[", "escape_normal"),
        ("ctrl+w", "delete_word_backward"),
        ("ctrl+k", "actions_menu"),
        ("alt+return", "actions_menu"),
        ("ctrl+,", "open_settings"),
        ("ctrl+shift+c", "copy_name"),
        ("ctrl+shift+i", "copy_id"),
        ("ctrl+d", "toggle_favorite"),
        ("ctrl+shift+d", "toggle_favorite"),
        ("ctrl+shift+p", "clip_pin"),
        ("ctrl+shift+x", "clip_delete"),
        ("ctrl+shift+backspace", "clip_clear_unpinned"),
        ("ctrl+alt+backspace", "clip_clear_all"),
        ("ctrl+n", "move_down"),
        ("ctrl+p", "move_up"),
        ("ctrl+u", "clear_input"),
        ("ctrl+l", "focus_filter"),
        ("ctrl+f", "focus_filter"),
        ("down", "move_down"),
        ("up", "move_up"),
        ("left", "move_left"),
        ("right", "move_right"),
        ("tab", "move_down"),
        ("shift+tab", "move_up"),
        ("return", "activate"),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v.to_string()))
    .collect()
}

fn default_vim_visual_binds() -> HashMap<String, String> {
    [
        ("escape", "escape_normal"),
        ("ctrl+[", "escape_normal"),
        ("return", "activate"),
        ("ctrl+k", "actions_menu"),
        ("alt+return", "actions_menu"),
        ("ctrl+,", "open_settings"),
        ("ctrl+shift+c", "copy_name"),
        ("ctrl+shift+i", "copy_id"),
        ("ctrl+shift+d", "toggle_favorite"),
        ("ctrl+shift+p", "clip_pin"),
        ("ctrl+shift+x", "clip_delete"),
        ("ctrl+shift+backspace", "clip_clear_unpinned"),
        ("ctrl+alt+backspace", "clip_clear_all"),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v.to_string()))
    .collect()
}

fn default_vim_cmd_binds() -> HashMap<String, String> {
    [
        ("escape", "cancel"),
        ("ctrl+[", "cancel"),
        ("ctrl+c", "cancel"),
        ("return", "execute"),
        ("tab", "complete"),
        ("backspace", "backspace"),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v.to_string()))
    .collect()
}

fn default_menu_binds(vim_enabled: bool) -> HashMap<String, String> {
    let mut map: HashMap<String, String> = [
        ("escape", "close"),
        ("ctrl+[", "close"),
        ("down", "move_down"),
        ("up", "move_up"),
        ("ctrl+n", "move_down"),
        ("ctrl+p", "move_up"),
        ("tab", "move_down"),
        ("shift+tab", "move_up"),
        ("home", "select_first"),
        ("end", "select_last"),
        ("return", "confirm"),
        ("space", "confirm"),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v.to_string()))
    .collect();

    if vim_enabled {
        for (k, v) in [
            ("j", "move_down"),
            ("k", "move_up"),
            ("G", "select_last"),
            ("l", "confirm"),
            ("right", "confirm"),
            ("h", "close"),
            ("left", "close"),
            ("q", "close"),
            ("/", "close"),
        ] {
            map.insert(k.to_string(), v.to_string());
        }
    }
    map
}

fn parse_mode(s: &str) -> VimMode {
    if s.eq_ignore_ascii_case("normal") {
        VimMode::Normal
    } else {
        VimMode::Insert
    }
}

impl InputController {
    pub fn from_config(cfg: &KiteConfig) -> Self {
        Self::from_config_with_registers_path(cfg, default_registers_path())
    }

    pub fn from_config_with_registers_path(
        cfg: &KiteConfig,
        registers_path: Option<PathBuf>,
    ) -> Self {
        let vcfg: &VimConfig = &cfg.vim;
        let mut std_binds = default_standard_binds();
        std_binds.extend(normalized_map(&cfg.keybinds.standard));

        let mut vim_normal_binds = default_vim_normal_binds();
        vim_normal_binds.extend(normalized_map(&vcfg.keybinds.normal));

        let mut vim_insert_binds = default_vim_insert_binds();
        vim_insert_binds.extend(normalized_map(&vcfg.keybinds.insert));

        let mut vim_visual_binds = default_vim_visual_binds();
        vim_visual_binds.extend(normalized_map(&vcfg.keybinds.visual));

        let mut vim_cmd_binds = default_vim_cmd_binds();
        vim_cmd_binds.extend(normalized_map(&vcfg.keybinds.command));

        let mut menu_binds = default_menu_binds(vcfg.enabled);
        menu_binds.extend(normalized_map(&cfg.keybinds.menu));
        if vcfg.enabled {
            menu_binds.extend(normalized_map(&vcfg.keybinds.menu));
        }

        let mut plugin_modes = HashMap::new();
        for (k, v) in &vcfg.plugin_modes {
            plugin_modes.insert(k.trim().to_string(), parse_mode(v));
        }

        let chord: String = vcfg.escape_chord.chars().take(2).collect();
        let mut ctrl = Self {
            vim_enabled: vcfg.enabled,
            start_mode: parse_mode(&vcfg.start_mode),
            escape_chord: if chord.chars().count() >= 2 { chord } else { String::new() },
            clipboard_sync: vcfg.clipboard_sync,
            show_indicator: vcfg.show_indicator,
            plugin_modes,
            std_binds,
            vim_normal_binds,
            vim_insert_binds,
            vim_visual_binds,
            vim_cmd_binds,
            menu_binds,
            plugin_shortcuts: HashMap::new(),
            stages: HashMap::new(),
            current_stage_id: "root".to_string(),
            registers: HashMap::from([('"', String::new())]),
            numbered_ring: Vec::new(),
            registers_path,
            unnamed_is_session: false,
            last_find: None,
        };
        if !cfg!(test) {
            let shortcuts = commands::discover_plugin_shortcuts(Some(cfg));
            ctrl.set_plugin_shortcuts(&shortcuts);
        }
        ctrl.load_persisted_registers(cfg);
        ctrl
    }

    pub fn set_plugin_shortcuts(&mut self, shortcuts: &[commands::PluginShortcut]) {
        let mut grouped: HashMap<String, Vec<&commands::PluginShortcut>> = HashMap::new();
        for item in shortcuts {
            let norm = normalize_key_spec(&item.shortcut);
            if !norm.is_empty() && !item.plugin_id.is_empty() {
                grouped.entry(norm).or_default().push(item);
            }
        }
        let mut map = HashMap::new();
        for (spec, items) in grouped {
            let winners = commands::resolve_shortcut_tier(&items, |s| s.shortcut_from_config);
            let cloned: Vec<commands::PluginShortcut> = winners.into_iter().cloned().collect();
            if !cloned.is_empty() {
                map.insert(spec, cloned);
            }
        }
        self.plugin_shortcuts = map;
    }

    fn plugin_shortcut_action(winners: &[commands::PluginShortcut], spec: &str) -> Value {
        if winners.len() == 1 {
            json!({
                "type": "push_stage",
                "action_type": "plugin",
                "plugin_id": winners[0].plugin_id,
                "query": "",
            })
        } else {
            let cands: Vec<Value> = winners
                .iter()
                .map(|w| {
                    json!({
                        "plugin_id": w.plugin_id,
                        "plugin_name": if w.plugin_name.is_empty() { w.plugin_id.clone() } else { w.plugin_name.clone() },
                        "description": w.description,
                        "icon": w.icon,
                        "glyph": w.glyph,
                        "from_config": w.shortcut_from_config,
                    })
                })
                .collect();
            json!({
                "type": "choose_plugin_shortcut",
                "shortcut": spec,
                "candidates": cands,
            })
        }
    }

    fn is_typing_safe_shortcut(spec: &str, ctrl: bool, alt: bool) -> bool {
        ctrl || alt
            || (spec.chars().count() > 1
                && !matches!(
                    spec,
                    "space"
                        | "return"
                        | "backspace"
                        | "delete"
                        | "tab"
                        | "shift+tab"
                        | "up"
                        | "down"
                        | "left"
                        | "right"
                        | "home"
                        | "end"
                        | "page_up"
                        | "page_down"
                        | "escape"
                ))
    }

    fn load_persisted_registers(&mut self, cfg: &KiteConfig) {
        let mut persisted_numbered = Vec::new();
        if let Some(path) = &self.registers_path {
            if let Ok(raw) = fs::read_to_string(path) {
                if let Ok(data) = serde_json::from_str::<PersistedRegisters>(&raw) {
                    if !data.unnamed.is_empty() {
                        self.registers.insert('"', data.unnamed);
                    }
                    if !data.last_yank.is_empty() {
                        self.registers.insert('0', data.last_yank);
                    }
                    for (k, v) in data.named {
                        if let Some(ch) = k.chars().next() {
                            if ch.is_ascii_lowercase() && !v.is_empty() {
                                self.registers.insert(ch, v);
                            }
                        }
                    }
                    persisted_numbered = data.numbered;
                }
            }
        }

        // Seed "1.."9 from built-in clipboard history (newest first), then append any remaining persisted slots.
        let mut merged_ring: Vec<String> = Vec::with_capacity(9);
        let allow_clip_db = !cfg!(test) || std::env::var_os("KITE_CLIPBOARD_DIR").is_some();
        if allow_clip_db
            && cfg.vim.clipboard_sync
            && cfg.clipboard.backend.eq_ignore_ascii_case("builtin")
        {
            for item in crate::clipboard::recent_text_entries(9) {
                if !item.is_empty() && !merged_ring.contains(&item) {
                    merged_ring.push(item);
                    if merged_ring.len() >= 9 {
                        break;
                    }
                }
            }
        }
        for item in persisted_numbered {
            if !item.is_empty() && !merged_ring.contains(&item) {
                merged_ring.push(item);
                if merged_ring.len() >= 9 {
                    break;
                }
            }
        }
        self.numbered_ring = merged_ring;
        self.sync_numbered_to_map();
    }

    fn sync_numbered_to_map(&mut self) {
        for idx in 1u8..=9u8 {
            let reg_ch = char::from(b'0' + idx);
            if let Some(val) = self.numbered_ring.get((idx - 1) as usize) {
                self.registers.insert(reg_ch, val.clone());
            } else {
                self.registers.remove(&reg_ch);
            }
        }
    }

    fn push_numbered_register(&mut self, value: &str) {
        if value.is_empty() {
            return;
        }
        self.numbered_ring.retain(|x| x != value);
        self.numbered_ring.insert(0, value.to_string());
        self.numbered_ring.truncate(9);
        self.sync_numbered_to_map();
    }

    fn save_registers(&self) {
        let Some(path) = &self.registers_path else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let mut named = BTreeMap::new();
        for ch in 'a'..='z' {
            if let Some(val) = self.registers.get(&ch) {
                if !val.is_empty() {
                    named.insert(ch.to_string(), val.clone());
                }
            }
        }
        let payload = PersistedRegisters {
            unnamed: self.registers.get(&'"').cloned().unwrap_or_default(),
            last_yank: self.registers.get(&'0').cloned().unwrap_or_default(),
            numbered: self.numbered_ring.clone(),
            named,
        };
        if let Ok(json_str) = serde_json::to_string_pretty(&payload) {
            let tmp = path.with_extension("json.tmp");
            if fs::write(&tmp, &json_str).is_ok() {
                if fs::rename(&tmp, path).is_err() {
                    let _ = fs::remove_file(&tmp);
                    let _ = fs::write(path, json_str);
                }
            } else {
                let _ = fs::write(path, json_str);
            }
        }
    }

    pub fn update_config(&mut self, cfg: &KiteConfig) {
        let registers = std::mem::take(&mut self.registers);
        let numbered_ring = std::mem::take(&mut self.numbered_ring);
        let registers_path = self.registers_path.clone();
        let unnamed_is_session = self.unnamed_is_session;
        let existing_shortcuts = std::mem::take(&mut self.plugin_shortcuts);
        let mut next = Self::from_config_with_registers_path(cfg, registers_path);
        next.stages = std::mem::take(&mut self.stages);
        next.current_stage_id = std::mem::take(&mut self.current_stage_id);
        next.registers = registers;
        next.numbered_ring = numbered_ring;
        next.unnamed_is_session = unnamed_is_session;
        next.last_find = self.last_find;
        if cfg!(test) {
            next.plugin_shortcuts = existing_shortcuts;
        }
        *self = next;
    }

    pub fn is_vim_enabled(&self) -> bool {
        self.vim_enabled
    }

    fn is_modal_vim_active(&self, stage_id: &str) -> bool {
        self.vim_enabled && stage_id != "dmenu_password"
    }

    fn stage_mut(&mut self, stage_id: &str) -> &mut StageState {
        let sid = if stage_id.is_empty() {
            self.current_stage_id.clone()
        } else {
            stage_id.to_string()
        };
        let initial = self.plugin_modes.get(&sid).copied().unwrap_or(self.start_mode);
        self.stages
            .entry(sid)
            .or_insert_with(|| StageState::new(initial, String::new()))
    }

    pub fn set_register(&mut self, reg: &str, value: &str) {
        let key = reg.chars().next().unwrap_or('"');
        if key.is_ascii_uppercase() {
            let lower = key.to_ascii_lowercase();
            let entry = self.registers.entry(lower).or_default();
            entry.push_str(value);
            let combined = entry.clone();
            self.registers.insert('"', combined);
        } else {
            self.registers.insert(key, value.to_string());
            self.registers.insert('"', value.to_string());
            if matches!(key, '"' | '0') {
                self.registers.insert('0', value.to_string());
                self.push_numbered_register(value);
            }
        }
        self.unnamed_is_session = true;
        self.save_registers();
    }

    fn badge_for(&self, st: &StageState) -> Option<BadgeDto> {
        if !self.vim_enabled || !self.show_indicator {
            return None;
        }
        Some(match st.mode {
            VimMode::Insert => BadgeDto {
                label: if st.pending_reg {
                    "I \"".to_string()
                } else {
                    "I".to_string()
                },
                style: "insert".to_string(),
                tooltip: Some(if st.pending_reg {
                    "Vim: Insert Register (press a-z, 0-9, \", or +)".to_string()
                } else {
                    "Vim: Insert Mode (click to switch to Normal)".to_string()
                }),
            },
            VimMode::Command => BadgeDto {
                label: "C".to_string(),
                style: "command".to_string(),
                tooltip: Some("Vim: Command Mode (click to cancel)".to_string()),
            },
            VimMode::Visual => BadgeDto {
                label: "V".to_string(),
                style: "visual".to_string(),
                tooltip: Some("Vim: Visual Mode (click to return to Normal)".to_string()),
            },
            VimMode::VisualLine => BadgeDto {
                label: "VL".to_string(),
                style: "visual".to_string(),
                tooltip: Some("Vim: Visual Line Mode (click to return to Normal)".to_string()),
            },
            VimMode::Normal => {
                let mut pending = st.count_str.clone();
                if st.pending_reg {
                    pending.push('"');
                } else if st.selected_reg != '"' {
                    pending.push('"');
                    pending.push(st.selected_reg);
                }
                if let Some(op) = st.op {
                    pending.push(op);
                }
                if st.pending_g {
                    pending.push('g');
                }
                BadgeDto {
                    label: if pending.is_empty() {
                        "N".to_string()
                    } else {
                        format!("N {}", pending)
                    },
                    style: "normal".to_string(),
                    tooltip: Some("Vim: Normal Mode (click to switch to Insert)".to_string()),
                }
            }
        })
    }

    fn cursor_style_for(&self, st: &StageState) -> &'static str {
        if !self.vim_enabled {
            return "caret";
        }
        match st.mode {
            VimMode::Normal => "block",
            VimMode::Visual | VimMode::VisualLine => "selection",
            VimMode::Insert | VimMode::Command => "caret",
        }
    }

    fn selection_for(&self, st: &StageState) -> Option<Vec<i32>> {
        if !self.vim_enabled {
            return None;
        }
        let n = char_len(&st.text) as i32;
        if st.mode == VimMode::VisualLine {
            return (n > 0).then(|| vec![0, n]);
        }
        if st.mode == VimMode::Visual && n > 0 {
            let a = clamp_normal_cursor(&st.text, st.visual_anchor);
            let b = clamp_normal_cursor(&st.text, st.cursor);
            let (s, e) = if a <= b { (a, b) } else { (b, a) };
            return Some(vec![s, (e + 1).min(n)]);
        }
        None
    }

    fn build_response(
        &self,
        st: &StageState,
        handled: bool,
        passthrough: bool,
        sync_text: bool,
        sync_cursor: bool,
        suppress_change: Option<bool>,
        actions: Vec<Value>,
    ) -> InputActionResponse {
        InputActionResponse {
            handled,
            passthrough,
            mode: if self.vim_enabled {
                st.mode.as_str().to_string()
            } else {
                "standard".to_string()
            },
            cursor_style: self.cursor_style_for(st).to_string(),
            badge: self.badge_for(st),
            text: sync_text.then(|| st.text.clone()),
            cursor: sync_cursor.then_some(st.cursor),
            selection: self.selection_for(st),
            suppress_change,
            actions,
        }
    }

    pub fn notify_stage(
        &mut self,
        stage_id: &str,
        is_grid: bool,
        text: &str,
        cursor: Option<i32>,
    ) -> InputActionResponse {
        self.current_stage_id = if stage_id.is_empty() {
            "root".to_string()
        } else {
            stage_id.to_string()
        };
        if self.current_stage_id == "dmenu_password" {
            return InputActionResponse {
                handled: true,
                passthrough: false,
                mode: "standard".to_string(),
                cursor_style: "caret".to_string(),
                badge: None,
                text: None,
                cursor: None,
                selection: None,
                suppress_change: None,
                actions: Vec::new(),
            };
        }
        let sid = self.current_stage_id.clone();
        let initial = self.plugin_modes.get(&sid).copied().unwrap_or(self.start_mode);
        {
            let st = self
                .stages
                .entry(sid.clone())
                .or_insert_with(|| StageState::new(initial, text.to_string()));
            st.is_grid = is_grid;
            st.text = text.to_string();
            st.reset_pending();
            st.chord_buf.clear();
            if st.mode == VimMode::Command {
                st.mode = VimMode::Normal;
            }
            let n = char_len(&st.text) as i32;
            st.cursor = match cursor {
                Some(c) => {
                    if st.mode == VimMode::Insert {
                        clamp_insert_cursor(&st.text, c)
                    } else {
                        clamp_normal_cursor(&st.text, c)
                    }
                }
                None => {
                    if st.mode == VimMode::Insert {
                        n
                    } else {
                        clamp_normal_cursor(&st.text, n)
                    }
                }
            };
        }
        let st = self.stages.get(&sid).unwrap();
        self.build_response(st, true, false, false, false, None, Vec::new())
    }

    pub fn toggle_mode(
        &mut self,
        stage_id: &str,
        is_grid: bool,
        text: &str,
        cursor: i32,
        cfg: &KiteConfig,
    ) -> InputActionResponse {
        let sid = if stage_id.is_empty() {
            self.current_stage_id.clone()
        } else {
            stage_id.to_string()
        };
        if !self.is_modal_vim_active(&sid) {
            return InputActionResponse {
                handled: false,
                passthrough: true,
                mode: "standard".to_string(),
                cursor_style: "caret".to_string(),
                badge: None,
                text: None,
                cursor: None,
                selection: None,
                suppress_change: None,
                actions: Vec::new(),
            };
        }
        let key = if self.stage_mut(&sid).mode == VimMode::Normal {
            "i"
        } else {
            "Escape"
        };
        self.handle_key(key, &[], text, cursor, &sid, is_grid, false, None, None, cfg)
    }

    pub fn should_fast_passthrough(
        &self,
        key_name: &str,
        key_char: Option<char>,
        ctrl: bool,
        alt: bool,
        shift: bool,
    ) -> bool {
        let spec = format_key_spec(key_name, ctrl, alt, shift);
        if !self.is_modal_vim_active(&self.current_stage_id) {
            if self.std_binds.contains_key(&spec) {
                return false;
            }
            if Self::is_typing_safe_shortcut(&spec, ctrl, alt)
                && self.plugin_shortcuts.contains_key(&spec)
            {
                return false;
            }
            return true;
        }
        let cur_st = self.stages.get(&self.current_stage_id);
        let cur_mode = cur_st.map(|s| s.mode).unwrap_or(self.start_mode);
        if cur_mode != VimMode::Insert {
            return false;
        }
        if cur_st.is_some_and(|s| s.pending_reg) || spec == "ctrl+r" {
            return false;
        }
        if self.vim_insert_binds.contains_key(&spec) {
            return false;
        }
        if Self::is_typing_safe_shortcut(&spec, ctrl, alt)
            && self.plugin_shortcuts.contains_key(&spec)
        {
            return false;
        }
        if !self.escape_chord.is_empty() {
            if let Some(ch) = key_char {
                if self.escape_chord.contains(ch) {
                    return false;
                }
            }
        }
        true
    }

    pub fn handle_menu_key(
        &self,
        key_name: &str,
        mods: &[String],
        pending_g: &mut bool,
    ) -> Option<&'static str> {
        let ctrl = mods.iter().any(|m| m.eq_ignore_ascii_case("ctrl"));
        let alt = mods.iter().any(|m| m.eq_ignore_ascii_case("alt"));
        let shift = mods.iter().any(|m| m.eq_ignore_ascii_case("shift"));
        let spec = format_key_spec(key_name, ctrl, alt, shift);

        if self.vim_enabled && *pending_g {
            *pending_g = false;
            if spec == "g" {
                return Some("select_first");
            }
        }
        if self.vim_enabled && spec == "g" && !self.menu_binds.contains_key("g") {
            *pending_g = true;
            return Some("pending");
        }
        *pending_g = false;
        let act = self.menu_binds.get(&spec)?.as_str();
        Some(match act {
            "move_down" | "down" => "move_down",
            "move_up" | "up" => "move_up",
            "select_first" | "first" => "select_first",
            "select_last" | "last" => "select_last",
            "confirm" | "activate" | "select" => "confirm",
            "close" | "cancel" | "escape" => "close",
            "nop" | "none" | "" => "nop",
            _ => return None,
        })
    }

    fn named_action_to_json(act: &str, is_grid: bool) -> Option<Value> {
        match act {
            "move_down" | "down" => Some(json!({ "type": "move_selection", "delta": 1 })),
            "move_up" | "up" => Some(json!({ "type": "move_selection", "delta": -1 })),
            "move_left" | "left" => {
                if is_grid {
                    Some(json!({ "type": "move_grid_horiz", "delta": -1 }))
                } else {
                    None
                }
            }
            "move_right" | "right" => {
                if is_grid {
                    Some(json!({ "type": "move_grid_horiz", "delta": 1 }))
                } else {
                    None
                }
            }
            "scroll_half_down" => Some(json!({ "type": "move_page", "fraction": 0.5 })),
            "scroll_half_up" => Some(json!({ "type": "move_page", "fraction": -0.5 })),
            "select_first" => Some(json!({ "type": "select_first" })),
            "select_last" => Some(json!({ "type": "select_last" })),
            "activate" | "submit" => Some(json!({ "type": "activate" })),
            "pop_or_close" | "close" | "back" => Some(json!({ "type": "pop_or_close" })),
            "actions_menu" => Some(json!({ "type": "actions_menu" })),
            "open_settings" | "settings" => Some(json!({ "type": "open_settings" })),
            "clear_input" => Some(json!({ "type": "clear_input" })),
            "copy_name" => Some(json!({ "type": "copy_name" })),
            "copy_id" => Some(json!({ "type": "copy_id" })),
            "toggle_favorite" => Some(json!({ "type": "toggle_favorite" })),
            "focus_filter" => Some(json!({ "type": "focus_filter" })),
            "clip_pin" => Some(json!({ "type": "clip_pin" })),
            "clip_delete" => Some(json!({ "type": "clip_delete" })),
            "clip_clear_unpinned" => Some(json!({ "type": "clip_clear_unpinned" })),
            "clip_clear_all" => Some(json!({ "type": "clip_clear_all" })),
            _ => None,
        }
    }

    fn is_clipboard_action(act: &str) -> bool {
        matches!(
            act,
            "clip_pin" | "clip_delete" | "clip_clear_unpinned" | "clip_clear_all"
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn handle_key(
        &mut self,
        key: &str,
        modifiers: &[String],
        text: &str,
        cursor: i32,
        stage_id: &str,
        is_grid: bool,
        has_filter: bool,
        clipboard_text: Option<&str>,
        selected_text: Option<&str>,
        cfg: &KiteConfig,
    ) -> InputActionResponse {
        let _ = selected_text;
        let ctrl = modifiers.iter().any(|m| m.eq_ignore_ascii_case("ctrl"));
        let alt = modifiers.iter().any(|m| m.eq_ignore_ascii_case("alt"));
        let shift = modifiers.iter().any(|m| m.eq_ignore_ascii_case("shift"));
        let spec = format_key_spec(key, ctrl, alt, shift);

        if !self.is_modal_vim_active(stage_id) {
            let is_pw = stage_id == "dmenu_password";
            let dummy = StageState::new(
                VimMode::Insert,
                if is_pw { String::new() } else { text.to_string() },
            );
            if let Some(act_name) = self.std_binds.get(&spec) {
                let act_name = act_name.as_str();
                if is_pw
                    && !matches!(
                        act_name,
                        "pop_or_close" | "close" | "back" | "activate" | "submit" | "clear_input" | "nop" | "none" | ""
                    )
                {
                    return self.build_response(&dummy, false, true, false, false, None, Vec::new());
                }
                if act_name == "nop" || act_name == "none" || act_name.is_empty() {
                    return self.build_response(&dummy, true, false, false, false, None, Vec::new());
                }
                if act_name == "focus_filter" && !has_filter {
                    return self.build_response(&dummy, false, true, false, false, None, Vec::new());
                }
                if Self::is_clipboard_action(act_name) && stage_id != "clipboard" {
                    return self.build_response(&dummy, false, true, false, false, None, Vec::new());
                }
                if (act_name == "move_left" || act_name == "move_right") && (!is_grid || !text.is_empty()) {
                    return self.build_response(&dummy, false, true, false, false, None, Vec::new());
                }
                if let Some(a) = Self::named_action_to_json(act_name, is_grid) {
                    let mut resp = self.build_response(&dummy, true, false, false, false, None, vec![a]);
                    if is_pw {
                        resp.mode = "standard".to_string();
                        resp.cursor_style = "caret".to_string();
                        resp.badge = None;
                    }
                    return resp;
                }
            }
            if !is_pw && Self::is_typing_safe_shortcut(&spec, ctrl, alt) {
                if let Some(winners) = self.plugin_shortcuts.get(&spec) {
                    return self.build_response(
                        &dummy,
                        true,
                        false,
                        false,
                        false,
                        None,
                        vec![Self::plugin_shortcut_action(winners, &spec)],
                    );
                }
            }
            let mut resp = self.build_response(&dummy, false, true, false, false, None, Vec::new());
            if is_pw {
                resp.mode = "standard".to_string();
                resp.cursor_style = "caret".to_string();
                resp.badge = None;
            }
            return resp;
        }

        let sid = if stage_id.is_empty() {
            self.current_stage_id.clone()
        } else {
            stage_id.to_string()
        };
        if sid != self.current_stage_id {
            self.notify_stage(&sid, is_grid, text, Some(cursor));
        }

        let initial = self.plugin_modes.get(&sid).copied().unwrap_or(self.start_mode);
        let mut st = self
            .stages
            .get(&sid)
            .cloned()
            .unwrap_or_else(|| StageState::new(initial, text.to_string()));
        st.is_grid = is_grid;

        if st.mode != VimMode::Command {
            let text_changed = text != st.text;
            st.text = text.to_string();
            if st.mode == VimMode::Insert || text_changed {
                st.cursor = if st.mode == VimMode::Insert {
                    clamp_insert_cursor(&st.text, cursor)
                } else {
                    clamp_normal_cursor(&st.text, cursor)
                };
            } else {
                st.cursor = if st.mode == VimMode::Insert {
                    clamp_insert_cursor(&st.text, st.cursor)
                } else {
                    clamp_normal_cursor(&st.text, st.cursor)
                };
            }
        }

        let resp = match st.mode {
            VimMode::Insert => {
                self.handle_insert(&mut st, key, &spec, ctrl, alt, &sid, has_filter, clipboard_text)
            }
            VimMode::Command => self.handle_command(&mut st, key, &spec, ctrl, cfg),
            VimMode::Visual | VimMode::VisualLine => {
                self.handle_visual(&mut st, key, &spec, ctrl, alt, &sid, clipboard_text)
            }
            VimMode::Normal => {
                self.handle_normal(&mut st, key, &spec, ctrl, alt, &sid, has_filter, clipboard_text)
            }
        };

        self.stages.insert(sid, st);
        resp
    }

    fn yank_text(
        &mut self,
        st: &mut StageState,
        chunk: &str,
        is_yank: bool,
        actions: &mut Vec<Value>,
    ) {
        let reg = st.selected_reg;
        st.selected_reg = '"';

        if reg == '+' || reg == '*' {
            self.registers.insert('"', chunk.to_string());
            self.unnamed_is_session = true;
            self.push_numbered_register(chunk);
            actions.push(json!({ "type": "copy_to_clipboard", "value": chunk }));
            self.save_registers();
            return;
        }

        if reg.is_ascii_uppercase() {
            let lower = reg.to_ascii_lowercase();
            let entry = self.registers.entry(lower).or_default();
            entry.push_str(chunk);
            let combined = entry.clone();
            self.registers.insert('"', combined.clone());
            self.unnamed_is_session = true;
            if is_yank && self.clipboard_sync {
                actions.push(json!({ "type": "copy_to_clipboard", "value": combined }));
            }
            self.save_registers();
            return;
        }

        if reg.is_ascii_lowercase() {
            self.registers.insert(reg, chunk.to_string());
            self.registers.insert('"', chunk.to_string());
            self.unnamed_is_session = true;
            if is_yank && self.clipboard_sync {
                actions.push(json!({ "type": "copy_to_clipboard", "value": chunk }));
            }
            self.save_registers();
            return;
        }

        if matches!(reg, '1'..='9') {
            self.registers.insert(reg, chunk.to_string());
            self.registers.insert('"', chunk.to_string());
            self.unnamed_is_session = true;
            if is_yank && self.clipboard_sync {
                actions.push(json!({ "type": "copy_to_clipboard", "value": chunk }));
            }
            self.save_registers();
            return;
        }

        // Default '"' or explicit '0'
        self.registers.insert('"', chunk.to_string());
        self.unnamed_is_session = true;
        if is_yank || reg == '0' {
            self.registers.insert('0', chunk.to_string());
        }
        if !chunk.is_empty() {
            self.push_numbered_register(chunk);
        }
        if (is_yank || reg == '0') && self.clipboard_sync {
            actions.push(json!({ "type": "copy_to_clipboard", "value": chunk }));
        }
        self.save_registers();
    }

    fn resolve_register_for_paste(&self, reg: char, clipboard_text: Option<&str>) -> String {
        if matches!(reg, '+' | '*') {
            return clipboard_text.unwrap_or("").to_string();
        }
        if reg.is_ascii_alphabetic() {
            return self
                .registers
                .get(&reg.to_ascii_lowercase())
                .cloned()
                .unwrap_or_default();
        }
        if reg == '"' {
            let stored = self.registers.get(&'"').cloned().unwrap_or_default();
            if self.clipboard_sync && !self.unnamed_is_session {
                if let Some(cb) = clipboard_text {
                    if !cb.is_empty() {
                        return cb.to_string();
                    }
                }
            }
            if stored.is_empty() && self.clipboard_sync {
                return clipboard_text.unwrap_or("").to_string();
            }
            return stored;
        }
        self.registers.get(&reg).cloned().unwrap_or_default()
    }

    fn apply_span(
        &mut self,
        st: &mut StageState,
        op: char,
        start: usize,
        end: usize,
    ) -> InputActionResponse {
        let n = char_len(&st.text);
        let s = start.min(n);
        let e = end.clamp(s, n);
        let chunk = slice_chars(&st.text, s, e);
        let mut actions = Vec::new();
        if op == 'y' {
            self.yank_text(st, &chunk, true, &mut actions);
            st.cursor = clamp_normal_cursor(&st.text, s as i32);
            return self.build_response(st, true, false, false, true, None, actions);
        }
        st.push_undo();
        self.yank_text(st, &chunk, false, &mut actions);
        st.text = replace_char_span(&st.text, s, e, "");
        if op == 'c' {
            st.mode = VimMode::Insert;
            st.cursor = s as i32;
        } else {
            st.cursor = clamp_normal_cursor(&st.text, s as i32);
        }
        self.build_response(st, true, false, true, true, None, actions)
    }

    fn apply_op_range(
        &mut self,
        st: &mut StageState,
        op: char,
        pos: i32,
        tgt: i32,
        inclusive: bool,
    ) -> InputActionResponse {
        let n = char_len(&st.text) as i32;
        let (start, end) = if tgt >= pos {
            (
                pos.max(0) as usize,
                (tgt + if inclusive { 1 } else { 0 }).min(n).max(0) as usize,
            )
        } else {
            (
                tgt.max(0) as usize,
                (pos + if inclusive { 1 } else { 0 }).min(n).max(0) as usize,
            )
        };
        self.apply_span(st, op, start, end)
    }

    fn motion_target(text: &str, pos: i32, key: &str, count: usize) -> Option<(i32, bool)> {
        let n = char_len(text) as i32;
        match key {
            "h" => Some(((pos - count as i32).max(0), false)),
            "l" => Some(((pos + count as i32).min(n), false)),
            "0" => Some((0, false)),
            "^" => Some((first_non_blank(text), false)),
            "$" => Some((n, true)),
            "w" | "W" => {
                let mut cur = pos;
                for _ in 0..count {
                    cur = move_word_forward(text, cur, key == "W");
                }
                Some((cur, false))
            }
            "b" | "B" => {
                let mut cur = pos;
                for _ in 0..count {
                    cur = move_word_backward(text, cur, key == "B");
                }
                Some((cur, false))
            }
            "e" | "E" => {
                let mut cur = pos;
                for _ in 0..count {
                    cur = move_word_end(text, cur, key == "E");
                }
                Some((cur, true))
            }
            _ => None,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn handle_insert(
        &self,
        st: &mut StageState,
        key: &str,
        spec: &str,
        ctrl: bool,
        alt: bool,
        stage_id: &str,
        has_filter: bool,
        clipboard_text: Option<&str>,
    ) -> InputActionResponse {
        if st.pending_reg {
            st.pending_reg = false;
            if key == "Escape" || (ctrl && (key == "[" || key == "bracketleft" || key == "c")) {
                return self.build_response(st, true, false, false, false, None, Vec::new());
            }
            if key.chars().count() == 1 && !ctrl && !alt {
                let reg_ch = key.chars().next().unwrap();
                let val = self.resolve_register_for_paste(reg_ch, clipboard_text);
                if !val.is_empty() {
                    st.push_undo();
                    let n = char_len(&st.text);
                    let pos = (st.cursor.max(0) as usize).min(n);
                    let val_chars = char_len(&val);
                    st.text = replace_char_span(&st.text, pos, pos, &val);
                    st.cursor = (pos + val_chars) as i32;
                    return self.build_response(st, true, false, true, true, None, Vec::new());
                }
            }
            return self.build_response(st, true, false, false, false, None, Vec::new());
        }

        if spec == "ctrl+r" {
            st.pending_reg = true;
            return self.build_response(st, true, false, false, false, None, Vec::new());
        }

        if let Some(bind) = self.vim_insert_binds.get(spec).cloned() {
            match bind.as_str() {
                "escape_normal" => {
                    st.chord_buf.clear();
                    st.mode = VimMode::Normal;
                    let n = char_len(&st.text) as i32;
                    let next_c = if st.cursor > 0 && st.cursor == n {
                        st.cursor - 1
                    } else {
                        st.cursor
                    };
                    st.cursor = clamp_normal_cursor(&st.text, next_c);
                    return self.build_response(st, true, false, false, true, None, Vec::new());
                }
                "delete_word_backward" => {
                    if st.cursor > 0 {
                        st.push_undo();
                        let start = move_word_backward(&st.text, st.cursor, false);
                        st.text = replace_char_span(&st.text, start.max(0) as usize, st.cursor.max(0) as usize, "");
                        st.cursor = start;
                        return self.build_response(st, true, false, true, true, None, Vec::new());
                    }
                    return self.build_response(st, true, false, false, false, None, Vec::new());
                }
                "nop" | "" => {
                    return self.build_response(st, true, false, false, false, None, Vec::new());
                }
                other => {
                    if other == "focus_filter" && !has_filter {
                        return self.build_response(st, false, true, false, false, None, Vec::new());
                    }
                    if Self::is_clipboard_action(other) && stage_id != "clipboard" {
                        return self.build_response(st, false, true, false, false, None, Vec::new());
                    }
                    if (other == "move_left" || other == "move_right") && (!st.is_grid || !st.text.is_empty()) {
                        return self.build_response(st, false, true, false, false, None, Vec::new());
                    }
                    if other == "clear_input" && !st.text.is_empty() {
                        st.push_undo();
                        st.text.clear();
                        st.cursor = 0;
                    }
                    if let Some(a) = Self::named_action_to_json(other, st.is_grid) {
                        return self.build_response(st, true, false, false, false, None, vec![a]);
                    }
                }
            }
        }

        if !ctrl && !alt && key.chars().count() == 1 && !self.escape_chord.is_empty() {
            let ch = key.chars().next().unwrap();
            let mut combined = st.chord_buf.clone();
            combined.push(ch);
            if !st.chord_buf.is_empty() && combined == self.escape_chord {
                let idx = (st.cursor - 1).max(0) as usize;
                if char_at(&st.text, idx) == st.chord_buf.chars().next() {
                    st.text = replace_char_span(&st.text, idx, idx + 1, "");
                    st.cursor = clamp_normal_cursor(&st.text, idx as i32);
                }
                st.chord_buf.clear();
                st.mode = VimMode::Normal;
                return self.build_response(st, true, false, true, true, None, Vec::new());
            }
            if self.escape_chord.starts_with(ch) {
                st.chord_buf = ch.to_string();
            } else {
                st.chord_buf.clear();
            }
        } else {
            st.chord_buf.clear();
        }

        if Self::is_typing_safe_shortcut(spec, ctrl, alt) {
            if let Some(winners) = self.plugin_shortcuts.get(spec) {
                return self.build_response(
                    st,
                    true,
                    false,
                    false,
                    false,
                    None,
                    vec![Self::plugin_shortcut_action(winners, spec)],
                );
            }
        }

        self.build_response(st, false, true, false, false, None, Vec::new())
    }

    fn execute_ex(
        &mut self,
        st: &mut StageState,
        cmd_line: &str,
        commands: &[CommandItem],
        aliases: &[AliasEntry],
    ) -> Vec<Value> {
        let trimmed = cmd_line.trim();
        if trimmed.is_empty() {
            return vec![json!({ "type": "ex_cancel" })];
        }
        let mut parts = trimmed.splitn(2, char::is_whitespace);
        let head = parts.next().unwrap_or("");
        let rest = parts.next().unwrap_or("").trim().to_string();
        let matches = match_ex_commands(head, commands, aliases);
        let Some(top) = matches.first() else {
            return vec![json!({ "type": "toast", "message": format!("Unknown command: :{}", head) })];
        };
        if top.kind == "host" {
            match top.op.as_str() {
                "undo" => {
                    if let Some((prev_text, prev_cursor)) = st.undo_stack.pop() {
                        st.redo_stack.push((st.text.clone(), st.cursor));
                        st.text = prev_text;
                        st.cursor = clamp_normal_cursor(&st.text, prev_cursor);
                    }
                    return vec![json!({ "type": "ex_cancel" })];
                }
                "show_registers" => {
                    let filter_low = rest.trim().to_lowercase();
                    let mut items = Vec::new();
                    let mut push_reg = |reg_ch: char, kind_label: &str, val: &str| {
                        if val.is_empty() {
                            return;
                        }
                        let reg_str = reg_ch.to_string();
                        if !filter_low.is_empty()
                            && !reg_str.eq_ignore_ascii_case(&filter_low)
                            && !val.to_lowercase().contains(&filter_low)
                            && !kind_label.to_lowercase().contains(&filter_low)
                        {
                            return;
                        }
                        let single_line: String = val
                            .split_whitespace()
                            .collect::<Vec<_>>()
                            .join(" ");
                        let preview = if single_line.chars().count() > 80 {
                            let truncated: String = single_line.chars().take(79).collect();
                            format!("{}…", truncated)
                        } else {
                            single_line
                        };
                        items.push(json!({
                            "register": reg_str,
                            "kind": kind_label,
                            "preview": preview,
                            "value": val,
                        }));
                    };

                    if let Some(v) = self.registers.get(&'"') {
                        push_reg('"', "Unnamed (current)", v);
                    }
                    if let Some(v) = self.registers.get(&'0') {
                        push_reg('0', "Last yank", v);
                    }
                    for idx in 1u8..=9u8 {
                        let ch = char::from(b'0' + idx);
                        if let Some(v) = self.registers.get(&ch) {
                            push_reg(ch, "Recent history", v);
                        }
                    }
                    for ch in 'a'..='z' {
                        if let Some(v) = self.registers.get(&ch) {
                            push_reg(ch, "Saved register", v);
                        }
                    }

                    if items.is_empty() {
                        return vec![
                            json!({ "type": "ex_cancel" }),
                            json!({ "type": "toast", "message": "No active Vim registers" }),
                        ];
                    }
                    return vec![json!({ "type": "ex_registers", "items": items })];
                }
                "delete_register" => {
                    let arg = rest.trim();
                    if arg.is_empty() {
                        return vec![
                            json!({ "type": "ex_cancel" }),
                            json!({ "type": "toast", "message": "Usage: :delreg <a-z|0-9|*>" }),
                        ];
                    }
                    if arg == "*" || arg.eq_ignore_ascii_case("all") {
                        for ch in 'a'..='z' {
                            self.registers.remove(&ch);
                        }
                        self.registers.remove(&'0');
                        self.registers.insert('"', String::new());
                        self.numbered_ring.clear();
                        self.sync_numbered_to_map();
                        self.unnamed_is_session = false;
                        self.save_registers();
                        return vec![
                            json!({ "type": "ex_cancel" }),
                            json!({ "type": "toast", "message": "Cleared all Vim registers" }),
                        ];
                    }
                    let mut removed = Vec::new();
                    for ch in arg.chars() {
                        let c = ch.to_ascii_lowercase();
                        if c.is_ascii_lowercase() || c == '0' {
                            if self.registers.remove(&c).is_some() {
                                removed.push(c);
                            }
                        } else if matches!(c, '1'..='9') {
                            if let Some(val) = self.registers.remove(&c) {
                                self.numbered_ring.retain(|x| x != &val);
                                self.sync_numbered_to_map();
                                removed.push(c);
                            }
                        }
                    }
                    self.save_registers();
                    let msg = if removed.is_empty() {
                        format!("Register '{}' is empty", arg)
                    } else {
                        let names: String = removed.into_iter().collect();
                        format!("Cleared register(s): \"{}", names)
                    };
                    return vec![
                        json!({ "type": "ex_cancel" }),
                        json!({ "type": "toast", "message": msg }),
                    ];
                }
                op => return vec![json!({ "type": op })],
            }
        }
        vec![json!({
            "type": "push_stage",
            "action_type": top.action_type,
            "plugin_id": top.action_value,
            "query": rest,
        })]
    }

    fn handle_command(
        &mut self,
        st: &mut StageState,
        key: &str,
        spec: &str,
        ctrl: bool,
        cfg: &KiteConfig,
    ) -> InputActionResponse {
        if let Some(bind) = self.vim_cmd_binds.get(spec).cloned() {
            match bind.as_str() {
                "cancel" => {
                    st.mode = VimMode::Normal;
                    st.text = st.saved_text.clone();
                    st.cursor = clamp_normal_cursor(&st.text, st.saved_cursor);
                    st.cmd_text.clear();
                    return self.build_response(
                        st,
                        true,
                        false,
                        true,
                        true,
                        Some(false),
                        vec![json!({ "type": "ex_cancel" })],
                    );
                }
                "execute" => {
                    let line = st.cmd_text.trim().to_string();
                    st.mode = VimMode::Normal;
                    st.text = st.saved_text.clone();
                    st.cursor = clamp_normal_cursor(&st.text, st.saved_cursor);
                    st.cmd_text.clear();
                    let commands = commands::get_all_commands(Some(cfg));
                    let actions = self.execute_ex(st, &line, &commands, &cfg.aliases);
                    let suppress = actions.iter().any(|a| {
                        matches!(
                            a.get("type").and_then(|v| v.as_str()),
                            Some("ex_cancel" | "ex_registers" | "push_stage")
                        )
                    });
                    return self.build_response(st, true, false, true, true, Some(suppress), actions);
                }
                "backspace" => {
                    if st.cmd_text.is_empty() {
                        st.mode = VimMode::Normal;
                        st.text = st.saved_text.clone();
                        st.cursor = clamp_normal_cursor(&st.text, st.saved_cursor);
                        return self.build_response(
                            st,
                            true,
                            false,
                            true,
                            true,
                            Some(false),
                            vec![json!({ "type": "ex_cancel" })],
                        );
                    }
                    st.cmd_text.pop();
                }
                "complete" => {
                    let commands = commands::get_all_commands(Some(cfg));
                    let matches = match_ex_commands(&st.cmd_text, &commands, &cfg.aliases);
                    if let Some(first) = matches.first() {
                        st.cmd_text = format!("{} ", first.cmd);
                    }
                }
                "nop" | "" => {
                    return self.build_response(st, true, false, false, false, None, Vec::new());
                }
                _ => {}
            }
        } else if !ctrl && key.chars().count() == 1 && !key.chars().next().unwrap().is_control() {
            st.cmd_text.push_str(key);
        } else {
            return self.build_response(st, true, false, false, false, None, Vec::new());
        }

        st.text = format!(":{}", st.cmd_text);
        st.cursor = char_len(&st.text) as i32;
        let commands = commands::get_all_commands(Some(cfg));
        let matches: Vec<Value> = match_ex_commands(&st.cmd_text, &commands, &cfg.aliases)
            .into_iter()
            .map(|c| c.to_json())
            .collect();
        self.build_response(
            st,
            true,
            false,
            true,
            true,
            Some(true),
            vec![json!({ "type": "ex_completions", "items": matches })],
        )
    }

    fn enter_insert_action(&mut self, st: &mut StageState, action: &str, count: usize) -> InputActionResponse {
        match action {
            "enter_insert" => {
                st.mode = VimMode::Insert;
                self.build_response(st, true, false, false, true, None, Vec::new())
            }
            "enter_insert_eol" => {
                st.mode = VimMode::Insert;
                st.cursor = char_len(&st.text) as i32;
                self.build_response(st, true, false, false, true, None, Vec::new())
            }
            "enter_insert_anchor" => {
                st.mode = VimMode::Insert;
                st.cursor = first_non_blank(&st.text);
                self.build_response(st, true, false, false, true, None, Vec::new())
            }
            "enter_append" => {
                st.mode = VimMode::Insert;
                let n = char_len(&st.text) as i32;
                if n > 0 && st.cursor < n {
                    st.cursor += 1;
                }
                self.build_response(st, true, false, false, true, None, Vec::new())
            }
            "enter_append_eol" => {
                st.mode = VimMode::Insert;
                st.cursor = char_len(&st.text) as i32;
                self.build_response(st, true, false, false, true, None, Vec::new())
            }
            "sub_char" => {
                let n = char_len(&st.text) as i32;
                if n > 0 && st.cursor < n {
                    let s = st.cursor.max(0) as usize;
                    let e = (s + count).min(n as usize);
                    self.apply_span(st, 'c', s, e)
                } else {
                    st.mode = VimMode::Insert;
                    self.build_response(st, true, false, false, false, None, Vec::new())
                }
            }
            "sub_line" => {
                let n = char_len(&st.text);
                self.apply_span(st, 'c', 0, n)
            }
            _ => self.build_response(st, false, true, false, false, None, Vec::new()),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn handle_normal(
        &mut self,
        st: &mut StageState,
        key: &str,
        spec: &str,
        ctrl: bool,
        alt: bool,
        stage_id: &str,
        has_filter: bool,
        clipboard_text: Option<&str>,
    ) -> InputActionResponse {
        if key == "Escape" || (ctrl && (key == "[" || key == "bracketleft")) {
            if st.has_pending() || st.selected_reg != '"' {
                st.reset_pending();
                st.selected_reg = '"';
                return self.build_response(st, true, false, false, false, None, Vec::new());
            }
            return self.build_response(
                st,
                true,
                false,
                false,
                false,
                None,
                vec![json!({ "type": "pop_or_close" })],
            );
        }

        // Keybind overrides checked cleanly before built-in defaults (unless a motion/find/text-object is mid-sequence)
        let mid_sequence = st.pending_find.is_some()
            || st.pending_text_obj.is_some()
            || st.pending_reg
            || st.pending_g
            || st.op.is_some();

        if !mid_sequence {
            if let Some(bind) = self.vim_normal_binds.get(spec).cloned() {
                match bind.as_str() {
                    "nop" | "" => {
                        st.reset_pending();
                        return self.build_response(st, true, false, false, false, None, Vec::new());
                    }
                    "redo" => {
                        st.reset_pending();
                        if let Some((next_t, next_c)) = st.redo_stack.pop() {
                            st.undo_stack.push((st.text.clone(), st.cursor));
                            st.text = next_t;
                            st.cursor = clamp_normal_cursor(&st.text, next_c);
                            return self.build_response(st, true, false, true, true, None, Vec::new());
                        }
                        return self.build_response(st, true, false, false, false, None, Vec::new());
                    }
                    "focus_filter" => {
                        st.reset_pending();
                        if has_filter {
                            return self.build_response(
                                st,
                                true,
                                false,
                                false,
                                false,
                                None,
                                vec![json!({ "type": "focus_filter" })],
                            );
                        }
                        if spec == "/" {
                            return self.enter_insert_action(st, "enter_insert_eol", 1);
                        }
                        return self.build_response(st, true, false, false, false, None, Vec::new());
                    }
                    "enter_insert" | "enter_insert_eol" | "enter_insert_anchor" | "enter_append" | "enter_append_eol" => {
                        st.reset_pending();
                        return self.enter_insert_action(st, bind.as_str(), 1);
                    }
                    "enter_command" => {
                        st.reset_pending();
                        st.saved_text = st.text.clone();
                        st.saved_cursor = st.cursor;
                        st.cmd_text.clear();
                        st.mode = VimMode::Command;
                        st.text = ":".to_string();
                        st.cursor = 1;
                        return self.build_response(
                            st,
                            true,
                            false,
                            true,
                            true,
                            Some(true),
                            vec![json!({ "type": "ex_start" })],
                        );
                    }
                    "enter_visual" => {
                        st.reset_pending();
                        st.mode = VimMode::Visual;
                        st.visual_anchor = clamp_normal_cursor(&st.text, st.cursor);
                        st.cursor = st.visual_anchor;
                        return self.build_response(st, true, false, false, true, None, Vec::new());
                    }
                    "enter_visual_line" => {
                        st.reset_pending();
                        st.mode = VimMode::VisualLine;
                        st.visual_anchor = 0;
                        st.cursor = clamp_normal_cursor(&st.text, char_len(&st.text) as i32);
                        return self.build_response(st, true, false, false, true, None, Vec::new());
                    }
                    other => {
                        let count = st.count_str.parse::<i32>().unwrap_or(1).max(1);
                        if other == "move_down" {
                            st.reset_pending();
                            return self.build_response(
                                st,
                                true,
                                false,
                                false,
                                false,
                                None,
                                vec![json!({ "type": "move_selection", "delta": count })],
                            );
                        }
                        if other == "move_up" {
                            st.reset_pending();
                            return self.build_response(
                                st,
                                true,
                                false,
                                false,
                                false,
                                None,
                                vec![json!({ "type": "move_selection", "delta": -count })],
                            );
                        }
                        if other == "move_left" || other == "move_right" {
                            st.reset_pending();
                            let delta = if other == "move_left" { -count } else { count };
                            if st.is_grid && st.text.is_empty() {
                                return self.build_response(
                                    st,
                                    true,
                                    false,
                                    false,
                                    false,
                                    None,
                                    vec![json!({ "type": "move_grid_horiz", "delta": delta })],
                                );
                            }
                            st.cursor = clamp_normal_cursor(&st.text, st.cursor + delta);
                            return self.build_response(st, true, false, false, true, None, Vec::new());
                        }
                        if other == "clear_input" {
                            st.reset_pending();
                            if !st.text.is_empty() {
                                st.push_undo();
                                st.text.clear();
                                st.cursor = 0;
                            }
                            return self.build_response(
                                st,
                                true,
                                false,
                                false,
                                false,
                                None,
                                vec![json!({ "type": "clear_input" })],
                            );
                        }
                        if Self::is_clipboard_action(other) && stage_id != "clipboard" {
                            return self.build_response(st, false, true, false, false, None, Vec::new());
                        }
                        if let Some(a) = Self::named_action_to_json(other, st.is_grid) {
                            st.reset_pending();
                            return self.build_response(st, true, false, false, false, None, vec![a]);
                        }
                    }
                }
            }
            if let Some(winners) = self.plugin_shortcuts.get(spec) {
                st.reset_pending();
                st.selected_reg = '"';
                return self.build_response(
                    st,
                    true,
                    false,
                    false,
                    false,
                    None,
                    vec![Self::plugin_shortcut_action(winners, spec)],
                );
            }
        }

        if alt || ctrl {
            return self.build_response(st, false, true, false, false, None, Vec::new());
        }

        // Pending register ("x)
        if st.pending_reg {
            st.pending_reg = false;
            if key.chars().count() == 1 {
                st.selected_reg = key.chars().next().unwrap();
            }
            return self.build_response(st, true, false, false, false, None, Vec::new());
        }

        // Pending char find (f/F/t/T)
        if let Some((fwd, incl)) = st.pending_find {
            st.pending_find = None;
            if key.chars().count() == 1 {
                let target_ch = key.chars().next().unwrap();
                self.last_find = Some((target_ch, fwd, incl));
                let count = st.count_str.parse::<usize>().unwrap_or(1).max(1);
                if let Some(target) = find_char(&st.text, st.cursor, target_ch, fwd, incl, count) {
                    if let Some(op) = st.op {
                        st.reset_pending();
                        return self.apply_op_range(st, op, st.cursor, target, true);
                    }
                    st.cursor = target;
                }
                st.count_str.clear();
                st.op = None;
                return self.build_response(st, true, false, false, true, None, Vec::new());
            }
            st.reset_pending();
            return self.build_response(st, true, false, false, false, None, Vec::new());
        }

        // Pending text object (i/a after d/c/y)
        if let Some(inner) = st.pending_text_obj {
            st.pending_text_obj = None;
            let op = st.op;
            st.reset_pending();
            if let (Some(op_ch), Some(obj_ch)) = (op, (key.chars().count() == 1).then(|| key.chars().next().unwrap())) {
                if let Some((s, e)) = text_object_range(&st.text, st.cursor, inner, obj_ch) {
                    return self.apply_span(st, op_ch, s, e);
                }
            }
            return self.build_response(st, true, false, false, false, None, Vec::new());
        }

        // Pending 'g' (gg)
        if st.pending_g {
            st.pending_g = false;
            st.count_str.clear();
            if key == "g" {
                return self.build_response(
                    st,
                    true,
                    false,
                    false,
                    false,
                    None,
                    vec![json!({ "type": "select_first" })],
                );
            }
            return self.build_response(st, true, false, false, false, None, Vec::new());
        }

        // Count digits
        if key.chars().count() == 1 {
            let ch = key.chars().next().unwrap();
            if ch.is_ascii_digit() && (ch != '0' || !st.count_str.is_empty()) {
                if st.count_str.len() < 4 {
                    st.count_str.push(ch);
                }
                return self.build_response(st, true, false, false, false, None, Vec::new());
            }
        }

        let count = st.count_str.parse::<usize>().unwrap_or(1).max(1);

        // Pending operator (d / c / y)
        if let Some(op) = st.op {
            if key.len() == 1 && key.chars().next() == Some(op) {
                st.reset_pending();
                let n = char_len(&st.text);
                return self.apply_span(st, op, 0, n);
            }
            if key == "i" || key == "a" {
                st.pending_text_obj = Some(key == "i");
                return self.build_response(st, true, false, false, false, None, Vec::new());
            }
            if matches!(key, "f" | "F" | "t" | "T") {
                st.pending_find = Some((matches!(key, "f" | "t"), matches!(key, "f" | "F")));
                return self.build_response(st, true, false, false, false, None, Vec::new());
            }
            if let Some((tgt, incl)) = Self::motion_target(&st.text, st.cursor, key, count) {
                st.reset_pending();
                return self.apply_op_range(st, op, st.cursor, tgt, incl);
            }
            st.reset_pending();
            return self.build_response(st, true, false, false, false, None, Vec::new());
        }

        if key == ":" {
            st.reset_pending();
            st.saved_text = st.text.clone();
            st.saved_cursor = st.cursor;
            st.cmd_text.clear();
            st.mode = VimMode::Command;
            st.text = ":".to_string();
            st.cursor = 1;
            return self.build_response(
                st,
                true,
                false,
                true,
                true,
                Some(true),
                vec![json!({ "type": "ex_start" })],
            );
        }

        if key == "\"" {
            st.pending_reg = true;
            return self.build_response(st, true, false, false, false, None, Vec::new());
        }

        if key == "g" {
            st.pending_g = true;
            return self.build_response(st, true, false, false, false, None, Vec::new());
        }

        if st.is_grid && ((matches!(key, "h" | "l") && st.text.is_empty()) || matches!(key, "H" | "L")) {
            let delta = if matches!(key, "h" | "H") {
                -(count as i32)
            } else {
                count as i32
            };
            st.reset_pending();
            return self.build_response(
                st,
                true,
                false,
                false,
                false,
                None,
                vec![json!({ "type": "move_grid_horiz", "delta": delta })],
            );
        }

        match key {
            "v" => {
                st.reset_pending();
                st.mode = VimMode::Visual;
                st.visual_anchor = clamp_normal_cursor(&st.text, st.cursor);
                st.cursor = st.visual_anchor;
                return self.build_response(st, true, false, false, true, None, Vec::new());
            }
            "V" => {
                st.reset_pending();
                st.mode = VimMode::VisualLine;
                st.visual_anchor = 0;
                st.cursor = clamp_normal_cursor(&st.text, char_len(&st.text) as i32);
                return self.build_response(st, true, false, false, true, None, Vec::new());
            }
            "i" => {
                st.reset_pending();
                return self.enter_insert_action(st, "enter_insert", count);
            }
            "/" => {
                st.reset_pending();
                return self.enter_insert_action(st, "enter_insert_eol", count);
            }
            "a" => {
                st.reset_pending();
                return self.enter_insert_action(st, "enter_append", count);
            }
            "I" => {
                st.reset_pending();
                return self.enter_insert_action(st, "enter_insert_anchor", count);
            }
            "A" => {
                st.reset_pending();
                return self.enter_insert_action(st, "enter_append_eol", count);
            }
            "s" => {
                st.reset_pending();
                return self.enter_insert_action(st, "sub_char", count);
            }
            "S" => {
                st.reset_pending();
                return self.enter_insert_action(st, "sub_line", count);
            }
            "d" | "c" | "y" => {
                st.op = key.chars().next();
                return self.build_response(st, true, false, false, false, None, Vec::new());
            }
            "D" => {
                st.reset_pending();
                let s = st.cursor.max(0) as usize;
                let n = char_len(&st.text);
                return self.apply_span(st, 'd', s, n);
            }
            "C" => {
                st.reset_pending();
                let s = st.cursor.max(0) as usize;
                let n = char_len(&st.text);
                return self.apply_span(st, 'c', s, n);
            }
            "x" => {
                st.reset_pending();
                let n = char_len(&st.text);
                let s = st.cursor.max(0) as usize;
                if n > 0 && s < n {
                    return self.apply_span(st, 'd', s, (s + count).min(n));
                }
                return self.build_response(st, true, false, false, false, None, Vec::new());
            }
            "X" => {
                st.reset_pending();
                if st.cursor > 0 && !st.text.is_empty() {
                    let e = st.cursor as usize;
                    let s = e.saturating_sub(count);
                    return self.apply_span(st, 'd', s, e);
                }
                return self.build_response(st, true, false, false, false, None, Vec::new());
            }
            "p" | "P" => {
                let reg = st.selected_reg;
                st.selected_reg = '"';
                st.reset_pending();
                let val = self.resolve_register_for_paste(reg, clipboard_text);
                if !val.is_empty() {
                    st.push_undo();
                    let n = char_len(&st.text);
                    let ins_at = if key == "P" || n == 0 {
                        (st.cursor.max(0) as usize).min(n)
                    } else {
                        ((st.cursor + 1).max(0) as usize).min(n)
                    };
                    let repeated = val.repeat(count);
                    let rep_chars = char_len(&repeated);
                    st.text = replace_char_span(&st.text, ins_at, ins_at, &repeated);
                    st.cursor = clamp_normal_cursor(&st.text, (ins_at + rep_chars) as i32 - 1);
                    return self.build_response(st, true, false, true, true, None, Vec::new());
                }
                return self.build_response(st, true, false, false, false, None, Vec::new());
            }
            "u" => {
                st.reset_pending();
                if let Some((prev_t, prev_c)) = st.undo_stack.pop() {
                    st.redo_stack.push((st.text.clone(), st.cursor));
                    st.text = prev_t;
                    st.cursor = clamp_normal_cursor(&st.text, prev_c);
                    return self.build_response(st, true, false, true, true, None, Vec::new());
                }
                return self.build_response(st, true, false, false, false, None, Vec::new());
            }
            "f" | "F" | "t" | "T" => {
                st.pending_find = Some((matches!(key, "f" | "t"), matches!(key, "f" | "F")));
                return self.build_response(st, true, false, false, false, None, Vec::new());
            }
            ";" | "," => {
                if let Some((ch, mut fwd, incl)) = self.last_find {
                    if key == "," {
                        fwd = !fwd;
                    }
                    st.reset_pending();
                    if let Some(target) = find_char(&st.text, st.cursor, ch, fwd, incl, count) {
                        st.cursor = target;
                    }
                    return self.build_response(st, true, false, false, true, None, Vec::new());
                }
            }
            _ => {}
        }

        if let Some((tgt, _)) = Self::motion_target(&st.text, st.cursor, key, count) {
            st.reset_pending();
            st.cursor = clamp_normal_cursor(&st.text, tgt);
            return self.build_response(st, true, false, false, true, None, Vec::new());
        }

        if key.chars().count() == 1 && !key.chars().next().unwrap().is_control() {
            return self.build_response(st, true, false, false, false, None, Vec::new());
        }
        self.build_response(st, false, true, false, false, None, Vec::new())
    }

    fn visual_span(st: &StageState) -> (usize, usize) {
        let n = char_len(&st.text);
        if n == 0 {
            return (0, 0);
        }
        if st.mode == VimMode::VisualLine {
            return (0, n);
        }
        let a = clamp_normal_cursor(&st.text, st.visual_anchor).max(0) as usize;
        let b = clamp_normal_cursor(&st.text, st.cursor).max(0) as usize;
        let (s, e) = if a <= b { (a, b) } else { (b, a) };
        (s, (e + 1).min(n))
    }

    #[allow(clippy::too_many_arguments)]
    fn handle_visual(
        &mut self,
        st: &mut StageState,
        key: &str,
        spec: &str,
        ctrl: bool,
        alt: bool,
        stage_id: &str,
        clipboard_text: Option<&str>,
    ) -> InputActionResponse {
        if let Some(bind) = self.vim_visual_binds.get(spec).cloned() {
            match bind.as_str() {
                "escape_normal" => {
                    st.reset_pending();
                    st.mode = VimMode::Normal;
                    return self.build_response(st, true, false, false, true, None, Vec::new());
                }
                "nop" | "" => {
                    return self.build_response(st, true, false, false, false, None, Vec::new());
                }
                other => {
                    if Self::is_clipboard_action(other) && stage_id != "clipboard" {
                        return self.build_response(st, false, true, false, false, None, Vec::new());
                    }
                    if let Some(a) = Self::named_action_to_json(other, st.is_grid) {
                        st.reset_pending();
                        st.mode = VimMode::Normal;
                        return self.build_response(st, true, false, false, true, None, vec![a]);
                    }
                }
            }
        }
        if alt || ctrl {
            return self.build_response(st, false, true, false, false, None, Vec::new());
        }

        if (key == "v" && st.mode == VimMode::Visual) || (key == "V" && st.mode == VimMode::VisualLine) {
            st.reset_pending();
            st.mode = VimMode::Normal;
            return self.build_response(st, true, false, false, true, None, Vec::new());
        }
        if key == "v" && st.mode == VimMode::VisualLine {
            st.mode = VimMode::Visual;
            return self.build_response(st, true, false, false, true, None, Vec::new());
        }
        if key == "V" && st.mode == VimMode::Visual {
            st.mode = VimMode::VisualLine;
            return self.build_response(st, true, false, false, true, None, Vec::new());
        }
        if key == "o" {
            std::mem::swap(&mut st.visual_anchor, &mut st.cursor);
            return self.build_response(st, true, false, false, true, None, Vec::new());
        }
        if key == "\"" {
            st.pending_reg = true;
            return self.build_response(st, true, false, false, false, None, Vec::new());
        }
        if st.pending_reg {
            st.pending_reg = false;
            if key.chars().count() == 1 {
                st.selected_reg = key.chars().next().unwrap();
            }
            return self.build_response(st, true, false, false, false, None, Vec::new());
        }
        if let Some((fwd, incl)) = st.pending_find {
            st.pending_find = None;
            if key.chars().count() == 1 {
                let target_ch = key.chars().next().unwrap();
                self.last_find = Some((target_ch, fwd, incl));
                let count = st.count_str.parse::<usize>().unwrap_or(1).max(1);
                if let Some(target) = find_char(&st.text, st.cursor, target_ch, fwd, incl, count) {
                    st.cursor = target;
                }
            }
            st.count_str.clear();
            return self.build_response(st, true, false, false, true, None, Vec::new());
        }
        if let Some(inner) = st.pending_text_obj {
            st.pending_text_obj = None;
            st.count_str.clear();
            if let Some(obj_ch) = (key.chars().count() == 1).then(|| key.chars().next().unwrap()) {
                if let Some((s, e)) = text_object_range(&st.text, st.cursor, inner, obj_ch) {
                    if e > s {
                        st.mode = VimMode::Visual;
                        st.visual_anchor = s as i32;
                        st.cursor = (e - 1) as i32;
                    }
                }
            }
            return self.build_response(st, true, false, false, true, None, Vec::new());
        }
        if key == "i" || key == "a" {
            st.pending_text_obj = Some(key == "i");
            return self.build_response(st, true, false, false, false, None, Vec::new());
        }
        if key.chars().count() == 1 {
            let ch = key.chars().next().unwrap();
            if ch.is_ascii_digit() && (ch != '0' || !st.count_str.is_empty()) {
                if st.count_str.len() < 4 {
                    st.count_str.push(ch);
                }
                return self.build_response(st, true, false, false, false, None, Vec::new());
            }
        }

        let count = st.count_str.parse::<usize>().unwrap_or(1).max(1);
        if matches!(key, "f" | "F" | "t" | "T") {
            st.pending_find = Some((matches!(key, "f" | "t"), matches!(key, "f" | "F")));
            return self.build_response(st, true, false, false, false, None, Vec::new());
        }
        if matches!(key, ";" | ",") {
            if let Some((ch, mut fwd, incl)) = self.last_find {
                if key == "," {
                    fwd = !fwd;
                }
                st.reset_pending();
                if let Some(target) = find_char(&st.text, st.cursor, ch, fwd, incl, count) {
                    st.cursor = target;
                }
                return self.build_response(st, true, false, false, true, None, Vec::new());
            }
        }
        if matches!(key, "d" | "x" | "X" | "c" | "s" | "y") {
            let (s, e) = Self::visual_span(st);
            st.reset_pending();
            let op = match key {
                "d" | "x" | "X" => 'd',
                "c" | "s" => 'c',
                _ => 'y',
            };
            st.mode = VimMode::Normal;
            return self.apply_span(st, op, s, e);
        }
        if matches!(key, "p" | "P") {
            let reg = st.selected_reg;
            st.selected_reg = '"';
            st.reset_pending();
            let val = self.resolve_register_for_paste(reg, clipboard_text);
            let (s, e) = Self::visual_span(st);
            st.push_undo();
            let chunk = slice_chars(&st.text, s, e);
            let mut actions = Vec::new();
            self.yank_text(st, &chunk, false, &mut actions);
            let val_chars = char_len(&val);
            st.text = replace_char_span(&st.text, s, e, &val);
            st.mode = VimMode::Normal;
            st.cursor = clamp_normal_cursor(&st.text, (s + val_chars.saturating_sub(1)) as i32);
            return self.build_response(st, true, false, true, true, None, actions);
        }

        if let Some((tgt, _)) = Self::motion_target(&st.text, st.cursor, key, count) {
            st.reset_pending();
            st.cursor = clamp_normal_cursor(&st.text, tgt);
            return self.build_response(st, true, false, false, true, None, Vec::new());
        }

        if key.chars().count() == 1 && !key.chars().next().unwrap().is_control() {
            return self.build_response(st, true, false, false, false, None, Vec::new());
        }
        self.build_response(st, false, true, false, false, None, Vec::new())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_standard_mode_custom_keybinds() {
        let mut cfg = KiteConfig::default();
        cfg.vim.enabled = false;
        cfg.keybinds.standard.insert("ctrl+j".into(), "move_down".into());
        cfg.keybinds.standard.insert("ctrl+k".into(), "nop".into());
        cfg.keybinds.standard.insert("alt+space".into(), "actions_menu".into());

        let mut ctrl = InputController::from_config(&cfg);
        assert!(!ctrl.is_vim_enabled());
        assert!(ctrl.should_fast_passthrough("a", Some('a'), false, false, false));
        assert!(!ctrl.should_fast_passthrough("j", Some('j'), true, false, false));

        let r1 = ctrl.handle_key("j", &["ctrl".into()], "kitty", 5, "root", false, false, None, None, &cfg);
        assert!(r1.handled);
        assert_eq!(r1.mode, "standard");
        assert!(r1.badge.is_none());
        assert_eq!(r1.actions[0]["type"], "move_selection");
        assert_eq!(r1.actions[0]["delta"], 1);

        let r_nop = ctrl.handle_key("k", &["ctrl".into()], "", 0, "root", false, false, None, None, &cfg);
        assert!(r_nop.handled);
        assert!(r_nop.actions.is_empty());

        let r_menu = ctrl.handle_key(" ", &["alt".into()], "", 0, "root", false, false, None, None, &cfg);
        assert!(r_menu.handled);
        assert_eq!(r_menu.actions[0]["type"], "actions_menu");
    }

    #[test]
    fn test_vim_mode_custom_keybinds_and_motions() {
        let mut cfg = KiteConfig::default();
        cfg.vim.enabled = true;
        cfg.vim.start_mode = "normal".into();
        cfg.vim.escape_chord = "jk".into();
        cfg.vim.keybinds.normal.insert("J".into(), "scroll_half_down".into());
        cfg.vim.keybinds.insert.insert("ctrl+j".into(), "move_down".into());

        let mut ctrl = InputController::from_config(&cfg);
        ctrl.notify_stage("root", false, "hello world", Some(0));

        // Motion 'w'
        let rw = ctrl.handle_key("w", &[], "hello world", 0, "root", false, false, None, None, &cfg);
        assert_eq!(rw.cursor, Some(6));

        // Custom Normal 'J' -> scroll_half_down
        let rj = ctrl.handle_key("J", &["shift".into()], "hello world", 6, "root", false, false, None, None, &cfg);
        assert_eq!(rj.actions[0]["type"], "move_page");

        // Operator + text object: 'diw' deletes "world"
        ctrl.handle_key("d", &[], "hello world", 6, "root", false, false, None, None, &cfg);
        ctrl.handle_key("i", &[], "hello world", 6, "root", false, false, None, None, &cfg);
        let r_del = ctrl.handle_key("w", &[], "hello world", 6, "root", false, false, None, None, &cfg);
        assert_eq!(r_del.text.as_deref(), Some("hello "));

        // Undo 'u'
        let r_u = ctrl.handle_key("u", &[], "hello ", 5, "root", false, false, None, None, &cfg);
        assert_eq!(r_u.text.as_deref(), Some("hello world"));

        // Enter Insert ('i'), test custom insert bind ctrl+j and escape_chord 'jk'
        ctrl.handle_key("i", &[], "hello world", 5, "root", false, false, None, None, &cfg);
        let r_ins_down = ctrl.handle_key("j", &["ctrl".into()], "hello world", 5, "root", false, false, None, None, &cfg);
        assert!(r_ins_down.handled);
        assert_eq!(r_ins_down.actions[0]["type"], "move_selection");

        // ':' Ex mode & ':c' completions
        ctrl.handle_key("Escape", &[], "hello world", 5, "root", false, false, None, None, &cfg);
        let rex0 = ctrl.handle_key(":", &["shift".into()], "hello world", 5, "root", false, false, None, None, &cfg);
        assert_eq!(rex0.actions[0]["type"], "ex_start");
        let rex1 = ctrl.handle_key("c", &[], ":", 1, "root", false, false, None, None, &cfg);
        assert_eq!(rex1.actions[0]["type"], "ex_completions");
        assert!(!rex1.actions[0]["items"].as_array().unwrap().is_empty());

        // Clipboard '/' -> focus_filter
        ctrl.handle_key("Escape", &[], ":c", 2, "root", false, false, None, None, &cfg);
        ctrl.notify_stage("clipboard", false, "", Some(0));
        let rf = ctrl.handle_key("/", &[], "", 0, "clipboard", false, true, None, None, &cfg);
        assert_eq!(rf.actions[0]["type"], "focus_filter");

        // dmenu_password always stays non-modal standard mode (even with vim start_mode=normal)
        let rpw_stage = ctrl.notify_stage("dmenu_password", false, "", Some(0));
        assert_eq!(rpw_stage.mode, "standard");
        assert_eq!(rpw_stage.cursor_style, "caret");
        assert!(rpw_stage.badge.is_none());
        assert!(ctrl.should_fast_passthrough("s", Some('s'), false, false, false));
        let rpw_ret = ctrl.handle_key("Return", &[], "secret", 6, "dmenu_password", false, false, None, None, &cfg);
        assert_eq!(rpw_ret.actions[0]["type"], "activate");
    }

    #[test]
    fn test_favorites_and_non_overlapping_keybinds() {
        // Standard mode: Ctrl+D and Ctrl+Shift+D both toggle favorites
        let mut std_cfg = KiteConfig::default();
        std_cfg.vim.enabled = false;
        let mut std_ctrl = InputController::from_config(&std_cfg);
        assert!(!std_ctrl.should_fast_passthrough("d", Some('d'), true, false, false));
        let std_fav = std_ctrl.handle_key("d", &["ctrl".into()], "", 0, "root", false, false, None, None, &std_cfg);
        assert!(std_fav.handled);
        assert_eq!(std_fav.actions[0]["type"], "toggle_favorite");
        let std_fav2 = std_ctrl.handle_key("D", &["ctrl".into(), "shift".into()], "", 0, "root", false, false, None, None, &std_cfg);
        assert!(std_fav2.handled);
        assert_eq!(std_fav2.actions[0]["type"], "toggle_favorite");

        // Vim mode: Normal Ctrl+D scrolls half down without overlapping Ctrl+Shift+D (toggle_favorite)
        let mut vim_cfg = KiteConfig::default();
        vim_cfg.vim.enabled = true;
        vim_cfg.vim.start_mode = "normal".into();
        let mut vim_ctrl = InputController::from_config(&vim_cfg);
        vim_ctrl.notify_stage("root", false, "hello", Some(0));

        let n_scroll = vim_ctrl.handle_key("d", &["ctrl".into()], "hello", 0, "root", false, false, None, None, &vim_cfg);
        assert_eq!(n_scroll.actions[0]["type"], "move_page");
        let n_fav = vim_ctrl.handle_key("D", &["ctrl".into(), "shift".into()], "hello", 0, "root", false, false, None, None, &vim_cfg);
        assert_eq!(n_fav.actions[0]["type"], "toggle_favorite");
        let n_clear = vim_ctrl.handle_key("U", &["ctrl".into(), "shift".into()], "hello", 0, "root", false, false, None, None, &vim_cfg);
        assert_eq!(n_clear.actions[0]["type"], "clear_input");
        let n_flt = vim_ctrl.handle_key("l", &["ctrl".into()], "", 0, "clipboard", false, true, None, None, &vim_cfg);
        assert_eq!(n_flt.actions[0]["type"], "focus_filter");

        // Vim Insert mode: Ctrl+D and Ctrl+Shift+D toggle favorite, Ctrl+L opens filter
        vim_ctrl.handle_key("i", &[], "", 0, "root", false, false, None, None, &vim_cfg);
        let i_fav = vim_ctrl.handle_key("d", &["ctrl".into()], "", 0, "root", false, false, None, None, &vim_cfg);
        assert_eq!(i_fav.actions[0]["type"], "toggle_favorite");
        let i_fav2 = vim_ctrl.handle_key("D", &["ctrl".into(), "shift".into()], "", 0, "root", false, false, None, None, &vim_cfg);
        assert_eq!(i_fav2.actions[0]["type"], "toggle_favorite");
        let i_flt = vim_ctrl.handle_key("l", &["ctrl".into()], "", 0, "clipboard", false, true, None, None, &vim_cfg);
        assert_eq!(i_flt.actions[0]["type"], "focus_filter");

        // Clipboard shortcuts work in clipboard stage (standard & vim) and pass through outside clipboard
        vim_ctrl.notify_stage("clipboard", false, "", Some(0));
        let c_pin = vim_ctrl.handle_key("P", &["ctrl".into(), "shift".into()], "", 0, "clipboard", false, true, None, None, &vim_cfg);
        assert_eq!(c_pin.actions[0]["type"], "clip_pin");
        let c_del = vim_ctrl.handle_key("X", &["ctrl".into(), "shift".into()], "", 0, "clipboard", false, true, None, None, &vim_cfg);
        assert_eq!(c_del.actions[0]["type"], "clip_delete");
        let c_clr = vim_ctrl.handle_key("BackSpace", &["ctrl".into(), "shift".into()], "", 0, "clipboard", false, true, None, None, &vim_cfg);
        assert_eq!(c_clr.actions[0]["type"], "clip_clear_unpinned");
        let c_all = vim_ctrl.handle_key("BackSpace", &["ctrl".into(), "alt".into()], "", 0, "clipboard", false, true, None, None, &vim_cfg);
        assert_eq!(c_all.actions[0]["type"], "clip_clear_all");
        let non_clip = std_ctrl.handle_key("P", &["ctrl".into(), "shift".into()], "", 0, "root", false, false, None, None, &std_cfg);
        assert!(non_clip.passthrough);
    }

    #[test]
    fn test_saved_and_numbered_registers_persistence() {
        let tmp_dir = std::env::temp_dir().join(format!("kite-vim-reg-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp_dir);
        fs::create_dir_all(&tmp_dir).unwrap();
        let reg_path = tmp_dir.join("vim_registers.json");

        let mut cfg = KiteConfig::default();
        cfg.vim.enabled = true;
        cfg.vim.start_mode = "normal".into();
        cfg.vim.clipboard_sync = true;

        let mut ctrl = InputController::from_config_with_registers_path(&cfg, Some(reg_path.clone()));
        ctrl.notify_stage("root", false, "alpha beta", Some(0));

        // 1. Yank "alpha" into saved register 'a' ("ayw), then append " beta" via "Ay$
        ctrl.handle_key("\"", &["shift".into()], "alpha beta", 0, "root", false, false, None, None, &cfg);
        ctrl.handle_key("a", &[], "alpha beta", 0, "root", false, false, None, None, &cfg);
        ctrl.handle_key("y", &[], "alpha beta", 0, "root", false, false, None, None, &cfg);
        let ry = ctrl.handle_key("e", &[], "alpha beta", 0, "root", false, false, None, None, &cfg);
        assert_eq!(ctrl.registers.get(&'a').map(String::as_str), Some("alpha"));
        assert_eq!(ry.actions[0]["type"], "copy_to_clipboard");

        // Move cursor to space at index 5 via 'w' (lands on 'b' at 6), or 'f ' -> index 5
        ctrl.handle_key("f", &[], "alpha beta", 0, "root", false, false, None, None, &cfg);
        ctrl.handle_key(" ", &[], "alpha beta", 0, "root", false, false, None, None, &cfg);
        ctrl.handle_key("\"", &["shift".into()], "alpha beta", 5, "root", false, false, None, None, &cfg);
        ctrl.handle_key("A", &["shift".into()], "alpha beta", 5, "root", false, false, None, None, &cfg);
        ctrl.handle_key("y", &[], "alpha beta", 5, "root", false, false, None, None, &cfg);
        ctrl.handle_key("$", &["shift".into()], "alpha beta", 5, "root", false, false, None, None, &cfg);
        assert_eq!(ctrl.registers.get(&'a').map(String::as_str), Some("alpha beta"));

        // 2. Unnamed yank goes to "0 and "1, and subsequent deletes push "1/"2/"3 WITHOUT clobbering "0 or OS clipboard
        ctrl.notify_stage("root", false, "keep_me drop_one drop_two", Some(0));
        ctrl.handle_key("y", &[], "keep_me drop_one drop_two", 0, "root", false, false, None, None, &cfg);
        let r_yank = ctrl.handle_key("w", &[], "keep_me drop_one drop_two", 0, "root", false, false, None, None, &cfg);
        assert_eq!(ctrl.registers.get(&'0').map(String::as_str), Some("keep_me "));
        assert_eq!(ctrl.registers.get(&'1').map(String::as_str), Some("keep_me "));
        assert_eq!(r_yank.actions[0]["type"], "copy_to_clipboard");

        // Delete "drop_one " -> "1 = "drop_one ", "2 = "keep_me ", "0 still "keep_me ", no copy_to_clipboard
        ctrl.handle_key("w", &[], "keep_me drop_one drop_two", 0, "root", false, false, None, None, &cfg);
        ctrl.handle_key("d", &[], "keep_me drop_one drop_two", 8, "root", false, false, None, None, &cfg);
        let r_del1 = ctrl.handle_key("w", &[], "keep_me drop_one drop_two", 8, "root", false, false, None, None, &cfg);
        assert_eq!(r_del1.text.as_deref(), Some("keep_me drop_two"));
        assert!(r_del1.actions.is_empty());
        assert_eq!(ctrl.registers.get(&'0').map(String::as_str), Some("keep_me "));
        assert_eq!(ctrl.registers.get(&'1').map(String::as_str), Some("drop_one "));
        assert_eq!(ctrl.registers.get(&'2').map(String::as_str), Some("keep_me "));

        // 3. Reload into a brand-new InputController (simulates kite-shell restart)
        let mut reloaded = InputController::from_config_with_registers_path(&cfg, Some(reg_path.clone()));
        reloaded.notify_stage("root", false, "", Some(0));

        // On fresh launch with clipboard_sync, plain 'p' uses external clipboard before stale unnamed
        let r_ext = reloaded.handle_key("p", &[], "", 0, "root", false, false, Some("https://external"), None, &cfg);
        assert_eq!(r_ext.text.as_deref(), Some("https://external"));

        // Persisted "ap and "2p and "0p work across restarts
        reloaded.notify_stage("root", false, "", Some(0));
        reloaded.handle_key("\"", &["shift".into()], "", 0, "root", false, false, None, None, &cfg);
        reloaded.handle_key("a", &[], "", 0, "root", false, false, None, None, &cfg);
        let rp_a = reloaded.handle_key("p", &[], "", 0, "root", false, false, None, None, &cfg);
        assert_eq!(rp_a.text.as_deref(), Some("alpha beta"));

        reloaded.notify_stage("root", false, "", Some(0));
        reloaded.handle_key("\"", &["shift".into()], "", 0, "root", false, false, None, None, &cfg);
        reloaded.handle_key("1", &[], "", 0, "root", false, false, None, None, &cfg);
        let rp_1 = reloaded.handle_key("p", &[], "", 0, "root", false, false, None, None, &cfg);
        assert_eq!(rp_1.text.as_deref(), Some("drop_one "));

        // 4. Insert mode Ctrl+R a inserts saved register 'a' at cursor
        reloaded.notify_stage("root", false, "hi ", Some(0));
        reloaded.handle_key("A", &["shift".into()], "hi ", 0, "root", false, false, None, None, &cfg);
        assert!(!reloaded.should_fast_passthrough("r", Some('r'), true, false, false));
        reloaded.handle_key("r", &["ctrl".into()], "hi ", 3, "root", false, false, None, None, &cfg);
        assert!(!reloaded.should_fast_passthrough("a", Some('a'), false, false, false));
        let r_ins_paste = reloaded.handle_key("a", &[], "hi ", 3, "root", false, false, None, None, &cfg);
        assert_eq!(r_ins_paste.text.as_deref(), Some("hi alpha beta"));
        assert_eq!(r_ins_paste.cursor, Some(13));

        // 5. :reg returns ex_registers with saved & numbered registers; :delreg a clears 'a'
        reloaded.handle_key("Escape", &[], "hi alpha beta", 13, "root", false, false, None, None, &cfg);
        reloaded.handle_key(":", &["shift".into()], "hi alpha beta", 13, "root", false, false, None, None, &cfg);
        for ch in ["r", "e", "g"] {
            reloaded.handle_key(ch, &[], ":", 1, "root", false, false, None, None, &cfg);
        }
        let r_reg = reloaded.handle_key("Return", &[], ":reg", 4, "root", false, false, None, None, &cfg);
        assert_eq!(r_reg.actions[0]["type"], "ex_registers");
        let reg_items = r_reg.actions[0]["items"].as_array().unwrap();
        assert!(reg_items.iter().any(|it| it["register"] == "a" && it["value"] == "alpha beta"));
        assert!(reg_items.iter().any(|it| it["register"] == "1" && it["value"] == "drop_one "));

        reloaded.handle_key(":", &["shift".into()], "hi alpha beta", 13, "root", false, false, None, None, &cfg);
        for ch in ["d", "e", "l", "r", "e", "g", " ", "a"] {
            reloaded.handle_key(ch, &[], ":", 1, "root", false, false, None, None, &cfg);
        }
        let r_delreg = reloaded.handle_key("Return", &[], ":delreg a", 9, "root", false, false, None, None, &cfg);
        assert_eq!(r_delreg.actions[0]["type"], "ex_cancel");

        let reloaded_after_del = InputController::from_config_with_registers_path(&cfg, Some(reg_path));
        assert!(!reloaded_after_del.registers.contains_key(&'a'));

        let _ = fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn test_plugin_keybind_shortcuts_across_modes() {
        let mut cfg = KiteConfig::default();
        cfg.vim.enabled = true;
        cfg.vim.start_mode = "normal".into();

        let mk_shortcut = |id: &str, pfx: &str, sc: &str, sc_cfg: bool| commands::PluginShortcut {
            plugin_id: id.to_string(),
            plugin_name: id.to_string(),
            description: String::new(),
            icon: String::new(),
            glyph: String::new(),
            prefix: pfx.to_string(),
            prefix_from_config: false,
            shortcut: sc.to_string(),
            shortcut_from_config: sc_cfg,
            is_user_dir: false,
        };

        let mut ctrl = InputController::from_config(&cfg);
        ctrl.set_plugin_shortcuts(&[mk_shortcut("wallpapers", "!", "alt+w", false)]);

        // Works in Vim Normal mode
        ctrl.notify_stage("root", false, "", Some(0));
        let r_norm = ctrl.handle_key("w", &["alt".into()], "", 0, "root", false, false, None, None, &cfg);
        assert!(r_norm.handled);
        assert_eq!(r_norm.actions[0]["type"], "push_stage");
        assert_eq!(r_norm.actions[0]["plugin_id"], "wallpapers");

        // Works in Vim Insert mode
        ctrl.handle_key("i", &[], "", 0, "root", false, false, None, None, &cfg);
        assert!(!ctrl.should_fast_passthrough("w", Some('w'), false, true, false));
        let r_ins = ctrl.handle_key("w", &["alt".into()], "", 0, "root", false, false, None, None, &cfg);
        assert!(r_ins.handled);
        assert_eq!(r_ins.actions[0]["type"], "push_stage");
        assert_eq!(r_ins.actions[0]["plugin_id"], "wallpapers");

        // Conflict on same shortcut emits choose_plugin_shortcut chooser; config override resolves directly
        ctrl.set_plugin_shortcuts(&[
            mk_shortcut("alpha", "", "alt+x", false),
            mk_shortcut("beta", "", "alt+x", false),
        ]);
        let r_conflict = ctrl.handle_key("x", &["alt".into()], "", 0, "root", false, false, None, None, &cfg);
        assert_eq!(r_conflict.actions[0]["type"], "choose_plugin_shortcut");
        assert_eq!(r_conflict.actions[0]["candidates"].as_array().unwrap().len(), 2);

        ctrl.set_plugin_shortcuts(&[
            mk_shortcut("alpha", "", "alt+x", false),
            mk_shortcut("beta", "", "alt+x", true),
        ]);
        let r_resolved = ctrl.handle_key("x", &["alt".into()], "", 0, "root", false, false, None, None, &cfg);
        assert_eq!(r_resolved.actions[0]["type"], "push_stage");
        assert_eq!(r_resolved.actions[0]["plugin_id"], "beta");

        // Works in Standard mode
        cfg.vim.enabled = false;
        let mut std_ctrl = InputController::from_config(&cfg);
        std_ctrl.set_plugin_shortcuts(&[mk_shortcut("wallpapers", "!", "alt+w", false)]);
        assert!(!std_ctrl.should_fast_passthrough("w", Some('w'), false, true, false));
        let r_std = std_ctrl.handle_key("w", &["alt".into()], "", 0, "root", false, false, None, None, &cfg);
        assert!(r_std.handled);
        assert_eq!(r_std.actions[0]["type"], "push_stage");
        assert_eq!(r_std.actions[0]["plugin_id"], "wallpapers");
    }
}
