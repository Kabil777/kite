use crate::apps::{self, AppItem};
use crate::backend;
use crate::catalog;
use crate::commands::{self, CommandItem};
use crate::config::{self, KiteConfig};
use crate::favorites;
use crate::model::ResultItem;
use crate::native_plugins;
use crate::ranking;
use crate::vim::InputController;
use crate::watcher::ConfigWatcher;
use serde_json::json;
use std::ffi::{c_char, CStr, CString};
use std::ptr;

pub struct KiteCore {
    pub cfg: KiteConfig,
    pub apps: Vec<AppItem>,
    pub commands: Vec<CommandItem>,
    pub plugin_shortcuts: Vec<commands::PluginShortcut>,
    pub inline_providers: Vec<commands::InlineProvider>,
    pub favorites: Vec<String>,
    pub dmenu_items: Vec<String>,
    pub input: InputController,
    pub watcher: Option<ConfigWatcher>,
}

fn to_c_string(s: String) -> *mut c_char {
    let clean = if s.contains('\0') {
        s.replace('\0', "")
    } else {
        s
    };
    CString::new(clean)
        .unwrap_or_else(|_| CString::new("").unwrap())
        .into_raw()
}

unsafe fn from_c_str<'a>(ptr: *const c_char) -> &'a str {
    if ptr.is_null() {
        return "";
    }
    CStr::from_ptr(ptr).to_str().unwrap_or("")
}

fn err_to_json(err: String) -> *mut c_char {
    to_c_string(json!({ "ok": false, "error": err }).to_string())
}

#[no_mangle]
pub extern "C" fn kite_string_free(ptr: *mut c_char) {
    if !ptr.is_null() {
        unsafe {
            drop(CString::from_raw(ptr));
        }
    }
}

#[no_mangle]
pub extern "C" fn kite_bytes_free(ptr: *mut u8, len: usize, cap: usize) {
    if !ptr.is_null() && cap > 0 {
        unsafe {
            drop(Vec::from_raw_parts(ptr, len, cap));
        }
    }
}

#[no_mangle]
pub extern "C" fn kite_core_new() -> *mut KiteCore {
    let _ = config::ensure_default_config_file();
    let cfg = config::load_config();
    config::sync_pinentry_config(&cfg);
    if std::env::var_os("KITE_NO_AUTO_WATCH").is_none() {
        crate::clipboard::ensure_watcher_running(&cfg.clipboard);
    }
    let loaded_favs = favorites::load_favorites();
    let favorites = if loaded_favs.is_empty() {
        cfg.favorites.clone()
    } else {
        loaded_favs
    };
    let apps = apps::load_cached_desktop_applications().unwrap_or_default();
    let commands = commands::get_all_commands(Some(&cfg));
    let plugin_shortcuts = commands::discover_plugin_shortcuts(Some(&cfg));
    let inline_providers = commands::discover_inline_providers(Some(&cfg));
    let mut input = InputController::from_config(&cfg);
    input.set_plugin_shortcuts(&plugin_shortcuts);
    let watcher = ConfigWatcher::spawn();
    Box::into_raw(Box::new(KiteCore {
        cfg,
        apps,
        commands,
        plugin_shortcuts,
        inline_providers,
        favorites,
        dmenu_items: Vec::new(),
        input,
        watcher,
    }))
}

#[no_mangle]
pub unsafe extern "C" fn kite_core_free(core: *mut KiteCore) {
    if !core.is_null() {
        drop(Box::from_raw(core));
    }
}

#[no_mangle]
pub unsafe extern "C" fn kite_core_config_json(core: *const KiteCore) -> *mut c_char {
    if core.is_null() {
        return to_c_string("{}".to_string());
    }
    let c = &*core;
    to_c_string(serde_json::to_string(&c.cfg).unwrap_or_else(|_| "{}".to_string()))
}

#[no_mangle]
pub unsafe extern "C" fn kite_core_poll_config_changed(core: *mut KiteCore) -> bool {
    if core.is_null() {
        return false;
    }
    let c = &mut *core;
    let dirty = c.watcher.as_ref().is_some_and(|w| w.poll_dirty());
    if dirty {
        kite_core_reload_all(core);
    }
    dirty
}

#[no_mangle]
pub unsafe extern "C" fn kite_core_reload_all(core: *mut KiteCore) {
    if core.is_null() {
        return;
    }
    let c = &mut *core;
    c.cfg = config::load_config();
    config::sync_pinentry_config(&c.cfg);
    let loaded_favs = favorites::load_favorites();
    c.favorites = if loaded_favs.is_empty() {
        c.cfg.favorites.clone()
    } else {
        loaded_favs
    };
    c.commands = commands::get_all_commands(Some(&c.cfg));
    c.plugin_shortcuts = commands::discover_plugin_shortcuts(Some(&c.cfg));
    c.inline_providers = commands::discover_inline_providers(Some(&c.cfg));
    c.input.update_config(&c.cfg);
    c.input.set_plugin_shortcuts(&c.plugin_shortcuts);
}

#[no_mangle]
pub unsafe extern "C" fn kite_core_apps_summary_json(core: *const KiteCore) -> *mut c_char {
    if core.is_null() {
        return to_c_string("{\"favorites\":0,\"apps\":0}".to_string());
    }
    let c = &*core;
    to_c_string(
        json!({
            "favorites": c.favorites.len(),
            "apps": c.apps.len(),
        })
        .to_string(),
    )
}

#[no_mangle]
pub unsafe extern "C" fn kite_core_root_items_json(
    core: *const KiteCore,
    query: *const c_char,
) -> *mut c_char {
    if core.is_null() {
        return to_c_string("[]".to_string());
    }
    let c = &*core;
    let q = from_c_str(query);
    let mut items = ranking::rank_items(q, &c.apps, &c.commands, &c.favorites, c.cfg.results.limit);
    ranking::append_web_fallbacks(&mut items, q);
    to_c_string(serde_json::to_string(&items).unwrap_or_else(|_| "[]".to_string()))
}

#[no_mangle]
pub unsafe extern "C" fn kite_core_set_dmenu_lines(
    core: *mut KiteCore,
    lines_utf8: *const c_char,
) {
    if core.is_null() {
        return;
    }
    let c = &mut *core;
    let raw = from_c_str(lines_utf8);
    let lines = if raw.is_empty() {
        Vec::new()
    } else {
        let mut v: Vec<String> = raw
            .split('\n')
            .map(|s| s.strip_suffix('\r').unwrap_or(s).to_string())
            .collect();
        if raw.ends_with('\n') && v.last().is_some_and(|s| s.is_empty()) {
            v.pop();
        }
        v
    };
    c.dmenu_items = lines;
}

#[no_mangle]
pub unsafe extern "C" fn kite_core_dmenu_count(core: *const KiteCore) -> i32 {
    if core.is_null() {
        return 0;
    }
    (*core).dmenu_items.len() as i32
}

#[no_mangle]
pub unsafe extern "C" fn kite_core_dmenu_items_json(
    core: *const KiteCore,
    query: *const c_char,
) -> *mut c_char {
    if core.is_null() {
        return to_c_string("[]".to_string());
    }
    let c = &*core;
    let q = from_c_str(query);
    let limit = c.cfg.results.limit.max(250);
    let items = ranking::rank_dmenu_items(&c.dmenu_items, q, limit);
    to_c_string(serde_json::to_string(&items).unwrap_or_else(|_| "[]".to_string()))
}

#[no_mangle]
pub extern "C" fn kite_scan_apps_json() -> *mut c_char {
    let apps = apps::scan_desktop_applications();
    to_c_string(serde_json::to_string(&apps).unwrap_or_else(|_| "[]".to_string()))
}

#[no_mangle]
pub unsafe extern "C" fn kite_core_apply_apps_json(
    core: *mut KiteCore,
    apps_json: *const c_char,
) -> bool {
    if core.is_null() || apps_json.is_null() {
        return false;
    }
    let c = &mut *core;
    let raw = from_c_str(apps_json);
    match serde_json::from_str::<Vec<AppItem>>(raw) {
        Ok(apps) => {
            c.apps = apps;
            true
        }
        Err(_) => false,
    }
}

#[no_mangle]
pub unsafe extern "C" fn kite_core_toggle_favorite(
    core: *mut KiteCore,
    item_id: *const c_char,
) -> bool {
    if core.is_null() {
        return false;
    }
    let c = &mut *core;
    let id = from_c_str(item_id);
    if id.is_empty() {
        return false;
    }
    let is_now_fav = favorites::toggle_favorite(id);
    c.favorites = favorites::load_favorites();
    is_now_fav
}

#[no_mangle]
pub unsafe extern "C" fn kite_core_record_and_launch_app(
    core: *mut KiteCore,
    item_id: *const c_char,
    exec_cmd: *const c_char,
) -> *mut c_char {
    let id = from_c_str(item_id);
    let exec = from_c_str(exec_cmd);
    if !id.is_empty() {
        apps::record_launch(id);
        if !core.is_null() {
            let c = &mut *core;
            if let Some(app) = c.apps.iter_mut().find(|a| a.id == id) {
                app.frecency = app.frecency.saturating_add(1);
            }
        }
    }
    if !exec.is_empty() {
        if let Err(e) = apps::launch_app(exec) {
            return to_c_string(e.to_string());
        }
    }
    ptr::null_mut()
}

#[no_mangle]
pub unsafe extern "C" fn kite_is_backend_query(q: *const c_char) -> bool {
    backend::is_backend_query(from_c_str(q))
}

#[no_mangle]
pub unsafe extern "C" fn kite_core_is_backend_query(
    core: *const KiteCore,
    q: *const c_char,
) -> bool {
    let query = from_c_str(q);
    if core.is_null() {
        return backend::is_backend_query(query);
    }
    let c = &*core;
    backend::is_backend_query_for_providers(&c.inline_providers, query)
}

#[no_mangle]
pub unsafe extern "C" fn kite_core_inline_debounce_ms(
    core: *const KiteCore,
    q: *const c_char,
) -> i32 {
    if core.is_null() {
        return 50;
    }
    let c = &*core;
    let matched = commands::match_inline_providers(&c.inline_providers, from_c_str(q));
    if matched.is_empty() {
        90
    } else {
        commands::min_inline_debounce_ms(&matched)
    }
}

#[no_mangle]
pub unsafe extern "C" fn kite_core_match_plugin_prefix_json(
    core: *const KiteCore,
    text: *const c_char,
) -> *mut c_char {
    if core.is_null() {
        return ptr::null_mut();
    }
    let c = &*core;
    match commands::match_plugin_prefix_full(&c.plugin_shortcuts, from_c_str(text)) {
        Some(commands::PrefixMatchResult::Single { plugin_id, query }) => to_c_string(
            json!({ "ambiguous": false, "plugin_id": plugin_id, "query": query }).to_string(),
        ),
        Some(commands::PrefixMatchResult::Conflict {
            prefix,
            query,
            candidates,
        }) => to_c_string(
            json!({
                "ambiguous": true,
                "prefix": prefix,
                "query": query,
                "candidates": candidates,
            })
            .to_string(),
        ),
        None => ptr::null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn kite_query_backend_json(
    cfg_json: *const c_char,
    query: *const c_char,
    files_dir: *const c_char,
) -> *mut c_char {
    let cfg: KiteConfig = serde_json::from_str(from_c_str(cfg_json)).unwrap_or_default();
    let q = from_c_str(query);
    let fdir = from_c_str(files_dir);
    let fdir_opt = if fdir.is_empty() { None } else { Some(fdir) };
    match backend::query_backend_full_with_dir(q, &cfg, fdir_opt) {
        Ok(res) => to_c_string(
            json!({
                "ok": true,
                "items": res.items,
                "actions": res.actions,
                "filters": res.filters,
                "catalog": res.catalog,
                "nodes": res.nodes,
            })
            .to_string(),
        ),
        Err(e) => err_to_json(e),
    }
}

#[no_mangle]
pub unsafe extern "C" fn kite_run_plugin_event_json(
    cfg_json: *const c_char,
    plugin_id: *const c_char,
    subquery: *const c_char,
    result_id: *const c_char,
    value_json: *const c_char,
) -> *mut c_char {
    let cfg: KiteConfig = serde_json::from_str(from_c_str(cfg_json)).unwrap_or_default();
    let pid = from_c_str(plugin_id);
    let subq = from_c_str(subquery);
    let rid = from_c_str(result_id);
    let val: serde_json::Value =
        serde_json::from_str(from_c_str(value_json)).unwrap_or(serde_json::Value::Null);
    match backend::run_plugin_event(pid, subq, rid, &val, &cfg) {
        Ok(outcome) => to_c_string(json!({ "ok": true, "outcome": outcome }).to_string()),
        Err(e) => err_to_json(e),
    }
}

#[no_mangle]
pub unsafe extern "C" fn kite_run_plugin_node_event_json(
    cfg_json: *const c_char,
    plugin_id: *const c_char,
    subquery: *const c_char,
    node_id: *const c_char,
    event_name: *const c_char,
    payload_json: *const c_char,
) -> *mut c_char {
    let cfg: KiteConfig = serde_json::from_str(from_c_str(cfg_json)).unwrap_or_default();
    let pid = from_c_str(plugin_id);
    let subq = from_c_str(subquery);
    let nid = from_c_str(node_id);
    let ev = from_c_str(event_name);
    let payload: serde_json::Value =
        serde_json::from_str(from_c_str(payload_json)).unwrap_or_else(|_| json!({}));
    let value = payload.get("value").cloned().unwrap_or(serde_json::Value::Null);
    let inputs = payload.get("inputs").cloned();
    match backend::run_plugin_event_full(pid, subq, nid, Some(ev), &value, inputs.as_ref(), &cfg) {
        Ok(outcome) => to_c_string(json!({ "ok": true, "outcome": outcome }).to_string()),
        Err(e) => err_to_json(e),
    }
}

#[no_mangle]
pub unsafe extern "C" fn kite_run_core_action(
    kind: *const c_char,
    value: *const c_char,
) -> *mut c_char {
    match backend::run_core_action(from_c_str(kind), from_c_str(value)) {
        Ok(()) => ptr::null_mut(),
        Err(e) => to_c_string(e),
    }
}

#[no_mangle]
pub unsafe extern "C" fn kite_clip_preview(
    clip_id: *const c_char,
    out_meta_json: *mut *mut c_char,
    out_bytes: *mut *mut u8,
    out_len: *mut usize,
    out_cap: *mut usize,
) -> bool {
    if !out_meta_json.is_null() {
        *out_meta_json = ptr::null_mut();
    }
    if !out_bytes.is_null() {
        *out_bytes = ptr::null_mut();
    }
    if !out_len.is_null() {
        *out_len = 0;
    }
    if !out_cap.is_null() {
        *out_cap = 0;
    }
    let cfg = config::load_config();
    let preview_res = if cfg.clipboard.backend.eq_ignore_ascii_case("cliphist") {
        native_plugins::query_clip_preview(from_c_str(clip_id))
    } else {
        crate::clipboard::preview_item(from_c_str(clip_id))
    };
    match preview_res {
        Ok(prev) => {
            let meta = json!({
                "ok": true,
                "content_type": prev.content_type,
                "preview_text": prev.preview_text,
                "dimensions": prev.dimensions,
                "size": prev.size,
            });
            if !out_meta_json.is_null() {
                *out_meta_json = to_c_string(meta.to_string());
            }
            if let Some(mut img) = prev.image_png {
                if !out_bytes.is_null() && !out_len.is_null() && !out_cap.is_null() && !img.is_empty()
                {
                    *out_len = img.len();
                    *out_cap = img.capacity();
                    *out_bytes = img.as_mut_ptr();
                    std::mem::forget(img);
                }
            }
            true
        }
        Err(e) => {
            if !out_meta_json.is_null() {
                *out_meta_json = err_to_json(e);
            }
            false
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn kite_clip_toggle_pin(clip_id: *const c_char) -> i32 {
    let cfg = config::load_config();
    if cfg.clipboard.backend.eq_ignore_ascii_case("cliphist") {
        return -1;
    }
    match crate::clipboard::toggle_pin(from_c_str(clip_id)) {
        Ok(true) => 1,
        Ok(false) => 0,
        Err(_) => -1,
    }
}

#[no_mangle]
pub unsafe extern "C" fn kite_clip_delete(clip_id: *const c_char) -> bool {
    let cfg = config::load_config();
    if cfg.clipboard.backend.eq_ignore_ascii_case("cliphist") {
        return false;
    }
    crate::clipboard::delete_item(from_c_str(clip_id)).is_ok()
}

#[no_mangle]
pub extern "C" fn kite_clip_clear(include_pinned: bool) -> i32 {
    let cfg = config::load_config();
    if cfg.clipboard.backend.eq_ignore_ascii_case("cliphist") {
        return -1;
    }
    match crate::clipboard::clear_history(include_pinned) {
        Ok(n) => n as i32,
        Err(_) => -1,
    }
}

#[no_mangle]
pub unsafe extern "C" fn kite_clipboard_copy_text(text: *const c_char) {
    backend::copy_text_clipboard(from_c_str(text));
}

#[no_mangle]
pub extern "C" fn kite_clipboard_read_text() -> *mut c_char {
    match backend::read_text_clipboard() {
        Some(s) => to_c_string(s),
        None => ptr::null_mut(),
    }
}

#[no_mangle]
pub extern "C" fn kite_open_config_in_editor() {
    config::open_config_in_editor();
}

#[no_mangle]
pub unsafe extern "C" fn kite_resolve_howto_plugin_id(
    active_stage_pid: *const c_char,
    selected_item_json: *const c_char,
) -> *mut c_char {
    let pid_raw = from_c_str(active_stage_pid);
    let pid_opt = if pid_raw.is_empty() {
        None
    } else {
        Some(pid_raw)
    };
    let sel_raw = from_c_str(selected_item_json);
    let sel_opt: Option<ResultItem> = if sel_raw.is_empty() {
        None
    } else {
        serde_json::from_str(sel_raw).ok()
    };
    match backend::resolve_howto_plugin_id(pid_opt, sel_opt.as_ref()) {
        Some(id) => to_c_string(id),
        None => ptr::null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn kite_has_plugin_howto(plugin_id: *const c_char) -> bool {
    backend::plugin_howto_path(from_c_str(plugin_id)).is_some()
}

#[no_mangle]
pub unsafe extern "C" fn kite_load_plugin_howto(plugin_id: *const c_char) -> *mut c_char {
    match backend::load_plugin_howto(from_c_str(plugin_id)) {
        Some(md) => to_c_string(md),
        None => ptr::null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn kite_core_has_input_plugin(core: *const KiteCore) -> bool {
    !core.is_null()
}

#[no_mangle]
pub unsafe extern "C" fn kite_core_is_vim_enabled(core: *const KiteCore) -> bool {
    !core.is_null() && (*core).input.is_vim_enabled()
}

#[no_mangle]
pub unsafe extern "C" fn kite_core_input_fast_passthrough(
    core: *const KiteCore,
    key_name: *const c_char,
    key_char_utf8: *const c_char,
    ctrl: bool,
    alt: bool,
    shift: bool,
) -> bool {
    if core.is_null() {
        return true;
    }
    let name = from_c_str(key_name);
    let ch = from_c_str(key_char_utf8).chars().next();
    (*core)
        .input
        .should_fast_passthrough(name, ch, ctrl, alt, shift)
}

#[no_mangle]
pub unsafe extern "C" fn kite_core_input_send_key_json(
    core: *mut KiteCore,
    params_json: *const c_char,
) -> *mut c_char {
    if core.is_null() {
        return ptr::null_mut();
    }
    let c = &mut *core;
    let params: serde_json::Value =
        serde_json::from_str(from_c_str(params_json)).unwrap_or_else(|_| json!({}));
    let key = params.get("key").and_then(|v| v.as_str()).unwrap_or("");
    let modifiers: Vec<String> = params
        .get("modifiers")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let text = params.get("text").and_then(|v| v.as_str()).unwrap_or("");
    let cursor = params.get("cursor").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
    let stage_id = params
        .get("stage_id")
        .and_then(|v| v.as_str())
        .unwrap_or("root");
    let is_grid = params
        .get("is_grid")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let has_filter = params
        .get("has_filter")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let clipboard_text = params.get("clipboard_text").and_then(|v| v.as_str());
    let selected_text = params.get("selected_text").and_then(|v| v.as_str());

    let resp = c.input.handle_key(
        key,
        &modifiers,
        text,
        cursor,
        stage_id,
        is_grid,
        has_filter,
        clipboard_text,
        selected_text,
        &c.cfg,
    );
    to_c_string(serde_json::to_string(&resp).unwrap_or_else(|_| "{}".to_string()))
}

#[no_mangle]
pub unsafe extern "C" fn kite_core_input_notify_stage_json(
    core: *mut KiteCore,
    stage_id: *const c_char,
    is_grid: bool,
    text: *const c_char,
    cursor: i32,
) -> *mut c_char {
    if core.is_null() {
        return ptr::null_mut();
    }
    let resp = (*core).input.notify_stage(
        from_c_str(stage_id),
        is_grid,
        from_c_str(text),
        (cursor >= 0).then_some(cursor),
    );
    to_c_string(serde_json::to_string(&resp).unwrap_or_else(|_| "{}".to_string()))
}

#[no_mangle]
pub unsafe extern "C" fn kite_core_input_toggle_mode_json(
    core: *mut KiteCore,
    stage_id: *const c_char,
    is_grid: bool,
    text: *const c_char,
    cursor: i32,
) -> *mut c_char {
    if core.is_null() {
        return ptr::null_mut();
    }
    let c = &mut *core;
    let resp = c.input.toggle_mode(
        from_c_str(stage_id),
        is_grid,
        from_c_str(text),
        cursor,
        &c.cfg,
    );
    to_c_string(serde_json::to_string(&resp).unwrap_or_else(|_| "{}".to_string()))
}

#[no_mangle]
pub unsafe extern "C" fn kite_core_input_set_register(
    core: *mut KiteCore,
    reg: *const c_char,
    value: *const c_char,
) {
    if core.is_null() {
        return;
    }
    (*core)
        .input
        .set_register(from_c_str(reg), from_c_str(value));
}

#[no_mangle]
pub unsafe extern "C" fn kite_core_input_menu_key_json(
    core: *const KiteCore,
    key_name: *const c_char,
    mods_json: *const c_char,
    pending_g: *mut bool,
) -> *mut c_char {
    if core.is_null() {
        return to_c_string("{\"handled\":false}".to_string());
    }
    let mods: Vec<String> = serde_json::from_str(from_c_str(mods_json)).unwrap_or_default();
    let mut pg = if pending_g.is_null() {
        false
    } else {
        *pending_g
    };
    let action = (*core)
        .input
        .handle_menu_key(from_c_str(key_name), &mods, &mut pg);
    if !pending_g.is_null() {
        *pending_g = pg;
    }
    let out = match action {
        Some(act) => json!({ "handled": true, "action": act }),
        None => json!({ "handled": false }),
    };
    to_c_string(out.to_string())
}

#[no_mangle]
pub unsafe extern "C" fn kite_core_ex_context_json(core: *const KiteCore) -> *mut c_char {
    let default_cfg;
    let cfg_ref = if core.is_null() {
        default_cfg = KiteConfig::default();
        &default_cfg
    } else {
        &(*core).cfg
    };
    let cmds_val = commands::export_ex_commands(cfg_ref);
    to_c_string(
        json!({
            "commands": cmds_val,
            "aliases": cfg_ref.aliases,
        })
        .to_string(),
    )
}

#[no_mangle]
pub unsafe extern "C" fn kite_core_ex_commands_json(
    core: *const KiteCore,
    filter: *const c_char,
) -> *mut c_char {
    let default_cfg;
    let cfg_ref = if core.is_null() {
        default_cfg = KiteConfig::default();
        &default_cfg
    } else {
        &(*core).cfg
    };
    let cmds_val = commands::export_ex_commands(cfg_ref);
    let q_low = from_c_str(filter).trim().to_lowercase();
    let mut items: Vec<ResultItem> = Vec::new();

    for (cmd, title, sub) in [
        ("q", ":q — Quit / Back", "Pop current stage or close KITE"),
        ("set", ":set — Edit Settings", "Open ~/.config/kite/config.yaml"),
        ("u", ":u — Undo", "Undo last input bar edit"),
        ("reg", ":reg — Registers", "Browse & paste Vim registers"),
        ("delreg", ":delreg — Delete Register", "Clear a saved register (:delreg a or *)"),
    ] {
        if q_low.is_empty() || cmd.contains(&q_low) || title.to_lowercase().contains(&q_low) {
            items.push(ResultItem {
                id: format!("host:{}", cmd),
                title: title.to_string(),
                subtitle: sub.to_string(),
                icon: String::new(),
                glyph: "\u{f120}".to_string(),
                keywords: String::new(),
                expression: String::new(),
                type_label: "Host".to_string(),
                action_type: "ex_noop".to_string(),
                action_value: cmd.to_string(),
                is_favorite: false,
                is_header: false,
                push: false,
                preview: None,
            });
        }
    }

    if let Some(arr) = cmds_val.as_array() {
        for v in arr {
            let Some(raw_id) = v.get("id").and_then(|x| x.as_str()) else {
                continue;
            };
            let slug = raw_id
                .strip_prefix("cmd:")
                .or_else(|| raw_id.strip_prefix("plugin:"))
                .or_else(|| raw_id.strip_prefix("mode:"))
                .unwrap_or(raw_id)
                .to_lowercase();
            let raw_title = v.get("title").and_then(|x| x.as_str()).unwrap_or(&slug);
            let sub = v.get("subtitle").and_then(|x| x.as_str()).unwrap_or("");
            let kw = v.get("keywords").and_then(|x| x.as_str()).unwrap_or("");
            if !q_low.is_empty()
                && !slug.contains(&q_low)
                && !raw_title.to_lowercase().contains(&q_low)
                && !kw.to_lowercase().contains(&q_low)
            {
                continue;
            }
            items.push(ResultItem {
                id: format!("ex:{}", slug),
                title: format!(":{} — {}", slug, raw_title),
                subtitle: sub.to_string(),
                icon: String::new(),
                glyph: "\u{f120}".to_string(),
                keywords: String::new(),
                expression: String::new(),
                type_label: "Ex".to_string(),
                action_type: "ex_noop".to_string(),
                action_value: slug,
                is_favorite: false,
                is_header: false,
                push: false,
                preview: None,
            });
        }
    }
    to_c_string(serde_json::to_string(&items).unwrap_or_else(|_| "[]".to_string()))
}

#[no_mangle]
pub extern "C" fn kite_marketplace_list_json() -> *mut c_char {
    let plugins = catalog::load_marketplace_snapshot();
    to_c_string(serde_json::to_string(&plugins).unwrap_or_else(|_| "[]".to_string()))
}

#[no_mangle]
pub extern "C" fn kite_marketplace_refresh_sources_json() -> *mut c_char {
    match catalog::refresh_sources(None) {
        Ok(summary) => to_c_string(json!({ "ok": true, "sources": summary }).to_string()),
        Err(e) => err_to_json(e),
    }
}

#[no_mangle]
pub unsafe extern "C" fn kite_marketplace_install_json(
    target: *const c_char,
    install_deps: bool,
) -> *mut c_char {
    let t = from_c_str(target);
    match catalog::install_plugin(t) {
        Ok(meta) => {
            let deps_msg = if install_deps {
                if let Ok(rep) = catalog::check_plugin_dependencies(&meta.id) {
                    if !rep.is_satisfied() {
                        catalog::install_missing_dependencies_cli(&rep, false).err()
                    } else {
                        None
                    }
                } else {
                    None
                }
            } else {
                None
            };
            to_c_string(
                json!({
                    "ok": true,
                    "id": meta.id,
                    "version": meta.version,
                    "deps_warning": deps_msg,
                })
                .to_string(),
            )
        }
        Err(e) => err_to_json(e),
    }
}

#[no_mangle]
pub unsafe extern "C" fn kite_marketplace_update_json(target: *const c_char) -> *mut c_char {
    let raw = from_c_str(target);
    let target_opt = if raw.is_empty() { None } else { Some(raw) };
    match catalog::update_plugins(target_opt) {
        Ok(metas) => {
            let ids: Vec<String> = metas.into_iter().map(|m| m.id).collect();
            to_c_string(json!({ "ok": true, "updated": ids }).to_string())
        }
        Err(e) => err_to_json(e),
    }
}

#[no_mangle]
pub unsafe extern "C" fn kite_marketplace_uninstall_json(plugin_id: *const c_char) -> *mut c_char {
    match catalog::uninstall_plugin(from_c_str(plugin_id)) {
        Ok(msg) => to_c_string(json!({ "ok": true, "message": msg }).to_string()),
        Err(e) => err_to_json(e),
    }
}

#[no_mangle]
pub unsafe extern "C" fn kite_marketplace_toggle_enabled(
    plugin_id: *const c_char,
    enabled: bool,
) -> *mut c_char {
    match config::save_plugin_enabled(from_c_str(plugin_id), enabled) {
        Ok(()) => to_c_string("{\"ok\":true}".to_string()),
        Err(e) => err_to_json(e),
    }
}

#[no_mangle]
pub unsafe extern "C" fn kite_marketplace_save_overrides(
    plugin_id: *const c_char,
    config_json: *const c_char,
    defaults_json: *const c_char,
) -> *mut c_char {
    let values: serde_json::Value =
        serde_json::from_str(from_c_str(config_json)).unwrap_or_else(|_| json!({}));
    let defaults: serde_json::Value =
        serde_json::from_str(from_c_str(defaults_json)).unwrap_or_else(|_| json!({}));
    match config::save_plugin_config_overrides(from_c_str(plugin_id), &values, &defaults) {
        Ok(()) => to_c_string("{\"ok\":true}".to_string()),
        Err(e) => err_to_json(e),
    }
}

#[no_mangle]
pub unsafe extern "C" fn kite_marketplace_reset_overrides(plugin_id: *const c_char) -> *mut c_char {
    match config::reset_plugin_overrides(from_c_str(plugin_id)) {
        Ok(()) => to_c_string("{\"ok\":true}".to_string()),
        Err(e) => err_to_json(e),
    }
}
