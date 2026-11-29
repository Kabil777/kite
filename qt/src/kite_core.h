#pragma once

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct KiteCore KiteCore;

void kite_string_free(char *ptr);
void kite_bytes_free(uint8_t *ptr, size_t len, size_t cap);

KiteCore *kite_core_new(void);
void kite_core_free(KiteCore *core);

char *kite_core_config_json(const KiteCore *core);
bool kite_core_poll_config_changed(KiteCore *core);
void kite_core_reload_all(KiteCore *core);

char *kite_core_apps_summary_json(const KiteCore *core);
char *kite_core_root_items_json(const KiteCore *core, const char *query);
void kite_core_set_dmenu_lines(KiteCore *core, const char *lines_utf8);
int32_t kite_core_dmenu_count(const KiteCore *core);
char *kite_core_dmenu_items_json(const KiteCore *core, const char *query);

char *kite_scan_apps_json(void);
bool kite_core_apply_apps_json(KiteCore *core, const char *apps_json);

bool kite_core_toggle_favorite(KiteCore *core, const char *item_id);
char *kite_core_record_and_launch_app(KiteCore *core, const char *item_id, const char *exec_cmd);

bool kite_is_backend_query(const char *q);
bool kite_core_is_backend_query(const KiteCore *core, const char *q);
int32_t kite_core_inline_debounce_ms(const KiteCore *core, const char *q);
char *kite_core_match_plugin_prefix_json(const KiteCore *core, const char *text);
char *kite_query_backend_json(const char *cfg_json, const char *query, const char *files_dir);
char *kite_run_plugin_event_json(
    const char *cfg_json,
    const char *plugin_id,
    const char *subquery,
    const char *result_id,
    const char *value_json);
char *kite_run_plugin_node_event_json(
    const char *cfg_json,
    const char *plugin_id,
    const char *subquery,
    const char *node_id,
    const char *event_name,
    const char *payload_json);
char *kite_run_core_action(const char *kind, const char *value);

bool kite_clip_preview(
    const char *clip_id,
    char **out_meta_json,
    uint8_t **out_bytes,
    size_t *out_len,
    size_t *out_cap);
int32_t kite_clip_toggle_pin(const char *clip_id);
bool kite_clip_delete(const char *clip_id);
int32_t kite_clip_clear(bool include_pinned);

void kite_clipboard_copy_text(const char *text);
char *kite_clipboard_read_text(void);
void kite_open_config_in_editor(void);

char *kite_resolve_howto_plugin_id(const char *active_stage_pid, const char *selected_item_json);
bool kite_has_plugin_howto(const char *plugin_id);
char *kite_load_plugin_howto(const char *plugin_id);

bool kite_core_has_input_plugin(const KiteCore *core);
bool kite_core_is_vim_enabled(const KiteCore *core);
bool kite_core_input_fast_passthrough(
    const KiteCore *core,
    const char *key_name,
    const char *key_char_utf8,
    bool ctrl,
    bool alt,
    bool shift);
char *kite_core_input_send_key_json(KiteCore *core, const char *params_json);
char *kite_core_input_notify_stage_json(
    KiteCore *core,
    const char *stage_id,
    bool is_grid,
    const char *text,
    int32_t cursor);
char *kite_core_input_toggle_mode_json(
    KiteCore *core,
    const char *stage_id,
    bool is_grid,
    const char *text,
    int32_t cursor);
void kite_core_input_set_register(KiteCore *core, const char *reg, const char *value);
char *kite_core_input_menu_key_json(
    const KiteCore *core,
    const char *key_name,
    const char *mods_json,
    bool *pending_g);
char *kite_core_ex_context_json(const KiteCore *core);

char *kite_core_ex_commands_json(const KiteCore *core, const char *filter);

char *kite_marketplace_list_json(void);
char *kite_marketplace_refresh_sources_json(void);
char *kite_marketplace_install_json(const char *target, bool install_deps);
char *kite_marketplace_update_json(const char *target);
char *kite_marketplace_uninstall_json(const char *plugin_id);
char *kite_marketplace_toggle_enabled(const char *plugin_id, bool enabled);
char *kite_marketplace_save_overrides(
    const char *plugin_id,
    const char *config_json,
    const char *defaults_json);
char *kite_marketplace_reset_overrides(const char *plugin_id);

#ifdef __cplusplus
}
#endif
