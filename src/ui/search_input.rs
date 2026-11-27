use crate::config::KiteConfig;
use gtk4::gdk;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Box, Button, DrawingArea, DropDown, Entry, EventControllerKey, Label, Orientation, Overlay,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

fn parse_hex_rgb(hex: &str) -> (f64, f64, f64) {
    let clean = hex.trim().trim_start_matches('#');
    if clean.len() >= 6 {
        let r = u8::from_str_radix(&clean[0..2], 16).unwrap_or(143) as f64 / 255.0;
        let g = u8::from_str_radix(&clean[2..4], 16).unwrap_or(185) as f64 / 255.0;
        let b = u8::from_str_radix(&clean[4..6], 16).unwrap_or(255) as f64 / 255.0;
        return (r, g, b);
    }
    (0.56, 0.725, 1.0)
}

/// Resolve canonical cursor presentation style ("caret" | "block" | "selection")
fn resolve_cursor_style(mode: &str, explicit: Option<&str>) -> &'static str {
    if let Some(style) = explicit {
        match style {
            "block" => return "block",
            "selection" => return "selection",
            "caret" => return "caret",
            _ => {}
        }
    }
    match mode {
        "normal" => "block",
        "visual" | "visual_line" => "selection",
        _ => "caret",
    }
}

pub const CLIP_FILTERS: [&str; 6] = [
    "All Types",
    "Text Only",
    "Images Only",
    "Files Only",
    "Links Only",
    "Colors Only",
];

pub const MARKETPLACE_FILTERS: [&str; 4] = [
    "All Plugins",
    "Installed",
    "Available",
    "Disabled",
];

type KeyInterceptor = Rc<RefCell<Option<Rc<dyn Fn(gdk::Key, gdk::ModifierType) -> bool>>>>;

pub struct SearchInput {
    pub outer_container: Overlay,
    pub container: Box,
    pub lead_btn: Button,
    pub lead_label: Label,
    pub entry_overlay: Overlay,
    pub entry: Entry,
    cursor_area: DrawingArea,
    cursor_style: Rc<Cell<&'static str>>,
    pub clip_filter: DropDown,
    pub progress_area: DrawingArea,
    loading_active: Rc<Cell<bool>>,
    pulse_gen: Rc<Cell<u64>>,
    progress_phase: Rc<Cell<f64>>,
    cursor_char_pos: Rc<Cell<i32>>,
    key_interceptor: KeyInterceptor,
}

impl SearchInput {
    pub fn new(cfg: &KiteConfig) -> Self {
        let outer_container = Overlay::new();
        outer_container.set_hexpand(true);
        outer_container.set_vexpand(false);

        let container = Box::new(Orientation::Horizontal, 12);
        container.add_css_class("search-container");
        container.set_hexpand(true);
        container.set_vexpand(false);
        container.set_size_request(-1, cfg.search.height);

        // Lead button (\uf002 search, \uf060 back) — never steals focus
        let lead_btn = Button::new();
        lead_btn.add_css_class("search-lead-btn");
        lead_btn.set_focus_on_click(false);
        lead_btn.set_can_focus(false);
        lead_btn.set_size_request(28, 28);
        lead_btn.set_valign(gtk4::Align::Center);
        lead_btn.set_halign(gtk4::Align::Center);

        let lead_label = Label::new(Some("\u{f002}"));
        lead_label.add_css_class("search-icon");
        lead_label.set_halign(gtk4::Align::Center);
        lead_label.set_valign(gtk4::Align::Center);
        lead_label.set_yalign(0.5);
        lead_btn.set_child(Some(&lead_label));
        container.append(&lead_btn);

        let entry_overlay = Overlay::new();
        entry_overlay.set_hexpand(true);
        entry_overlay.set_vexpand(false);
        entry_overlay.set_valign(gtk4::Align::Center);

        let entry = Entry::new();
        entry.add_css_class("search-entry");
        entry.set_placeholder_text(Some(&cfg.search.placeholder));
        entry.set_hexpand(true);
        entry.set_vexpand(false);
        entry.set_valign(gtk4::Align::Center);
        entry_overlay.set_child(Some(&entry));

        let (ar, ag, ab) = parse_hex_rgb(&cfg.colors.accent);
        let (tr, tg, tb) = parse_hex_rgb(&cfg.colors.text);
        let cursor_char_pos = Rc::new(Cell::new(0i32));
        let cursor_style = Rc::new(Cell::new("caret"));

        // Rectangular block cursor overlay rendered only when input is empty or cursor is at EOL
        // (when a character exists under cursor, GTK > text > selection renders the exact inverted block).
        let cursor_area = DrawingArea::new();
        cursor_area.set_can_target(false);
        cursor_area.set_can_focus(false);
        cursor_area.set_hexpand(true);
        cursor_area.set_vexpand(true);
        {
            let e_d = entry.clone();
            let p_d = Rc::clone(&cursor_char_pos);
            let s_d = Rc::clone(&cursor_style);
            cursor_area.set_draw_func(move |area, cr, _, _| {
                let style = s_d.get();
                if !e_d.is_editable() || !matches!(style, "block" | "selection") {
                    return;
                }
                let char_len = e_d.text().chars().count() as i32;
                let pos = p_d.get().max(0);
                if char_len > 0 && pos < char_len {
                    return;
                }
                let Some(text_w) = e_d
                    .first_child()
                    .and_then(|w| w.downcast::<gtk4::Text>().ok())
                else {
                    return;
                };
                let placeholder_first_char_rect = || -> Option<(f64, f64, f64, f64)> {
                    let lbl = text_w
                        .first_child()
                        .and_then(|w| w.downcast::<gtk4::Label>().ok())
                        .filter(|l| !l.text().is_empty())?;
                    let (ox, oy) = lbl.layout_offsets();
                    let r = lbl.layout().index_to_pos(0);
                    let scale = gtk4::pango::SCALE as f64;
                    let px = ox as f64 + (r.x() as f64 / scale);
                    let py = oy as f64 + (r.y() as f64 / scale);
                    let pw = (r.width() as f64 / scale).clamp(7.0, 18.0);
                    let ph = r.height() as f64 / scale;
                    if ph <= 0.0 {
                        return None;
                    }
                    let pt = lbl
                        .compute_point(area, &gtk4::graphene::Point::new(px as f32, py as f32))
                        .unwrap_or_else(|| gtk4::graphene::Point::new(px as f32, py as f32));
                    Some((
                        (pt.x() as f64).round(),
                        (pt.y() as f64).round(),
                        pw.ceil(),
                        ph.round(),
                    ))
                };

                let (x, y, block_w, h) = if let Some(rect) = (char_len == 0)
                    .then(|| placeholder_first_char_rect())
                    .flatten()
                {
                    rect
                } else {
                    let clamped = if char_len == 0 {
                        0usize
                    } else {
                        pos.clamp(0, char_len) as usize
                    };
                    let (strong, _) = text_w.compute_cursor_extents(clamped);
                    if strong.height() <= 0.0 {
                        return;
                    }
                    let origin = text_w
                        .compute_point(
                            area,
                            &gtk4::graphene::Point::new(strong.x(), strong.y()),
                        )
                        .unwrap_or_else(|| gtk4::graphene::Point::new(strong.x(), strong.y()));
                    let fallback_w =
                        ((e_d.create_pango_layout(Some("0")).pixel_size().0 as f64) * 0.62)
                            .round()
                            .clamp(7.0, 10.0);
                    (
                        (origin.x() as f64).round(),
                        (origin.y() as f64).round(),
                        fallback_w,
                        (strong.height() as f64).round(),
                    )
                };

                if style == "selection" {
                    cr.set_source_rgba(tr, tg, tb, 0.18);
                } else {
                    cr.set_source_rgba(tr, tg, tb, 0.28);
                }
                cr.rectangle(x, y, block_w, h);
                let _ = cr.fill();
            });
        }
        entry_overlay.add_overlay(&cursor_area);
        container.append(&entry_overlay);

        {
            let ca = cursor_area.clone();
            entry.connect_map(move |_| ca.queue_draw());
        }
        {
            let ca = cursor_area.clone();
            entry.connect_changed(move |_| ca.queue_draw());
        }
        {
            let ca = cursor_area.clone();
            entry.connect_notify_local(Some("editable"), move |_, _| ca.queue_draw());
        }
        if let Some(text_w) = entry
            .first_child()
            .and_then(|w| w.downcast::<gtk4::Text>().ok())
        {
            let ca = cursor_area.clone();
            text_w.connect_scroll_offset_notify(move |_| ca.queue_draw());
        }

        // Clipboard TypeFilter dropdown — hidden unless clipboard mode is active
        let clip_filter = DropDown::from_strings(&CLIP_FILTERS);
        clip_filter.add_css_class("clip-filter");
        clip_filter.set_size_request(160, 34);
        clip_filter.set_valign(gtk4::Align::Center);
        clip_filter.set_focus_on_click(false);
        clip_filter.set_visible(false);
        container.append(&clip_filter);

        outer_container.set_child(Some(&container));

        // 2px smooth left-to-right indeterminate loading bar at bottom edge of search bar
        let progress_phase = Rc::new(Cell::new(0.0_f64));
        let progress_area = DrawingArea::new();
        progress_area.set_hexpand(true);
        progress_area.set_valign(gtk4::Align::End);
        progress_area.set_content_height(2);
        progress_area.set_size_request(-1, 2);
        progress_area.set_can_target(false);
        progress_area.set_visible(false);
        {
            let phase_draw = Rc::clone(&progress_phase);
            progress_area.set_draw_func(move |_, cr, width, height| {
                let w = width as f64;
                let h = height as f64;
                if w <= 0.0 || h <= 0.0 {
                    return;
                }
                let p = phase_draw.get();
                let bar_w = (w * 0.28).clamp(80.0, 220.0);
                let x = -bar_w + (w + bar_w) * p;
                cr.set_source_rgba(ar, ag, ab, 0.16);
                cr.rectangle(0.0, 0.0, w, h);
                let _ = cr.fill();
                cr.set_source_rgba(ar, ag, ab, 1.0);
                cr.rectangle(x, 0.0, bar_w, h);
                let _ = cr.fill();
            });
        }
        outer_container.add_overlay(&progress_area);

        Self {
            outer_container,
            container,
            lead_btn,
            lead_label,
            entry_overlay,
            entry,
            cursor_area,
            cursor_style,
            clip_filter,
            progress_area,
            loading_active: Rc::new(Cell::new(false)),
            pulse_gen: Rc::new(Cell::new(0)),
            progress_phase,
            cursor_char_pos,
            key_interceptor: Rc::new(RefCell::new(None)),
        }
    }

    pub fn set_input_cursor_mode(
        &self,
        mode: &str,
        cursor_style: Option<&str>,
        cursor_pos: Option<i32>,
    ) {
        for cls in &[
            "input-cursor-caret",
            "input-cursor-block",
            "input-cursor-selection",
        ] {
            self.entry.remove_css_class(cls);
        }
        let style = resolve_cursor_style(mode, cursor_style);
        self.cursor_style.set(style);
        self.entry.add_css_class(&format!("input-cursor-{}", style));

        if let Some(pos) = cursor_pos {
            self.cursor_char_pos.set(pos);
        }

        match style {
            "block" => {
                let pos = self.cursor_char_pos.get().max(0);
                let char_len = self.entry.text().chars().count() as i32;
                if pos < char_len {
                    self.entry.select_region(pos, pos + 1);
                } else {
                    self.entry.select_region(pos, pos);
                }
            }
            "caret" => {
                let pos = self.cursor_char_pos.get().max(0);
                self.entry.select_region(pos, pos);
            }
            _ => {
                // selection: caller sets selection range explicitly
            }
        }

        self.cursor_area.queue_draw();
    }

    pub fn apply_input_state(
        &self,
        mode: &str,
        cursor_style: Option<&str>,
        cursor: Option<i32>,
        selection: Option<&[i32]>,
    ) {
        if let Some(pos) = cursor {
            self.set_cursor_position(pos);
        }
        if let Some(sel) = selection {
            if sel.len() == 2 {
                self.set_selection_range(sel[0], sel[1]);
            }
        } else {
            self.clear_selection();
        }
        self.set_input_cursor_mode(mode, cursor_style, cursor);
    }

    pub fn cursor_position(&self) -> i32 {
        self.entry.position()
    }

    pub fn set_cursor_position(&self, pos: i32) {
        self.cursor_char_pos.set(pos);
        self.entry.set_position(pos);
        self.cursor_area.queue_draw();
    }

    pub fn set_selection_range(&self, start: i32, end: i32) {
        self.entry.select_region(start, end);
        self.cursor_area.queue_draw();
    }

    pub fn clear_selection(&self) {
        let pos = self.cursor_char_pos.get().max(0);
        self.entry.select_region(pos, pos);
        self.cursor_area.queue_draw();
    }

    pub fn set_key_interceptor<F: Fn(gdk::Key, gdk::ModifierType) -> bool + 'static>(&self, f: F) {
        *self.key_interceptor.borrow_mut() = Some(Rc::new(f));
    }

    pub fn set_clip_filter_visible(&self, visible: bool) {
        if visible {
            let model = gtk4::StringList::new(&CLIP_FILTERS);
            self.clip_filter.set_model(Some(&model));
            self.clip_filter.set_selected(0);
        }
        self.clip_filter.set_visible(visible);
    }

    pub fn set_marketplace_filter_visible(&self, visible: bool) {
        if visible {
            let model = gtk4::StringList::new(&MARKETPLACE_FILTERS);
            self.clip_filter.set_model(Some(&model));
            self.clip_filter.set_selected(0);
        }
        self.clip_filter.set_visible(visible);
    }

    pub fn current_clip_filter(&self) -> &'static str {
        let idx = self.clip_filter.selected() as usize;
        CLIP_FILTERS.get(idx).copied().unwrap_or("All Types")
    }

    pub fn current_marketplace_filter(&self) -> &'static str {
        let idx = self.clip_filter.selected() as usize;
        MARKETPLACE_FILTERS
            .get(idx)
            .copied()
            .unwrap_or("All Plugins")
    }

    pub fn connect_clip_filter_changed<F: Fn(usize) + 'static>(&self, f: F) {
        self.clip_filter.connect_selected_notify(move |dd| {
            f(dd.selected() as usize);
        });
    }

    pub fn widget(&self) -> &Overlay {
        &self.outer_container
    }

    pub fn text(&self) -> String {
        self.entry.text().to_string()
    }

    pub fn set_text(&self, text: &str) {
        self.entry.set_text(text);
        self.entry.set_position(-1);
    }

    pub fn set_submode(&self, is_submode: bool, placeholder: Option<&str>) {
        if is_submode {
            self.lead_label.set_text("\u{f060}");
            self.lead_btn.add_css_class("lead-back");
        } else {
            self.lead_label.set_text("\u{f002}");
            self.lead_btn.remove_css_class("lead-back");
        }
        if let Some(p) = placeholder {
            self.entry.set_placeholder_text(Some(p));
        }
    }

    pub fn set_editable(&self, editable: bool) {
        self.entry.set_editable(editable);
        if editable {
            self.entry.remove_css_class("detail-readonly");
            self.lead_btn.remove_css_class("lead-detail");
        } else {
            self.entry.add_css_class("detail-readonly");
            self.lead_btn.add_css_class("lead-detail");
        }
    }

    pub fn set_loading(&self, loading: bool) {
        if loading {
            if self.loading_active.get() {
                return;
            }
            self.loading_active.set(true);
            let my_gen = self.pulse_gen.get() + 1;
            self.pulse_gen.set(my_gen);
            self.progress_phase.set(0.0);
            self.progress_area.set_visible(true);
            self.progress_area.queue_draw();

            let area = self.progress_area.clone();
            let active = Rc::clone(&self.loading_active);
            let gen_ref = Rc::clone(&self.pulse_gen);
            let phase_ref = Rc::clone(&self.progress_phase);
            glib::timeout_add_local(Duration::from_millis(16), move || {
                if !active.get() || gen_ref.get() != my_gen {
                    return glib::ControlFlow::Break;
                }
                let next = (phase_ref.get() + 0.022).rem_euclid(1.0);
                phase_ref.set(next);
                area.queue_draw();
                glib::ControlFlow::Continue
            });
        } else {
            self.loading_active.set(false);
            self.pulse_gen.set(self.pulse_gen.get() + 1);
            self.progress_area.set_visible(false);
        }
    }

    pub fn grab_focus(&self) {
        if let Some(text_widget) = self
            .entry
            .first_child()
            .and_then(|w| w.downcast::<gtk4::Text>().ok())
        {
            text_widget.grab_focus_without_selecting();
        } else {
            self.entry.grab_focus();
        }
    }

    pub fn connect_lead_clicked<F: Fn() + 'static>(&self, f: F) {
        let f_rc = Rc::new(f);
        self.lead_btn.connect_clicked(move |_| {
            f_rc();
        });
    }

    pub fn setup_key_controller<FEsc, FNav, FHoriz, FAct, FSet, FFav, FActMenu>(
        &self,
        on_escape: FEsc,
        on_navigate: FNav,
        on_horiz: FHoriz,
        on_activate: FAct,
        on_settings: FSet,
        on_fav_toggle: FFav,
        on_actions_menu: FActMenu,
    ) where
        FEsc: Fn() + 'static,
        FNav: Fn(i32, bool) + 'static,
        FHoriz: Fn(i32) -> bool + 'static,
        FAct: Fn() + 'static,
        FSet: Fn() + 'static,
        FFav: Fn() + 'static,
        FActMenu: Fn() + 'static,
    {
        let controller = EventControllerKey::new();
        // Capture phase ensures Entry/Text doesn't swallow Tab, Arrows, Esc, or Ctrl shortcuts!
        controller.set_propagation_phase(gtk4::PropagationPhase::Capture);
        let on_esc = Rc::new(on_escape);
        let on_nav = Rc::new(on_navigate);
        let on_h = Rc::new(on_horiz);
        let on_act = Rc::new(on_activate);
        let on_set = Rc::new(on_settings);
        let on_fav = Rc::new(on_fav_toggle);
        let on_actions = Rc::new(on_actions_menu);
        let entry_weak = self.entry.downgrade();
        let interceptor_ref = Rc::clone(&self.key_interceptor);

        controller.connect_key_pressed(move |_, key, _, modifier| {
            if let Some(cb) = interceptor_ref.borrow().as_ref().cloned() {
                if cb(key, modifier) {
                    return glib::Propagation::Stop;
                }
            }
            let ctrl = modifier.contains(gdk::ModifierType::CONTROL_MASK);

            if ctrl {
                match key {
                    gdk::Key::comma => {
                        on_set();
                        return glib::Propagation::Stop;
                    }
                    gdk::Key::d | gdk::Key::D => {
                        on_fav();
                        return glib::Propagation::Stop;
                    }
                    gdk::Key::k | gdk::Key::K => {
                        on_actions();
                        return glib::Propagation::Stop;
                    }
                    gdk::Key::n | gdk::Key::N => {
                        on_nav(1, true);
                        return glib::Propagation::Stop;
                    }
                    gdk::Key::p | gdk::Key::P => {
                        on_nav(-1, true);
                        return glib::Propagation::Stop;
                    }
                    gdk::Key::u | gdk::Key::U => {
                        if let Some(entry) = entry_weak.upgrade() {
                            entry.set_text("");
                        }
                        return glib::Propagation::Stop;
                    }
                    _ => {}
                }
            }

            match key {
                gdk::Key::Escape => {
                    on_esc();
                    glib::Propagation::Stop
                }
                gdk::Key::Down => {
                    on_nav(1, false);
                    glib::Propagation::Stop
                }
                gdk::Key::Up => {
                    on_nav(-1, false);
                    glib::Propagation::Stop
                }
                gdk::Key::Right => {
                    if entry_weak.upgrade().is_some_and(|e| e.text().is_empty()) && on_h(1) {
                        glib::Propagation::Stop
                    } else {
                        glib::Propagation::Proceed
                    }
                }
                gdk::Key::Left => {
                    if entry_weak.upgrade().is_some_and(|e| e.text().is_empty()) && on_h(-1) {
                        glib::Propagation::Stop
                    } else {
                        glib::Propagation::Proceed
                    }
                }
                gdk::Key::Tab => {
                    if modifier.contains(gdk::ModifierType::SHIFT_MASK) {
                        on_nav(-1, true);
                    } else {
                        on_nav(1, true);
                    }
                    glib::Propagation::Stop
                }
                gdk::Key::ISO_Left_Tab => {
                    on_nav(-1, true);
                    glib::Propagation::Stop
                }
                gdk::Key::Return | gdk::Key::KP_Enter => {
                    on_act();
                    glib::Propagation::Stop
                }
                _ => glib::Propagation::Proceed,
            }
        });

        self.entry.add_controller(controller);
    }

    pub fn connect_changed<F: Fn(&str) + 'static>(&self, f: F) {
        self.entry.connect_changed(move |entry| {
            f(&entry.text());
        });
    }
}
