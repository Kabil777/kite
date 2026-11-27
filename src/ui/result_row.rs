use crate::config::KiteConfig;
pub use crate::model::ResultItem;
use gtk4::prelude::*;
use gtk4::{Box, Image, Label, ListBoxRow, Orientation, Overlay};

pub struct ResultRowWidget {
    pub row: ListBoxRow,
    pub item: ResultItem,
}

impl ResultRowWidget {
    pub fn new(item: ResultItem, cfg: &KiteConfig) -> Self {
        let row = ListBoxRow::new();

        // ── SECTION HEADER ────────────────────────────────────────────────────
        // Python: QSize(0, 32), drawText(rect.adjusted(12, 0, -12, -6), AlignBottom)
        if item.is_header {
            row.set_activatable(false);
            row.set_selectable(false);
            row.add_css_class("section-header-row");
            row.set_size_request(-1, 32);

            let container = Box::new(Orientation::Horizontal, 0);
            container.set_hexpand(true);
            container.set_vexpand(true);
            container.set_valign(gtk4::Align::Fill);

            let label = Label::new(Some(&item.title));
            label.add_css_class("section-header-label");
            label.set_halign(gtk4::Align::Start);
            label.set_valign(gtk4::Align::End);
            container.append(&label);

            row.set_child(Some(&container));
            return Self { row, item };
        }

        // ── CALCULATOR CARD (id == "math" or "plugin:calculator:math") ─────────
        // Python ResultDelegate: 118px two-column card [Question] (→) [Answer / ≈ approx]
        if item.id == "math" || item.id == "plugin:calculator:math" {
            row.add_css_class("math-card-row");
            row.set_size_request(-1, 118.max(cfg.results.row_height));

            let overlay = Overlay::new();
            overlay.set_hexpand(true);
            overlay.set_vexpand(true);

            let cols = Box::new(Orientation::Horizontal, 0);
            cols.set_homogeneous(true);
            cols.set_hexpand(true);
            cols.set_vexpand(true);

            let (expr_text, approx) = if !item.expression.is_empty() {
                let ap = item
                    .subtitle
                    .strip_suffix(&item.expression)
                    .unwrap_or("")
                    .strip_suffix(" · ")
                    .unwrap_or("")
                    .trim();
                (item.expression.as_str(), ap)
            } else if let Some((ap, ex)) = item.subtitle.rsplit_once(" · ") {
                (ex.trim(), ap.trim())
            } else {
                (item.subtitle.as_str(), "")
            };
            let right_caption = if !approx.is_empty() {
                format!("≈ {}", approx)
            } else {
                "Answer".to_string()
            };

            // Left column: Question
            let left_col = Box::new(Orientation::Vertical, 8);
            left_col.set_valign(gtk4::Align::Center);
            left_col.set_halign(gtk4::Align::Fill);
            left_col.set_margin_start(16);
            left_col.set_margin_end(24);

            let expr_label = Label::new(Some(expr_text));
            expr_label.add_css_class("math-expr");
            expr_label.set_halign(gtk4::Align::Center);
            expr_label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            left_col.append(&expr_label);

            let q_pill = Label::new(Some("Question"));
            q_pill.add_css_class("math-pill");
            q_pill.set_halign(gtk4::Align::Center);
            left_col.append(&q_pill);
            cols.append(&left_col);

            // Right column: Answer
            let right_col = Box::new(Orientation::Vertical, 8);
            right_col.set_valign(gtk4::Align::Center);
            right_col.set_halign(gtk4::Align::Fill);
            right_col.set_margin_start(24);
            right_col.set_margin_end(16);

            let ans_label = Label::new(Some(&item.title));
            ans_label.add_css_class("math-ans");
            ans_label.set_halign(gtk4::Align::Center);
            ans_label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            right_col.append(&ans_label);

            let a_pill = Label::new(Some(&right_caption));
            a_pill.add_css_class("math-pill");
            a_pill.set_halign(gtk4::Align::Center);
            a_pill.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            right_col.append(&a_pill);
            cols.append(&right_col);

            overlay.set_child(Some(&cols));

            // Center arrow pill
            let arrow = Label::new(Some("→"));
            arrow.add_css_class("math-arrow");
            arrow.set_size_request(28, 28);
            arrow.set_halign(gtk4::Align::Center);
            arrow.set_valign(gtk4::Align::Center);
            arrow.set_xalign(0.5);
            arrow.set_yalign(0.5);
            arrow.set_can_target(false);
            overlay.add_overlay(&arrow);

            row.set_child(Some(&overlay));
            return Self { row, item };
        }

        // ── CLIPBOARD COMPACT ROW (action_type == "clip") ─────────────────────
        // Python ResultDelegate: 56px tall, 20x20 icon/color swatch + single-line title
        if item.action_type == "clip" {
            row.add_css_class("result-row");
            row.set_size_request(-1, 56);

            let container = Box::new(Orientation::Horizontal, 10);
            container.set_hexpand(true);
            container.set_vexpand(true);
            container.set_valign(gtk4::Align::Fill);

            let icon_box = Box::new(Orientation::Horizontal, 0);
            icon_box.set_size_request(20, 20);
            icon_box.set_valign(gtk4::Align::Center);
            icon_box.set_halign(gtk4::Align::Start);
            icon_box.set_hexpand(false);

            if item.subtitle == "Color" {
                if let Some((r, g, b)) = crate::ui::detail_panel::parse_hex_rgb(&item.title) {
                    let swatch = gtk4::DrawingArea::new();
                    swatch.set_content_width(18);
                    swatch.set_content_height(18);
                    swatch.set_valign(gtk4::Align::Center);
                    swatch.set_halign(gtk4::Align::Center);
                    swatch.set_draw_func(move |_, cr, w, h| {
                        let rad = (w.min(h) as f64) / 2.0 - 1.0;
                        cr.arc(w as f64 / 2.0, h as f64 / 2.0, rad, 0.0, std::f64::consts::TAU);
                        cr.set_source_rgb(r, g, b);
                        let _ = cr.fill_preserve();
                        cr.set_source_rgb((r * 0.7).max(0.0), (g * 0.7).max(0.0), (b * 0.7).max(0.0));
                        cr.set_line_width(1.0);
                        let _ = cr.stroke();
                    });
                    icon_box.append(&swatch);
                }
            } else if !item.glyph.is_empty() {
                let g = Label::new(Some(&item.glyph));
                g.add_css_class("result-glyph");
                g.set_size_request(20, 20);
                g.set_halign(gtk4::Align::Center);
                g.set_valign(gtk4::Align::Center);
                g.set_xalign(0.5);
                g.set_yalign(0.5);
                icon_box.append(&g);
            } else {
                let img = Image::from_icon_name(if item.icon.is_empty() {
                    "text-x-generic"
                } else {
                    &item.icon
                });
                img.set_pixel_size(18);
                img.set_halign(gtk4::Align::Center);
                img.set_valign(gtk4::Align::Center);
                icon_box.append(&img);
            }
            container.append(&icon_box);

            let title_label = Label::new(Some(&item.title));
            title_label.add_css_class("result-title");
            title_label.set_hexpand(true);
            title_label.set_halign(gtk4::Align::Start);
            title_label.set_valign(gtk4::Align::Center);
            title_label.set_yalign(0.5);
            title_label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            container.append(&title_label);

            row.set_child(Some(&container));
            return Self { row, item };
        }

        // ── STANDARD RESULT ROW ───────────────────────────────────────────────
        row.add_css_class("result-row");
        row.set_size_request(-1, cfg.results.row_height);

        let container = Box::new(Orientation::Horizontal, 0);
        container.set_hexpand(true);
        container.set_vexpand(true);
        container.set_valign(gtk4::Align::Fill);

        // ── ICON (left) ───────────────────────────────────────────────────────
        let icon_box = Box::new(Orientation::Horizontal, 0);
        icon_box.set_size_request(cfg.icons.size, cfg.icons.size);
        icon_box.set_valign(gtk4::Align::Center);
        icon_box.set_halign(gtk4::Align::Start);
        icon_box.set_hexpand(false);
        icon_box.set_margin_end(10);

        if (item.id.starts_with("emoji:") || item.id.starts_with("plugin:emoji:"))
            && !item.action_value.is_empty()
        {
            let emoji_label = Label::new(Some(&item.action_value));
            emoji_label.add_css_class("result-emoji");
            emoji_label.set_size_request(cfg.icons.size, cfg.icons.size);
            emoji_label.set_halign(gtk4::Align::Center);
            emoji_label.set_valign(gtk4::Align::Center);
            emoji_label.set_xalign(0.5);
            emoji_label.set_yalign(0.5);
            icon_box.append(&emoji_label);
        } else if !item.glyph.is_empty() {
            let glyph_label = Label::new(Some(&item.glyph));
            glyph_label.add_css_class("result-glyph");
            glyph_label.set_size_request(cfg.icons.size, cfg.icons.size);
            glyph_label.set_halign(gtk4::Align::Center);
            glyph_label.set_valign(gtk4::Align::Center);
            glyph_label.set_xalign(0.5);
            glyph_label.set_yalign(0.5);
            icon_box.append(&glyph_label);
        } else {
            let icon_widget = if item.icon.starts_with('/') {
                Image::from_file(&item.icon)
            } else if item.icon.is_empty() {
                Image::from_icon_name(if item.type_label == "Window" {
                    "preferences-system-windows"
                } else {
                    "application-x-executable"
                })
            } else {
                let resolved_name = gtk4::gdk::Display::default()
                    .filter(|d| !gtk4::IconTheme::for_display(d).has_icon(&item.icon))
                    .map(|_| {
                        if item.type_label == "Window" {
                            "preferences-system-windows"
                        } else {
                            "application-x-executable"
                        }
                    })
                    .unwrap_or(item.icon.as_str());
                Image::from_icon_name(resolved_name)
            };
            icon_widget.add_css_class("result-icon");
            icon_widget.set_pixel_size(cfg.icons.size);
            icon_widget.set_halign(gtk4::Align::Center);
            icon_widget.set_valign(gtk4::Align::Center);
            icon_box.append(&icon_widget);
        }
        container.append(&icon_box);

        // ── TEXT CONTENT (center, expands) ────────────────────────────────────
        let is_stacked = cfg.results.layout.eq_ignore_ascii_case("stacked");
        let content_box = Box::new(
            if is_stacked {
                Orientation::Vertical
            } else {
                Orientation::Horizontal
            },
            if is_stacked { 2 } else { 0 },
        );
        content_box.set_hexpand(true);
        content_box.set_valign(gtk4::Align::Center);
        content_box.set_halign(gtk4::Align::Fill);

        let title_label = Label::new(Some(&item.title));
        title_label.add_css_class("result-title");
        title_label.set_halign(gtk4::Align::Start);
        title_label.set_valign(gtk4::Align::Center);
        title_label.set_yalign(0.5);
        title_label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        title_label.set_hexpand(false);
        content_box.append(&title_label);

        let show_subtitle = is_stacked && !item.subtitle.is_empty();
        if show_subtitle {
            let subtitle_label = Label::new(Some(&item.subtitle));
            subtitle_label.add_css_class(if is_stacked {
                "result-subtitle-stacked"
            } else {
                "result-subtitle"
            });
            subtitle_label.set_halign(gtk4::Align::Start);
            subtitle_label.set_valign(gtk4::Align::Center);
            subtitle_label.set_yalign(0.5);
            subtitle_label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            content_box.append(&subtitle_label);
        } else {
            title_label.set_hexpand(true);
        }

        container.append(&content_box);

        // ── RIGHT SIDE: favorite star + type label ────────────────────────────
        let right_box = Box::new(Orientation::Horizontal, 10);
        right_box.set_halign(gtk4::Align::End);
        right_box.set_valign(gtk4::Align::Center);
        right_box.set_margin_start(10);

        if item.is_favorite {
            let star = Label::new(Some("\u{f005}"));
            star.add_css_class("favorite-icon");
            star.set_valign(gtk4::Align::Center);
            star.set_yalign(0.5);
            right_box.append(&star);
        }

        if !item.type_label.is_empty() {
            let badge = Label::new(Some(&item.type_label));
            badge.add_css_class("type-label");
            badge.set_halign(gtk4::Align::End);
            badge.set_valign(gtk4::Align::Center);
            badge.set_yalign(0.5);
            badge.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            badge.set_max_width_chars(20);
            right_box.append(&badge);
        }

        container.append(&right_box);
        row.set_child(Some(&container));

        Self { row, item }
    }

    pub fn widget(&self) -> &ListBoxRow {
        &self.row
    }
}
