use crate::catalog::{missing_cli_for_requires, MarketplacePluginInfo, PluginConfigField};
use crate::ui::detail_panel::parse_hex_rgb;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Box, Button, CheckButton, DrawingArea, DropDown, Entry, Label, Orientation, PolicyType,
    ScrolledWindow, Separator, StringList, Switch,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

type ToggleEnabledCb = Rc<RefCell<Option<Rc<dyn Fn(String, bool)>>>>;
type IdCb = Rc<RefCell<Option<Rc<dyn Fn(String)>>>>;
type VoidCb = Rc<RefCell<Option<Rc<dyn Fn()>>>>;
type SaveConfigCb = Rc<RefCell<Option<Rc<dyn Fn(String, serde_json::Value, serde_json::Value)>>>>;
type FieldReader = Rc<dyn Fn() -> Option<serde_json::Value>>;

pub struct MarketplacePanel {
    pub body: Box,
    pub current: Rc<RefCell<Option<MarketplacePluginInfo>>>,
    pub show_advanced: Rc<Cell<bool>>,
    on_toggle_enabled: ToggleEnabledCb,
    on_install: IdCb,
    on_update: IdCb,
    on_uninstall: IdCb,
    on_refresh_catalogs: VoidCb,
    on_save_config: SaveConfigCb,
    on_reset_config: IdCb,
    on_return_focus: VoidCb,
}

impl MarketplacePanel {
    pub fn new() -> Self {
        let body = Box::new(Orientation::Vertical, 0);
        body.add_css_class("marketplace-panel");
        body.set_hexpand(true);
        body.set_vexpand(true);

        Self {
            body,
            current: Rc::new(RefCell::new(None)),
            show_advanced: Rc::new(Cell::new(false)),
            on_toggle_enabled: Rc::new(RefCell::new(None)),
            on_install: Rc::new(RefCell::new(None)),
            on_update: Rc::new(RefCell::new(None)),
            on_uninstall: Rc::new(RefCell::new(None)),
            on_refresh_catalogs: Rc::new(RefCell::new(None)),
            on_save_config: Rc::new(RefCell::new(None)),
            on_reset_config: Rc::new(RefCell::new(None)),
            on_return_focus: Rc::new(RefCell::new(None)),
        }
    }

    pub fn widget(&self) -> &Box {
        &self.body
    }

    fn clone_handle(&self) -> Self {
        Self {
            body: self.body.clone(),
            current: Rc::clone(&self.current),
            show_advanced: Rc::clone(&self.show_advanced),
            on_toggle_enabled: Rc::clone(&self.on_toggle_enabled),
            on_install: Rc::clone(&self.on_install),
            on_update: Rc::clone(&self.on_update),
            on_uninstall: Rc::clone(&self.on_uninstall),
            on_refresh_catalogs: Rc::clone(&self.on_refresh_catalogs),
            on_save_config: Rc::clone(&self.on_save_config),
            on_reset_config: Rc::clone(&self.on_reset_config),
            on_return_focus: Rc::clone(&self.on_return_focus),
        }
    }

    pub fn connect_toggle_enabled<F: Fn(String, bool) + 'static>(&self, f: F) {
        *self.on_toggle_enabled.borrow_mut() = Some(Rc::new(f));
    }
    pub fn connect_install<F: Fn(String) + 'static>(&self, f: F) {
        *self.on_install.borrow_mut() = Some(Rc::new(f));
    }
    pub fn connect_update<F: Fn(String) + 'static>(&self, f: F) {
        *self.on_update.borrow_mut() = Some(Rc::new(f));
    }
    pub fn connect_uninstall<F: Fn(String) + 'static>(&self, f: F) {
        *self.on_uninstall.borrow_mut() = Some(Rc::new(f));
    }
    pub fn connect_refresh_catalogs<F: Fn() + 'static>(&self, f: F) {
        *self.on_refresh_catalogs.borrow_mut() = Some(Rc::new(f));
    }
    pub fn connect_save_config<F: Fn(String, serde_json::Value, serde_json::Value) + 'static>(
        &self,
        f: F,
    ) {
        *self.on_save_config.borrow_mut() = Some(Rc::new(f));
    }
    pub fn connect_reset_config<F: Fn(String) + 'static>(&self, f: F) {
        *self.on_reset_config.borrow_mut() = Some(Rc::new(f));
    }
    pub fn connect_return_focus<F: Fn() + 'static>(&self, f: F) {
        *self.on_return_focus.borrow_mut() = Some(Rc::new(f));
    }

    fn clear_body(&self) {
        while let Some(child) = self.body.first_child() {
            self.body.remove(&child);
        }
    }

    pub fn show_empty(&self, msg: &str) {
        self.clear_body();
        *self.current.borrow_mut() = None;
        let lbl = Label::new(Some(msg));
        lbl.add_css_class("empty-state");
        lbl.set_halign(gtk4::Align::Center);
        lbl.set_valign(gtk4::Align::Center);
        lbl.set_vexpand(true);
        self.body.append(&lbl);
    }

    pub fn show_plugin(&self, info: &MarketplacePluginInfo) {
        self.clear_body();
        *self.current.borrow_mut() = Some(info.clone());

        let glyph_str = if info.glyph.is_empty() {
            "\u{f1e6}"
        } else {
            info.glyph.as_str()
        };

        // ── HERO BANNER (full width, separated below by hairline divider) ─────
        let hero = Box::new(Orientation::Horizontal, 16);
        hero.add_css_class("mp-detail-hero");
        hero.set_hexpand(true);
        hero.set_valign(gtk4::Align::Center);

        let icon_lbl = Label::new(Some(glyph_str));
        icon_lbl.add_css_class("mp-detail-icon");
        icon_lbl.set_size_request(56, 56);
        icon_lbl.set_xalign(0.5);
        icon_lbl.set_yalign(0.5);
        icon_lbl.set_valign(gtk4::Align::Center);
        hero.append(&icon_lbl);

        let title_col = Box::new(Orientation::Vertical, 6);
        title_col.set_hexpand(true);
        title_col.set_valign(gtk4::Align::Center);

        let title_lbl = Label::new(Some(&info.name));
        title_lbl.add_css_class("mp-detail-title");
        title_lbl.set_halign(gtk4::Align::Start);
        title_lbl.set_valign(gtk4::Align::Center);
        title_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        title_col.append(&title_lbl);
        hero.append(&title_col);

        // Hero right-side status pill + quick actions
        let hero_actions = Box::new(Orientation::Horizontal, 10);
        hero_actions.set_valign(gtk4::Align::Center);

        if info.installed {
            let status_lbl = if info.enabled {
                let l = Label::new(Some("\u{f058}  Installed"));
                l.add_css_class("mp-store-badge-installed");
                l
            } else {
                let l = Label::new(Some("\u{f05e}  Disabled"));
                l.add_css_class("mp-store-badge-disabled");
                l
            };
            hero_actions.append(&status_lbl);

            let sw = Switch::new();
            sw.set_active(info.enabled);
            sw.set_valign(gtk4::Align::Center);
            sw.set_tooltip_text(Some("Enable or disable plugin"));
            sw.set_focus_on_click(false);
            {
                let pid = info.id.clone();
                let cb = Rc::clone(&self.on_toggle_enabled);
                sw.connect_state_set(move |_, active| {
                    let pid_c = pid.clone();
                    let cb_c = Rc::clone(&cb);
                    glib::idle_add_local_once(move || {
                        if let Some(f) = cb_c.borrow().as_ref() {
                            f(pid_c, active);
                        }
                    });
                    glib::Propagation::Proceed
                });
            }
            hero_actions.append(&sw);

            if let Some(ref new_ver) = info.update_available {
                let upd_btn = Button::with_label(&format!("Update v{}", new_ver));
                upd_btn.add_css_class("mp-btn-primary");
                upd_btn.set_focus_on_click(false);
                let pid = info.id.clone();
                let cb = Rc::clone(&self.on_update);
                upd_btn.connect_clicked(move |_| {
                    if let Some(f) = cb.borrow().as_ref() {
                        f(pid.clone());
                    }
                });
                hero_actions.append(&upd_btn);
            }

            if !info.is_symlink {
                let un_btn = Button::with_label("Uninstall");
                un_btn.add_css_class("mp-btn-danger");
                un_btn.set_focus_on_click(false);
                let pid = info.id.clone();
                let cb = Rc::clone(&self.on_uninstall);
                un_btn.connect_clicked(move |_| {
                    if let Some(f) = cb.borrow().as_ref() {
                        f(pid.clone());
                    }
                });
                hero_actions.append(&un_btn);
            }
        } else if let Some(ref target) = info.catalog_target {
            let inst_btn = Button::with_label("Install Plugin");
            inst_btn.add_css_class("mp-btn-primary");
            inst_btn.set_focus_on_click(false);
            let tgt = target.clone();
            let cb = Rc::clone(&self.on_install);
            inst_btn.connect_clicked(move |_| {
                if let Some(f) = cb.borrow().as_ref() {
                    f(tgt.clone());
                }
            });
            hero_actions.append(&inst_btn);
        }

        hero.append(&hero_actions);
        self.body.append(&hero);

        // Full-width horizontal divider matching screenshot
        let hsep = Separator::new(Orientation::Horizontal);
        hsep.add_css_class("mp-sep");
        self.body.append(&hsep);

        // ── TWO-COLUMN CONTENT AREA ───────────────────────────────────────────
        let columns = Box::new(Orientation::Horizontal, 0);
        columns.set_hexpand(true);
        columns.set_vexpand(true);

        // Left Column (Description, Commands, Behavior & Overrides)
        let left_scroll = ScrolledWindow::new();
        left_scroll.add_css_class("detail-scroll");
        left_scroll.set_policy(PolicyType::Never, PolicyType::Automatic);
        left_scroll.set_hexpand(true);
        left_scroll.set_vexpand(true);
        left_scroll.set_can_focus(false);

        let left_box = Box::new(Orientation::Vertical, 0);
        left_box.set_margin_top(18);
        left_box.set_margin_bottom(22);
        left_box.set_margin_start(24);
        left_box.set_margin_end(24);
        left_box.set_valign(gtk4::Align::Start);

        // Description
        let desc_section = Box::new(Orientation::Vertical, 6);
        desc_section.set_margin_bottom(16);
        let desc_heading = Label::new(Some("Description"));
        desc_heading.add_css_class("mp-col-heading");
        desc_heading.set_halign(gtk4::Align::Start);
        desc_section.append(&desc_heading);

        let desc_text = if info.description.is_empty() {
            "No description provided."
        } else {
            info.description.as_str()
        };
        let desc_lbl = Label::new(Some(desc_text));
        desc_lbl.add_css_class("mp-detail-desc");
        desc_lbl.set_halign(gtk4::Align::Start);
        desc_lbl.set_xalign(0.0);
        desc_lbl.set_wrap(true);
        desc_section.append(&desc_lbl);
        left_box.append(&desc_section);

        let desc_sep = Separator::new(Orientation::Horizontal);
        desc_sep.add_css_class("mp-sep");
        left_box.append(&desc_sep);

        // Commands section (flat unboxed rows matching Raycast extension view)
        let cmd_section = Box::new(Orientation::Vertical, 8);
        cmd_section.set_margin_top(16);
        cmd_section.set_margin_bottom(14);
        let cmd_heading = Label::new(Some("Commands"));
        cmd_heading.add_css_class("mp-col-heading");
        cmd_heading.set_halign(gtk4::Align::Start);
        cmd_section.append(&cmd_heading);

        let cmd_row = Box::new(Orientation::Horizontal, 12);
        cmd_row.add_css_class("mp-cmd-row");
        cmd_row.set_valign(gtk4::Align::Center);

        let cmd_icon = Label::new(Some(glyph_str));
        cmd_icon.add_css_class("mp-cmd-icon");
        cmd_icon.set_size_request(24, 24);
        cmd_icon.set_xalign(0.5);
        cmd_icon.set_yalign(0.5);
        cmd_icon.set_valign(gtk4::Align::Center);
        cmd_row.append(&cmd_icon);

        let cmd_title = Label::new(Some(&format!("Search {}", info.name)));
        cmd_title.add_css_class("mp-field-label");
        cmd_title.set_hexpand(true);
        cmd_title.set_halign(gtk4::Align::Start);
        cmd_title.set_valign(gtk4::Align::Center);
        cmd_row.append(&cmd_title);
        cmd_section.append(&cmd_row);
        left_box.append(&cmd_section);

        // Configuration & Overrides form (when installed)
        if info.installed {
            let form_sep = Separator::new(Orientation::Horizontal);
            form_sep.add_css_class("mp-sep");
            left_box.append(&form_sep);

            if info.fields.is_empty() {
                let note = Label::new(Some("This plugin has no configurable options."));
                note.add_css_class("mp-help");
                note.set_halign(gtk4::Align::Start);
                note.set_margin_top(14);
                left_box.append(&note);
            } else {
                let form_header = Box::new(Orientation::Horizontal, 8);
                form_header.set_margin_top(16);
                form_header.set_margin_bottom(6);
                form_header.set_valign(gtk4::Align::Center);

                let form_title = Label::new(Some("Preferences"));
                form_title.add_css_class("mp-col-heading");
                form_title.set_halign(gtk4::Align::Start);
                form_header.append(&form_title);

                let form_cap = Label::new(Some("· config.yaml"));
                form_cap.add_css_class("mp-caption");
                form_cap.set_hexpand(true);
                form_cap.set_halign(gtk4::Align::Start);
                form_header.append(&form_cap);

                let has_adv = info.fields.iter().any(|f| f.advanced);
                if has_adv {
                    let adv_chk = CheckButton::with_label("Show advanced");
                    adv_chk.add_css_class("mp-adv-toggle");
                    adv_chk.set_active(self.show_advanced.get());
                    adv_chk.set_focus_on_click(false);
                    let adv_flag = Rc::clone(&self.show_advanced);
                    let cloned_info = info.clone();
                    let handle = self.clone_handle();
                    adv_chk.connect_toggled(move |chk| {
                        adv_flag.set(chk.is_active());
                        handle.show_plugin(&cloned_info);
                    });
                    form_header.append(&adv_chk);
                }
                left_box.append(&form_header);

                let readers: Rc<RefCell<Vec<(String, FieldReader)>>> =
                    Rc::new(RefCell::new(Vec::new()));
                let show_adv = self.show_advanced.get();
                let mut last_group: Option<String> = None;
                let mut first_in_group = true;

                for field in &info.fields {
                    if field.advanced && !show_adv {
                        continue;
                    }
                    if field.group != last_group {
                        last_group = field.group.clone();
                        first_in_group = true;
                        if let Some(ref gname) = last_group {
                            let g_lbl = Label::new(Some(gname));
                            g_lbl.add_css_class("mp-group-title");
                            g_lbl.set_halign(gtk4::Align::Start);
                            left_box.append(&g_lbl);
                        }
                    }

                    if !first_in_group {
                        let rsep = Separator::new(Orientation::Horizontal);
                        rsep.add_css_class("mp-row-sep");
                        left_box.append(&rsep);
                    }
                    first_in_group = false;

                    let cur_val = info
                        .merged_config
                        .get(&field.key)
                        .cloned()
                        .unwrap_or_else(|| field.default.clone());
                    let def_val = info
                        .default_config
                        .get(&field.key)
                        .cloned()
                        .unwrap_or_else(|| field.default.clone());
                    let is_overridden = info.merged_config.get(&field.key).is_some()
                        && info.merged_config.get(&field.key)
                            != info.default_config.get(&field.key);

                    let (row_widget, reader) = build_field_row(
                        field,
                        &cur_val,
                        &def_val,
                        is_overridden,
                        &self.on_return_focus,
                    );
                    readers.borrow_mut().push((field.key.clone(), reader));
                    left_box.append(&row_widget);
                }

                let btn_sep = Separator::new(Orientation::Horizontal);
                btn_sep.add_css_class("mp-sep");
                btn_sep.set_margin_top(12);
                left_box.append(&btn_sep);

                let footer_btns = Box::new(Orientation::Horizontal, 10);
                footer_btns.set_margin_top(14);

                let save_btn = Button::with_label("Save Changes");
                save_btn.add_css_class("mp-btn-primary");
                save_btn.set_focus_on_click(false);
                {
                    let pid = info.id.clone();
                    let base_merged = info.merged_config.clone();
                    let def_cfg = info.default_config.clone();
                    let readers_c = Rc::clone(&readers);
                    let cb = Rc::clone(&self.on_save_config);
                    save_btn.connect_clicked(move |_| {
                        let mut next_map =
                            base_merged.as_object().cloned().unwrap_or_default();
                        for (key, reader) in readers_c.borrow().iter() {
                            if let Some(v) = reader() {
                                next_map.insert(key.clone(), v);
                            }
                        }
                        if let Some(f) = cb.borrow().as_ref() {
                            f(
                                pid.clone(),
                                serde_json::Value::Object(next_map),
                                def_cfg.clone(),
                            );
                        }
                    });
                }
                footer_btns.append(&save_btn);

                if info.has_overrides {
                    let reset_btn = Button::with_label("Reset to Defaults");
                    reset_btn.add_css_class("mp-btn-subtle");
                    reset_btn.set_focus_on_click(false);
                    let pid = info.id.clone();
                    let cb = Rc::clone(&self.on_reset_config);
                    reset_btn.connect_clicked(move |_| {
                        if let Some(f) = cb.borrow().as_ref() {
                            f(pid.clone());
                        }
                    });
                    footer_btns.append(&reset_btn);
                }

                left_box.append(&footer_btns);
            }
        } else {
            let note_sep = Separator::new(Orientation::Horizontal);
            note_sep.add_css_class("mp-sep");
            left_box.append(&note_sep);

            let note = Label::new(Some(
                "Install this plugin to customize its preferences in config.yaml.",
            ));
            note.add_css_class("mp-help");
            note.set_halign(gtk4::Align::Start);
            note.set_margin_top(14);
            note.set_wrap(true);
            left_box.append(&note);
        }

        left_scroll.set_child(Some(&left_box));
        columns.append(&left_scroll);

        // Vertical hairline divider
        let vsep = Separator::new(Orientation::Vertical);
        vsep.add_css_class("mp-vsep");
        columns.append(&vsep);

        // Right Sidebar (Metadata: Version, Contributors, Source, Requirements, Overrides)
        let right_scroll = ScrolledWindow::new();
        right_scroll.add_css_class("detail-scroll");
        right_scroll.add_css_class("mp-sidebar-scroll");
        right_scroll.set_policy(PolicyType::Never, PolicyType::Automatic);
        right_scroll.set_size_request(256, -1);
        right_scroll.set_vexpand(true);
        right_scroll.set_can_focus(false);

        let right_box = Box::new(Orientation::Vertical, 16);
        right_box.set_margin_top(20);
        right_box.set_margin_bottom(20);
        right_box.set_margin_start(20);
        right_box.set_margin_end(20);
        right_box.set_valign(gtk4::Align::Start);

        let add_meta_block = |parent: &Box, title: &str, value: &str| {
            let blk = Box::new(Orientation::Vertical, 4);
            let h = Label::new(Some(title));
            h.add_css_class("mp-col-heading");
            h.set_halign(gtk4::Align::Start);
            let v = Label::new(Some(value));
            v.add_css_class("mp-meta-val");
            v.set_halign(gtk4::Align::Start);
            v.set_xalign(0.0);
            v.set_wrap(true);
            blk.append(&h);
            blk.append(&v);
            parent.append(&blk);
        };

        let status_summary = if info.installed {
            if info.enabled {
                "Enabled"
            } else {
                "Disabled"
            }
        } else {
            "Not installed"
        };
        add_meta_block(&right_box, "Status", status_summary);

        let ver_val = if info.version.is_empty() {
            "Local".to_string()
        } else {
            format!("v{}", info.version)
        };
        add_meta_block(&right_box, "Version", &ver_val);

        if !info.author.is_empty() {
            let contrib_blk = Box::new(Orientation::Vertical, 6);
            let h = Label::new(Some("Contributors"));
            h.add_css_class("mp-col-heading");
            h.set_halign(gtk4::Align::Start);
            contrib_blk.append(&h);

            let row = Box::new(Orientation::Horizontal, 8);
            row.set_valign(gtk4::Align::Center);
            let av = Label::new(Some("\u{f007}"));
            av.add_css_class("mp-glyph-muted");
            av.set_size_request(18, 18);
            av.set_xalign(0.5);
            av.set_yalign(0.5);
            let name = Label::new(Some(&info.author));
            name.add_css_class("mp-meta-val");
            row.append(&av);
            row.append(&name);
            contrib_blk.append(&row);
            right_box.append(&contrib_blk);
        }

        let src_label = if info.is_symlink {
            format!("{} (linked locally)", info.source_name)
        } else if !info.source_name.is_empty() {
            info.source_name.clone()
        } else {
            "Local plugins directory".to_string()
        };
        add_meta_block(&right_box, "Source Code", &src_label);

        if !info.requires.is_empty() {
            let missing = missing_cli_for_requires(&info.requires);
            let req_blk = Box::new(Orientation::Vertical, 5);
            let h = Label::new(Some("Requirements"));
            h.add_css_class("mp-col-heading");
            h.set_halign(gtk4::Align::Start);
            req_blk.append(&h);

            let parts: Vec<String> = info
                .requires
                .iter()
                .map(|r| {
                    if missing.iter().any(|m| m == r) {
                        format!("{} (missing)", r)
                    } else {
                        r.clone()
                    }
                })
                .collect();
            let v = Label::new(Some(&parts.join(", ")));
            v.add_css_class(if missing.is_empty() {
                "mp-meta-val"
            } else {
                "mp-req-missing"
            });
            v.set_halign(gtk4::Align::Start);
            v.set_xalign(0.0);
            v.set_wrap(true);
            req_blk.append(&v);

            if !missing.is_empty() {
                let hint = Label::new(Some(&format!(
                    "Install in terminal:\nkite plugin deps {} --install",
                    info.id
                )));
                hint.add_css_class("mp-help");
                hint.set_halign(gtk4::Align::Start);
                hint.set_xalign(0.0);
                hint.set_wrap(true);
                req_blk.append(&hint);
            }
            right_box.append(&req_blk);
        }

        let refresh_btn = Button::with_label("Refresh Catalogs");
        refresh_btn.add_css_class("mp-btn-subtle");
        refresh_btn.set_halign(gtk4::Align::Start);
        refresh_btn.set_margin_top(4);
        refresh_btn.set_focus_on_click(false);
        {
            let cb = Rc::clone(&self.on_refresh_catalogs);
            refresh_btn.connect_clicked(move |_| {
                if let Some(f) = cb.borrow().as_ref() {
                    f();
                }
            });
        }
        right_box.append(&refresh_btn);

        right_scroll.set_child(Some(&right_box));
        columns.append(&right_scroll);

        self.body.append(&columns);
    }
}

fn attach_escape_to_search(widget: &impl IsA<gtk4::Widget>, on_ret: &VoidCb) {
    let ctrl = gtk4::EventControllerKey::new();
    let cb = Rc::clone(on_ret);
    ctrl.connect_key_pressed(move |_, key, _, _| {
        if key == gtk4::gdk::Key::Escape {
            if let Some(f) = cb.borrow().as_ref() {
                f();
            }
            return gtk4::glib::Propagation::Stop;
        }
        gtk4::glib::Propagation::Proceed
    });
    widget.add_controller(ctrl);
}

fn parse_directory_list(val: &serde_json::Value) -> Vec<String> {
    if let Some(arr) = val.as_array() {
        return arr
            .iter()
            .filter_map(|v| v.as_str().map(|s| s.to_string()))
            .collect();
    }
    if let Some(s) = val.as_str() {
        if let Ok(parsed) = serde_json::from_str::<Vec<String>>(s) {
            return parsed;
        }
        if !s.trim().is_empty() {
            return vec![s.trim().to_string()];
        }
    }
    Vec::new()
}

fn value_to_display_string(val: &serde_json::Value) -> String {
    match val {
        serde_json::Value::Null => String::new(),
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Number(n) => n.to_string(),
        serde_json::Value::Bool(b) => b.to_string(),
        other => other.to_string(),
    }
}

fn build_field_row(
    field: &PluginConfigField,
    cur_val: &serde_json::Value,
    def_val: &serde_json::Value,
    is_overridden: bool,
    on_ret: &VoidCb,
) -> (Box, FieldReader) {
    let row = Box::new(Orientation::Vertical, 8);
    row.add_css_class("mp-field-row");

    let top = Box::new(Orientation::Horizontal, 16);
    top.set_valign(gtk4::Align::Center);

    let text_col = Box::new(Orientation::Vertical, 2);
    text_col.set_hexpand(true);
    text_col.set_valign(gtk4::Align::Center);

    let lbl_box = Box::new(Orientation::Horizontal, 8);
    lbl_box.set_valign(gtk4::Align::Center);
    let label = Label::new(Some(&field.label));
    label.add_css_class("mp-field-label");
    label.set_halign(gtk4::Align::Start);
    label.set_xalign(0.0);
    label.set_wrap(true);
    lbl_box.append(&label);

    if is_overridden {
        let tag = Label::new(Some("Modified"));
        tag.add_css_class("mp-modified-tag");
        lbl_box.append(&tag);
    }
    text_col.append(&lbl_box);

    if let Some(ref help) = field.help {
        let h = Label::new(Some(help));
        h.add_css_class("mp-help");
        h.set_halign(gtk4::Align::Start);
        h.set_xalign(0.0);
        h.set_wrap(true);
        text_col.append(&h);
    }
    top.append(&text_col);

    let reader: FieldReader = match field.field_type.as_str() {
        "boolean" => {
            let sw = Switch::new();
            sw.set_active(cur_val.as_bool().unwrap_or(false));
            sw.set_valign(gtk4::Align::Center);
            sw.set_focus_on_click(false);
            top.append(&sw);
            let opt = field.optional;
            let was_null = cur_val.is_null();
            let sw_c = sw.clone();
            let def_b = def_val.as_bool();
            Rc::new(move || {
                let b = sw_c.is_active();
                if opt && was_null && !b && def_b.is_none() {
                    Some(serde_json::Value::Null)
                } else {
                    Some(serde_json::Value::Bool(b))
                }
            })
        }
        "choice" => {
            let mut choices: Vec<String> = Vec::new();
            if field.optional {
                choices.push("(Default)".to_string());
            }
            for o in &field.options {
                choices.push(o.clone());
            }
            let str_refs: Vec<&str> = choices.iter().map(|s| s.as_str()).collect();
            let model = StringList::new(&str_refs);
            let dd = DropDown::new(Some(model), gtk4::Expression::NONE);
            dd.add_css_class("clip-filter");
            dd.add_css_class("mp-dropdown");
            dd.set_size_request(164, 30);
            dd.set_valign(gtk4::Align::Center);
            dd.set_focus_on_click(false);

            let sel_idx = if cur_val.is_null() && field.optional {
                0
            } else if let Some(cur_s) = cur_val.as_str() {
                choices.iter().position(|c| c == cur_s).unwrap_or(0)
            } else {
                0
            };
            dd.set_selected(sel_idx as u32);
            top.append(&dd);

            let opt = field.optional;
            let dd_c = dd.clone();
            Rc::new(move || {
                let idx = dd_c.selected() as usize;
                if opt && idx == 0 {
                    Some(serde_json::Value::Null)
                } else {
                    choices
                        .get(idx)
                        .map(|s| serde_json::Value::String(s.clone()))
                }
            })
        }
        "number" => {
            let entry = Entry::new();
            entry.add_css_class("mp-entry");
            entry.set_width_chars(10);
            entry.set_valign(gtk4::Align::Center);
            let ph = if field.optional {
                "Default".to_string()
            } else {
                value_to_display_string(def_val)
            };
            entry.set_placeholder_text(Some(&ph));
            if !cur_val.is_null() {
                entry.set_text(&value_to_display_string(cur_val));
            }
            attach_escape_to_search(&entry, on_ret);
            top.append(&entry);

            let e_c = entry.clone();
            let opt = field.optional;
            let is_int = field.integer;
            let min_v = field.min;
            let max_v = field.max;
            let fallback = def_val.clone();
            Rc::new(move || {
                let raw = e_c.text().trim().to_string();
                if raw.is_empty() {
                    return if opt {
                        Some(serde_json::Value::Null)
                    } else {
                        Some(fallback.clone())
                    };
                }
                if is_int {
                    if let Ok(mut n) = raw.parse::<i64>() {
                        if let Some(mn) = min_v {
                            n = n.max(mn as i64);
                        }
                        if let Some(mx) = max_v {
                            n = n.min(mx as i64);
                        }
                        return Some(serde_json::json!(n));
                    }
                }
                if let Ok(mut f) = raw.parse::<f64>() {
                    if let Some(mn) = min_v {
                        f = f.max(mn);
                    }
                    if let Some(mx) = max_v {
                        f = f.min(mx);
                    }
                    return Some(serde_json::json!(f));
                }
                None
            })
        }
        "directory_list" => {
            let list_state = Rc::new(RefCell::new(parse_directory_list(cur_val)));
            let items_box = Box::new(Orientation::Vertical, 4);

            let rebuild_list: Rc<RefCell<Option<Rc<dyn Fn()>>>> = Rc::new(RefCell::new(None));
            {
                let items_c = items_box.clone();
                let state_c = Rc::clone(&list_state);
                let rebuild_weak = Rc::downgrade(&rebuild_list);
                let cb_fn: Rc<dyn Fn()> = Rc::new(move || {
                    while let Some(c) = items_c.first_child() {
                        items_c.remove(&c);
                    }
                    let cur = state_c.borrow().clone();
                    for (idx, path_str) in cur.iter().enumerate() {
                        let p_row = Box::new(Orientation::Horizontal, 8);
                        p_row.add_css_class("mp-path-row");
                        let p_lbl = Label::new(Some(path_str));
                        p_lbl.add_css_class("mp-path-chip");
                        p_lbl.set_hexpand(true);
                        p_lbl.set_halign(gtk4::Align::Start);
                        p_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::Middle);
                        p_row.append(&p_lbl);

                        let rm = Button::with_label("\u{00d7}");
                        rm.add_css_class("mp-btn-ghost-icon");
                        rm.set_focus_on_click(false);
                        let st_rm = Rc::clone(&state_c);
                        let rb_w = rebuild_weak.clone();
                        rm.connect_clicked(move |_| {
                            let mut v = st_rm.borrow_mut();
                            if idx < v.len() {
                                v.remove(idx);
                            }
                            drop(v);
                            if let Some(rb) = rb_w.upgrade() {
                                if let Some(f) = rb.borrow().as_ref() {
                                    f();
                                }
                            }
                        });
                        p_row.append(&rm);
                        items_c.append(&p_row);
                    }
                });
                cb_fn();
                *rebuild_list.borrow_mut() = Some(cb_fn);
            }

            let add_row = Box::new(Orientation::Horizontal, 8);
            let add_entry = Entry::new();
            add_entry.add_css_class("mp-entry");
            add_entry.set_hexpand(true);
            add_entry.set_placeholder_text(Some("~/Pictures/Wallpapers"));
            attach_escape_to_search(&add_entry, on_ret);
            add_row.append(&add_entry);

            let add_btn = Button::with_label("Add");
            add_btn.add_css_class("mp-btn-subtle");
            add_btn.set_focus_on_click(false);
            {
                let st_add = Rc::clone(&list_state);
                let e_add = add_entry.clone();
                let rb = Rc::clone(&rebuild_list);
                add_btn.connect_clicked(move |_| {
                    let text = e_add.text().trim().to_string();
                    if !text.is_empty() {
                        let mut v = st_add.borrow_mut();
                        if !v.contains(&text) {
                            v.push(text);
                        }
                        drop(v);
                        e_add.set_text("");
                        if let Some(f) = rb.borrow().as_ref() {
                            f();
                        }
                    }
                });
            }
            add_row.append(&add_btn);

            row.append(&top);
            row.append(&items_box);
            row.append(&add_row);

            let st_r = Rc::clone(&list_state);
            let e_r = add_entry.clone();
            return (
                row,
                Rc::new(move || {
                    let mut v = st_r.borrow().clone();
                    let pending = e_r.text().trim().to_string();
                    if !pending.is_empty() && !v.contains(&pending) {
                        v.push(pending);
                    }
                    Some(serde_json::json!(v))
                }),
            );
        }
        "color" => {
            let color_wrap = Box::new(Orientation::Horizontal, 8);
            color_wrap.set_valign(gtk4::Align::Center);
            let swatch = DrawingArea::new();
            swatch.set_content_width(20);
            swatch.set_content_height(20);
            let rgb_state = Rc::new(RefCell::new(
                cur_val
                    .as_str()
                    .and_then(parse_hex_rgb)
                    .unwrap_or((0.3, 0.3, 0.3)),
            ));
            {
                let rgb_draw = Rc::clone(&rgb_state);
                swatch.set_draw_func(move |_, cr, w, h| {
                    let (r, g, b) = *rgb_draw.borrow();
                    cr.arc(w as f64 / 2.0, h as f64 / 2.0, 8.0, 0.0, std::f64::consts::TAU);
                    cr.set_source_rgb(r, g, b);
                    let _ = cr.fill();
                });
            }
            color_wrap.append(&swatch);

            let entry = Entry::new();
            entry.add_css_class("mp-entry");
            entry.set_width_chars(12);
            entry.set_placeholder_text(Some("#RRGGBB"));
            if !cur_val.is_null() {
                entry.set_text(&value_to_display_string(cur_val));
            }
            attach_escape_to_search(&entry, on_ret);
            {
                let rgb_c = Rc::clone(&rgb_state);
                let sw_c = swatch.clone();
                entry.connect_changed(move |e| {
                    if let Some(rgb) = parse_hex_rgb(e.text().trim()) {
                        *rgb_c.borrow_mut() = rgb;
                        sw_c.queue_draw();
                    }
                });
            }
            color_wrap.append(&entry);
            top.append(&color_wrap);

            let opt = field.optional;
            let e_c = entry.clone();
            Rc::new(move || {
                let t = e_c.text().trim().to_string();
                if t.is_empty() && opt {
                    Some(serde_json::Value::Null)
                } else {
                    Some(serde_json::Value::String(t))
                }
            })
        }
        _ => {
            let entry = Entry::new();
            entry.add_css_class("mp-entry");
            entry.set_width_chars(16);
            entry.set_valign(gtk4::Align::Center);
            if let Some(ref ph) = field.placeholder {
                entry.set_placeholder_text(Some(ph));
            } else if field.optional {
                entry.set_placeholder_text(Some("Default"));
            }
            if !cur_val.is_null() {
                entry.set_text(&value_to_display_string(cur_val));
            }
            attach_escape_to_search(&entry, on_ret);
            top.append(&entry);

            let opt = field.optional;
            let e_c = entry.clone();
            Rc::new(move || {
                let t = e_c.text().trim().to_string();
                if t.is_empty() && opt {
                    Some(serde_json::Value::Null)
                } else {
                    Some(serde_json::Value::String(t))
                }
            })
        }
    };

    row.append(&top);
    (row, reader)
}
