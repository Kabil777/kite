pub use kite_shell::{
    apps, backend, catalog, commands, config, favorites, input_plugin, model, native_plugins,
    plugin, ranking, watcher,
};
mod theme;
mod ui;

use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{Application, Box, Orientation, Paned, Stack, StackTransitionType, Widget};
use std::cell::{Cell, RefCell};
use std::io::Write;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc;
use std::time::Duration;
use ui::{
    result_list::ViewMode, ActionEntry, ActionPanel, DetailPanel, FooterBar, MarkdownView,
    MarketplacePanel, ResultItem, ResultList, SearchInput,
};

struct Stage {
    plugin_id: String,
    placeholder: String,
    query: String,
    widget: Widget,
    list: Rc<ResultList>,
    _detail: Option<Rc<DetailPanel>>,
    _marketplace: Option<Rc<MarketplacePanel>>,
    files_dir: PathBuf,
    clip_filter_idx: u32,
    clip_all_items: Rc<RefCell<Vec<ResultItem>>>,
    mp_all_items: Rc<RefCell<Vec<catalog::MarketplacePluginInfo>>>,
    mp_sync: Option<Rc<dyn Fn(Option<&str>, Option<&str>)>>,
}

fn active_list(stages: &Rc<RefCell<Vec<Stage>>>, root_list: &Rc<ResultList>) -> Rc<ResultList> {
    stages
        .borrow()
        .last()
        .map(|s| Rc::clone(&s.list))
        .unwrap_or_else(|| Rc::clone(root_list))
}

fn clip_matches(item: &ResultItem, filter: &str) -> bool {
    match filter {
        "Text Only" => item.subtitle == "Text",
        "Images Only" => item.subtitle == "Image",
        "Files Only" | "File Paths" => item.subtitle == "File" || item.subtitle == "File Path",
        "Links Only" => item.subtitle == "Link",
        "Colors Only" => item.subtitle == "Color",
        _ => true,
    }
}

fn mp_build_list_items(
    all: &[catalog::MarketplacePluginInfo],
    filter: &str,
    query: &str,
) -> Vec<ResultItem> {
    let q = query.trim().to_lowercase();
    let filtered: Vec<&catalog::MarketplacePluginInfo> = all
        .iter()
        .filter(|info| {
            let filter_ok = match filter {
                "Installed" => info.installed,
                "Available" => !info.installed,
                "Disabled" => info.installed && !info.enabled,
                _ => true,
            };
            if !filter_ok {
                return false;
            }
            if q.is_empty() {
                return true;
            }
            info.name.to_lowercase().contains(&q)
                || info.id.to_lowercase().contains(&q)
                || info.description.to_lowercase().contains(&q)
                || info.source_name.to_lowercase().contains(&q)
        })
        .collect();

    let to_item = |info: &catalog::MarketplacePluginInfo| {
        let status = if info.installed {
            if !info.enabled {
                "Disabled"
            } else if info.update_available.is_some() {
                "Update"
            } else {
                "Installed"
            }
        } else {
            "Available"
        };
        let subtitle = if info.description.is_empty() {
            if info.version.is_empty() {
                info.source_name.clone()
            } else {
                format!("v{} · {}", info.version, info.source_name)
            }
        } else if info.version.is_empty() {
            info.description.clone()
        } else {
            format!("v{} · {} · {}", info.version, info.source_name, info.description)
        };
        ResultItem {
            id: format!("mp:{}", info.id),
            title: info.name.clone(),
            subtitle,
            icon: String::new(),
            glyph: if info.glyph.is_empty() {
                "\u{f1e6}".to_string()
            } else {
                info.glyph.clone()
            },
            keywords: info.description.clone(),
            expression: String::new(),
            type_label: status.to_string(),
            action_type: "mp_plugin".to_string(),
            action_value: info.id.clone(),
            is_favorite: false,
            is_header: false,
        }
    };

    let installed: Vec<ResultItem> = filtered
        .iter()
        .filter(|i| i.installed)
        .map(|i| to_item(i))
        .collect();
    let available: Vec<ResultItem> = filtered
        .iter()
        .filter(|i| !i.installed)
        .map(|i| to_item(i))
        .collect();

    let mut out = Vec::new();
    if !installed.is_empty() {
        out.push(ResultItem::new_header("Installed Plugins"));
        out.extend(installed);
    }
    if !available.is_empty() {
        out.push(ResultItem::new_header("Available in Catalogs"));
        out.extend(available);
    }
    out
}

fn mp_footer_summary(all: &[catalog::MarketplacePluginInfo]) -> String {
    let installed_cnt = all.iter().filter(|i| i.installed).count();
    format!("{} plugins ({} installed)", all.len(), installed_cnt)
}

fn mp_detail_primary_label(info: &catalog::MarketplacePluginInfo) -> &'static str {
    if info.installed {
        if info.enabled {
            "Open Plugin"
        } else {
            "Enable Plugin"
        }
    } else {
        "Install Plugin"
    }
}

fn spawn_mp_job<F, C>(
    search: &Rc<SearchInput>,
    footer: &Rc<FooterBar>,
    pending_msg: &str,
    work: F,
    on_done: C,
) where
    F: FnOnce() -> Result<String, String> + Send + 'static,
    C: FnOnce(Result<String, String>) + 'static,
{
    search.set_loading(true);
    footer.details_label.set_text(pending_msg);
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(work());
    });
    let s_ref = Rc::clone(search);
    let mut done_opt = Some(on_done);
    let mut attempts = 0usize;
    glib::timeout_add_local(Duration::from_millis(16), move || {
        attempts += 1;
        if let Ok(res) = rx.try_recv() {
            s_ref.set_loading(false);
            if let Some(cb) = done_opt.take() {
                cb(res);
            }
            return glib::ControlFlow::Break;
        }
        if attempts > 3750 {
            s_ref.set_loading(false);
            if let Some(cb) = done_opt.take() {
                cb(Err("Catalog operation timed out".to_string()));
            }
            return glib::ControlFlow::Break;
        }
        glib::ControlFlow::Continue
    });
}

fn copy_to_clipboard(_window: &gtk4::ApplicationWindow, text: &str) {
    backend::copy_text_clipboard(text);
}

fn read_from_clipboard() -> Option<String> {
    backend::read_text_clipboard()
}

fn selected_item_text(item: &ResultItem) -> String {
    if !item.expression.is_empty() {
        item.expression.clone()
    } else if !item.action_value.is_empty() {
        item.action_value.clone()
    } else {
        item.title.clone()
    }
}

fn apply_input_text_and_suppress(
    search: &SearchInput,
    suppress: &Cell<bool>,
    new_text: Option<&str>,
    suppress_change: Option<bool>,
) {
    if let Some(txt) = new_text {
        let prev = suppress.get();
        if suppress_change.is_some() {
            suppress.set(true);
        }
        search.set_text(txt);
        suppress.set(suppress_change.unwrap_or(prev));
    } else if let Some(sup) = suppress_change {
        suppress.set(sup);
    }
}

fn apply_input_response_ui(
    search: &SearchInput,
    footer: &FooterBar,
    resp: &input_plugin::InputKeyResponse,
    fallback_cursor: Option<i32>,
) {
    footer.set_mode_badge(
        resp.badge
            .as_ref()
            .map(|b| (b.label.as_str(), b.style.as_str(), b.tooltip.as_deref())),
    );
    search.apply_input_state(
        &resp.mode,
        resp.cursor_style.as_deref(),
        resp.cursor.or(fallback_cursor),
        resp.selection.as_deref(),
    );
}

fn ex_items_to_result_items(items: &[serde_json::Value]) -> Vec<ResultItem> {
    items
        .iter()
        .filter_map(|v| {
            let cmd = v.get("cmd")?.as_str()?;
            let title = v.get("title").and_then(|x| x.as_str()).unwrap_or(cmd);
            let subtitle = v.get("subtitle").and_then(|x| x.as_str()).unwrap_or("");
            let kind = v.get("kind").and_then(|x| x.as_str()).unwrap_or("command");
            Some(ResultItem {
                id: format!("ex:{}", cmd),
                title: title.to_string(),
                subtitle: subtitle.to_string(),
                icon: String::new(),
                glyph: "\u{f120}".to_string(),
                keywords: String::new(),
                expression: String::new(),
                type_label: if kind == "host" { "Host" } else { "Ex" }.to_string(),
                action_type: "ex_noop".to_string(),
                action_value: cmd.to_string(),
                is_favorite: false,
                is_header: false,
            })
        })
        .collect()
}

use backend::{is_backend_query, resolve_howto_plugin_id};
use config::open_config_in_editor as open_settings;

fn empty_hint_for_plugin(plugin_id: &str) -> &'static str {
    match plugin_id {
        "web" => "Type to search the web",
        "math" | "calculator" => "Type a calculation to begin",
        "windows" => "No open windows",
        "files" => "This folder is empty",
        "clipboard" => "No clipboard items",
        "emoji" => "No matching emoji",
        "marketplace" => "No matching plugins",
        _ => "No matching results",
    }
}

fn placeholder_for_plugin(plugin_id: &str) -> String {
    if plugin_id.starts_with("mp_detail:") {
        return "Plugin details".to_string();
    }
    match plugin_id {
        "clipboard" => "Search clipboard\u{2026}".to_string(),
        "windows" => "Switch to window\u{2026}".to_string(),
        "emoji" => "Search emoji\u{2026}".to_string(),
        "files" => "Filter files\u{2026}".to_string(),
        "math" | "calculator" => "Type a calculation\u{2026}".to_string(),
        "web" => "Search the web\u{2026}".to_string(),
        "marketplace" => "Search plugins\u{2026}".to_string(),
        _ => format!("Search {}\u{2026}", plugin_id),
    }
}

fn build_action_menu_entries(
    active_pid: Option<&str>,
    is_howto_open: bool,
    has_howto: bool,
    detail_info_opt: Option<&catalog::MarketplacePluginInfo>,
    mp_selected_info_opt: Option<&catalog::MarketplacePluginInfo>,
    selected_opt: Option<&ResultItem>,
) -> Vec<ActionEntry> {
    let mut entries = Vec::new();

    if is_howto_open {
        entries.push(ActionEntry {
            id: "toggle_howto".into(),
            title: "Hide Guide (HOWTO.md)".into(),
            glyph: "\u{f02d}".into(),
            shortcuts: vec!["Esc".into()],
            is_separator: false,
        });
        entries.push(ActionEntry::separator());
        entries.push(ActionEntry {
            id: "settings".into(),
            title: "Edit YAML Settings".into(),
            glyph: "\u{f013}".into(),
            shortcuts: vec!["\u{2303}".into(), ",".into()],
            is_separator: false,
        });
        return entries;
    }

    if let Some(info) = detail_info_opt {
        entries.push(ActionEntry {
            id: "mp_detail_primary".into(),
            title: mp_detail_primary_label(info).into(),
            glyph: if info.installed && info.enabled {
                "\u{f054}".into()
            } else if info.installed {
                "\u{f011}".into()
            } else {
                "\u{f019}".into()
            },
            shortcuts: vec!["↩".into()],
            is_separator: false,
        });
        entries.push(ActionEntry::separator());
        if has_howto {
            entries.push(ActionEntry {
                id: "toggle_howto".into(),
                title: "Show Guide (HOWTO.md)".into(),
                glyph: "\u{f02d}".into(),
                shortcuts: vec![],
                is_separator: false,
            });
        }
        if info.installed {
            entries.push(ActionEntry {
                id: "mp_toggle_enable".into(),
                title: if info.enabled {
                    "Disable Plugin".into()
                } else {
                    "Enable Plugin".into()
                },
                glyph: "\u{f011}".into(),
                shortcuts: vec![],
                is_separator: false,
            });
        }
        entries.push(ActionEntry {
            id: "mp_refresh".into(),
            title: "Refresh Catalogs".into(),
            glyph: "\u{f021}".into(),
            shortcuts: vec![],
            is_separator: false,
        });
        entries.push(ActionEntry::separator());
    } else if let Some(selected) = selected_opt {
        let (primary_title, primary_glyph) = match selected.action_type.as_str() {
            "app" => ("Open Application", "\u{f35d}"),
            "plugin" | "mode" => ("Open Plugin", "\u{f054}"),
            "marketplace" => ("Open Marketplace", "\u{f290}"),
            "mp_plugin" => ("View Details", "\u{f054}"),
            "copy" | "clip" => ("Copy", "\u{f0c5}"),
            "focus" => ("Focus Window", "\u{f2d0}"),
            "web" => ("Search Google", "\u{f1a0}"),
            _ => ("Open / Run", "\u{f35d}"),
        };
        entries.push(ActionEntry {
            id: "primary".into(),
            title: primary_title.into(),
            glyph: primary_glyph.into(),
            shortcuts: vec!["↩".into()],
            is_separator: false,
        });

        entries.push(ActionEntry::separator());

        if has_howto {
            entries.push(ActionEntry {
                id: "toggle_howto".into(),
                title: "Show Guide (HOWTO.md)".into(),
                glyph: "\u{f02d}".into(),
                shortcuts: vec![],
                is_separator: false,
            });
            entries.push(ActionEntry::separator());
        }

        if selected.action_type == "mp_plugin" {
            if let Some(info) = mp_selected_info_opt {
                if info.installed {
                    entries.push(ActionEntry {
                        id: "mp_toggle_enable".into(),
                        title: if info.enabled {
                            "Disable Plugin".into()
                        } else {
                            "Enable Plugin".into()
                        },
                        glyph: "\u{f011}".into(),
                        shortcuts: vec![],
                        is_separator: false,
                    });
                }
            }
            entries.push(ActionEntry {
                id: "mp_refresh".into(),
                title: "Refresh Catalogs".into(),
                glyph: "\u{f021}".into(),
                shortcuts: vec![],
                is_separator: false,
            });
            entries.push(ActionEntry::separator());
        }

        entries.push(ActionEntry {
            id: "copy_name".into(),
            title: "Copy Name".into(),
            glyph: "\u{f0c5}".into(),
            shortcuts: vec!["\u{2303}".into(), "\u{21e7}".into(), "C".into()],
            is_separator: false,
        });

        entries.push(ActionEntry {
            id: "copy_id".into(),
            title: "Copy Result ID".into(),
            glyph: "\u{f0c5}".into(),
            shortcuts: vec!["\u{2303}".into(), "\u{21e7}".into(), "I".into()],
            is_separator: false,
        });

        let fav_label = if selected.is_favorite {
            "Remove from Favorites"
        } else {
            "Add to Favorites"
        };
        entries.push(ActionEntry {
            id: "toggle_fav".into(),
            title: fav_label.into(),
            glyph: "\u{f005}".into(),
            shortcuts: vec!["\u{2303}".into(), "D".into()],
            is_separator: false,
        });

        if selected.action_type == "app" {
            entries.push(ActionEntry {
                id: "copy_desktop_id".into(),
                title: "Copy Desktop ID".into(),
                glyph: "\u{f0c5}".into(),
                shortcuts: vec!["\u{2303}".into(), "\u{21e7}".into(), "D".into()],
                is_separator: false,
            });
        } else if !selected.action_value.is_empty() {
            entries.push(ActionEntry {
                id: "copy_path".into(),
                title: "Copy Value".into(),
                glyph: "\u{f0c5}".into(),
                shortcuts: vec!["\u{2303}".into(), "C".into()],
                is_separator: false,
            });
        }

        let item_text = selected_item_text(selected);
        if !item_text.is_empty() {
            entries.push(ActionEntry {
                id: "yank_value".into(),
                title: "Yank Value to Register".into(),
                glyph: "\u{f0c5}".into(),
                shortcuts: vec![],
                is_separator: false,
            });
            entries.push(ActionEntry {
                id: "insert_to_input".into(),
                title: "Insert Value into Input Bar".into(),
                glyph: "\u{f044}".into(),
                shortcuts: vec![],
                is_separator: false,
            });
            entries.push(ActionEntry {
                id: "pipe_to_plugin".into(),
                title: "Pipe Value to Plugin\u{2026}".into(),
                glyph: "\u{f120}".into(),
                shortcuts: vec![],
                is_separator: false,
            });
        }

        entries.push(ActionEntry::separator());
    } else if has_howto && active_pid.is_some() {
        entries.push(ActionEntry {
            id: "toggle_howto".into(),
            title: "Show Guide (HOWTO.md)".into(),
            glyph: "\u{f02d}".into(),
            shortcuts: vec![],
            is_separator: false,
        });
        entries.push(ActionEntry::separator());
    }

    entries.push(ActionEntry {
        id: "settings".into(),
        title: "Edit YAML Settings".into(),
        glyph: "\u{f013}".into(),
        shortcuts: vec!["\u{2303}".into(), ",".into()],
        is_separator: false,
    });

    entries
}

fn main() {
    // Use hardware GL renderer to skip slow cold Vulkan shader compilation
    // while keeping CSS backdrop-filter blur GPU-accelerated (Cairo falls back to CPU blur)
    if std::env::var_os("GSK_RENDERER").is_none() {
        std::env::set_var("GSK_RENDERER", "gl");
    }

    let app = Application::builder()
        .application_id("com.kabil.kite.shell")
        .flags(gtk4::gio::ApplicationFlags::NON_UNIQUE)
        .build();

    app.connect_activate(|app| {
        let cfg = Rc::new(RefCell::new(config::load_config()));
        theme::apply_theme(&cfg.borrow());

        let loaded_favs = favorites::load_favorites();
        let initial_favs = if loaded_favs.is_empty() {
            cfg.borrow().favorites.clone()
        } else {
            loaded_favs
        };
        let favorites_data = Rc::new(RefCell::new(initial_favs));

        let cached_apps = apps::load_cached_desktop_applications();
        let had_cache = cached_apps.is_some();
        let apps_data = Rc::new(RefCell::new(cached_apps.unwrap_or_default()));
        let commands_data = Rc::new(RefCell::new(commands::get_all_commands(Some(&cfg.borrow()))));

        // Navigation stage stack: root stays intact in content_stack page "root"
        let stages: Rc<RefCell<Vec<Stage>>> = Rc::new(RefCell::new(Vec::new()));
        let root_query: Rc<RefCell<String>> = Rc::new(RefCell::new(String::new()));
        let suppress_change = Rc::new(Cell::new(false));
        let input_plugin_rc: Rc<RefCell<Option<input_plugin::InputPluginClient>>> =
            Rc::new(RefCell::new(input_plugin::InputPluginClient::spawn_if_enabled(Some(
                &cfg.borrow(),
            ))));
        let pre_ex_items: Rc<RefCell<Option<(Vec<ResultItem>, ViewMode)>>> =
            Rc::new(RefCell::new(None));
        let pending_pipe_value: Rc<RefCell<String>> = Rc::new(RefCell::new(String::new()));

        let window = Rc::new(ui::build_layer_window(app, &cfg.borrow()));

        // Main layout container
        let panel = Box::new(Orientation::Vertical, 0);
        panel.add_css_class("main-panel");
        panel.set_hexpand(true);
        panel.set_vexpand(true);

        // Search bar
        let search_input = Rc::new(SearchInput::new(&cfg.borrow()));
        panel.append(search_input.widget());

        // Stage Stack (instant transitions, never overwrites root list!)
        let content_stack = Stack::new();
        content_stack.set_transition_type(StackTransitionType::None);
        content_stack.set_hexpand(true);
        content_stack.set_vexpand(true);

        let root_list = Rc::new(ResultList::new());
        content_stack.add_named(root_list.widget(), Some("root"));
        content_stack.set_visible_child(root_list.widget());

        let howto_view = Rc::new(MarkdownView::new());
        howto_view.apply_theme(&cfg.borrow());
        content_stack.add_named(howto_view.widget(), Some("howto"));
        let howto_open: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));

        panel.append(&content_stack);

        // Footer bar
        let footer_bar = Rc::new(FooterBar::new(&cfg.borrow()));
        panel.append(footer_bar.widget());

        // Overlay for Ctrl+K ActionPanel
        let overlay = gtk4::Overlay::new();
        overlay.set_child(Some(&panel));

        let action_panel = Rc::new(ActionPanel::new());
        action_panel.widget().set_halign(gtk4::Align::End);
        action_panel.widget().set_valign(gtk4::Align::End);
        overlay.add_overlay(action_panel.widget());
        action_panel.setup_navigation();

        let search_focus_ref = Rc::clone(&search_input);
        let howto_focus_ref = Rc::clone(&howto_view);
        let howto_open_focus = Rc::clone(&howto_open);
        action_panel.set_on_close(move || {
            if howto_open_focus.borrow().is_some() {
                howto_focus_ref.text_view.grab_focus();
            } else {
                search_focus_ref.grab_focus();
            }
        });

        let click_outside = gtk4::GestureClick::new();
        let ap_click_ref = Rc::clone(&action_panel);
        let actions_btn_ref = footer_bar.actions_btn.clone();
        let panel_ref = panel.clone();
        click_outside.connect_pressed(move |_, _, x, y| {
            if ap_click_ref.is_open() {
                if let Some(bounds) = actions_btn_ref.compute_bounds(&panel_ref) {
                    let pt = gtk4::graphene::Point::new(x as f32, y as f32);
                    if bounds.contains_point(&pt) {
                        return;
                    }
                }
                ap_click_ref.close();
            }
        });
        panel.add_controller(click_outside);

        window.set_child(Some(&overlay));

        let favs_count = favorites_data.borrow().len();
        let apps_count = apps_data.borrow().len();
        let default_summary = format!("{} favorites · {} applications", favs_count, apps_count);

        // Initial root result display
        {
            let current_cfg = cfg.borrow();
            let apps_borrow = apps_data.borrow();
            let cmds_borrow = commands_data.borrow();
            let favs_borrow = favorites_data.borrow();
            let initial_items = ranking::rank_items(
                "",
                &apps_borrow,
                &cmds_borrow,
                &favs_borrow,
                current_cfg.results.limit,
            );
            root_list.set_items(initial_items, &current_cfg);
            footer_bar.update_for_item(root_list.selected_item().as_ref(), &default_summary);
        }

        // Wire root_list selection -> footer
        {
            let footer_sel = Rc::clone(&footer_bar);
            let stages_sel = Rc::clone(&stages);
            let sum_sel = default_summary.clone();
            root_list.connect_selection_changed(move |item_opt| {
                if stages_sel.borrow().is_empty() {
                    footer_sel.update_for_item(item_opt.as_ref(), &sum_sel);
                }
            });
        }

        // Shared root + theme reload helper (used by config watcher & Marketplace)
        let reload_commands_and_root: Rc<dyn Fn()> = {
            let cfg_clone = Rc::clone(&cfg);
            let root_list_reload = Rc::clone(&root_list);
            let apps_clone = Rc::clone(&apps_data);
            let commands_clone = Rc::clone(&commands_data);
            let favs_clone = Rc::clone(&favorites_data);
            let root_q_reload = Rc::clone(&root_query);
            let ip_reload = Rc::clone(&input_plugin_rc);
            let stages_reload = Rc::clone(&stages);
            let search_reload = Rc::clone(&search_input);
            let footer_reload = Rc::clone(&footer_bar);
            let howto_reload = Rc::clone(&howto_view);
            Rc::new(move || {
                let updated = config::load_config();
                theme::apply_theme(&updated);
                howto_reload.apply_theme(&updated);
                *cfg_clone.borrow_mut() = updated.clone();
                let new_cmds = commands::get_all_commands(Some(&updated));
                *commands_clone.borrow_mut() = new_cmds;
                let apps = apps_clone.borrow();
                let cmds = commands_clone.borrow();
                let favs = favs_clone.borrow();
                let q = root_q_reload.borrow().clone();
                let mut items = ranking::rank_items(&q, &apps, &cmds, &favs, updated.results.limit);
                ranking::append_web_fallbacks(&mut items, &q);
                root_list_reload.set_items(items, &updated);

                // Re-sync active input plugin after config reload
                let new_client = input_plugin::InputPluginClient::spawn_if_enabled(Some(&updated));
                *ip_reload.borrow_mut() = new_client;
                if let Some(ref mut client) = *ip_reload.borrow_mut() {
                    let (sid, is_grid) = stages_reload
                        .try_borrow()
                        .ok()
                        .and_then(|st| st.last().map(|s| (s.plugin_id.clone(), s.list.is_grid())))
                        .unwrap_or_else(|| ("root".to_string(), root_list_reload.is_grid()));
                    let cur_text = search_reload.text();
                    let cur_pos = search_reload.cursor_position();
                    if let Ok(resp) = client.notify_stage(&sid, is_grid, &cur_text, cur_pos) {
                        apply_input_response_ui(
                            &search_reload,
                            &footer_reload,
                            &resp,
                            Some(cur_pos),
                        );
                    }
                } else {
                    footer_reload.set_mode_badge(None);
                    search_reload.set_input_cursor_mode("insert", Some("caret"), None);
                    search_reload.clear_selection();
                }
            })
        };

        // Defer live config file watcher setup until after first paint
        let watcher_holder: Rc<RefCell<Option<_>>> = Rc::new(RefCell::new(None));
        {
            let reload_watcher = Rc::clone(&reload_commands_and_root);
            let watcher_holder_c = Rc::clone(&watcher_holder);
            glib::idle_add_local_once(move || {
                *watcher_holder_c.borrow_mut() = watcher::start_config_watcher(move || {
                    reload_watcher();
                });
            });
        }

        // Refresh .desktop app index off the main thread after window.present()
        {
            let apps_bg = Rc::clone(&apps_data);
            let cmds_bg = Rc::clone(&commands_data);
            let favs_bg = Rc::clone(&favorites_data);
            let cfg_bg = Rc::clone(&cfg);
            let list_bg = Rc::clone(&root_list);
            let rq_bg = Rc::clone(&root_query);
            let stages_bg = Rc::clone(&stages);
            let footer_bg = Rc::clone(&footer_bar);
            let favs_count_bg = favorites_data.borrow().len();
            glib::idle_add_local_once(move || {
                let (tx, rx) = mpsc::channel();
                std::thread::spawn(move || {
                    let _ = tx.send(apps::scan_desktop_applications());
                });
                glib::timeout_add_local(Duration::from_millis(16), move || {
                    if let Ok(fresh_apps) = rx.try_recv() {
                        let new_cnt = fresh_apps.len();
                        let old_ids: Vec<String> = apps_bg.borrow().iter().map(|a| a.id.clone()).collect();
                        let new_ids: Vec<String> = fresh_apps.iter().map(|a| a.id.clone()).collect();
                        *apps_bg.borrow_mut() = fresh_apps;
                        if !had_cache || old_ids != new_ids {
                            let cur_q = rq_bg.borrow().clone();
                            let c = cfg_bg.borrow();
                            let cmds = cmds_bg.borrow();
                            let favs = favs_bg.borrow();
                            let mut items =
                                ranking::rank_items(&cur_q, &apps_bg.borrow(), &cmds, &favs, c.results.limit);
                            ranking::append_web_fallbacks(&mut items, &cur_q);
                            list_bg.set_items(items, &c);
                            if stages_bg.borrow().is_empty() {
                                let sum = format!("{} favorites · {} applications", favs_count_bg, new_cnt);
                                footer_bg.update_for_item(list_bg.selected_item().as_ref(), &sum);
                            }
                        }
                        return glib::ControlFlow::Break;
                    }
                    glib::ControlFlow::Continue
                });
            });
        }

        // Generation counters (never call SourceId::remove)
        let query_gen = Rc::new(Cell::new(0u64));
        let debounce_gen = Rc::new(Cell::new(0u64));
        let clip_preview_gen = Rc::new(Cell::new(0u64));

        // Dropdown filter handler -> filters active stage if clipboard or marketplace
        {
            let stages_cf = Rc::clone(&stages);
            let cfg_cf = Rc::clone(&cfg);
            let footer_cf = Rc::clone(&footer_bar);
            let search_cf = Rc::clone(&search_input);
            let sum_cf = default_summary.clone();
            search_input.connect_clip_filter_changed(move |filter_idx| {
                enum FilterTarget {
                    Clip(Rc<ResultList>, Rc<RefCell<Vec<ResultItem>>>, &'static str),
                    Mp(
                        Rc<ResultList>,
                        Rc<RefCell<Vec<catalog::MarketplacePluginInfo>>>,
                        Option<Rc<MarketplacePanel>>,
                        &'static str,
                    ),
                }
                let target_opt = {
                    let mut st_mut = stages_cf.borrow_mut();
                    st_mut.last_mut().and_then(|st| {
                        if st.plugin_id == "clipboard" {
                            let filter = ui::search_input::CLIP_FILTERS
                                .get(filter_idx)
                                .copied()
                                .unwrap_or("All Types");
                            st.clip_filter_idx = filter_idx as u32;
                            Some(FilterTarget::Clip(
                                Rc::clone(&st.list),
                                Rc::clone(&st.clip_all_items),
                                filter,
                            ))
                        } else if st.plugin_id == "marketplace" {
                            let filter = ui::search_input::MARKETPLACE_FILTERS
                                .get(filter_idx)
                                .copied()
                                .unwrap_or("All Plugins");
                            st.clip_filter_idx = filter_idx as u32;
                            Some(FilterTarget::Mp(
                                Rc::clone(&st.list),
                                Rc::clone(&st.mp_all_items),
                                st._marketplace.clone(),
                                filter,
                            ))
                        } else {
                            None
                        }
                    })
                };
                match target_opt {
                    Some(FilterTarget::Clip(list_rc, all_items_rc, filter)) => {
                        let filtered: Vec<ResultItem> = all_items_rc
                            .borrow()
                            .iter()
                            .filter(|it| clip_matches(it, filter))
                            .cloned()
                            .collect();
                        let count = filtered.len();
                        list_rc.set_items(filtered, &cfg_cf.borrow());
                        if count == 0 {
                            footer_cf.update_for_item(None, "No matching clipboard entries");
                        } else {
                            footer_cf.update_for_item(list_rc.selected_item().as_ref(), &sum_cf);
                        }
                        search_cf.grab_focus();
                    }
                    Some(FilterTarget::Mp(list_rc, all_mp_rc, mp_opt, filter)) => {
                        let q = search_cf.text();
                        let all_mp = all_mp_rc.borrow();
                        let filtered = mp_build_list_items(&all_mp, filter, &q);
                        let summary = mp_footer_summary(&all_mp);
                        let count = filtered.len();
                        list_rc.set_items(filtered, &cfg_cf.borrow());
                        if count == 0 {
                            if let Some(mp) = mp_opt.as_ref() {
                                mp.show_empty("No matching plugins");
                            }
                            footer_cf.update_for_item(None, "No matching plugins");
                        } else {
                            let sel = list_rc.selected_item();
                            if let (Some(mp), Some(it)) = (mp_opt.as_ref(), sel.as_ref()) {
                                if let Some(info) = all_mp.iter().find(|i| i.id == it.action_value) {
                                    mp.show_plugin(info);
                                }
                            }
                            footer_cf.update_for_item(sel.as_ref(), &summary);
                        }
                        search_cf.grab_focus();
                    }
                    None => {}
                }
            });
        }

        // Shared query runner targeting a specific stage's ResultList
        let run_stage_query = {
            let gen_rc = Rc::clone(&query_gen);
            let cfg_rc = Rc::clone(&cfg);
            let search_rc = Rc::clone(&search_input);
            let footer_rc = Rc::clone(&footer_bar);
            let summary_c = default_summary.clone();
            move |plugin_id: String,
                  subquery: String,
                  dir_opt: Option<String>,
                  target_list: Rc<ResultList>,
                  clip_store: Rc<RefCell<Vec<ResultItem>>>| {
                let gen = gen_rc.get() + 1;
                gen_rc.set(gen);
                search_rc.set_loading(true);

                let q_full = if subquery.trim().is_empty() {
                    format!("plugin:{}", plugin_id)
                } else {
                    format!("plugin:{} {}", plugin_id, subquery.trim())
                };
                let cfg_snap = cfg_rc.borrow().clone();

                let (tx, rx) = mpsc::channel::<Result<Vec<ResultItem>, String>>();
                std::thread::spawn(move || {
                    let res = backend::query_backend_with_dir(
                        &q_full,
                        &cfg_snap,
                        dir_opt.as_deref(),
                    );
                    let _ = tx.send(res);
                });

                let list_dest = Rc::clone(&target_list);
                let gen_dest = Rc::clone(&gen_rc);
                let cfg_dest = Rc::clone(&cfg_rc);
                let s_ref = Rc::clone(&search_rc);
                let f_ref = Rc::clone(&footer_rc);
                let sum = summary_c.clone();
                let pid_mode = plugin_id.clone();
                let mut attempts = 0;
                glib::timeout_add_local(Duration::from_millis(25), move || {
                    if gen_dest.get() != gen {
                        return glib::ControlFlow::Break;
                    }
                    attempts += 1;
                    if let Ok(res) = rx.try_recv() {
                        s_ref.set_loading(false);
                        match res {
                            Ok(items) => {
                                let final_items = if pid_mode == "clipboard" {
                                    *clip_store.borrow_mut() = items.clone();
                                    let filter = s_ref.current_clip_filter();
                                    items
                                        .into_iter()
                                        .filter(|it| clip_matches(it, filter))
                                        .collect()
                                } else {
                                    items
                                };
                                let count = final_items.len();
                                let mode = if pid_mode == "emoji" {
                                    ViewMode::EmojiGrid
                                } else if pid_mode == "hyprland-wallpapers" {
                                    ViewMode::GalleryGrid
                                } else {
                                    ViewMode::List
                                };
                                list_dest.set_items_with_mode(final_items, &cfg_dest.borrow(), mode);
                                if count == 0 {
                                    f_ref.update_for_item(None, "No results");
                                } else {
                                    f_ref.update_for_item(list_dest.selected_item().as_ref(), &sum);
                                }
                            }
                            Err(err) => {
                                list_dest.set_items(Vec::new(), &cfg_dest.borrow());
                                f_ref.details_label.set_text(&err);
                            }
                        }
                        return glib::ControlFlow::Break;
                    }
                    if attempts > 240 {
                        s_ref.set_loading(false);
                        f_ref.details_label.set_text("Plugin query timed out");
                        return glib::ControlFlow::Break;
                    }
                    glib::ControlFlow::Continue
                });
            }
        };

        // Shared activation dispatcher (recursively bound via Rc<RefCell<Option<Rc<dyn Fn(ResultItem)>>>>)
        let activate_slot: Rc<RefCell<Option<Rc<dyn Fn(ResultItem)>>>> = Rc::new(RefCell::new(None));

        // Helper to push a new stage overlay onto content_stack (zero overwrite of root!)
        let push_stage = {
            let stages_rc = Rc::clone(&stages);
            let stack_rc = content_stack.clone();
            let search_rc = Rc::clone(&search_input);
            let suppress_rc = Rc::clone(&suppress_change);
            let footer_rc = Rc::clone(&footer_bar);
            let cfg_rc = Rc::clone(&cfg);
            let clip_gen_rc = Rc::clone(&clip_preview_gen);
            let act_slot = Rc::clone(&activate_slot);
            let run_q = run_stage_query.clone();
            let reload_root_rc = Rc::clone(&reload_commands_and_root);
            let sum_c = default_summary.clone();
            let ip_push = Rc::clone(&input_plugin_rc);
            let howto_open_push = Rc::clone(&howto_open);
            move |plugin_id: String,
                  initial_query: String,
                  dir_path: PathBuf,
                  preloaded_items: Option<Vec<ResultItem>>| {
                *howto_open_push.borrow_mut() = None;
                search_rc.widget().set_visible(true);
                footer_rc.primary_btn.set_visible(true);
                // Save current query into top stage if any
                if let Some(top) = stages_rc.borrow_mut().last_mut() {
                    top.query = search_rc.text();
                }

                let stage_list = Rc::new(ResultList::new());
                stage_list.set_empty_hint(Some(empty_hint_for_plugin(&plugin_id)));
                let clip_store = Rc::new(RefCell::new(Vec::<ResultItem>::new()));
                let is_clip = plugin_id == "clipboard";
                let is_mp = plugin_id == "marketplace";
                let detail_pid = plugin_id.strip_prefix("mp_detail:").map(str::to_string);
                let is_mp_detail = detail_pid.is_some();
                let mp_store = Rc::new(RefCell::new(if is_mp || is_mp_detail {
                    catalog::load_marketplace_snapshot()
                } else {
                    Vec::new()
                }));

                let (widget, detail_opt, mp_opt, mp_sync_opt): (
                    Widget,
                    Option<Rc<DetailPanel>>,
                    Option<Rc<MarketplacePanel>>,
                    Option<Rc<dyn Fn(Option<&str>, Option<&str>)>>,
                ) = if is_clip {
                    let paned = Paned::new(Orientation::Horizontal);
                    paned.set_hexpand(true);
                    paned.set_vexpand(true);
                    paned.set_shrink_start_child(false);
                    paned.set_shrink_end_child(false);
                    paned.set_start_child(Some(stage_list.widget()));
                    let det = Rc::new(DetailPanel::new());
                    det.show_clip_message("Loading preview\u{2026}");
                    paned.set_end_child(Some(det.widget()));
                    paned.set_position(cfg_rc.borrow().window.width * 3 / 8);
                    (paned.upcast::<Widget>(), Some(det), None, None)
                } else if let Some(ref target_pid) = detail_pid {
                    let mp = Rc::new(MarketplacePanel::new());
                    let sync_mp: Rc<dyn Fn(Option<&str>, Option<&str>)> = {
                        let mp_store_s = Rc::clone(&mp_store);
                        let mp_panel_s = Rc::clone(&mp);
                        let stages_s = Rc::clone(&stages_rc);
                        let footer_s = Rc::clone(&footer_rc);
                        let cfg_s = Rc::clone(&cfg_rc);
                        let reload_s = Rc::clone(&reload_root_rc);
                        let pid_fixed = target_pid.clone();
                        Rc::new(move |preserve_id: Option<&str>, status_msg: Option<&str>| {
                            let target = preserve_id.unwrap_or(&pid_fixed);
                            reload_s();
                            let snap = catalog::load_marketplace_snapshot();
                            *mp_store_s.borrow_mut() = snap.clone();

                            let mut parent_sync: Option<(
                                Rc<ResultList>,
                                String,
                                &'static str,
                                String,
                            )> = None;
                            if let Ok(st_list) = stages_s.try_borrow() {
                                for st in st_list.iter() {
                                    if st.plugin_id == "marketplace" {
                                        *st.mp_all_items.borrow_mut() = snap.clone();
                                        let filter = ui::search_input::MARKETPLACE_FILTERS
                                            .get(st.clip_filter_idx as usize)
                                            .copied()
                                            .unwrap_or("All Plugins");
                                        parent_sync = Some((
                                            Rc::clone(&st.list),
                                            st.query.clone(),
                                            filter,
                                            format!("mp:{}", target),
                                        ));
                                    }
                                }
                            }
                            if let Some((plist, pq, pfilter, keep)) = parent_sync {
                                let pitems = mp_build_list_items(&snap, pfilter, &pq);
                                plist.set_items(pitems, &cfg_s.borrow());
                                let _ = plist.select_by_id(&keep);
                            }

                            if let Some(info) = snap.iter().find(|i| i.id == target) {
                                mp_panel_s.show_plugin(info);
                                footer_s.set_primary_label(mp_detail_primary_label(info));
                                footer_s.details_label.set_text(status_msg.unwrap_or(&info.name));
                            } else {
                                mp_panel_s.show_empty("Plugin no longer available");
                                footer_s.set_primary_label("Open");
                                if let Some(msg) = status_msg {
                                    footer_s.details_label.set_text(msg);
                                }
                            }
                        })
                    };

                    {
                        let search_f = Rc::clone(&search_rc);
                        mp.connect_return_focus(move || {
                            search_f.grab_focus();
                        });
                    }
                    {
                        let sync_c = Rc::clone(&sync_mp);
                        let footer_c = Rc::clone(&footer_rc);
                        mp.connect_toggle_enabled(move |id, enabled| {
                            match config::save_plugin_enabled(&id, enabled) {
                                Ok(()) => {
                                    let msg = if enabled {
                                        format!("Enabled {}", id)
                                    } else {
                                        format!("Disabled {}", id)
                                    };
                                    sync_c(Some(&id), Some(&msg));
                                }
                                Err(e) => footer_c.details_label.set_text(&e),
                            }
                        });
                    }
                    {
                        let sync_c = Rc::clone(&sync_mp);
                        let footer_c = Rc::clone(&footer_rc);
                        mp.connect_save_config(move |id, new_vals, defaults| {
                            match config::save_plugin_config_overrides(&id, &new_vals, &defaults) {
                                Ok(()) => {
                                    sync_c(Some(&id), Some(&format!("Saved {} settings", id)));
                                }
                                Err(e) => footer_c.details_label.set_text(&e),
                            }
                        });
                    }
                    {
                        let sync_c = Rc::clone(&sync_mp);
                        let footer_c = Rc::clone(&footer_rc);
                        mp.connect_reset_config(move |id| {
                            match config::reset_plugin_overrides(&id) {
                                Ok(()) => {
                                    sync_c(Some(&id), Some(&format!("Reset {} settings to defaults", id)));
                                }
                                Err(e) => footer_c.details_label.set_text(&e),
                            }
                        });
                    }
                    {
                        let sync_c = Rc::clone(&sync_mp);
                        let search_c = Rc::clone(&search_rc);
                        let footer_c = Rc::clone(&footer_rc);
                        mp.connect_install(move |target| {
                            let preserve = target
                                .split('/')
                                .next_back()
                                .unwrap_or(&target)
                                .to_string();
                            let target_bg = target.clone();
                            let sync_done = Rc::clone(&sync_c);
                            let footer_err = Rc::clone(&footer_c);
                            spawn_mp_job(
                                &search_c,
                                &footer_c,
                                &format!("Installing {}\u{2026}", target),
                                move || {
                                    let m = catalog::install_plugin(&target_bg)?;
                                    let missing_note = catalog::check_plugin_dependencies(&m.id)
                                        .ok()
                                        .filter(|r| !r.is_satisfied())
                                        .map(|r| {
                                            format!(
                                                " · missing deps: {} (run: kite plugin deps {} --install)",
                                                r.missing_summary(),
                                                m.id
                                            )
                                        })
                                        .unwrap_or_default();
                                    Ok(format!("Installed {} v{}{}", m.id, m.version, missing_note))
                                },
                                move |res| match res {
                                    Ok(msg) => sync_done(Some(&preserve), Some(&msg)),
                                    Err(err) => footer_err.details_label.set_text(&err),
                                },
                            );
                        });
                    }
                    {
                        let sync_c = Rc::clone(&sync_mp);
                        let search_c = Rc::clone(&search_rc);
                        let footer_c = Rc::clone(&footer_rc);
                        mp.connect_update(move |id| {
                            let id_bg = id.clone();
                            let id_keep = id.clone();
                            let sync_done = Rc::clone(&sync_c);
                            let footer_err = Rc::clone(&footer_c);
                            spawn_mp_job(
                                &search_c,
                                &footer_c,
                                &format!("Updating {}\u{2026}", id),
                                move || {
                                    catalog::update_plugins(Some(&id_bg))
                                        .map(|_| format!("Updated {}", id_bg))
                                },
                                move |res| match res {
                                    Ok(msg) => sync_done(Some(&id_keep), Some(&msg)),
                                    Err(err) => footer_err.details_label.set_text(&err),
                                },
                            );
                        });
                    }
                    {
                        let sync_c = Rc::clone(&sync_mp);
                        let search_c = Rc::clone(&search_rc);
                        let footer_c = Rc::clone(&footer_rc);
                        mp.connect_uninstall(move |id| {
                            let id_bg = id.clone();
                            let id_keep = id.clone();
                            let sync_done = Rc::clone(&sync_c);
                            let footer_err = Rc::clone(&footer_c);
                            spawn_mp_job(
                                &search_c,
                                &footer_c,
                                &format!("Uninstalling {}\u{2026}", id),
                                move || catalog::uninstall_plugin(&id_bg),
                                move |res| match res {
                                    Ok(msg) => sync_done(Some(&id_keep), Some(&msg)),
                                    Err(err) => footer_err.details_label.set_text(&err),
                                },
                            );
                        });
                    }
                    {
                        let sync_c = Rc::clone(&sync_mp);
                        let search_c = Rc::clone(&search_rc);
                        let footer_c = Rc::clone(&footer_rc);
                        let keep_pid = target_pid.clone();
                        mp.connect_refresh_catalogs(move || {
                            let sync_done = Rc::clone(&sync_c);
                            let footer_err = Rc::clone(&footer_c);
                            let pid_ref = keep_pid.clone();
                            spawn_mp_job(
                                &search_c,
                                &footer_c,
                                "Refreshing catalogs\u{2026}",
                                || {
                                    let res = catalog::refresh_sources(None)?;
                                    let total: usize = res.iter().map(|(_, n)| *n).sum();
                                    Ok(format!("Refreshed {} catalog(s) · {} plugins", res.len(), total))
                                },
                                move |res| match res {
                                    Ok(msg) => sync_done(Some(&pid_ref), Some(&msg)),
                                    Err(err) => footer_err.details_label.set_text(&err),
                                },
                            );
                        });
                    }

                    (mp.widget().clone().upcast::<Widget>(), None, Some(mp), Some(sync_mp))
                } else {
                    (stage_list.widget().clone().upcast::<Widget>(), None, None, None)
                };

                // Wire activation on this stage's ResultList
                {
                    let slot = Rc::clone(&act_slot);
                    stage_list.connect_activate(move |item| {
                        if let Some(cb) = slot.borrow().as_ref() {
                            cb(item);
                        }
                    });
                }

                // Wire selection_changed on this stage's ResultList
                {
                    let f_sel = Rc::clone(&footer_rc);
                    let sum_sel = sum_c.clone();
                    let det_opt = detail_opt.clone();
                    let mp_sel_opt = mp_opt.clone();
                    let mp_store_sel = Rc::clone(&mp_store);
                    let c_gen = Rc::clone(&clip_gen_rc);
                    let list_chk = Rc::clone(&stage_list);
                    stage_list.connect_selection_changed(move |item_opt| {
                        if let Some(mp) = mp_sel_opt.as_ref() {
                            let snap = mp_store_sel.borrow();
                            f_sel.update_for_item(item_opt.as_ref(), &mp_footer_summary(&snap));
                            if let Some(it) = item_opt {
                                if let Some(info) = snap.iter().find(|i| i.id == it.action_value) {
                                    mp.show_plugin(info);
                                } else {
                                    mp.show_empty("Plugin metadata unavailable");
                                }
                            } else {
                                mp.show_empty("Select a plugin to view or configure");
                            }
                            return;
                        }
                        f_sel.update_for_item(item_opt.as_ref(), &sum_sel);
                        if let Some(det) = det_opt.as_ref() {
                            if list_chk.is_grid() {
                                det.hide();
                                return;
                            }
                            let my_gen = c_gen.get() + 1;
                            c_gen.set(my_gen);
                            let Some(item) = item_opt else {
                                det.show_clip_message("Select clipboard item");
                                return;
                            };
                            det.show_clip_message("Loading preview\u{2026}");
                            let clip_id = item.action_value.clone();
                            let gen_check = Rc::clone(&c_gen);
                            let det_dest = Rc::clone(det);
                            glib::timeout_add_local_once(Duration::from_millis(15), move || {
                                if gen_check.get() != my_gen {
                                    return;
                                }
                                let (tx, rx) = mpsc::channel();
                                std::thread::spawn(move || {
                                    let _ = tx.send(backend::query_clip_preview(&clip_id));
                                });
                                let mut attempts = 0;
                                glib::timeout_add_local(Duration::from_millis(5), move || {
                                    if gen_check.get() != my_gen {
                                        return glib::ControlFlow::Break;
                                    }
                                    attempts += 1;
                                    if let Ok(res) = rx.try_recv() {
                                        match res {
                                            Ok(preview) => det_dest.show_clip_preview(&preview),
                                            Err(err) => det_dest.show_clip_message(&err),
                                        }
                                        return glib::ControlFlow::Break;
                                    }
                                    if attempts > 150 {
                                        det_dest.show_clip_message("Preview timed out");
                                        return glib::ControlFlow::Break;
                                    }
                                    glib::ControlFlow::Continue
                                });
                            });
                        }
                    });
                }

                let placeholder = if let Some(ref target_pid) = detail_pid {
                    let snap = mp_store.borrow();
                    snap.iter()
                        .find(|i| i.id == *target_pid)
                        .map(|i| i.name.clone())
                        .unwrap_or_else(|| placeholder_for_plugin(&plugin_id))
                } else {
                    placeholder_for_plugin(&plugin_id)
                };
                stack_rc.add_child(&widget);
                stack_rc.set_visible_child(&widget);

                let stage = Stage {
                    plugin_id: plugin_id.clone(),
                    placeholder: placeholder.clone(),
                    query: initial_query.clone(),
                    widget,
                    list: Rc::clone(&stage_list),
                    _detail: detail_opt,
                    _marketplace: mp_opt.clone(),
                    files_dir: dir_path.clone(),
                    clip_filter_idx: 0,
                    clip_all_items: Rc::clone(&clip_store),
                    mp_all_items: Rc::clone(&mp_store),
                    mp_sync: mp_sync_opt,
                };
                stages_rc.borrow_mut().push(stage);

                search_rc.set_clip_filter_visible(is_clip);
                search_rc.set_marketplace_filter_visible(is_mp);
                search_rc.set_editable(!is_mp_detail);
                suppress_rc.set(true);
                search_rc.set_submode(true, Some(&placeholder));
                search_rc.set_text(if is_mp_detail { "" } else { &initial_query });
                suppress_rc.set(false);
                search_rc.grab_focus();

                if let Some(ref mut client) = *ip_push.borrow_mut() {
                    let cur_text = search_rc.text();
                    let cur_pos = search_rc.cursor_position();
                    if let Ok(resp) =
                        client.notify_stage(&plugin_id, stage_list.is_grid(), &cur_text, cur_pos)
                    {
                        apply_input_response_ui(&search_rc, &footer_rc, &resp, Some(cur_pos));
                    }
                }

                if let Some(ref target_pid) = detail_pid {
                    let snap = mp_store.borrow();
                    search_rc.set_loading(false);
                    if let (Some(mp), Some(info)) =
                        (mp_opt.as_ref(), snap.iter().find(|i| i.id == *target_pid))
                    {
                        mp.show_plugin(info);
                        footer_rc.set_primary_label(mp_detail_primary_label(info));
                        footer_rc.details_label.set_text(&info.name);
                    } else {
                        if let Some(mp) = mp_opt.as_ref() {
                            mp.show_empty("Plugin not found");
                        }
                        footer_rc.set_primary_label("Open");
                        footer_rc.details_label.set_text("Plugin not found");
                    }
                    return;
                }

                if is_mp {
                    let snap = mp_store.borrow();
                    let items = mp_build_list_items(&snap, "All Plugins", &initial_query);
                    let count = items.len();
                    stage_list.set_items(items, &cfg_rc.borrow());
                    search_rc.set_loading(false);
                    if count == 0 {
                        footer_rc.update_for_item(None, &mp_footer_summary(&snap));
                    } else {
                        footer_rc.update_for_item(
                            stage_list.selected_item().as_ref(),
                            &mp_footer_summary(&snap),
                        );
                    }
                    return;
                }

                if let Some(items) = preloaded_items {
                    let mode = if plugin_id == "emoji" {
                        ViewMode::EmojiGrid
                    } else if plugin_id == "hyprland-wallpapers" {
                        ViewMode::GalleryGrid
                    } else {
                        ViewMode::List
                    };
                    stage_list.set_items_with_mode(items, &cfg_rc.borrow(), mode);
                    footer_rc.update_for_item(stage_list.selected_item().as_ref(), &sum_c);
                    return;
                }

                if plugin_id == "web" && initial_query.trim().is_empty() {
                    stage_list.set_items(Vec::new(), &cfg_rc.borrow());
                    search_rc.set_loading(false);
                    footer_rc.update_for_item(None, "Type to search Google");
                    return;
                }

                if (plugin_id == "math" || plugin_id == "calculator") && initial_query.trim().is_empty() {
                    stage_list.set_items(Vec::new(), &cfg_rc.borrow());
                    search_rc.set_loading(false);
                    footer_rc.update_for_item(None, "Type an equation, unit, currency, or date");
                    return;
                }

                if plugin_id == "web" && !initial_query.trim().is_empty() {
                    let immediate = ranking::make_web_fallback_items(&initial_query, false);
                    stage_list.set_items(immediate, &cfg_rc.borrow());
                    footer_rc.update_for_item(stage_list.selected_item().as_ref(), &sum_c);
                } else {
                    footer_rc.update_for_item(None, "Loading\u{2026}");
                }

                let dir_str = if plugin_id == "files" {
                    Some(dir_path.to_string_lossy().to_string())
                } else {
                    None
                };
                run_q(plugin_id, initial_query, dir_str, stage_list, clip_store);
            }
        };

        // Instant stage pop on Esc / Back (restores cached widget in <1ms, defers cleanup!)
        let pop_stage = {
            let stages_rc = Rc::clone(&stages);
            let stack_rc = content_stack.clone();
            let root_list_rc = Rc::clone(&root_list);
            let root_q_rc = Rc::clone(&root_query);
            let search_rc = Rc::clone(&search_input);
            let suppress_rc = Rc::clone(&suppress_change);
            let cfg_rc = Rc::clone(&cfg);
            let gen_rc = Rc::clone(&query_gen);
            let deb_rc = Rc::clone(&debounce_gen);
            let clip_gen_rc = Rc::clone(&clip_preview_gen);
            let footer_rc = Rc::clone(&footer_bar);
            let sum_c = default_summary.clone();
            let ip_pop = Rc::clone(&input_plugin_rc);
            let howto_open_pop = Rc::clone(&howto_open);
            move || -> bool {
                *howto_open_pop.borrow_mut() = None;
                search_rc.widget().set_visible(true);
                footer_rc.primary_btn.set_visible(true);
                let popped = stages_rc.borrow_mut().pop();
                let Some(old_stage) = popped else {
                    return false;
                };

                gen_rc.set(gen_rc.get() + 1);
                deb_rc.set(deb_rc.get() + 1);
                clip_gen_rc.set(clip_gen_rc.get() + 1);
                search_rc.set_loading(false);

                let prev_info = stages_rc.borrow().last().map(|prev| {
                    (
                        prev.widget.clone(),
                        prev.plugin_id.clone(),
                        prev.placeholder.clone(),
                        prev.query.clone(),
                        prev.clip_filter_idx,
                        Rc::clone(&prev.list),
                    )
                });

                if let Some((prev_w, prev_pid, prev_ph, prev_q, prev_cf, prev_list)) = prev_info {
                    stack_rc.set_visible_child(&prev_w);
                    search_rc.set_clip_filter_visible(prev_pid == "clipboard");
                    search_rc.set_marketplace_filter_visible(prev_pid == "marketplace");
                    let prev_is_detail = prev_pid.starts_with("mp_detail:");
                    search_rc.set_editable(!prev_is_detail);
                    if prev_pid == "clipboard" || prev_pid == "marketplace" {
                        search_rc.clip_filter.set_selected(prev_cf);
                    }
                    suppress_rc.set(true);
                    search_rc.set_submode(true, Some(&prev_ph));
                    search_rc.set_text(if prev_is_detail { "" } else { &prev_q });
                    suppress_rc.set(false);
                    footer_rc.update_for_item(prev_list.selected_item().as_ref(), &sum_c);
                } else {
                    stack_rc.set_visible_child(root_list_rc.widget());
                    search_rc.set_clip_filter_visible(false);
                    search_rc.set_marketplace_filter_visible(false);
                    search_rc.set_editable(true);
                    let ph = cfg_rc.borrow().search.placeholder.clone();
                    let rq = root_q_rc.borrow().clone();
                    suppress_rc.set(true);
                    search_rc.set_submode(false, Some(&ph));
                    search_rc.set_text(&rq);
                    suppress_rc.set(false);
                    footer_rc.update_for_item(root_list_rc.selected_item().as_ref(), &sum_c);
                }
                search_rc.grab_focus();

                if let Some(ref mut client) = *ip_pop.borrow_mut() {
                    let (sid, is_grid) = stages_rc
                        .borrow()
                        .last()
                        .map(|s| (s.plugin_id.clone(), s.list.is_grid()))
                        .unwrap_or_else(|| ("root".to_string(), root_list_rc.is_grid()));
                    let cur_text = search_rc.text();
                    let cur_pos = search_rc.cursor_position();
                    if let Ok(resp) = client.notify_stage(&sid, is_grid, &cur_text, cur_pos) {
                        apply_input_response_ui(&search_rc, &footer_rc, &resp, Some(cur_pos));
                    }
                }

                // Defer widget removal after frame renders so Esc never stutters
                let stack_cleanup = stack_rc.clone();
                let old_widget = old_stage.widget;
                glib::timeout_add_local_once(Duration::from_millis(40), move || {
                    stack_cleanup.remove(&old_widget);
                });
                true
            }
        };

        // Lead button click -> pop stage
        {
            let pop_lead = pop_stage.clone();
            search_input.connect_lead_clicked(move || {
                let _ = pop_lead();
            });
        }

        // Fill unified item activation dispatcher
        let activate_item: Rc<dyn Fn(ResultItem)> = {
            let win_act = Rc::clone(&window);
            let push_act = push_stage.clone();
            let stages_act = Rc::clone(&stages);
            let search_act = Rc::clone(&search_input);
            let footer_act = Rc::clone(&footer_bar);
            let gen_act = Rc::clone(&query_gen);
            let cfg_act = Rc::clone(&cfg);
            let home_dir = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/"));

            Rc::new(move |selected: ResultItem| {
                match selected.action_type.as_str() {
                    "plugin" | "mode" => {
                        let pid = selected.action_value.clone();
                        let dir = if pid == "files" {
                            home_dir.clone()
                        } else {
                            PathBuf::from("/")
                        };
                        push_act(pid, String::new(), dir, None);
                    }
                    "marketplace" => {
                        push_act("marketplace".to_string(), String::new(), PathBuf::from("/"), None);
                    }
                    "mp_plugin" => {
                        push_act(
                            format!("mp_detail:{}", selected.action_value),
                            String::new(),
                            PathBuf::from("/"),
                            None,
                        );
                    }
                    "app" => {
                        apps::record_launch(&selected.id);
                        let _ = apps::launch_app(&selected.action_value);
                        win_act.close();
                    }
                    "settings" => {
                        open_settings();
                        win_act.close();
                    }
                    "copy" => {
                        copy_to_clipboard(&win_act, &selected.action_value);
                        win_act.close();
                    }
                    "insert" => {
                        search_act.set_text(&selected.action_value);
                        search_act.grab_focus();
                    }
                    "clip" => {
                        let val = selected.action_value.clone();
                        let win_c = Rc::clone(&win_act);
                        let f_c = Rc::clone(&footer_act);
                        let (tx, rx) = mpsc::channel::<Result<(), String>>();
                        std::thread::spawn(move || {
                            let _ = tx.send(backend::run_core_action("clip", &val));
                        });
                        glib::timeout_add_local(Duration::from_millis(20), move || {
                            if let Ok(res) = rx.try_recv() {
                                match res {
                                    Ok(()) => win_c.close(),
                                    Err(e) => f_c.details_label.set_text(&e),
                                }
                                return glib::ControlFlow::Break;
                            }
                            glib::ControlFlow::Continue
                        });
                    }
                    "focus" => {
                        let val = selected.action_value.clone();
                        let win_c = Rc::clone(&win_act);
                        let f_c = Rc::clone(&footer_act);
                        let (tx, rx) = mpsc::channel::<Result<(), String>>();
                        std::thread::spawn(move || {
                            let _ = tx.send(backend::run_core_action("focus", &val));
                        });
                        glib::timeout_add_local(Duration::from_millis(20), move || {
                            if let Ok(res) = rx.try_recv() {
                                match res {
                                    Ok(()) => win_c.close(),
                                    Err(e) => f_c.details_label.set_text(&e),
                                }
                                return glib::ControlFlow::Break;
                            }
                            glib::ControlFlow::Continue
                        });
                    }
                    "query" => {
                        let top_info = stages_act
                            .borrow()
                            .last()
                            .map(|s| (s.plugin_id.clone(), s.files_dir.clone()));
                        if let Some((pid, dir)) = top_info {
                            push_act(pid, selected.action_value, dir, None);
                        }
                    }
                    "directory" => {
                        push_act(
                            "files".to_string(),
                            String::new(),
                            PathBuf::from(&selected.action_value),
                            None,
                        );
                    }
                    "web" => {
                        let encoded = ranking::url_encode_component(&selected.action_value);
                        let url = format!("https://www.google.com/search?q={}", encoded);
                        let _ = std::process::Command::new("xdg-open")
                            .arg(&url)
                            .stdin(std::process::Stdio::null())
                            .stdout(std::process::Stdio::null())
                            .stderr(std::process::Stdio::null())
                            .spawn();
                        win_act.close();
                    }
                    "open" => {
                        let _ = std::process::Command::new("xdg-open")
                            .arg(&selected.action_value)
                            .stdin(std::process::Stdio::null())
                            .stdout(std::process::Stdio::null())
                            .stderr(std::process::Stdio::null())
                            .spawn();
                        win_act.close();
                    }
                    "exec" => {
                        if !selected.action_value.is_empty() {
                            let _ = std::process::Command::new("sh")
                                .args(["-c", &selected.action_value])
                                .stdin(std::process::Stdio::null())
                                .stdout(std::process::Stdio::null())
                                .stderr(std::process::Stdio::null())
                                .spawn();
                        }
                        win_act.close();
                    }
                    "plugin_action" | "activate" => {
                        let cur_pid = stages_act
                            .borrow()
                            .last()
                            .map(|s| s.plugin_id.clone());
                        let plugin_id = selected
                            .id
                            .strip_prefix("plugin:")
                            .and_then(|rest| rest.split(':').next())
                            .map(|s| s.to_string())
                            .or(cur_pid);

                        if let Some(pid) = plugin_id {
                            let parsed_val: serde_json::Value =
                                serde_json::from_str(&selected.action_value)
                                    .unwrap_or(serde_json::Value::Null);
                            let res_id = parsed_val
                                .get("result_id")
                                .and_then(|v| v.as_str())
                                .map(|s| s.to_string())
                                .unwrap_or_else(|| {
                                    selected
                                        .id
                                        .strip_prefix(&format!("plugin:{}:", pid))
                                        .unwrap_or(&selected.id)
                                        .to_string()
                                });
                            let payload_val = parsed_val
                                .get("value")
                                .cloned()
                                .unwrap_or(parsed_val.clone());
                            let subq = search_act.text();
                            let cfg_snap = cfg_act.borrow().clone();
                            let gen = gen_act.get() + 1;
                            gen_act.set(gen);

                            search_act.set_loading(true);
                            footer_act.details_label.set_text("Working\u{2026}");

                            let close_on_apply = pid == "hyprland-wallpapers" && res_id != "refresh";
                            let (tx, rx) = mpsc::channel::<Result<backend::PluginEventOutcome, String>>();
                            let pid_thread = pid.clone();
                            let subq_thread = subq.clone();
                            std::thread::spawn(move || {
                                let _ = tx.send(backend::run_plugin_event(
                                    &pid_thread,
                                    &subq_thread,
                                    &res_id,
                                    &payload_val,
                                    &cfg_snap,
                                ));
                            });

                            let s_c = Rc::clone(&search_act);
                            let f_c = Rc::clone(&footer_act);
                            let w_c = Rc::clone(&win_act);
                            let push_view = push_act.clone();
                            let mut attempts = 0;
                            glib::timeout_add_local(Duration::from_millis(25), move || {
                                attempts += 1;
                                if let Ok(res) = rx.try_recv() {
                                    s_c.set_loading(false);
                                    match res {
                                        Ok(backend::PluginEventOutcome::View {
                                            results,
                                            error,
                                            toast,
                                        }) => {
                                            if let Some(err) = error {
                                                f_c.details_label.set_text(&err);
                                            } else if close_on_apply {
                                                w_c.close();
                                            } else if !results.is_empty() {
                                                push_view(
                                                    pid.clone(),
                                                    String::new(),
                                                    PathBuf::from("/"),
                                                    Some(results),
                                                );
                                            } else if let Some(t) = toast {
                                                f_c.details_label.set_text(&t);
                                            }
                                        }
                                        Ok(backend::PluginEventOutcome::Toast {
                                            title,
                                            body,
                                            is_error,
                                        }) => {
                                            let msg = if body.is_empty() {
                                                title
                                            } else {
                                                format!("{}: {}", title, body)
                                            };
                                            if close_on_apply && !is_error {
                                                w_c.close();
                                            } else {
                                                f_c.details_label.set_text(&msg);
                                            }
                                        }
                                        Ok(backend::PluginEventOutcome::Ok) => {
                                            if close_on_apply {
                                                w_c.close();
                                            } else {
                                                f_c.details_label.set_text("Done");
                                            }
                                        }
                                        Err(e) => f_c.details_label.set_text(&e),
                                    }
                                    return glib::ControlFlow::Break;
                                }
                                if attempts > 400 {
                                    s_c.set_loading(false);
                                    f_c.details_label.set_text("Plugin action timed out");
                                    return glib::ControlFlow::Break;
                                }
                                glib::ControlFlow::Continue
                            });
                        }
                    }
                    _ => {
                        if !selected.action_value.is_empty() {
                            copy_to_clipboard(&win_act, &selected.action_value);
                        }
                        win_act.close();
                    }
                }
            })
        };
        *activate_slot.borrow_mut() = Some(Rc::clone(&activate_item));

        // Wire root_list double-click / activation
        {
            let act_root = Rc::clone(&activate_item);
            root_list.connect_activate(move |item| {
                act_root(item);
            });
        }

        // Search text change handler
        {
            let root_list_ref = Rc::clone(&root_list);
            let apps_ref = Rc::clone(&apps_data);
            let commands_ref = Rc::clone(&commands_data);
            let favs_ref = Rc::clone(&favorites_data);
            let cfg_ref = Rc::clone(&cfg);
            let footer_ref = Rc::clone(&footer_bar);
            let summary_ref = default_summary.clone();
            let q_gen_clone = Rc::clone(&query_gen);
            let deb_gen_clone = Rc::clone(&debounce_gen);
            let stages_search = Rc::clone(&stages);
            let root_q_ref = Rc::clone(&root_query);
            let search_ref = Rc::clone(&search_input);
            let suppress_ref = Rc::clone(&suppress_change);
            let run_q_changed = run_stage_query.clone();
            let push_prefix = push_stage.clone();

            search_input.connect_changed(move |query| {
                if suppress_ref.get() {
                    return;
                }

                let current_cfg = cfg_ref.borrow();
                let my_deb_gen = deb_gen_clone.get() + 1;
                deb_gen_clone.set(my_deb_gen);

                // Check if inside an active plugin stage
                let active_stage_info = {
                    let mut st_mut = stages_search.borrow_mut();
                    st_mut.last_mut().map(|st| {
                        st.query = query.to_string();
                        let dir = if st.plugin_id == "files" {
                            Some(st.files_dir.to_string_lossy().to_string())
                        } else {
                            None
                        };
                        (
                            st.plugin_id.clone(),
                            dir,
                            Rc::clone(&st.list),
                            Rc::clone(&st.clip_all_items),
                            Rc::clone(&st.mp_all_items),
                            st._marketplace.clone(),
                        )
                    })
                };

                if let Some((plugin_id, dir_opt, stage_list, clip_store, mp_store, mp_opt)) = active_stage_info {
                    if plugin_id.starts_with("mp_detail:") {
                        search_ref.set_loading(false);
                        return;
                    }
                    if plugin_id == "marketplace" {
                        let filter = search_ref.current_marketplace_filter();
                        let snap = mp_store.borrow();
                        let filtered = mp_build_list_items(&snap, filter, query);
                        let summary = mp_footer_summary(&snap);
                        let count = filtered.len();
                        stage_list.set_items(filtered, &current_cfg);
                        search_ref.set_loading(false);
                        if count == 0 {
                            if let Some(mp) = mp_opt.as_ref() {
                                mp.show_empty("No matching plugins");
                            }
                            footer_ref.update_for_item(None, "No matching plugins");
                        } else {
                            let sel = stage_list.selected_item();
                            if let (Some(mp), Some(it)) = (mp_opt.as_ref(), sel.as_ref()) {
                                if let Some(info) = snap.iter().find(|i| i.id == it.action_value) {
                                    mp.show_plugin(info);
                                }
                            }
                            footer_ref.update_for_item(sel.as_ref(), &summary);
                        }
                        return;
                    } else if plugin_id == "web" {
                        let trimmed = query.trim();
                        if trimmed.is_empty() {
                            stage_list.set_items(Vec::new(), &current_cfg);
                            search_ref.set_loading(false);
                            footer_ref.update_for_item(None, "Type to search Google");
                            return;
                        } else {
                            let immediate = ranking::make_web_fallback_items(trimmed, false);
                            stage_list.set_items(immediate, &current_cfg);
                            footer_ref.update_for_item(stage_list.selected_item().as_ref(), &summary_ref);
                        }
                    } else if (plugin_id == "math" || plugin_id == "calculator") && query.trim().is_empty() {
                        stage_list.set_items(Vec::new(), &current_cfg);
                        search_ref.set_loading(false);
                        footer_ref.update_for_item(None, "Type an equation, unit, currency, or date");
                        return;
                    }
                    search_ref.set_loading(true);
                    let q_str = query.to_string();
                    let run_q = run_q_changed.clone();
                    let deb_check = Rc::clone(&deb_gen_clone);
                    glib::timeout_add_local_once(Duration::from_millis(80), move || {
                        if deb_check.get() != my_deb_gen {
                            return;
                        }
                        run_q(plugin_id, q_str, dir_opt, stage_list, clip_store);
                    });
                    return;
                }

                // Root Mode shortcuts: ; -> clipboard, " -> emoji, ? -> web, = -> math
                // Matches launcher.py changed() lines 1210-1225: strips prefix char & enters plugin!
                let trimmed_start = query.trim_start();
                if let Some(first_ch) = trimmed_start.chars().next() {
                    let target_mode = match first_ch {
                        ';' => Some("clipboard"),
                        '"' => Some("emoji"),
                        '?' => Some("web"),
                        '=' => Some("calculator"),
                        _ => None,
                    };
                    if let Some(mode) = target_mode {
                        let rest = trimmed_start[first_ch.len_utf8()..].trim_start().to_string();
                        // Keep root clean (query='') on back/Esc
                        *root_q_ref.borrow_mut() = String::new();
                        let apps = apps_ref.borrow();
                        let cmds = commands_ref.borrow();
                        let favs = favs_ref.borrow();
                        let root_clean = ranking::rank_items(
                            "",
                            &apps,
                            &cmds,
                            &favs,
                            current_cfg.results.limit,
                        );
                        root_list_ref.set_items(root_clean, &current_cfg);
                        push_prefix(mode.to_string(), rest, PathBuf::from("/"), None);
                        return;
                    }
                }

                // Root Mode: normal search
                *root_q_ref.borrow_mut() = query.to_string();
                let apps = apps_ref.borrow();
                let cmds = commands_ref.borrow();
                let favs = favs_ref.borrow();
                let mut items = ranking::rank_items(
                    query,
                    &apps,
                    &cmds,
                    &favs,
                    current_cfg.results.limit,
                );
                ranking::append_web_fallbacks(&mut items, query);
                root_list_ref.set_items(items, &current_cfg);
                footer_ref.update_for_item(root_list_ref.selected_item().as_ref(), &summary_ref);

                if is_backend_query(query) {
                    search_ref.set_loading(true);
                    let gen = q_gen_clone.get() + 1;
                    q_gen_clone.set(gen);

                    let query_string = query.to_string();
                    let cfg_dest = Rc::clone(&cfg_ref);
                    let list_dest = Rc::clone(&root_list_ref);
                    let gen_dest = Rc::clone(&q_gen_clone);
                    let deb_check = Rc::clone(&deb_gen_clone);
                    let stages_chk = Rc::clone(&stages_search);
                    let s_ind = Rc::clone(&search_ref);
                    let f_dest = Rc::clone(&footer_ref);
                    let sum_d = summary_ref.clone();

                    glib::timeout_add_local_once(Duration::from_millis(100), move || {
                        if deb_check.get() != my_deb_gen || !stages_chk.borrow().is_empty() {
                            return;
                        }
                        let q_thread = query_string.clone();
                        let q_spawn = q_thread.clone();
                        let current_cfg_snapshot = cfg_dest.borrow().clone();
                        let (tx, rx) = mpsc::channel::<Result<Vec<ResultItem>, String>>();

                        std::thread::spawn(move || {
                            let _ = tx.send(backend::query_backend_with_dir(
                                &q_spawn,
                                &current_cfg_snapshot,
                                None,
                            ));
                        });

                        let mut attempts = 0;
                        glib::timeout_add_local(Duration::from_millis(25), move || {
                            if gen_dest.get() != gen || !stages_chk.borrow().is_empty() {
                                return glib::ControlFlow::Break;
                            }
                            attempts += 1;
                            if let Ok(res) = rx.try_recv() {
                                s_ind.set_loading(false);
                                if let Ok(backend_results) = res {
                                    if !backend_results.is_empty() {
                                        let mut current_items = list_dest.items.borrow().clone();
                                        current_items.retain(|i| {
                                            i.id != "math"
                                                && i.id != "plugin:calculator:math"
                                                && !i.id.starts_with("web:suggestion:")
                                                && !(q_thread.starts_with('?') && i.id == "web:raw")
                                        });
                                        let mut combined = backend_results;
                                        combined.extend(current_items);
                                        list_dest.set_items(combined, &cfg_dest.borrow());
                                        f_dest.update_for_item(
                                            list_dest.selected_item().as_ref(),
                                            &sum_d,
                                        );
                                    }
                                }
                                return glib::ControlFlow::Break;
                            }
                            if attempts > 160 {
                                s_ind.set_loading(false);
                                return glib::ControlFlow::Break;
                            }
                            glib::ControlFlow::Continue
                        });
                    });
                } else {
                    search_ref.set_loading(false);
                }
            });
        }

        // Favorite toggling handler
        let toggle_fav_action = {
            let stages_fav = Rc::clone(&stages);
            let root_fav = Rc::clone(&root_list);
            let fav_apps = Rc::clone(&apps_data);
            let fav_cmds = Rc::clone(&commands_data);
            let fav_data = Rc::clone(&favorites_data);
            let fav_cfg = Rc::clone(&cfg);
            let fav_rq = Rc::clone(&root_query);
            move || {
                let target_list = active_list(&stages_fav, &root_fav);
                if let Some(selected) = target_list.selected_item() {
                    let _ = favorites::toggle_favorite(&selected.id);
                    let updated_favs = favorites::load_favorites();
                    *fav_data.borrow_mut() = updated_favs.clone();

                    let current_cfg = fav_cfg.borrow();
                    let apps = fav_apps.borrow();
                    let cmds = fav_cmds.borrow();
                    let q = fav_rq.borrow().clone();
                    let mut items =
                        ranking::rank_items(&q, &apps, &cmds, &updated_favs, current_cfg.results.limit);
                    ranking::append_web_fallbacks(&mut items, &q);
                    root_fav.set_items(items, &current_cfg);
                }
            }
        };

        // In-window HOWTO.md viewer toggle (keeps footer only while open)
        let close_howto: Rc<dyn Fn()> = {
            let howto_open_c = Rc::clone(&howto_open);
            let search_c = Rc::clone(&search_input);
            let stack_c = content_stack.clone();
            let stages_c = Rc::clone(&stages);
            let root_c = Rc::clone(&root_list);
            let footer_c = Rc::clone(&footer_bar);
            let sum_c = default_summary.clone();
            let ip_c = Rc::clone(&input_plugin_rc);
            Rc::new(move || {
                if howto_open_c.borrow().is_none() {
                    return;
                }
                *howto_open_c.borrow_mut() = None;
                search_c.widget().set_visible(true);
                footer_c.primary_btn.set_visible(true);

                let target_widget = stages_c
                    .borrow()
                    .last()
                    .map(|s| s.widget.clone())
                    .unwrap_or_else(|| root_c.widget().clone().upcast::<Widget>());
                stack_c.set_visible_child(&target_widget);

                let cur = active_list(&stages_c, &root_c);
                footer_c.update_for_item(cur.selected_item().as_ref(), &sum_c);
                search_c.grab_focus();

                if let Some(ref mut client) = *ip_c.borrow_mut() {
                    let (sid, is_grid) = stages_c
                        .borrow()
                        .last()
                        .map(|s| (s.plugin_id.clone(), s.list.is_grid()))
                        .unwrap_or_else(|| ("root".to_string(), root_c.is_grid()));
                    let cur_text = search_c.text();
                    let cur_pos = search_c.cursor_position();
                    if let Ok(resp) = client.notify_stage(&sid, is_grid, &cur_text, cur_pos) {
                        apply_input_response_ui(&search_c, &footer_c, &resp, Some(cur_pos));
                    }
                }
            })
        };

        let toggle_howto: Rc<dyn Fn()> = {
            let howto_open_t = Rc::clone(&howto_open);
            let howto_view_t = Rc::clone(&howto_view);
            let close_t = Rc::clone(&close_howto);
            let stages_t = Rc::clone(&stages);
            let root_t = Rc::clone(&root_list);
            let search_t = Rc::clone(&search_input);
            let stack_t = content_stack.clone();
            let footer_t = Rc::clone(&footer_bar);
            let cfg_t = Rc::clone(&cfg);
            Rc::new(move || {
                if howto_open_t.borrow().is_some() {
                    close_t();
                    return;
                }
                let active_pid = stages_t.borrow().last().map(|s| s.plugin_id.clone());
                let sel_item = active_list(&stages_t, &root_t).selected_item();
                let Some(pid) = resolve_howto_plugin_id(active_pid.as_deref(), sel_item.as_ref()) else {
                    return;
                };
                let Some(md) = backend::load_plugin_howto(&pid) else {
                    return;
                };
                howto_view_t.apply_theme(&cfg_t.borrow());
                howto_view_t.set_markdown(&md);
                howto_view_t.scroll_to_top();
                *howto_open_t.borrow_mut() = Some(pid.clone());
                search_t.widget().set_visible(false);
                stack_t.set_visible_child(howto_view_t.widget());
                footer_t.primary_btn.set_visible(false);
                footer_t.mode_btn.set_visible(false);
                footer_t.mode_sep.set_visible(false);
                footer_t.details_label.set_text(&format!("{} \u{00b7} HOWTO.md", pid));
                howto_view_t.text_view.grab_focus();
            })
        };

        // Ctrl+K ActionPanel menu
        let open_action_menu = {
            let panel_action_ref = Rc::clone(&action_panel);
            let stages_ap = Rc::clone(&stages);
            let root_ap = Rc::clone(&root_list);
            let panel_cfg_ref = Rc::clone(&cfg);
            let howto_open_ap = Rc::clone(&howto_open);
            move || {
                if panel_action_ref.is_open() {
                    panel_action_ref.close();
                    return;
                }

                let cur_list = active_list(&stages_ap, &root_ap);
                let selected_opt = cur_list.selected_item();
                let active_pid = stages_ap.borrow().last().map(|st| st.plugin_id.clone());
                let is_howto_open = howto_open_ap.borrow().is_some();
                let howto_pid =
                    resolve_howto_plugin_id(active_pid.as_deref(), selected_opt.as_ref());
                let has_howto = howto_pid
                    .as_deref()
                    .is_some_and(|pid| backend::plugin_howto_path(pid).is_some());

                let detail_info_opt = stages_ap.borrow().last().and_then(|st| {
                    st.plugin_id.strip_prefix("mp_detail:").and_then(|pid| {
                        st.mp_all_items
                            .borrow()
                            .iter()
                            .find(|i| i.id == pid)
                            .cloned()
                    })
                });
                let mp_selected_info_opt = selected_opt
                    .as_ref()
                    .filter(|s| s.action_type == "mp_plugin")
                    .and_then(|s| {
                        stages_ap.borrow().last().and_then(|st| {
                            st.mp_all_items
                                .borrow()
                                .iter()
                                .find(|i| i.id == s.action_value)
                                .cloned()
                        })
                    });

                let entries = build_action_menu_entries(
                    active_pid.as_deref(),
                    is_howto_open,
                    has_howto,
                    detail_info_opt.as_ref(),
                    mp_selected_info_opt.as_ref(),
                    selected_opt.as_ref(),
                );

                let c = panel_cfg_ref.borrow();
                panel_action_ref.open(
                    entries,
                    c.window.width,
                    c.window.height,
                    c.search.height,
                    c.footer.height,
                );
            }
        };

        // Primary trigger shared by Enter key, Footer button, and ActionPanel in detail view
        let run_primary_action: Rc<dyn Fn()> = {
            let stages_p = Rc::clone(&stages);
            let root_p = Rc::clone(&root_list);
            let act_p = Rc::clone(&activate_item);
            let push_p = push_stage.clone();
            let search_p = Rc::clone(&search_input);
            let footer_p = Rc::clone(&footer_bar);
            let home_p = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/"));
            let howto_open_p = Rc::clone(&howto_open);
            Rc::new(move || {
                if howto_open_p.borrow().is_some() {
                    return;
                }
                let detail_target = {
                    let st_ref = stages_p.borrow();
                    st_ref.last().and_then(|st| {
                        st.plugin_id.strip_prefix("mp_detail:").and_then(|pid| {
                            st.mp_all_items
                                .borrow()
                                .iter()
                                .find(|i| i.id == pid)
                                .cloned()
                                .map(|info| (info, st.mp_sync.clone()))
                        })
                    })
                };
                if let Some((info, sync_opt)) = detail_target {
                    if info.installed && info.enabled {
                        let dir = if info.id == "files" {
                            home_p.clone()
                        } else {
                            PathBuf::from("/")
                        };
                        push_p(info.id, String::new(), dir, None);
                    } else if info.installed && !info.enabled {
                        match config::save_plugin_enabled(&info.id, true) {
                            Ok(()) => {
                                if let Some(sync_fn) = sync_opt {
                                    sync_fn(Some(&info.id), Some(&format!("Enabled {}", info.id)));
                                }
                            }
                            Err(e) => footer_p.details_label.set_text(&e),
                        }
                    } else if let Some(target) = info.catalog_target.clone() {
                        let pid_keep = info.id.clone();
                        let footer_err = Rc::clone(&footer_p);
                        spawn_mp_job(
                            &search_p,
                            &footer_p,
                            &format!("Installing {}\u{2026}", info.name),
                            move || {
                                let m = catalog::install_plugin(&target)?;
                                let missing_note = catalog::check_plugin_dependencies(&m.id)
                                    .ok()
                                    .filter(|r| !r.is_satisfied())
                                    .map(|r| {
                                        format!(
                                            " · missing deps: {} (run: kite plugin deps {} --install)",
                                            r.missing_summary(),
                                            m.id
                                        )
                                    })
                                    .unwrap_or_default();
                                Ok(format!("Installed {} v{}{}", m.id, m.version, missing_note))
                            },
                            move |res| match res {
                                Ok(msg) => {
                                    if let Some(sync_fn) = sync_opt {
                                        sync_fn(Some(&pid_keep), Some(&msg));
                                    }
                                }
                                Err(err) => footer_err.details_label.set_text(&err),
                            },
                        );
                    }
                    return;
                }
                let cur = active_list(&stages_p, &root_p);
                if let Some(selected) = cur.selected_item() {
                    act_p(selected);
                }
            })
        };

        // Wire ActionPanel item activations
        {
            let stages_ap = Rc::clone(&stages);
            let root_ap = Rc::clone(&root_list);
            let act_panel_win = Rc::clone(&window);
            let act_panel_fav = toggle_fav_action.clone();
            let act_panel_act = Rc::clone(&activate_item);
            let act_panel_prim = Rc::clone(&run_primary_action);
            let ap_search = Rc::clone(&search_input);
            let ap_footer = Rc::clone(&footer_bar);
            let ap_ip = Rc::clone(&input_plugin_rc);
            let ap_cfg = Rc::clone(&cfg);
            let ap_push = push_stage.clone();
            let ap_pipe_val = Rc::clone(&pending_pipe_value);
            let ap_panel = Rc::clone(&action_panel);
            let ap_home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/"));
            let ap_toggle_howto = Rc::clone(&toggle_howto);
            action_panel.connect_activate(move |action_id| {
                let cur = active_list(&stages_ap, &root_ap);
                if let Some(target_spec) = action_id.strip_prefix("pipe_target:") {
                    let piped = ap_pipe_val.borrow().clone();
                    if let Some((_atype, target_id)) = target_spec.split_once(':') {
                        let dir = if target_id == "files" {
                            ap_home.clone()
                        } else {
                            PathBuf::from("/")
                        };
                        ap_push(target_id.to_string(), piped, dir, None);
                    }
                    return;
                }
                match action_id.as_str() {
                    "primary" => {
                        if let Some(selected) = cur.selected_item() {
                            act_panel_act(selected);
                        }
                    }
                    "mp_detail_primary" => {
                        act_panel_prim();
                    }
                    "mp_toggle_enable" => {
                        let sel_pid = cur
                            .selected_item()
                            .map(|it| it.action_value)
                            .or_else(|| {
                                stages_ap.borrow().last().and_then(|st| {
                                    st.plugin_id.strip_prefix("mp_detail:").map(str::to_string)
                                })
                            });
                        if let Some(pid) = sel_pid {
                            let info_and_sync = stages_ap.borrow().last().and_then(|st| {
                                let info = st
                                    .mp_all_items
                                    .borrow()
                                    .iter()
                                    .find(|i| i.id == pid)
                                    .cloned();
                                info.zip(st.mp_sync.clone())
                            });
                            if let Some((info, sync_fn)) = info_and_sync {
                                let next_en = !info.enabled;
                                match config::save_plugin_enabled(&info.id, next_en) {
                                    Ok(()) => {
                                        let msg = if next_en {
                                            format!("Enabled {}", info.id)
                                        } else {
                                            format!("Disabled {}", info.id)
                                        };
                                        sync_fn(Some(&info.id), Some(&msg));
                                    }
                                    Err(e) => ap_footer.details_label.set_text(&e),
                                }
                            }
                        }
                    }
                    "mp_refresh" => {
                        let sync_opt = stages_ap
                            .borrow()
                            .last()
                            .and_then(|st| st.mp_sync.clone());
                        let keep_id = cur.selected_item().map(|it| it.action_value).or_else(|| {
                            stages_ap.borrow().last().and_then(|st| {
                                st.plugin_id.strip_prefix("mp_detail:").map(str::to_string)
                            })
                        });
                        if let Some(sync_fn) = sync_opt {
                            let footer_err = Rc::clone(&ap_footer);
                            spawn_mp_job(
                                &ap_search,
                                &ap_footer,
                                "Refreshing catalogs\u{2026}",
                                || {
                                    let res = catalog::refresh_sources(None)?;
                                    let total: usize = res.iter().map(|(_, n)| *n).sum();
                                    Ok(format!("Refreshed {} catalog(s) · {} plugins", res.len(), total))
                                },
                                move |res| match res {
                                    Ok(msg) => sync_fn(keep_id.as_deref(), Some(&msg)),
                                    Err(err) => footer_err.details_label.set_text(&err),
                                },
                            );
                        }
                    }
                    "toggle_fav" => {
                        act_panel_fav();
                    }
                    "copy_name" => {
                        if let Some(selected) = cur.selected_item() {
                            copy_to_clipboard(&act_panel_win, &selected.title);
                            act_panel_win.close();
                        }
                    }
                    "copy_id" => {
                        if let Some(selected) = cur.selected_item() {
                            copy_to_clipboard(&act_panel_win, &selected.id);
                            act_panel_win.close();
                        }
                    }
                    "copy_desktop_id" => {
                        if let Some(selected) = cur.selected_item() {
                            let desktop_id = selected.id.strip_prefix("app:").unwrap_or(&selected.id);
                            copy_to_clipboard(&act_panel_win, desktop_id);
                            act_panel_win.close();
                        }
                    }
                    "copy_path" => {
                        if let Some(selected) = cur.selected_item() {
                            copy_to_clipboard(&act_panel_win, &selected.action_value);
                            act_panel_win.close();
                        }
                    }
                    "yank_value" => {
                        if let Some(selected) = cur.selected_item() {
                            let val = selected_item_text(&selected);
                            copy_to_clipboard(&act_panel_win, &val);
                            if let Some(ref mut client) = *ap_ip.borrow_mut() {
                                client.set_register("\"", &val);
                            }
                            ap_footer.details_label.set_text("Yanked to register \"\"");
                        }
                    }
                    "insert_to_input" => {
                        if let Some(selected) = cur.selected_item() {
                            let val = selected_item_text(&selected);
                            ap_search.set_text(&val);
                            ap_search.grab_focus();
                        }
                    }
                    "pipe_to_plugin" => {
                        if let Some(selected) = cur.selected_item() {
                            let val = selected_item_text(&selected);
                            *ap_pipe_val.borrow_mut() = val;
                            let c = ap_cfg.borrow();
                            let targets: Vec<ActionEntry> = commands::get_all_commands(Some(&c))
                                .into_iter()
                                .filter(|cmd| cmd.action_type == "mode" || cmd.action_type == "plugin")
                                .map(|cmd| ActionEntry {
                                    id: format!("pipe_target:{}:{}", cmd.action_type, cmd.action_value),
                                    title: format!("Pipe to {}", cmd.title),
                                    glyph: cmd.glyph,
                                    shortcuts: vec![],
                                    is_separator: false,
                                })
                                .collect();
                            ap_panel.open(
                                targets,
                                c.window.width,
                                c.window.height,
                                c.search.height,
                                c.footer.height,
                            );
                        }
                    }
                    "toggle_howto" => {
                        ap_toggle_howto();
                    }
                    "settings" => {
                        open_settings();
                        act_panel_win.close();
                    }
                    _ => {}
                }
            });
        }

        let open_action_menu_for_keys = open_action_menu.clone();
        let open_action_menu_for_footer = open_action_menu.clone();
        let open_action_menu_win = open_action_menu.clone();

        // Window-level Capture fallback: ensures Esc/Ctrl+K and typing always work
        // even if focus temporarily moved to clip_filter or another widget.
        {
            let win_esc = Rc::clone(&window);
            let pop_win_esc = pop_stage.clone();
            let ap_win = Rc::clone(&action_panel);
            let search_win = Rc::clone(&search_input);
            let howto_open_win = Rc::clone(&howto_open);
            let howto_view_win = Rc::clone(&howto_view);
            let close_howto_win = Rc::clone(&close_howto);
            let win_ctrl = gtk4::EventControllerKey::new();
            win_ctrl.set_propagation_phase(gtk4::PropagationPhase::Capture);
            win_ctrl.connect_key_pressed(move |_, key, _, modifier| {
                // If an Entry currently has focus, its own Capture controller handles everything
                let focus_in_entry = gtk4::prelude::GtkWindowExt::focus(&*win_esc)
                    .is_some_and(|w| w.is::<gtk4::Entry>() || w.is::<gtk4::Text>());
                if focus_in_entry {
                    return glib::Propagation::Proceed;
                }
                let ctrl = modifier.contains(gtk4::gdk::ModifierType::CONTROL_MASK);
                if ctrl && matches!(key, gtk4::gdk::Key::k | gtk4::gdk::Key::K) {
                    open_action_menu_win();
                    return glib::Propagation::Stop;
                }

                if howto_open_win.borrow().is_some() && !ap_win.is_open() {
                    if key == gtk4::gdk::Key::Escape {
                        close_howto_win();
                        return glib::Propagation::Stop;
                    }
                    if ctrl {
                        match key {
                            gtk4::gdk::Key::d | gtk4::gdk::Key::D => {
                                howto_view_win.scroll_pages(0.5);
                                return glib::Propagation::Stop;
                            }
                            gtk4::gdk::Key::u | gtk4::gdk::Key::U => {
                                howto_view_win.scroll_pages(-0.5);
                                return glib::Propagation::Stop;
                            }
                            _ => return glib::Propagation::Stop,
                        }
                    }
                    match key {
                        gtk4::gdk::Key::Down | gtk4::gdk::Key::j => {
                            howto_view_win.scroll_by(48.0);
                        }
                        gtk4::gdk::Key::Up | gtk4::gdk::Key::k => {
                            howto_view_win.scroll_by(-48.0);
                        }
                        gtk4::gdk::Key::Page_Down | gtk4::gdk::Key::space => {
                            howto_view_win.scroll_pages(0.9);
                        }
                        gtk4::gdk::Key::Page_Up => {
                            howto_view_win.scroll_pages(-0.9);
                        }
                        gtk4::gdk::Key::Home | gtk4::gdk::Key::g => {
                            howto_view_win.scroll_to_top();
                        }
                        gtk4::gdk::Key::End | gtk4::gdk::Key::G => {
                            howto_view_win.scroll_to_bottom();
                        }
                        _ => {}
                    }
                    return glib::Propagation::Stop;
                }

                if key == gtk4::gdk::Key::Escape {
                    if ap_win.is_open() {
                        ap_win.close();
                    } else if !pop_win_esc() {
                        win_esc.close();
                    }
                    return glib::Propagation::Stop;
                }
                // Redirect focus back to search entry on arrow/printable input
                if !ctrl && !modifier.contains(gtk4::gdk::ModifierType::ALT_MASK) {
                    if let Some(ch) = key.to_unicode() {
                        if !ch.is_control() {
                            search_win.grab_focus();
                        }
                    }
                }
                glib::Propagation::Proceed
            });
            window.add_controller(win_ctrl);
        }

        // Keyboard controller on search bar
        {
            let window_close_ref = Rc::clone(&window);
            let stages_k = Rc::clone(&stages);
            let root_k = Rc::clone(&root_list);
            let pop_esc = pop_stage.clone();
            let ap_for_esc = Rc::clone(&action_panel);
            let act_for_enter = Rc::clone(&activate_item);

            let stages_nav = Rc::clone(&stages_k);
            let root_nav = Rc::clone(&root_k);
            let stages_horiz = Rc::clone(&stages_k);
            let root_horiz = Rc::clone(&root_k);
            let enter_handler = Rc::clone(&run_primary_action);
            let _ = &act_for_enter;

            search_input.setup_key_controller(
                move || {
                    if ap_for_esc.is_open() {
                        ap_for_esc.close();
                    } else if !pop_esc() {
                        window_close_ref.close();
                    }
                },
                move |delta, linear| {
                    let cur = active_list(&stages_nav, &root_nav);
                    if cur.is_grid() && !linear {
                        cur.move_selection_vertical_in_grid(delta);
                    } else {
                        cur.move_selection(delta);
                    }
                },
                move |delta| {
                    let cur = active_list(&stages_horiz, &root_horiz);
                    if cur.is_grid() {
                        cur.move_selection(delta);
                        true
                    } else {
                        false
                    }
                },
                move || {
                    enter_handler();
                },
                move || {
                    open_settings();
                },
                toggle_fav_action,
                open_action_menu_for_keys,
            );

            // Generic role="input" plugin key interceptor
            let ip_key = Rc::clone(&input_plugin_rc);
            let search_ip = Rc::clone(&search_input);
            let stages_ip = Rc::clone(&stages);
            let root_ip = Rc::clone(&root_list);
            let suppress_ip = Rc::clone(&suppress_change);
            let cfg_ip = Rc::clone(&cfg);
            let win_ip = Rc::clone(&window);
            let pop_ip = pop_stage.clone();
            let push_ip = push_stage.clone();
            let enter_ip = Rc::clone(&run_primary_action);
            let ap_ip_esc = Rc::clone(&action_panel);
            let footer_ip = Rc::clone(&footer_bar);
            let pre_ex_ip = Rc::clone(&pre_ex_items);
            let home_ip = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/"));

            if let Some(ref mut client) = *ip_key.borrow_mut() {
                if let Ok(resp) = client.notify_stage("root", false, "", 0) {
                    apply_input_response_ui(&search_ip, &footer_ip, &resp, Some(0));
                }
            }

            search_input.set_key_interceptor(move |key, modifier| {
                let mut guard = ip_key.borrow_mut();
                let Some(ref mut client) = *guard else {
                    return false;
                };
                if client.should_fast_passthrough(key, modifier) {
                    return false;
                }

                let (key_name, mods) = input_plugin::gdk_key_to_name(key, modifier);
                if key_name.is_empty() {
                    return false;
                }
                let cur_list = active_list(&stages_ip, &root_ip);
                let stage_id = stages_ip
                    .borrow()
                    .last()
                    .map(|s| s.plugin_id.clone())
                    .unwrap_or_else(|| "root".to_string());
                let is_grid = cur_list.is_grid();
                let cur_text = search_ip.text();
                let cur_pos = search_ip.cursor_position();

                let need_cmds = client.current_mode == "command"
                    || (client.current_mode == "normal" && key_name == ":");
                let mut params = serde_json::json!({
                    "key": key_name,
                    "modifiers": mods,
                    "text": cur_text,
                    "cursor": cur_pos,
                    "stage_id": stage_id,
                    "is_grid": is_grid,
                });
                if need_cmds {
                    let c = cfg_ip.borrow();
                    params["commands"] = commands::export_ex_commands(&c);
                    params["aliases"] = serde_json::to_value(&c.aliases).unwrap_or(serde_json::json!([]));
                }
                if client.current_mode == "normal" && matches!(key_name.as_str(), "p" | "P") {
                    if let Some(cb) = read_from_clipboard() {
                        params["clipboard_text"] = serde_json::Value::String(cb);
                    }
                }

                let Ok(resp) = client.send_input_key(params) else {
                    return false;
                };

                apply_input_text_and_suppress(
                    &search_ip,
                    &suppress_ip,
                    resp.text.as_deref(),
                    resp.suppress_change,
                );
                apply_input_response_ui(&search_ip, &footer_ip, &resp, None);

                // Snapshot / restore Ex items and execute host directives after releasing borrow if needed
                let actions = resp.actions;
                let handled = resp.handled && !resp.passthrough;
                drop(guard);

                for act in actions {
                    let Some(atype) = act.get("type").and_then(|v| v.as_str()) else {
                        continue;
                    };
                    match atype {
                        "move_selection" => {
                            let delta = act.get("delta").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
                            if cur_list.is_grid() {
                                cur_list.move_selection_vertical_in_grid(delta);
                            } else {
                                cur_list.move_selection(delta);
                            }
                        }
                        "move_grid_horiz" => {
                            let delta = act.get("delta").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
                            cur_list.move_selection(delta);
                        }
                        "select_first" => cur_list.select_first(),
                        "select_last" => cur_list.select_last(),
                        "move_page" => {
                            let frac = act.get("fraction").and_then(|v| v.as_f64()).unwrap_or(0.5);
                            cur_list.move_page(frac);
                        }
                        "activate" => enter_ip(),
                        "pop_or_close" => {
                            if ap_ip_esc.is_open() {
                                ap_ip_esc.close();
                            } else if !pop_ip() {
                                win_ip.close();
                            }
                        }
                        "open_settings" => {
                            open_settings();
                            win_ip.close();
                        }
                        "copy_to_clipboard" => {
                            if let Some(val) = act.get("value").and_then(|v| v.as_str()) {
                                copy_to_clipboard(&win_ip, val);
                            }
                        }
                        "toast" => {
                            if let Some(msg) = act.get("message").and_then(|v| v.as_str()) {
                                footer_ip.details_label.set_text(msg);
                            }
                        }
                        "ex_start" => {
                            let saved_items = cur_list.items.borrow().clone();
                            let saved_mode = cur_list.view_mode.get();
                            *pre_ex_ip.borrow_mut() = Some((saved_items, saved_mode));
                            let c = cfg_ip.borrow();
                            let init_cmds = commands::export_ex_commands(&c);
                            if let Some(arr) = init_cmds.as_array() {
                                let mapped: Vec<ResultItem> = arr
                                    .iter()
                                    .filter_map(|v| {
                                        let id = v.get("id")?.as_str()?;
                                        let slug = id
                                            .strip_prefix("cmd:")
                                            .or_else(|| id.strip_prefix("plugin:"))
                                            .unwrap_or(id);
                                        let title = v.get("title").and_then(|x| x.as_str()).unwrap_or(slug);
                                        let sub = v.get("subtitle").and_then(|x| x.as_str()).unwrap_or("");
                                        Some(ResultItem {
                                            id: format!("ex:{}", slug),
                                            title: format!(":{} — {}", slug, title),
                                            subtitle: sub.to_string(),
                                            icon: String::new(),
                                            glyph: "\u{f120}".to_string(),
                                            keywords: String::new(),
                                            expression: String::new(),
                                            type_label: "Ex".to_string(),
                                            action_type: "ex_noop".to_string(),
                                            action_value: slug.to_string(),
                                            is_favorite: false,
                                            is_header: false,
                                        })
                                    })
                                    .collect();
                                cur_list.set_items_with_mode(mapped, &c, ViewMode::List);
                            }
                        }
                        "ex_completions" => {
                            if let Some(arr) = act.get("items").and_then(|v| v.as_array()) {
                                let c = cfg_ip.borrow();
                                cur_list.set_items_with_mode(
                                    ex_items_to_result_items(arr),
                                    &c,
                                    ViewMode::List,
                                );
                            }
                        }
                        "ex_cancel" => {
                            if let Some((saved_items, saved_mode)) = pre_ex_ip.borrow_mut().take() {
                                let c = cfg_ip.borrow();
                                cur_list.set_items_with_mode(saved_items, &c, saved_mode);
                            }
                        }
                        "push_stage" => {
                            if let Some((saved_items, saved_mode)) = pre_ex_ip.borrow_mut().take() {
                                let c = cfg_ip.borrow();
                                cur_list.set_items_with_mode(saved_items, &c, saved_mode);
                            }
                            let pid = act.get("plugin_id").and_then(|v| v.as_str()).unwrap_or("");
                            let q = act.get("query").and_then(|v| v.as_str()).unwrap_or("");
                            let at = act.get("action_type").and_then(|v| v.as_str()).unwrap_or("plugin");
                            if at == "marketplace" {
                                push_ip("marketplace".to_string(), q.to_string(), PathBuf::from("/"), None);
                            } else if !pid.is_empty() {
                                let dir = if pid == "files" {
                                    if q.starts_with('/') {
                                        PathBuf::from(q)
                                    } else if q == "~" || q.starts_with("~/") {
                                        let rest = q.trim_start_matches("~/").trim_start_matches('~');
                                        if rest.is_empty() { home_ip.clone() } else { home_ip.join(rest) }
                                    } else {
                                        home_ip.clone()
                                    }
                                } else {
                                    PathBuf::from("/")
                                };
                                let stage_q = if pid == "files" && dir != home_ip {
                                    String::new()
                                } else {
                                    q.to_string()
                                };
                                push_ip(pid.to_string(), stage_q, dir, None);
                            }
                        }
                        _ => {}
                    }
                }

                handled
            });
        }

        // Footer buttons
        {
            let ip_mode = Rc::clone(&input_plugin_rc);
            let search_mode = Rc::clone(&search_input);
            let stages_mode = Rc::clone(&stages);
            let root_mode = Rc::clone(&root_list);
            let suppress_mode = Rc::clone(&suppress_change);
            let footer_mode = Rc::clone(&footer_bar);
            let pre_ex_mode = Rc::clone(&pre_ex_items);
            let cfg_mode = Rc::clone(&cfg);
            footer_bar.connect_mode(move || {
                let mut guard = ip_mode.borrow_mut();
                let Some(ref mut client) = *guard else {
                    return;
                };
                let cur_list = active_list(&stages_mode, &root_mode);
                let stage_id = stages_mode
                    .borrow()
                    .last()
                    .map(|s| s.plugin_id.clone())
                    .unwrap_or_else(|| "root".to_string());
                let Ok(resp) = client.toggle_mode(
                    &stage_id,
                    cur_list.is_grid(),
                    &search_mode.text(),
                    search_mode.cursor_position(),
                ) else {
                    return;
                };
                apply_input_text_and_suppress(
                    &search_mode,
                    &suppress_mode,
                    resp.text.as_deref(),
                    resp.suppress_change,
                );
                apply_input_response_ui(&search_mode, &footer_mode, &resp, None);
                let actions = resp.actions;
                drop(guard);
                for act in actions {
                    if act.get("type").and_then(|v| v.as_str()) == Some("ex_cancel") {
                        if let Some((saved_items, saved_mode)) = pre_ex_mode.borrow_mut().take() {
                            let c = cfg_mode.borrow();
                            cur_list.set_items_with_mode(saved_items, &c, saved_mode);
                        }
                    }
                }
                search_mode.grab_focus();
            });
        }
        {
            let primary_handler = Rc::clone(&run_primary_action);
            footer_bar.connect_primary(move || {
                primary_handler();
            });
        }
        footer_bar.connect_actions(open_action_menu_for_footer);

        window.present();
        search_input.grab_focus();

        let args: Vec<String> = std::env::args().collect();
        if args.iter().any(|a| a == "--test-action-menu") {
            let open_menu = open_action_menu.clone();
            glib::timeout_add_local_once(Duration::from_millis(300), move || {
                open_menu();
            });
        } else if let Some(plugin_id) = args
            .iter()
            .position(|a| a == "--test-plugin")
            .and_then(|idx| args.get(idx + 1))
            .cloned()
        {
            let push_test = push_stage.clone();
            glib::timeout_add_local_once(Duration::from_millis(300), move || {
                push_test(plugin_id, String::new(), PathBuf::from("/"), None);
            });
        }
    });

    app.run_with_args::<String>(&[]);
}

#[cfg(test)]
mod tests {
    use super::is_backend_query;

    #[test]
    fn test_raycast_backend_triggers() {
        for q in [
            "60 + 74",
            "32% of 5",
            "19m + 47%",
            "3.3 to nearest quarter",
            "100 usd in gbp",
            "5 btc in gbp",
            "8 dollars/hour in gbp",
            "now",
            "today",
            "time in tokyo",
            "4:00 PT in UTC",
            "35 days ago",
            "monday in 3 weeks",
            "days until 31 Mar",
            "speed of light in km/s",
            "molar mass of C6H12O6",
            "2 inches in px at 72 ppi",
            "5:00 min/km in km/h",
            "contrast #fff on #000",
        ] {
            assert!(is_backend_query(q), "is_backend_query({:?}) should be true", q);
        }
        assert!(!is_backend_query("firefox"));
        assert!(!is_backend_query("settings"));
    }

    #[test]
    fn test_resolve_howto_plugin_id() {
        assert_eq!(
            super::resolve_howto_plugin_id(Some("gopass"), None).as_deref(),
            Some("gopass")
        );
        assert_eq!(
            super::resolve_howto_plugin_id(Some("mp_detail:vim"), None).as_deref(),
            Some("vim")
        );
        let mp_item = super::ResultItem {
            id: "mp:gopass".into(),
            title: "Passwords".into(),
            subtitle: String::new(),
            icon: String::new(),
            glyph: String::new(),
            keywords: String::new(),
            expression: String::new(),
            type_label: String::new(),
            action_type: "mp_plugin".into(),
            action_value: "gopass".into(),
            is_favorite: false,
            is_header: false,
        };
        assert_eq!(
            super::resolve_howto_plugin_id(Some("marketplace"), Some(&mp_item)).as_deref(),
            Some("gopass")
        );
        let root_plugin = super::ResultItem {
            id: "plugin:gopass".into(),
            title: "Passwords".into(),
            subtitle: String::new(),
            icon: String::new(),
            glyph: String::new(),
            keywords: String::new(),
            expression: String::new(),
            type_label: "Plugin".into(),
            action_type: "plugin".into(),
            action_value: "gopass".into(),
            is_favorite: false,
            is_header: false,
        };
        assert_eq!(
            super::resolve_howto_plugin_id(None, Some(&root_plugin)).as_deref(),
            Some("gopass")
        );
        assert_eq!(super::resolve_howto_plugin_id(None, Some(&mp_item)), None);

        // Verify exact action menu placement for plugin stage and HOWTO-open state
        let row = super::ResultItem {
            id: "plugin:gopass:item1".into(),
            title: "example.com".into(),
            subtitle: "Vault".into(),
            icon: String::new(),
            glyph: String::new(),
            keywords: String::new(),
            expression: String::new(),
            type_label: "Password".into(),
            action_type: "copy".into(),
            action_value: "example.com".into(),
            is_favorite: false,
            is_header: false,
        };
        let entries = super::build_action_menu_entries(
            Some("gopass"),
            false,
            true,
            None,
            None,
            Some(&row),
        );
        assert_eq!(entries[0].id, "primary");
        assert!(entries[1].is_separator);
        assert_eq!(entries[2].id, "toggle_howto");
        assert_eq!(entries[2].title, "Show Guide (HOWTO.md)");

        let open_entries = super::build_action_menu_entries(
            Some("gopass"),
            true,
            true,
            None,
            None,
            Some(&row),
        );
        assert_eq!(open_entries[0].id, "toggle_howto");
        assert_eq!(open_entries[0].title, "Hide Guide (HOWTO.md)");
    }
}
