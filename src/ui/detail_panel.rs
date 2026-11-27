use crate::backend::ClipPreview;
use gtk4::gdk;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Box, ContentFit, DrawingArea, Label, Orientation, Picture, PolicyType, ScrolledWindow, Stack,
    TextBuffer, TextView, WrapMode,
};
use std::cell::RefCell;
use std::rc::Rc;

pub struct DetailPanel {
    pub container: Box,
    pub stack: Stack,
    pub msg_label: Label,
    pub picture: Picture,
    pub text_scroll: ScrolledWindow,
    pub text_view: TextView,
    pub text_buffer: TextBuffer,
    pub color_box: Box,
    pub color_swatch: DrawingArea,
    pub color_hex_label: Label,
    pub color_rgb: Rc<RefCell<(f64, f64, f64)>>,
    pub info_box: Box,
    pub type_value: Label,
    pub size_value: Label,
    pub dim_row: Box,
    pub dim_value: Label,
}

impl DetailPanel {
    pub fn new() -> Self {
        let container = Box::new(Orientation::Vertical, 0);
        container.add_css_class("detail-panel");
        container.set_hexpand(true);
        container.set_vexpand(true);
        container.set_visible(false);

        // Top preview stack (3/4 height)
        let stack = Stack::new();
        stack.set_hexpand(true);
        stack.set_vexpand(true);

        // Page 1: Message ("Select clipboard item" / "Loading preview…")
        let msg_box = Box::new(Orientation::Vertical, 0);
        msg_box.add_css_class("clip-preview-area");
        let msg_label = Label::new(Some("Select clipboard item"));
        msg_label.add_css_class("clip-preview-msg");
        msg_label.set_halign(gtk4::Align::Center);
        msg_label.set_valign(gtk4::Align::Center);
        msg_label.set_vexpand(true);
        msg_label.set_wrap(true);
        msg_box.append(&msg_label);
        stack.add_named(&msg_box, Some("msg"));

        // Page 2: Image preview
        let pic_box = Box::new(Orientation::Vertical, 0);
        pic_box.add_css_class("clip-preview-area");
        let picture = Picture::new();
        picture.add_css_class("detail-picture");
        picture.set_content_fit(ContentFit::Contain);
        picture.set_can_shrink(true);
        picture.set_hexpand(true);
        picture.set_vexpand(true);
        pic_box.append(&picture);
        stack.add_named(&pic_box, Some("image"));

        // Page 3: Text preview
        let text_scroll = ScrolledWindow::new();
        text_scroll.add_css_class("clip-text-scroll");
        text_scroll.set_policy(PolicyType::Automatic, PolicyType::Automatic);
        text_scroll.set_can_focus(false);
        text_scroll.set_hexpand(true);
        text_scroll.set_vexpand(true);

        let text_buffer = TextBuffer::new(None);
        let text_view = TextView::with_buffer(&text_buffer);
        text_view.add_css_class("clip-text");
        text_view.set_editable(false);
        text_view.set_cursor_visible(false);
        text_view.set_can_focus(false);
        text_view.set_wrap_mode(WrapMode::WordChar);
        text_view.set_left_margin(14);
        text_view.set_right_margin(14);
        text_view.set_top_margin(14);
        text_view.set_bottom_margin(14);
        text_scroll.set_child(Some(&text_view));
        stack.add_named(&text_scroll, Some("text"));

        // Page 4: Color swatch preview
        let color_rgb = Rc::new(RefCell::new((0.5, 0.5, 0.5)));
        let color_box = Box::new(Orientation::Vertical, 14);
        color_box.set_valign(gtk4::Align::Center);
        color_box.set_halign(gtk4::Align::Center);
        let color_swatch = DrawingArea::new();
        color_swatch.set_content_width(120);
        color_swatch.set_content_height(120);
        color_swatch.set_halign(gtk4::Align::Center);
        let rgb_draw = Rc::clone(&color_rgb);
        color_swatch.set_draw_func(move |_, cr, w, h| {
            let (r, g, b) = *rgb_draw.borrow();
            let radius = (w.min(h) as f64) / 2.0 - 2.0;
            cr.arc(w as f64 / 2.0, h as f64 / 2.0, radius, 0.0, std::f64::consts::TAU);
            cr.set_source_rgb(r, g, b);
            let _ = cr.fill_preserve();
            cr.set_source_rgb((r * 0.7).max(0.0), (g * 0.7).max(0.0), (b * 0.7).max(0.0));
            cr.set_line_width(1.5);
            let _ = cr.stroke();
        });
        let color_hex_label = Label::new(None);
        color_hex_label.add_css_class("clip-color-hex");
        color_hex_label.set_halign(gtk4::Align::Center);
        color_box.append(&color_swatch);
        color_box.append(&color_hex_label);
        stack.add_named(&color_box, Some("color"));

        container.append(&stack);

        // Bottom metadata ("Information")
        let info_box = Box::new(Orientation::Vertical, 6);
        info_box.add_css_class("clip-information");
        info_box.set_visible(false);

        let info_title = Label::new(Some("Information"));
        info_title.add_css_class("clip-type-header");
        info_title.set_halign(gtk4::Align::Start);
        info_box.append(&info_title);

        let (type_row, type_value) = make_meta_row("Content Type");
        let (size_row, size_value) = make_meta_row("Size");
        let (dim_row, dim_value) = make_meta_row("Dimensions");
        info_box.append(&type_row);
        info_box.append(&size_row);
        info_box.append(&dim_row);

        container.append(&info_box);

        Self {
            container,
            stack,
            msg_label,
            picture,
            text_scroll,
            text_view,
            text_buffer,
            color_box,
            color_swatch,
            color_hex_label,
            color_rgb,
            info_box,
            type_value,
            size_value,
            dim_row,
            dim_value,
        }
    }

    pub fn widget(&self) -> &Box {
        &self.container
    }

    pub fn show_clip_message(&self, msg: &str) {
        self.msg_label.set_text(msg);
        self.stack.set_visible_child_name("msg");
        self.info_box.set_visible(false);
        self.container.set_visible(true);
    }

    pub fn show_clip_preview(&self, preview: &ClipPreview) {
        self.type_value.set_text(&preview.content_type);
        self.size_value.set_text(&format_bytes(preview.size));
        if let Some(dim) = &preview.dimensions {
            self.dim_value.set_text(dim);
            self.dim_row.set_visible(true);
        } else {
            self.dim_row.set_visible(false);
        }
        self.info_box.set_visible(true);

        if preview.content_type == "Image" {
            if let Some(png_bytes) = &preview.image_png {
                let gbytes = glib::Bytes::from_owned(png_bytes.clone());
                if let Ok(tex) = gdk::Texture::from_bytes(&gbytes) {
                    self.picture.set_paintable(Some(&tex));
                    self.stack.set_visible_child_name("image");
                    self.container.set_visible(true);
                    return;
                }
            }
            self.msg_label.set_text("Image preview unavailable");
            self.stack.set_visible_child_name("msg");
        } else if preview.content_type == "Color" {
            if let Some(rgb) = parse_hex_rgb(preview.preview_text.trim()) {
                *self.color_rgb.borrow_mut() = rgb;
                self.color_swatch.queue_draw();
                self.color_hex_label.set_text(preview.preview_text.trim());
                self.stack.set_visible_child_name("color");
                self.container.set_visible(true);
                return;
            }
            self.text_buffer.set_text(&preview.preview_text);
            self.stack.set_visible_child_name("text");
        } else {
            let txt = if preview.preview_text.is_empty() {
                "Empty clipboard entry"
            } else {
                preview.preview_text.as_str()
            };
            self.text_buffer.set_text(txt);
            self.stack.set_visible_child_name("text");
        }
        self.container.set_visible(true);
    }

    pub fn hide(&self) {
        self.container.set_visible(false);
    }
}

fn make_meta_row(key: &str) -> (Box, Label) {
    let row = Box::new(Orientation::Horizontal, 12);
    row.add_css_class("clip-meta-row");
    row.set_size_request(-1, 28);

    let k = Label::new(Some(key));
    k.add_css_class("clip-meta-key");
    k.set_halign(gtk4::Align::Start);
    k.set_valign(gtk4::Align::Center);
    k.set_hexpand(true);

    let v = Label::new(None);
    v.add_css_class("clip-meta-val");
    v.set_halign(gtk4::Align::End);
    v.set_valign(gtk4::Align::Center);
    v.set_ellipsize(gtk4::pango::EllipsizeMode::End);

    row.append(&k);
    row.append(&v);
    (row, v)
}

fn format_bytes(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    format!("{} bytes", out.chars().rev().collect::<String>())
}

pub fn parse_hex_rgb(raw: &str) -> Option<(f64, f64, f64)> {
    let h = raw.trim().strip_prefix('#')?;
    match h.len() {
        3 => {
            let r = u8::from_str_radix(&h[0..1], 16).ok()? * 17;
            let g = u8::from_str_radix(&h[1..2], 16).ok()? * 17;
            let b = u8::from_str_radix(&h[2..3], 16).ok()? * 17;
            Some((r as f64 / 255.0, g as f64 / 255.0, b as f64 / 255.0))
        }
        6 | 8 => {
            let r = u8::from_str_radix(&h[0..2], 16).ok()?;
            let g = u8::from_str_radix(&h[2..4], 16).ok()?;
            let b = u8::from_str_radix(&h[4..6], 16).ok()?;
            Some((r as f64 / 255.0, g as f64 / 255.0, b as f64 / 255.0))
        }
        _ => None,
    }
}
