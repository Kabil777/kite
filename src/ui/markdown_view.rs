use crate::config::KiteConfig;
use crate::ui::detail_panel::parse_hex_rgb;
use gtk4::gdk;
use gtk4::pango::{Style, Underline};
use gtk4::prelude::*;
use gtk4::{PolicyType, ScrolledWindow, TextBuffer, TextIter, TextTag, TextView, WrapMode};

pub struct MarkdownView {
    pub scrolled: ScrolledWindow,
    pub text_view: TextView,
    pub buffer: TextBuffer,
}

fn rgba_from_hex(hex: &str, alpha: f32, fallback: (f32, f32, f32)) -> gdk::RGBA {
    if let Some((r, g, b)) = parse_hex_rgb(hex) {
        gdk::RGBA::new(r as f32, g as f32, b as f32, alpha)
    } else {
        gdk::RGBA::new(fallback.0, fallback.1, fallback.2, alpha)
    }
}

fn is_horizontal_rule(trimmed: &str) -> bool {
    if trimmed.len() < 3 {
        return false;
    }
    let ch = trimmed.chars().next().unwrap_or(' ');
    matches!(ch, '-' | '*' | '_')
        && trimmed.chars().all(|c| c == ch || c.is_whitespace())
        && trimmed.chars().filter(|&c| c == ch).count() >= 3
}

fn is_table_line(trimmed: &str) -> bool {
    trimmed.starts_with('|') && trimmed[1..].contains('|')
}

fn is_table_separator(trimmed: &str) -> bool {
    is_table_line(trimmed)
        && trimmed.contains('-')
        && trimmed
            .chars()
            .all(|c| matches!(c, '|' | '-' | ':' | ' ' | '\t'))
}

fn parse_table_cells(trimmed: &str) -> Vec<String> {
    let inner = trimmed.trim_matches('|');
    inner.split('|').map(|c| c.trim().to_string()).collect()
}

fn parse_ordered_list(line: &str) -> Option<(&str, &str)> {
    let trimmed = line.trim_start();
    let dot_idx = trimmed.find(". ")?;
    if dot_idx == 0 || !trimmed[..dot_idx].chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    Some((&trimmed[..dot_idx], trimmed[dot_idx + 2..].trim_start()))
}

/// Plain-text character width approximation after stripping inline markdown delimiters.
fn visible_markdown_len(text: &str) -> usize {
    let mut len = 0usize;
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if text[i..].starts_with("**") {
            if let Some(end) = text[i + 2..].find("**") {
                len += text[i + 2..i + 2 + end].chars().count();
                i += 4 + end;
                continue;
            }
        } else if bytes[i] == b'`' {
            if let Some(end) = text[i + 1..].find('`') {
                len += text[i + 1..i + 1 + end].chars().count() + 2;
                i += 2 + end;
                continue;
            }
        } else if bytes[i] == b'[' {
            if let Some(close_b) = text[i + 1..].find(']') {
                let after_b = i + 1 + close_b + 1;
                if text[after_b..].starts_with('(') {
                    if let Some(close_p) = text[after_b + 1..].find(')') {
                        len += text[i + 1..i + 1 + close_b].chars().count();
                        i = after_b + 1 + close_p + 1;
                        continue;
                    }
                }
            }
        }
        let ch = text[i..].chars().next().unwrap();
        len += 1;
        i += ch.len_utf8();
    }
    len
}

impl MarkdownView {
    pub fn new() -> Self {
        let buffer = TextBuffer::new(None);
        let tag_table = buffer.tag_table();

        let add_tag = |name: &str, init: &dyn Fn(&TextTag)| {
            let tag = TextTag::new(Some(name));
            init(&tag);
            tag_table.add(&tag);
        };

        add_tag("h1", &|t| {
            t.set_weight(700);
            t.set_scale(1.45);
            t.set_pixels_above_lines(4);
            t.set_pixels_below_lines(4);
        });
        add_tag("h2", &|t| {
            t.set_weight(700);
            t.set_scale(1.25);
            t.set_pixels_above_lines(10);
            t.set_pixels_below_lines(4);
        });
        add_tag("h3", &|t| {
            t.set_weight(700);
            t.set_scale(1.1);
            t.set_pixels_above_lines(8);
            t.set_pixels_below_lines(2);
        });
        add_tag("h4", &|t| {
            t.set_weight(700);
            t.set_scale(1.02);
            t.set_pixels_above_lines(6);
            t.set_pixels_below_lines(2);
        });
        add_tag("bold", &|t| {
            t.set_weight(700);
        });
        add_tag("italic", &|t| {
            t.set_style(Style::Italic);
        });
        add_tag("code_lang", &|t| {
            t.set_family(Some("JetBrainsMono Nerd Font"));
            t.set_scale(0.82);
            t.set_weight(600);
            t.set_left_margin(16);
            t.set_right_margin(16);
            t.set_pixels_above_lines(6);
            t.set_pixels_below_lines(2);
        });
        add_tag("code_block", &|t| {
            t.set_family(Some("JetBrainsMono Nerd Font"));
            t.set_scale(0.92);
            t.set_left_margin(18);
            t.set_right_margin(18);
            t.set_pixels_above_lines(3);
            t.set_pixels_below_lines(3);
        });
        add_tag("inline_code", &|t| {
            t.set_family(Some("JetBrainsMono Nerd Font"));
            t.set_scale(0.92);
        });
        add_tag("quote", &|t| {
            t.set_style(Style::Italic);
            t.set_left_margin(14);
            t.set_pixels_above_lines(2);
            t.set_pixels_below_lines(2);
        });
        add_tag("link", &|t| {
            t.set_underline(Underline::Single);
        });
        add_tag("hr", &|t| {
            t.set_pixels_above_lines(6);
            t.set_pixels_below_lines(6);
        });
        add_tag("table_header", &|t| {
            t.set_family(Some("JetBrainsMono Nerd Font"));
            t.set_weight(700);
            t.set_scale(0.9);
            t.set_left_margin(8);
            t.set_right_margin(8);
            t.set_pixels_above_lines(4);
            t.set_pixels_below_lines(4);
        });
        add_tag("table_row", &|t| {
            t.set_family(Some("JetBrainsMono Nerd Font"));
            t.set_scale(0.9);
            t.set_left_margin(8);
            t.set_right_margin(8);
            t.set_pixels_above_lines(2);
            t.set_pixels_below_lines(2);
        });

        let text_view = TextView::with_buffer(&buffer);
        text_view.add_css_class("markdown-view");
        text_view.set_editable(false);
        text_view.set_cursor_visible(false);
        text_view.set_can_focus(true);
        text_view.set_wrap_mode(WrapMode::WordChar);
        text_view.set_left_margin(20);
        text_view.set_right_margin(20);
        text_view.set_top_margin(16);
        text_view.set_bottom_margin(18);

        let scrolled = ScrolledWindow::new();
        scrolled.add_css_class("markdown-scroll");
        scrolled.set_policy(PolicyType::Never, PolicyType::Automatic);
        scrolled.set_hexpand(true);
        scrolled.set_vexpand(true);
        scrolled.set_child(Some(&text_view));

        let view = Self {
            scrolled,
            text_view,
            buffer,
        };
        view.apply_theme(&KiteConfig::default());
        view
    }

    pub fn widget(&self) -> &ScrolledWindow {
        &self.scrolled
    }

    pub fn apply_theme(&self, cfg: &KiteConfig) {
        let c = &cfg.colors;
        let text_col = rgba_from_hex(&c.text, 1.0, (0.95, 0.95, 0.96));
        let muted_col = rgba_from_hex(&c.muted, 0.9, (0.63, 0.64, 0.69));
        let accent_col = rgba_from_hex(&c.accent, 1.0, (0.56, 0.73, 1.0));
        let code_block_bg = rgba_from_hex(&c.search, 0.95, (0.16, 0.17, 0.19));
        let inline_code_bg = rgba_from_hex(&c.selected, 0.92, (0.22, 0.23, 0.25));
        let table_header_bg = rgba_from_hex(&c.search, 0.65, (0.16, 0.17, 0.19));

        let tt = self.buffer.tag_table();
        for name in ["h1", "h2", "h3", "h4", "bold", "table_header"] {
            if let Some(tag) = tt.lookup(name) {
                tag.set_foreground_rgba(Some(&text_col));
            }
        }
        for name in ["quote", "hr", "code_lang"] {
            if let Some(tag) = tt.lookup(name) {
                tag.set_foreground_rgba(Some(&muted_col));
            }
        }
        if let Some(tag) = tt.lookup("link") {
            tag.set_foreground_rgba(Some(&accent_col));
        }
        if let Some(tag) = tt.lookup("code_block") {
            tag.set_foreground_rgba(Some(&text_col));
            tag.set_paragraph_background_rgba(Some(&code_block_bg));
        }
        if let Some(tag) = tt.lookup("code_lang") {
            tag.set_paragraph_background_rgba(Some(&code_block_bg));
        }
        if let Some(tag) = tt.lookup("inline_code") {
            tag.set_foreground_rgba(Some(&accent_col));
            tag.set_background_rgba(Some(&inline_code_bg));
        }
        if let Some(tag) = tt.lookup("table_header") {
            tag.set_paragraph_background_rgba(Some(&table_header_bg));
        }
    }

    pub fn scroll_by(&self, delta_px: f64) {
        let adj = self.scrolled.vadjustment();
        let max_val = (adj.upper() - adj.page_size()).max(adj.lower());
        let next = (adj.value() + delta_px).clamp(adj.lower(), max_val);
        adj.set_value(next);
    }

    pub fn scroll_pages(&self, pages: f64) {
        let adj = self.scrolled.vadjustment();
        self.scroll_by(adj.page_size() * pages);
    }

    pub fn scroll_to_top(&self) {
        let adj = self.scrolled.vadjustment();
        adj.set_value(adj.lower());
    }

    pub fn scroll_to_bottom(&self) {
        let adj = self.scrolled.vadjustment();
        let max_val = (adj.upper() - adj.page_size()).max(adj.lower());
        adj.set_value(max_val);
    }

    pub fn clear(&self) {
        self.buffer.set_text("");
    }

    pub fn set_markdown(&self, text: &str) {
        self.clear();
        let mut iter = self.buffer.end_iter();
        let lines: Vec<&str> = text.lines().collect();
        let mut idx = 0usize;

        while idx < lines.len() {
            let line = lines[idx];
            let trimmed = line.trim();

            // Fenced code block: ```[lang] ... ```
            if let Some(lang_raw) = trimmed.strip_prefix("```") {
                let lang = lang_raw.trim();
                let mut block_lines: Vec<&str> = Vec::new();
                idx += 1;
                while idx < lines.len() {
                    if lines[idx].trim().starts_with("```") {
                        idx += 1;
                        break;
                    }
                    block_lines.push(lines[idx]);
                    idx += 1;
                }
                while block_lines.first().is_some_and(|l| l.trim().is_empty()) {
                    block_lines.remove(0);
                }
                while block_lines.last().is_some_and(|l| l.trim().is_empty()) {
                    block_lines.pop();
                }

                if !lang.is_empty() {
                    self.insert_tagged(&mut iter, lang, "code_lang");
                    self.insert_tagged(&mut iter, "\n", "code_lang");
                }
                if block_lines.is_empty() {
                    self.insert_tagged(&mut iter, " \n", "code_block");
                } else {
                    for code_line in block_lines {
                        // Non-empty line text keeps paragraph_background uniform across lines
                        let out = if code_line.is_empty() { " " } else { code_line };
                        self.insert_tagged(&mut iter, out, "code_block");
                        self.insert_tagged(&mut iter, "\n", "code_block");
                    }
                }
                self.buffer.insert(&mut iter, "\n");
                continue;
            }

            // Pipe-delimited Markdown table
            if is_table_line(trimmed) {
                let mut raw_rows: Vec<(bool, Vec<String>)> = Vec::new();
                while idx < lines.len() {
                    let t = lines[idx].trim();
                    if !is_table_line(t) {
                        break;
                    }
                    raw_rows.push((is_table_separator(t), parse_table_cells(t)));
                    idx += 1;
                }
                self.render_table(&mut iter, &raw_rows);
                self.buffer.insert(&mut iter, "\n");
                continue;
            }

            if let Some(h1_text) = line.strip_prefix("# ") {
                self.insert_tagged_inline(&mut iter, h1_text, "h1", "\n\n");
            } else if let Some(h2_text) = line.strip_prefix("## ") {
                self.insert_tagged_inline(&mut iter, h2_text, "h2", "\n\n");
            } else if let Some(h3_text) = line.strip_prefix("### ") {
                self.insert_tagged_inline(&mut iter, h3_text, "h3", "\n\n");
            } else if let Some(h4_text) = line.strip_prefix("#### ") {
                self.insert_tagged_inline(&mut iter, h4_text, "h4", "\n\n");
            } else if is_horizontal_rule(trimmed) {
                self.insert_tagged(&mut iter, "────────────────────────────────────────\n", "hr");
            } else if let Some(quote_text) = line.strip_prefix("> ") {
                let start_offset = iter.offset();
                self.buffer.insert(&mut iter, "│ ");
                self.insert_formatted_text(&mut iter, quote_text);
                self.buffer.insert(&mut iter, "\n\n");
                let start_iter = self.buffer.iter_at_offset(start_offset);
                self.buffer.apply_tag_by_name("quote", &start_iter, &iter);
            } else if let Some(list_item) =
                trimmed.strip_prefix("- ").or_else(|| trimmed.strip_prefix("* "))
            {
                let indent = line.len().saturating_sub(trimmed.len()) / 2;
                let prefix = format!("{}  • ", "  ".repeat(indent));
                self.buffer.insert(&mut iter, &prefix);
                self.insert_formatted_text(&mut iter, list_item);
                self.buffer.insert(&mut iter, "\n");
            } else if let Some((num, list_item)) = parse_ordered_list(line) {
                self.buffer.insert(&mut iter, &format!("  {}. ", num));
                self.insert_formatted_text(&mut iter, list_item);
                self.buffer.insert(&mut iter, "\n");
            } else if trimmed.is_empty() {
                self.buffer.insert(&mut iter, "\n");
            } else {
                self.insert_formatted_text(&mut iter, line);
                self.buffer.insert(&mut iter, "\n");
            }

            idx += 1;
        }
    }

    fn insert_tagged(&self, iter: &mut TextIter, text: &str, tag: &str) {
        let start_offset = iter.offset();
        self.buffer.insert(iter, text);
        let start_iter = self.buffer.iter_at_offset(start_offset);
        self.buffer.apply_tag_by_name(tag, &start_iter, iter);
    }

    fn insert_tagged_inline(&self, iter: &mut TextIter, text: &str, tag: &str, suffix: &str) {
        let start_offset = iter.offset();
        self.insert_formatted_text(iter, text);
        self.buffer.insert(iter, suffix);
        let start_iter = self.buffer.iter_at_offset(start_offset);
        self.buffer.apply_tag_by_name(tag, &start_iter, iter);
    }

    fn render_table(&self, iter: &mut TextIter, raw_rows: &[(bool, Vec<String>)]) {
        let has_header = raw_rows.get(1).is_some_and(|(is_sep, _)| *is_sep);
        let data_rows: Vec<&Vec<String>> = raw_rows
            .iter()
            .filter(|(is_sep, _)| !*is_sep)
            .map(|(_, cells)| cells)
            .collect();
        if data_rows.is_empty() {
            return;
        }

        let col_count = data_rows.iter().map(|r| r.len()).max().unwrap_or(0);
        let mut widths = vec![0usize; col_count];
        for row in &data_rows {
            for (c_idx, cell) in row.iter().enumerate() {
                widths[c_idx] = widths[c_idx].max(visible_markdown_len(cell));
            }
        }

        for (r_idx, row) in data_rows.iter().enumerate() {
            let row_tag = if has_header && r_idx == 0 {
                "table_header"
            } else {
                "table_row"
            };
            let start_offset = iter.offset();
            for c_idx in 0..col_count {
                if c_idx > 0 {
                    self.buffer.insert(iter, "  │  ");
                }
                let cell = row.get(c_idx).map(String::as_str).unwrap_or("");
                self.insert_formatted_text(iter, cell);
                let pad = widths[c_idx].saturating_sub(visible_markdown_len(cell));
                if pad > 0 {
                    self.buffer.insert(iter, &" ".repeat(pad));
                }
            }
            self.buffer.insert(iter, "\n");
            let start_iter = self.buffer.iter_at_offset(start_offset);
            self.buffer.apply_tag_by_name(row_tag, &start_iter, iter);
        }
    }

    fn insert_formatted_text(&self, iter: &mut TextIter, text: &str) {
        // Parse inline markdown: **bold**, *italic*, `code`, [label](url)
        let mut rest = text;
        let mut plain_buf = String::new();

        let flush_plain = |buf: &mut String, iter: &mut TextIter| {
            if !buf.is_empty() {
                self.buffer.insert(iter, buf);
                buf.clear();
            }
        };

        while !rest.is_empty() {
            if let Some(after_open) = rest.strip_prefix("**") {
                if let Some(end) = after_open.find("**") {
                    flush_plain(&mut plain_buf, iter);
                    let bold_content = &after_open[..end];
                    self.insert_tagged(iter, bold_content, "bold");
                    rest = &after_open[end + 2..];
                    continue;
                }
            } else if let Some(after_open) = rest.strip_prefix('*') {
                if !after_open.starts_with('*') {
                    if let Some(end) = after_open.find('*') {
                        if !after_open[..end].is_empty() {
                            flush_plain(&mut plain_buf, iter);
                            self.insert_tagged(iter, &after_open[..end], "italic");
                            rest = &after_open[end + 1..];
                            continue;
                        }
                    }
                }
            } else if let Some(after_open) = rest.strip_prefix('`') {
                if let Some(end) = after_open.find('`') {
                    flush_plain(&mut plain_buf, iter);
                    let code_content = &after_open[..end];
                    // Non-breaking thin spaces give inline code pills clear visual padding
                    let pill = format!("\u{00a0}{}\u{00a0}", code_content);
                    self.insert_tagged(iter, &pill, "inline_code");
                    rest = &after_open[end + 1..];
                    continue;
                }
            } else if let Some(after_open) = rest.strip_prefix('[') {
                if let Some(close_b) = after_open.find(']') {
                    let after_b = &after_open[close_b + 1..];
                    if let Some(after_paren) = after_b.strip_prefix('(') {
                        if let Some(close_p) = after_paren.find(')') {
                            flush_plain(&mut plain_buf, iter);
                            self.insert_tagged(iter, &after_open[..close_b], "link");
                            rest = &after_paren[close_p + 1..];
                            continue;
                        }
                    }
                }
            }

            let ch = rest.chars().next().unwrap();
            plain_buf.push(ch);
            rest = &rest[ch.len_utf8()..];
        }

        flush_plain(&mut plain_buf, iter);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_markdown_helpers() {
        assert!(is_table_line("| Control | Meaning |"));
        assert!(is_table_separator("| --- | --- |"));
        assert!(!is_table_separator("| Fit | Crop/fill |"));
        assert_eq!(
            parse_table_cells("| `Ctrl+K` | Actions menu |"),
            vec!["`Ctrl+K`", "Actions menu"]
        );
        assert_eq!(parse_ordered_list("1. First step"), Some(("1", "First step")));
        assert_eq!(parse_ordered_list("12. Twelfth"), Some(("12", "Twelfth")));
        assert_eq!(parse_ordered_list("Not a list."), None);
        assert!(is_horizontal_rule("---"));
        assert!(!is_horizontal_rule("--"));
        assert_eq!(visible_markdown_len("**Ctrl+K** & `ls`"), 13);
    }
}
