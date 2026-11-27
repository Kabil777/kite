use super::result_row::ResultItem;
use crate::config::KiteConfig;
use gtk4::prelude::*;
use gtk4::{Box, Button, Image, Label, Orientation, Separator};
use std::cell::RefCell;
use std::rc::Rc;

pub struct FooterBar {
    pub container: Box,
    pub primary_label: Label,
    pub details_label: Label,
    pub mode_btn: Button,
    pub mode_badge: Label,
    pub mode_sep: Separator,
    mode_style_cls: RefCell<Option<String>>,
    pub primary_btn: Button,
    pub actions_btn: Button,
}

impl FooterBar {
    pub fn new(cfg: &KiteConfig) -> Self {
        // Python: footerbar.setFixedHeight(46), contentsMargins(16, 0, 14, 0), spacing(8)
        let container = Box::new(Orientation::Horizontal, 8);
        container.add_css_class("footer-bar");
        container.set_size_request(-1, cfg.footer.height);
        container.set_hexpand(true);
        container.set_vexpand(false);
        container.set_valign(gtk4::Align::End);
        container.set_visible(cfg.footer.visible);

        // Brand icon only (24x24, centered)
        let brand_icon = Image::from_file("/home/kabil/.local/share/kite/assets/icons/kite.png");
        brand_icon.add_css_class("brand-logo");
        brand_icon.set_pixel_size(24);
        brand_icon.set_valign(gtk4::Align::Center);
        container.append(&brand_icon);

        // Footer text (ElidedLabel)
        let details_label = Label::new(Some("Ready"));
        details_label.add_css_class("footer-details");
        details_label.set_hexpand(true);
        details_label.set_halign(gtk4::Align::Start);
        details_label.set_valign(gtk4::Align::Center);
        details_label.set_yalign(0.5);
        details_label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        container.append(&details_label);

        // Right buttons — Python: spacing(8) between mode_btn, primary_button, divider, actions_button
        let buttons_box = Box::new(Orientation::Horizontal, 8);
        buttons_box.set_halign(gtk4::Align::End);
        buttons_box.set_valign(gtk4::Align::Center);

        // 1st right option (visible only when an active input plugin publishes a badge)
        let mode_btn = Button::new();
        mode_btn.add_css_class("footer-button");
        mode_btn.add_css_class("footer-mode-button");
        mode_btn.set_focus_on_click(false);
        mode_btn.set_can_focus(false);
        mode_btn.set_valign(gtk4::Align::Center);
        mode_btn.set_visible(false);

        let mode_badge = Label::new(None);
        mode_badge.add_css_class("key-badge");
        mode_badge.add_css_class("footer-mode-badge");
        mode_badge.set_valign(gtk4::Align::Center);
        mode_badge.set_yalign(0.5);
        mode_badge.set_xalign(0.5);
        mode_btn.set_child(Some(&mode_badge));
        buttons_box.append(&mode_btn);

        let mode_sep = Separator::new(Orientation::Vertical);
        mode_sep.add_css_class("footer-divider");
        mode_sep.set_size_request(1, 14);
        mode_sep.set_valign(gtk4::Align::Center);
        mode_sep.set_visible(false);
        buttons_box.append(&mode_sep);

        // Primary button: [Open] [↩]
        // Padding (4,4,4,4) handled by CSS .footer-button; spacing(8) in primary_box
        let primary_btn = Button::new();
        primary_btn.add_css_class("footer-button");
        primary_btn.set_focus_on_click(false);
        primary_btn.set_valign(gtk4::Align::Center);

        let primary_box = Box::new(Orientation::Horizontal, 8);
        primary_box.set_valign(gtk4::Align::Center);

        let primary_label = Label::new(Some("Open"));
        primary_label.add_css_class("footer-btn-primary-label");
        primary_label.set_valign(gtk4::Align::Center);
        primary_label.set_yalign(0.5);

        let enter_badge = Label::new(Some("↩"));
        enter_badge.add_css_class("key-badge");
        enter_badge.set_valign(gtk4::Align::Center);
        enter_badge.set_yalign(0.5);

        primary_box.append(&primary_label);
        primary_box.append(&enter_badge);
        primary_btn.set_child(Some(&primary_box));
        buttons_box.append(&primary_btn);

        // Divider: 1px × 14px, vertically centered
        let sep = Separator::new(Orientation::Vertical);
        sep.add_css_class("footer-divider");
        sep.set_size_request(1, 14);
        sep.set_valign(gtk4::Align::Center);
        buttons_box.append(&sep);

        // Actions button: [Actions] [⌃ K]
        // Python: spacing(8) between label and ShortcutHint; ShortcutHint has spacing(3)
        let actions_btn = Button::new();
        actions_btn.add_css_class("footer-button");
        actions_btn.set_focus_on_click(false);
        actions_btn.set_valign(gtk4::Align::Center);

        let actions_box = Box::new(Orientation::Horizontal, 8);
        actions_box.set_valign(gtk4::Align::Center);

        let actions_label = Label::new(Some("Actions"));
        actions_label.add_css_class("footer-btn-label");
        actions_label.set_valign(gtk4::Align::Center);
        actions_label.set_yalign(0.5);

        let keys_box = Box::new(Orientation::Horizontal, 3);
        keys_box.set_valign(gtk4::Align::Center);

        let ctrl_badge = Label::new(Some("\u{2303}")); // ⌃
        ctrl_badge.add_css_class("key-badge");
        ctrl_badge.set_valign(gtk4::Align::Center);
        ctrl_badge.set_yalign(0.5);

        let k_badge = Label::new(Some("K"));
        k_badge.add_css_class("key-badge");
        k_badge.set_valign(gtk4::Align::Center);
        k_badge.set_yalign(0.5);

        keys_box.append(&ctrl_badge);
        keys_box.append(&k_badge);

        actions_box.append(&actions_label);
        actions_box.append(&keys_box);
        actions_btn.set_child(Some(&actions_box));
        buttons_box.append(&actions_btn);

        container.append(&buttons_box);

        Self {
            container,
            primary_label,
            details_label,
            mode_btn,
            mode_badge,
            mode_sep,
            mode_style_cls: RefCell::new(None),
            primary_btn,
            actions_btn,
        }
    }

    pub fn set_mode_badge(&self, badge: Option<(&str, &str, Option<&str>)>) {
        if let Some(prev) = self.mode_style_cls.borrow_mut().take() {
            self.mode_badge.remove_css_class(&prev);
        }
        if let Some((label, style, tooltip)) = badge.filter(|(l, _, _)| !l.is_empty()) {
            let safe_style: String = style
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
                .collect();
            if !safe_style.is_empty() {
                let cls = format!("mode-{}", safe_style);
                self.mode_badge.add_css_class(&cls);
                *self.mode_style_cls.borrow_mut() = Some(cls);
            }
            let tip = tooltip
                .filter(|t| !t.trim().is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| format!("Input mode: {} (click to toggle)", label));
            self.mode_badge.set_text(label);
            self.mode_btn.set_tooltip_text(Some(&tip));
            self.mode_btn.set_visible(true);
            self.mode_sep.set_visible(true);
        } else {
            self.mode_btn.set_tooltip_text(None);
            self.mode_btn.set_visible(false);
            self.mode_sep.set_visible(false);
        }
    }

    pub fn connect_mode<F: Fn() + 'static>(&self, f: F) {
        let f_rc = Rc::new(f);
        self.mode_btn.connect_clicked(move |_| {
            f_rc();
        });
    }

    pub fn widget(&self) -> &Box {
        &self.container
    }

    pub fn set_primary_label(&self, text: &str) {
        self.primary_label.set_text(text);
    }

    pub fn update_for_item(&self, item_opt: Option<&ResultItem>, count_summary: &str) {
        match item_opt {
            Some(item) => {
                let action_text = match item.action_type.as_str() {
                    "app" => "Open Application",
                    "copy" | "clip" => "Copy",
                    "plugin" | "mode" => "Open Plugin",
                    "focus" => "Focus Window",
                    "web" => "Search Google",
                    "settings" => "Open Settings",
                    "marketplace" => "Open Marketplace",
                    "mp_plugin" => "View Details",
                    _ => "Open",
                };
                self.primary_label.set_text(action_text);

                if !item.subtitle.is_empty() {
                    self.details_label.set_text(&item.subtitle);
                } else {
                    self.details_label.set_text(&item.title);
                }
            }
            None => {
                self.primary_label.set_text("Open");
                self.details_label.set_text(count_summary);
            }
        }
    }

    pub fn connect_primary<F: Fn() + 'static>(&self, f: F) {
        let f_rc = Rc::new(f);
        self.primary_btn.connect_clicked(move |_| {
            f_rc();
        });
    }

    pub fn connect_actions<F: Fn() + 'static>(&self, f: F) {
        let f_rc = Rc::new(f);
        self.actions_btn.connect_clicked(move |_| {
            f_rc();
        });
    }
}
