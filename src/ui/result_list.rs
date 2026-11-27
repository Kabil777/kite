use super::result_row::{ResultItem, ResultRowWidget};
use crate::config::KiteConfig;
use gtk4::gdk;
use gtk4::gdk_pixbuf::Pixbuf;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Box, ContentFit, FlowBox, FlowBoxChild, Label, ListBox, Orientation, Overflow, Overlay,
    Picture, PolicyType, ScrolledWindow, SelectionMode,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::mpsc;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewMode {
    List,
    EmojiGrid,
    GalleryGrid,
}

type ActivateCb = Rc<RefCell<Option<Rc<dyn Fn(ResultItem)>>>>;
type SelectionCb = Rc<RefCell<Option<Rc<dyn Fn(Option<ResultItem>)>>>>;

pub struct ResultList {
    pub container: Overlay,
    pub scrolled: ScrolledWindow,
    pub empty_label: Label,
    pub empty_hint: Rc<RefCell<String>>,
    pub list_box: ListBox,
    pub grid_box: FlowBox,
    pub items: Rc<RefCell<Vec<ResultItem>>>,
    pub view_mode: Rc<Cell<ViewMode>>,
    pub grid_columns: Rc<Cell<i32>>,
    pub thumb_gen: Rc<Cell<u64>>,
    on_activate: ActivateCb,
    on_selection_changed: SelectionCb,
}

impl ResultList {
    pub fn new() -> Self {
        let list_box = ListBox::new();
        list_box.add_css_class("results-list");
        list_box.set_selection_mode(SelectionMode::Single);
        list_box.set_can_focus(false);

        let grid_box = FlowBox::new();
        grid_box.add_css_class("results-grid");
        grid_box.set_selection_mode(SelectionMode::Single);
        grid_box.set_can_focus(false);
        grid_box.set_homogeneous(true);
        grid_box.set_row_spacing(0);
        grid_box.set_column_spacing(0);
        grid_box.set_activate_on_single_click(true);
        grid_box.set_valign(gtk4::Align::Start);

        let scrolled = ScrolledWindow::new();
        scrolled.add_css_class("results-scroll");
        scrolled.set_policy(PolicyType::Never, PolicyType::Automatic);
        scrolled.set_can_focus(false);
        scrolled.set_hexpand(true);
        scrolled.set_vexpand(true);
        scrolled.set_child(Some(&list_box));

        let empty_label = Label::new(None);
        empty_label.add_css_class("empty-state");
        empty_label.set_halign(gtk4::Align::Center);
        empty_label.set_valign(gtk4::Align::Center);
        empty_label.set_justify(gtk4::Justification::Center);
        empty_label.set_wrap(true);
        empty_label.set_can_target(false);
        empty_label.set_visible(false);

        let container = Overlay::new();
        container.set_hexpand(true);
        container.set_vexpand(true);
        container.set_child(Some(&scrolled));
        container.add_overlay(&empty_label);

        let empty_hint = Rc::new(RefCell::new(String::new()));

        let items = Rc::new(RefCell::new(Vec::<ResultItem>::new()));
        let view_mode = Rc::new(Cell::new(ViewMode::List));
        let grid_columns = Rc::new(Cell::new(8));
        let thumb_gen = Rc::new(Cell::new(0u64));
        let on_activate: ActivateCb = Rc::new(RefCell::new(None));
        let on_selection_changed: SelectionCb = Rc::new(RefCell::new(None));

        // Wire list_box activation & selection
        {
            let items_rc = Rc::clone(&items);
            let cb_rc = Rc::clone(&on_activate);
            list_box.connect_row_activated(move |_, row| {
                let idx = row.index() as usize;
                let it = items_rc.borrow().get(idx).cloned();
                if let Some(item) = it {
                    if !item.is_header {
                        if let Some(cb) = cb_rc.borrow().as_ref() {
                            cb(item);
                        }
                    }
                }
            });
        }
        {
            let items_rc = Rc::clone(&items);
            let cb_rc = Rc::clone(&on_selection_changed);
            let mode_rc = Rc::clone(&view_mode);
            list_box.connect_row_selected(move |_, row_opt| {
                if mode_rc.get() != ViewMode::List {
                    return;
                }
                let item = row_opt.and_then(|r| {
                    let idx = r.index() as usize;
                    let it = items_rc.borrow().get(idx)?.clone();
                    if it.is_header { None } else { Some(it) }
                });
                if let Some(cb) = cb_rc.borrow().as_ref() {
                    cb(item);
                }
            });
        }

        // Wire grid_box activation & selection
        {
            let items_rc = Rc::clone(&items);
            let cb_rc = Rc::clone(&on_activate);
            grid_box.connect_child_activated(move |_, child| {
                let idx = child.index() as usize;
                let it = items_rc.borrow().get(idx).cloned();
                if let Some(item) = it {
                    if !item.is_header {
                        if let Some(cb) = cb_rc.borrow().as_ref() {
                            cb(item);
                        }
                    }
                }
            });
        }
        {
            let items_rc = Rc::clone(&items);
            let cb_rc = Rc::clone(&on_selection_changed);
            let mode_rc = Rc::clone(&view_mode);
            grid_box.connect_selected_children_changed(move |fb| {
                if mode_rc.get() == ViewMode::List {
                    return;
                }
                let item = fb.selected_children().into_iter().next().and_then(|c| {
                    let idx = c.index() as usize;
                    items_rc.borrow().get(idx).cloned()
                });
                if let Some(cb) = cb_rc.borrow().as_ref() {
                    cb(item);
                }
            });
        }

        Self {
            container,
            scrolled,
            empty_label,
            empty_hint,
            list_box,
            grid_box,
            items,
            view_mode,
            grid_columns,
            thumb_gen,
            on_activate,
            on_selection_changed,
        }
    }

    pub fn widget(&self) -> &Overlay {
        &self.container
    }

    pub fn set_empty_hint(&self, hint: Option<&str>) {
        let text = hint.unwrap_or("");
        *self.empty_hint.borrow_mut() = text.to_string();
        self.empty_label.set_text(text);
        self.empty_label
            .set_visible(self.items.borrow().is_empty() && !text.is_empty());
    }

    pub fn is_grid(&self) -> bool {
        self.view_mode.get() != ViewMode::List
    }

    fn clear_grid(&self) {
        while let Some(child) = self.grid_box.first_child() {
            self.grid_box.remove(&child);
        }
    }

    fn clear_list(&self) {
        while let Some(child) = self.list_box.first_child() {
            self.list_box.remove(&child);
        }
    }

    pub fn set_items(&self, new_items: Vec<ResultItem>, cfg: &KiteConfig) {
        self.set_items_with_mode(new_items, cfg, ViewMode::List);
    }

    pub fn set_items_with_mode(&self, new_items: Vec<ResultItem>, cfg: &KiteConfig, mode: ViewMode) {
        let gen = self.thumb_gen.get() + 1;
        self.thumb_gen.set(gen);

        self.view_mode.set(mode);
        self.clear_list();
        self.clear_grid();
        self.items.borrow_mut().clear();

        let show_empty = new_items.is_empty() && !self.empty_hint.borrow().is_empty();
        self.empty_label.set_visible(show_empty);

        if mode == ViewMode::List {
            let is_clip = new_items.iter().any(|it| it.action_type == "clip");
            self.list_box.set_activate_on_single_click(!is_clip);
            if self.scrolled.child().as_ref() != Some(self.list_box.upcast_ref()) {
                self.scrolled.set_child(Some(&self.list_box));
            }
            const SYNC_INITIAL_ROWS: usize = 12;
            let sync_end = new_items.len().min(SYNC_INITIAL_ROWS);
            for item in &new_items[..sync_end] {
                let row_widget = ResultRowWidget::new(item.clone(), cfg);
                row_widget.widget().set_focusable(false);
                row_widget.widget().set_can_focus(false);
                self.list_box.append(row_widget.widget());
            }
            *self.items.borrow_mut() = new_items;

            {
                let items_ref = self.items.borrow();
                for (idx, item) in items_ref[..sync_end].iter().enumerate() {
                    if !item.is_header {
                        if let Some(row) = self.list_box.row_at_index(idx as i32) {
                            self.list_box.select_row(Some(&row));
                        }
                        break;
                    }
                }
            }

            // Defer remaining list rows (if any) to idle passes so first paint stays fast
            let total = self.items.borrow().len();
            if total > sync_end {
                let list_box = self.list_box.clone();
                let items_rc = Rc::clone(&self.items);
                let gen_ref = Rc::clone(&self.thumb_gen);
                let cfg_snap = cfg.clone();
                let mut cursor = sync_end;
                glib::idle_add_local(move || {
                    if gen_ref.get() != gen {
                        return glib::ControlFlow::Break;
                    }
                    let items_ref = items_rc.borrow();
                    let batch_end = (cursor + 20).min(items_ref.len());
                    for item in &items_ref[cursor..batch_end] {
                        let row_widget = ResultRowWidget::new(item.clone(), &cfg_snap);
                        row_widget.widget().set_focusable(false);
                        row_widget.widget().set_can_focus(false);
                        list_box.append(row_widget.widget());
                    }
                    cursor = batch_end;
                    if cursor >= items_ref.len() {
                        glib::ControlFlow::Break
                    } else {
                        glib::ControlFlow::Continue
                    }
                });
            }
            return;
        }

        if self.scrolled.child().as_ref() != Some(self.grid_box.upcast_ref()) {
            self.scrolled.set_child(Some(&self.grid_box));
        }

        let avail_w = (cfg.window.width - cfg.window.padding * 2).max(200);

        if mode == ViewMode::EmojiGrid {
            self.grid_box.set_activate_on_single_click(true);
            let cols = cfg.emoji.columns.max(1);
            self.grid_columns.set(cols);
            self.grid_box.set_min_children_per_line(cols as u32);
            self.grid_box.set_max_children_per_line(cols as u32);
            let tile = (avail_w / cols).max(48) - 8;

            for item in &new_items {
                let child = FlowBoxChild::new();
                child.add_css_class("emoji-tile");
                child.set_focusable(false);
                child.set_can_focus(false);
                child.set_size_request(tile, tile);

                let glyph = if !item.action_value.is_empty() {
                    item.action_value.as_str()
                } else {
                    item.title.as_str()
                };
                let lbl = Label::new(Some(glyph));
                lbl.add_css_class("emoji-glyph");
                lbl.set_halign(gtk4::Align::Center);
                lbl.set_valign(gtk4::Align::Center);
                lbl.set_xalign(0.5);
                lbl.set_yalign(0.5);
                child.set_child(Some(&lbl));
                self.grid_box.insert(&child, -1);
            }

            *self.items.borrow_mut() = new_items;
            if let Some(first) = self.grid_box.child_at_index(0) {
                self.grid_box.select_child(&first);
            }
            return;
        }

        // ViewMode::GalleryGrid (Wallpapers)
        self.grid_box.set_activate_on_single_click(false);
        let cols = (avail_w / 210).clamp(2, 5);
        self.grid_columns.set(cols);
        self.grid_box.set_min_children_per_line(cols as u32);
        self.grid_box.set_max_children_per_line(cols as u32);

        let card_w = (avail_w / cols) - 10;
        let card_h = ((card_w as f32) * 0.68) as i32;
        let thumb_h = (card_h - 32).max(48);

        let mut thumb_jobs: Vec<(usize, String, Picture)> = Vec::new();

        for (idx, item) in new_items.iter().enumerate() {
            let child = FlowBoxChild::new();
            child.add_css_class("gallery-card");
            child.set_focusable(false);
            child.set_can_focus(false);
            child.set_size_request(card_w, card_h);

            let card_box = Box::new(Orientation::Vertical, 4);
            card_box.set_margin_top(4);
            card_box.set_margin_bottom(4);
            card_box.set_margin_start(4);
            card_box.set_margin_end(4);
            card_box.set_hexpand(true);
            card_box.set_vexpand(true);

            let pic = Picture::new();
            pic.add_css_class("gallery-thumb");
            pic.set_content_fit(ContentFit::Cover);
            pic.set_can_shrink(true);
            pic.set_hexpand(true);
            pic.set_vexpand(true);
            pic.set_size_request(-1, thumb_h);
            pic.set_overflow(Overflow::Hidden);
            card_box.append(&pic);

            if item.keywords.starts_with('/') {
                thumb_jobs.push((idx, item.keywords.clone(), pic));
            }

            let title_text = strip_image_ext(&item.title);
            let title_lbl = Label::new(Some(title_text));
            title_lbl.add_css_class("gallery-title");
            title_lbl.set_halign(gtk4::Align::Center);
            title_lbl.set_valign(gtk4::Align::Center);
            title_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            title_lbl.set_size_request(-1, 20);
            card_box.append(&title_lbl);

            child.set_child(Some(&card_box));
            self.grid_box.insert(&child, -1);
        }

        *self.items.borrow_mut() = new_items;
        if let Some(first) = self.grid_box.child_at_index(0) {
            self.grid_box.select_child(&first);
        }

        // Asynchronous scaled thumbnail decoding off main thread
        if !thumb_jobs.is_empty() {
            let paths: Vec<(usize, String)> =
                thumb_jobs.iter().map(|(i, p, _)| (*i, p.clone())).collect();
            let pics: Vec<(usize, Picture)> =
                thumb_jobs.into_iter().map(|(i, _, p)| (i, p)).collect();
            let (tx, rx) = mpsc::channel::<(usize, Vec<u8>, i32, i32, i32, bool)>();
            let req_w = (card_w * 2).max(240);
            let req_h = (thumb_h * 2).max(160);

            std::thread::spawn(move || {
                for (idx, path) in paths {
                    if let Ok(pb) = Pixbuf::from_file_at_scale(&path, req_w, req_h, true) {
                        let w = pb.width();
                        let h = pb.height();
                        let rs = pb.rowstride();
                        let alpha = pb.has_alpha();
                        let bytes = pb.read_pixel_bytes().to_vec();
                        if tx.send((idx, bytes, w, h, rs, alpha)).is_err() {
                            break;
                        }
                    }
                }
            });

            let gen_ref = Rc::clone(&self.thumb_gen);
            glib::timeout_add_local(Duration::from_millis(16), move || {
                if gen_ref.get() != gen {
                    return glib::ControlFlow::Break;
                }
                loop {
                    match rx.try_recv() {
                        Ok((idx, raw, w, h, rs, alpha)) => {
                            if let Some((_, pic)) = pics.iter().find(|(i, _)| *i == idx) {
                                let fmt = if alpha {
                                    gdk::MemoryFormat::R8g8b8a8
                                } else {
                                    gdk::MemoryFormat::R8g8b8
                                };
                                let gbytes = glib::Bytes::from_owned(raw);
                                let tex = gdk::MemoryTexture::new(w, h, fmt, &gbytes, rs as usize);
                                pic.set_paintable(Some(&tex));
                            }
                        }
                        Err(mpsc::TryRecvError::Empty) => return glib::ControlFlow::Continue,
                        Err(mpsc::TryRecvError::Disconnected) => return glib::ControlFlow::Break,
                    }
                }
            });
        }
    }

    pub fn move_selection(&self, delta: i32) {
        let items = self.items.borrow();
        let count = items.len() as i32;
        if count == 0 {
            return;
        }

        if self.view_mode.get() != ViewMode::List {
            let current_index = self
                .grid_box
                .selected_children()
                .into_iter()
                .next()
                .map(|c| c.index())
                .unwrap_or(0);
            let next_index = (current_index + delta).rem_euclid(count);
            if let Some(child) = self.grid_box.child_at_index(next_index) {
                self.grid_box.select_child(&child);
                scroll_widget_into_view(&self.scrolled, &child, &self.grid_box);
            }
            return;
        }

        let current_index = self
            .list_box
            .selected_row()
            .map(|r| r.index())
            .unwrap_or(0);

        let mut next_index = current_index;
        for _ in 0..count {
            next_index = (next_index + delta).rem_euclid(count);
            if let Some(item) = items.get(next_index as usize) {
                if !item.is_header && self.list_box.row_at_index(next_index).is_some() {
                    break;
                }
            }
        }

        if let Some(row) = self.list_box.row_at_index(next_index) {
            self.list_box.select_row(Some(&row));
            scroll_widget_into_view(&self.scrolled, &row, &self.list_box);
        }
    }

    pub fn move_selection_vertical_in_grid(&self, row_delta: i32) {
        let cols = self.grid_columns.get().max(1);
        self.move_selection(row_delta * cols);
    }

    fn select_nearest_non_header(&self, target_idx: i32, forward: bool) {
        let items = self.items.borrow();
        let count = items.len() as i32;
        if count == 0 {
            return;
        }
        let clamped = target_idx.clamp(0, count - 1);

        if self.view_mode.get() != ViewMode::List {
            if let Some(child) = self.grid_box.child_at_index(clamped) {
                self.grid_box.select_child(&child);
                scroll_widget_into_view(&self.scrolled, &child, &self.grid_box);
            }
            return;
        }

        let mut idx = clamped;
        let step = if forward { 1 } else { -1 };
        for _ in 0..count {
            if let Some(item) = items.get(idx as usize) {
                if !item.is_header && self.list_box.row_at_index(idx).is_some() {
                    if let Some(row) = self.list_box.row_at_index(idx) {
                        self.list_box.select_row(Some(&row));
                        scroll_widget_into_view(&self.scrolled, &row, &self.list_box);
                    }
                    return;
                }
            }
            let next = idx + step;
            if next < 0 || next >= count {
                break;
            }
            idx = next;
        }
    }

    pub fn select_first(&self) {
        self.select_nearest_non_header(0, true);
    }

    pub fn select_last(&self) {
        let count = self.items.borrow().len() as i32;
        if count > 0 {
            self.select_nearest_non_header(count - 1, false);
        }
    }

    pub fn move_page(&self, fraction: f64) {
        let items = self.items.borrow();
        let count = items.len() as i32;
        drop(items);
        if count == 0 {
            return;
        }

        let page_px = self.scrolled.vadjustment().page_size();
        let approx_rows = ((page_px / 48.0).round() as i32).max(2);
        let step_rows = ((approx_rows as f64) * fraction.abs()).round().max(1.0) as i32;
        let sign = if fraction >= 0.0 { 1 } else { -1 };

        if self.view_mode.get() != ViewMode::List {
            let cols = self.grid_columns.get().max(1);
            let cur = self
                .grid_box
                .selected_children()
                .into_iter()
                .next()
                .map(|c| c.index())
                .unwrap_or(0);
            let delta = sign * (step_rows / 2).max(1) * cols;
            self.select_nearest_non_header(cur + delta, sign >= 0);
            return;
        }

        let cur = self.list_box.selected_row().map(|r| r.index()).unwrap_or(0);
        self.select_nearest_non_header(cur + sign * step_rows, sign >= 0);
    }

    pub fn select_by_id(&self, id: &str) -> bool {
        let idx_opt = {
            let items = self.items.borrow();
            items.iter().position(|it| !it.is_header && it.id == id)
        };
        if let Some(idx) = idx_opt {
            if let Some(row) = self.list_box.row_at_index(idx as i32) {
                self.list_box.select_row(Some(&row));
                scroll_widget_into_view(&self.scrolled, &row, &self.list_box);
                return true;
            }
        }
        false
    }

    pub fn selected_item(&self) -> Option<ResultItem> {
        let idx = if self.view_mode.get() != ViewMode::List {
            self.grid_box
                .selected_children()
                .into_iter()
                .next()?
                .index() as usize
        } else {
            self.list_box.selected_row()?.index() as usize
        };
        let items = self.items.borrow();
        let item = items.get(idx)?.clone();
        if item.is_header {
            None
        } else {
            Some(item)
        }
    }

    pub fn connect_activate<F: Fn(ResultItem) + 'static>(&self, f: F) {
        *self.on_activate.borrow_mut() = Some(Rc::new(f));
    }

    pub fn connect_selection_changed<F: Fn(Option<ResultItem>) + 'static>(&self, f: F) {
        *self.on_selection_changed.borrow_mut() = Some(Rc::new(f));
    }
}

fn scroll_widget_into_view(
    scrolled: &ScrolledWindow,
    child: &impl IsA<gtk4::Widget>,
    container: &impl IsA<gtk4::Widget>,
) {
    if let Some(bounds) = child.compute_bounds(container) {
        let vadj = scrolled.vadjustment();
        let top = bounds.y() as f64;
        let bottom = (bounds.y() + bounds.height()) as f64;
        let cur = vadj.value();
        let page = vadj.page_size();
        if page > 0.0 {
            if top < cur {
                vadj.set_value(top);
            } else if bottom > cur + page {
                vadj.set_value((bottom - page).max(0.0));
            }
        }
    }
}

fn strip_image_ext(name: &str) -> &str {
    for ext in [
        ".png", ".jpg", ".jpeg", ".webp", ".gif", ".bmp", ".tiff", ".avif", ".PNG", ".JPG",
        ".JPEG", ".WEBP", ".GIF", ".BMP", ".TIFF", ".AVIF",
    ] {
        if let Some(stripped) = name.strip_suffix(ext) {
            return stripped;
        }
    }
    name
}
