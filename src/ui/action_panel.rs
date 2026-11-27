/// Action palette — matches Python's ActionPanel (QFrame child of panel).
/// Added as a gtk4::Overlay child, positioned above footer-right:
///   width  = min(340, parent.width - 24)
///   height <= 360 (via ScrolledWindow propagate_natural_height + max_content_height)
///   pos    = margin_end(12), margin_bottom(footer_height + 8)
use gtk4::prelude::*;
use gtk4::{
    Box, Entry, EventControllerKey, EventControllerMotion, Label, ListBox, ListBoxRow,
    Orientation, PolicyType, ScrolledWindow, Separator,
};
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Debug, Clone)]
pub struct ActionEntry {
    pub id: String,
    pub title: String,
    pub glyph: String,
    pub shortcuts: Vec<String>,
    pub is_separator: bool,
}

impl ActionEntry {
    pub fn separator() -> Self {
        Self {
            id: String::new(),
            title: String::new(),
            glyph: String::new(),
            shortcuts: Vec::new(),
            is_separator: true,
        }
    }
}

pub struct ActionPanel {
    pub container: Box,
    pub scrolled: ScrolledWindow,
    pub action_list: ListBox,
    pub search_entry: Entry,
    pub all_actions: Rc<RefCell<Vec<ActionEntry>>>,
    pub displayed_actions: Rc<RefCell<Vec<ActionEntry>>>,
    on_close_focus: Rc<RefCell<Option<Rc<dyn Fn()>>>>,
}

impl ActionPanel {
    pub fn new() -> Self {
        let container = Box::new(Orientation::Vertical, 0);
        container.add_css_class("action-palette");
        container.set_halign(gtk4::Align::End);
        container.set_valign(gtk4::Align::End);
        container.set_hexpand(false);
        container.set_vexpand(false);
        container.set_visible(false);

        // Scrollable action list (Python: max panel height 360; chrome takes ~45px -> list <= 310px)
        let action_list = ListBox::new();
        action_list.set_selection_mode(gtk4::SelectionMode::Single);
        action_list.add_css_class("action-list");
        action_list.set_can_focus(false);
        action_list.set_hexpand(true);

        let scrolled = ScrolledWindow::new();
        scrolled.add_css_class("action-scroll");
        scrolled.set_policy(PolicyType::Never, PolicyType::Automatic);
        scrolled.set_propagate_natural_height(true);
        scrolled.set_max_content_height(306);
        scrolled.set_can_focus(false);
        scrolled.set_hexpand(true);
        scrolled.set_child(Some(&action_list));
        container.append(&scrolled);

        // 1px bottom divider (with 6px top margin in CSS, matching addSpacing(6) + actionDivider)
        let sep = Separator::new(Orientation::Horizontal);
        sep.add_css_class("action-divider");
        container.append(&sep);

        // 38px search bar at bottom (matching QWidget fixedHeight(38), margins(8,0,8,0))
        let search_bar = Box::new(Orientation::Horizontal, 0);
        search_bar.add_css_class("action-search-bar");
        search_bar.set_size_request(-1, 38);
        search_bar.set_hexpand(true);

        let search_entry = Entry::new();
        search_entry.add_css_class("action-search");
        search_entry.set_placeholder_text(Some("Search for actions\u{2026}"));
        search_entry.set_hexpand(true);
        search_entry.set_valign(gtk4::Align::Center);
        search_bar.append(&search_entry);

        container.append(&search_bar);

        let all_actions = Rc::new(RefCell::new(Vec::<ActionEntry>::new()));
        let displayed_actions = Rc::new(RefCell::new(Vec::<ActionEntry>::new()));
        let on_close_focus = Rc::new(RefCell::new(None));

        let panel = Self {
            container,
            scrolled,
            action_list,
            search_entry,
            all_actions,
            displayed_actions,
            on_close_focus,
        };

        panel.setup_filtering();
        panel
    }

    pub fn set_on_close<F: Fn() + 'static>(&self, f: F) {
        *self.on_close_focus.borrow_mut() = Some(Rc::new(f));
    }

    fn fire_on_close(&self) {
        if let Some(cb) = self.on_close_focus.borrow().as_ref() {
            cb();
        }
    }

    fn rebuild_rows(
        action_list: &ListBox,
        all_actions: &[ActionEntry],
        displayed_actions: &Rc<RefCell<Vec<ActionEntry>>>,
        query: &str,
    ) {
        while let Some(child) = action_list.first_child() {
            action_list.remove(&child);
        }

        let q = query.trim().to_lowercase();
        let visible: Vec<&ActionEntry> = all_actions
            .iter()
            .filter(|a| a.is_separator || q.is_empty() || a.title.to_lowercase().contains(&q))
            .collect();

        let mut rendered = Vec::new();
        let mut pending_sep: Option<ActionEntry> = None;

        for entry in visible {
            if entry.is_separator {
                if !rendered.is_empty() {
                    pending_sep = Some(entry.clone());
                }
                continue;
            }
            if let Some(sep_entry) = pending_sep.take() {
                let sep_row = ListBoxRow::new();
                sep_row.add_css_class("action-separator-row");
                sep_row.set_activatable(false);
                sep_row.set_selectable(false);
                sep_row.set_size_request(-1, 9);

                let line = Separator::new(Orientation::Horizontal);
                line.add_css_class("action-list-divider");
                line.set_valign(gtk4::Align::Center);
                line.set_hexpand(true);
                sep_row.set_child(Some(&line));

                action_list.append(&sep_row);
                rendered.push(sep_entry);
            }

            let row = ListBoxRow::new();
            row.add_css_class("action-row");
            row.set_activatable(true);
            row.set_selectable(true);
            row.set_focusable(false);
            row.set_can_focus(false);
            row.set_size_request(-1, 38);

            // Hover selects row cleanly (matching QListWidget.itemEntered -> setCurrentItem)
            let motion = EventControllerMotion::new();
            let list_hover = action_list.clone();
            let row_weak = row.downgrade();
            motion.connect_enter(move |_, _, _| {
                if let Some(r) = row_weak.upgrade() {
                    list_hover.select_row(Some(&r));
                }
            });
            row.add_controller(motion);

            let row_box = Box::new(Orientation::Horizontal, 8);
            row_box.set_hexpand(true);
            row_box.set_vexpand(true);
            row_box.set_valign(gtk4::Align::Fill);

            // Glyph icon (20px box, 15px nerd glyph, #f1f2f5) — MUST NOT set hexpand!
            let glyph_box = Box::new(Orientation::Horizontal, 0);
            glyph_box.set_size_request(20, 20);
            glyph_box.set_valign(gtk4::Align::Center);
            glyph_box.set_halign(gtk4::Align::Start);
            glyph_box.set_hexpand(false);
            if !entry.glyph.is_empty() {
                let g = Label::new(Some(&entry.glyph));
                g.set_css_classes(&["action-glyph"]);
                g.set_size_request(20, 20);
                g.set_halign(gtk4::Align::Center);
                g.set_valign(gtk4::Align::Center);
                g.set_xalign(0.5);
                g.set_yalign(0.5);
                glyph_box.append(&g);
            }
            row_box.append(&glyph_box);

            // Title — 14px Medium, #f1f2f5
            let title = Label::new(Some(&entry.title));
            title.set_css_classes(&["action-title"]);
            title.set_hexpand(true);
            title.set_halign(gtk4::Align::Start);
            title.set_valign(gtk4::Align::Center);
            title.set_yalign(0.5);
            title.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            row_box.append(&title);

            // Shortcut keycaps (3px spacing)
            if !entry.shortcuts.is_empty() {
                let keys_box = Box::new(Orientation::Horizontal, 3);
                keys_box.set_halign(gtk4::Align::End);
                keys_box.set_valign(gtk4::Align::Center);
                for sc in &entry.shortcuts {
                    let cap = Label::new(Some(sc));
                    cap.add_css_class("key-badge");
                    cap.set_valign(gtk4::Align::Center);
                    cap.set_yalign(0.5);
                    keys_box.append(&cap);
                }
                row_box.append(&keys_box);
            }

            row.set_child(Some(&row_box));
            action_list.append(&row);
            rendered.push(entry.clone());
        }

        if rendered.is_empty() {
            let empty_row = ListBoxRow::new();
            empty_row.add_css_class("action-row");
            empty_row.set_activatable(false);
            empty_row.set_selectable(false);
            empty_row.set_size_request(-1, 38);

            let lbl = Label::new(Some("No matching actions"));
            lbl.add_css_class("action-empty-label");
            lbl.set_halign(gtk4::Align::Start);
            lbl.set_valign(gtk4::Align::Center);
            lbl.set_yalign(0.5);
            empty_row.set_child(Some(&lbl));
            action_list.append(&empty_row);
        }

        // Auto-select first selectable item
        for (idx, item) in rendered.iter().enumerate() {
            if !item.is_separator {
                if let Some(row) = action_list.row_at_index(idx as i32) {
                    action_list.select_row(Some(&row));
                }
                break;
            }
        }

        *displayed_actions.borrow_mut() = rendered;
    }

    fn setup_filtering(&self) {
        let list_rc = self.action_list.clone();
        let all_rc = Rc::clone(&self.all_actions);
        let disp_rc = Rc::clone(&self.displayed_actions);

        self.search_entry.connect_changed(move |entry| {
            Self::rebuild_rows(&list_rc, &all_rc.borrow(), &disp_rc, &entry.text());
        });
    }

    pub fn open(&self, entries: Vec<ActionEntry>, window_width: i32, window_height: i32, search_height: i32, footer_height: i32) {
        *self.all_actions.borrow_mut() = entries;
        self.search_entry.set_text("");
        Self::rebuild_rows(
            &self.action_list,
            &self.all_actions.borrow(),
            &self.displayed_actions,
            "",
        );

        let panel_width = (window_width - 24).clamp(200, 340);
        let max_panel_h = (window_height - search_height - footer_height - 20).clamp(96, 360);
        let max_list_h = (max_panel_h - 54).max(48);

        self.container.set_size_request(panel_width, -1);
        self.scrolled.set_max_content_height(max_list_h);
        self.container.set_margin_bottom(footer_height + 8);
        self.container.set_margin_end(12);
        self.container.set_visible(true);
        self.search_entry.grab_focus();
    }

    pub fn close(&self) {
        if self.container.is_visible() {
            self.container.set_visible(false);
            self.fire_on_close();
        }
    }

    pub fn is_open(&self) -> bool {
        self.container.is_visible()
    }

    pub fn widget(&self) -> &Box {
        &self.container
    }

    pub fn connect_activate<F: Fn(String) + 'static>(&self, f: F) {
        let f_rc = Rc::new(f);

        let f_row = Rc::clone(&f_rc);
        let container_row = self.container.clone();
        let disp_row = Rc::clone(&self.displayed_actions);
        let close_cb_row = Rc::clone(&self.on_close_focus);
        self.action_list.connect_row_activated(move |_, row| {
            let idx = row.index() as usize;
            let act_opt = disp_row.borrow().get(idx).cloned();
            if let Some(act) = act_opt {
                if !act.is_separator {
                    container_row.set_visible(false);
                    if let Some(cb) = close_cb_row.borrow().as_ref() {
                        cb();
                    }
                    f_row(act.id);
                }
            }
        });

        let f_enter = Rc::clone(&f_rc);
        let container_enter = self.container.clone();
        let list_enter = self.action_list.clone();
        let disp_enter = Rc::clone(&self.displayed_actions);
        let close_cb_enter = Rc::clone(&self.on_close_focus);
        self.search_entry.connect_activate(move |_| {
            if let Some(row) = list_enter.selected_row() {
                let idx = row.index() as usize;
                let act_opt = disp_enter.borrow().get(idx).cloned();
                if let Some(act) = act_opt {
                    if !act.is_separator {
                        container_enter.set_visible(false);
                        if let Some(cb) = close_cb_enter.borrow().as_ref() {
                            cb();
                        }
                        f_enter(act.id);
                    }
                }
            }
        });
    }

    pub fn setup_navigation(&self) {
        let list_rc = self.action_list.clone();
        let scrolled_rc = self.scrolled.clone();
        let disp_rc = Rc::clone(&self.displayed_actions);
        let container_rc = self.container.clone();
        let close_cb_rc = Rc::clone(&self.on_close_focus);

        let move_sel = Rc::new(move |dir: i32| {
            let items = disp_rc.borrow();
            let count = items.len() as i32;
            if count <= 0 {
                return;
            }
            let cur = list_rc.selected_row().map(|r| r.index()).unwrap_or(-1);
            let mut next = cur;
            for _ in 0..count {
                next = (next + dir).rem_euclid(count);
                if let Some(it) = items.get(next as usize) {
                    if !it.is_separator {
                        if let Some(row) = list_rc.row_at_index(next) {
                            list_rc.select_row(Some(&row));
                            if let Some(bounds) = row.compute_bounds(&list_rc) {
                                let vadj = scrolled_rc.vadjustment();
                                let top = bounds.y() as f64;
                                let bottom = (bounds.y() + bounds.height()) as f64;
                                let val = vadj.value();
                                let page = vadj.page_size();
                                if page > 0.0 {
                                    if top < val {
                                        vadj.set_value(top);
                                    } else if bottom > val + page {
                                        vadj.set_value((bottom - page).max(0.0));
                                    }
                                }
                            }
                        }
                        break;
                    }
                }
            }
        });

        let key_ctrl = EventControllerKey::new();
        key_ctrl.set_propagation_phase(gtk4::PropagationPhase::Capture);
        let move_up_down = Rc::clone(&move_sel);
        key_ctrl.connect_key_pressed(move |_, key, _, modifier| {
            let ctrl = modifier.contains(gtk4::gdk::ModifierType::CONTROL_MASK);
            match key {
                gtk4::gdk::Key::Down => {
                    move_up_down(1);
                    gtk4::glib::Propagation::Stop
                }
                gtk4::gdk::Key::Tab => {
                    if modifier.contains(gtk4::gdk::ModifierType::SHIFT_MASK) {
                        move_up_down(-1);
                    } else {
                        move_up_down(1);
                    }
                    gtk4::glib::Propagation::Stop
                }
                gtk4::gdk::Key::ISO_Left_Tab | gtk4::gdk::Key::Up => {
                    move_up_down(-1);
                    gtk4::glib::Propagation::Stop
                }
                gtk4::gdk::Key::n | gtk4::gdk::Key::N if ctrl => {
                    move_up_down(1);
                    gtk4::glib::Propagation::Stop
                }
                gtk4::gdk::Key::p | gtk4::gdk::Key::P if ctrl => {
                    move_up_down(-1);
                    gtk4::glib::Propagation::Stop
                }
                gtk4::gdk::Key::k | gtk4::gdk::Key::K if ctrl => {
                    container_rc.set_visible(false);
                    if let Some(cb) = close_cb_rc.borrow().as_ref() {
                        cb();
                    }
                    gtk4::glib::Propagation::Stop
                }
                gtk4::gdk::Key::Escape => {
                    container_rc.set_visible(false);
                    if let Some(cb) = close_cb_rc.borrow().as_ref() {
                        cb();
                    }
                    gtk4::glib::Propagation::Stop
                }
                _ => gtk4::glib::Propagation::Proceed,
            }
        });
        self.search_entry.add_controller(key_ctrl);
    }
}
