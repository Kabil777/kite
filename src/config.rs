use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

pub const DEFAULT_YAML: &str = include_str!("defaults.yaml");

fn default_window_width() -> i32 { 750 }
fn default_window_height() -> i32 { 520 }
fn default_window_padding() -> i32 { 8 }
fn default_window_radius() -> i32 { 8 }
fn default_window_opacity() -> f64 { 0.92 }
fn default_window_blur() -> bool { true }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WindowConfig {
    #[serde(default = "default_window_width")]
    pub width: i32,
    #[serde(default = "default_window_height")]
    pub height: i32,
    #[serde(default = "default_window_padding")]
    pub padding: i32,
    #[serde(default = "default_window_radius")]
    pub radius: i32,
    #[serde(default = "default_window_opacity")]
    pub opacity: f64,
    #[serde(default = "default_window_blur")]
    pub blur: bool,
}

impl WindowConfig {
    pub fn effective_opacity(&self) -> f64 {
        if self.opacity.is_finite() {
            self.opacity.clamp(0.20, 1.0)
        } else {
            default_window_opacity()
        }
    }

    pub fn should_blur(&self) -> bool {
        self.blur && self.effective_opacity() < 0.999
    }
}

impl Default for WindowConfig {
    fn default() -> Self {
        Self {
            width: default_window_width(),
            height: default_window_height(),
            padding: default_window_padding(),
            radius: default_window_radius(),
            opacity: default_window_opacity(),
            blur: default_window_blur(),
        }
    }
}

fn default_sans_font_family() -> String { "Adwaita Sans".to_string() }
fn default_mono_font_family() -> String { "JetBrainsMono Nerd Font".to_string() }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FontsConfig {
    #[serde(default = "default_sans_font_family")]
    pub sans: String,
    #[serde(default = "default_mono_font_family")]
    pub mono: String,
}

impl Default for FontsConfig {
    fn default() -> Self {
        Self {
            sans: default_sans_font_family(),
            mono: default_mono_font_family(),
        }
    }
}

fn default_search_height() -> i32 { 72 }
fn default_search_padding() -> i32 { 18 }
fn default_search_font_family() -> String { default_mono_font_family() }
fn default_search_font_size() -> i32 { 20 }
fn default_search_placeholder() -> String { "Search for apps and commands…".to_string() }
fn default_inline_timeout_ms() -> u64 { 250 }

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SearchInlineConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub provider: String,
    #[serde(default)]
    pub priority: Vec<String>,
    #[serde(default = "default_inline_timeout_ms")]
    pub timeout_ms: u64,
}

impl Default for SearchInlineConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            provider: String::new(),
            priority: Vec::new(),
            timeout_ms: default_inline_timeout_ms(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchConfig {
    #[serde(default = "default_search_height")]
    pub height: i32,
    #[serde(default = "default_search_padding")]
    pub padding: i32,
    #[serde(default = "default_search_font_family")]
    pub font_family: String,
    #[serde(default = "default_search_font_size")]
    pub font_size: i32,
    #[serde(default = "default_search_placeholder")]
    pub placeholder: String,
    #[serde(default)]
    pub inline: SearchInlineConfig,
}

impl Default for SearchConfig {
    fn default() -> Self {
        Self {
            height: default_search_height(),
            padding: default_search_padding(),
            font_family: default_search_font_family(),
            font_size: default_search_font_size(),
            placeholder: default_search_placeholder(),
            inline: SearchInlineConfig::default(),
        }
    }
}

fn default_results_row_height() -> i32 { 48 }
fn default_results_layout() -> String { "inline".to_string() }
fn default_results_padding() -> i32 { 12 }
fn default_results_gap() -> i32 { 0 }
fn default_results_limit() -> usize { 60 }
fn default_results_font_family() -> String { "JetBrainsMono Nerd Font".to_string() }
fn default_results_font_size() -> i32 { 16 }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResultsConfig {
    #[serde(default = "default_results_row_height")]
    pub row_height: i32,
    #[serde(default = "default_results_layout")]
    pub layout: String,
    #[serde(default = "default_results_padding")]
    pub padding: i32,
    #[serde(default = "default_results_gap")]
    pub gap: i32,
    #[serde(default = "default_results_limit")]
    pub limit: usize,
    #[serde(default = "default_results_font_family")]
    pub font_family: String,
    #[serde(default = "default_results_font_size")]
    pub font_size: i32,
}

impl Default for ResultsConfig {
    fn default() -> Self {
        Self {
            row_height: default_results_row_height(),
            layout: default_results_layout(),
            padding: default_results_padding(),
            gap: default_results_gap(),
            limit: default_results_limit(),
            font_family: default_results_font_family(),
            font_size: default_results_font_size(),
        }
    }
}

fn default_icons_theme() -> String { "Adwaita".to_string() }
fn default_icons_size() -> i32 { 28 }
fn default_icons_search_size() -> i32 { 20 }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IconsConfig {
    #[serde(default = "default_icons_theme")]
    pub theme: String,
    #[serde(default = "default_icons_size")]
    pub size: i32,
    #[serde(default = "default_icons_search_size")]
    pub search_size: i32,
}

impl Default for IconsConfig {
    fn default() -> Self {
        Self {
            theme: default_icons_theme(),
            size: default_icons_size(),
            search_size: default_icons_search_size(),
        }
    }
}

fn default_footer_visible() -> bool { true }
fn default_footer_height() -> i32 { 46 }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FooterConfig {
    #[serde(default = "default_footer_visible")]
    pub visible: bool,
    #[serde(default = "default_footer_height")]
    pub height: i32,
}

impl Default for FooterConfig {
    fn default() -> Self {
        Self {
            visible: default_footer_visible(),
            height: default_footer_height(),
        }
    }
}

fn default_color_background() -> String { "#232428".to_string() }
fn default_color_search() -> String { "#2a2b30".to_string() }
fn default_color_selected() -> String { "#373940".to_string() }
fn default_color_text() -> String { "#f1f2f5".to_string() }
fn default_color_muted() -> String { "#a1a4af".to_string() }
fn default_color_border() -> String { "#41434b".to_string() }
fn default_color_accent() -> String { "#8fb9ff".to_string() }
fn default_theme_name() -> String { "default".to_string() }

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ColorsConfig {
    #[serde(default = "default_color_background")]
    pub background: String,
    #[serde(default = "default_color_search")]
    pub search: String,
    #[serde(default = "default_color_selected")]
    pub selected: String,
    #[serde(default = "default_color_text")]
    pub text: String,
    #[serde(default = "default_color_muted")]
    pub muted: String,
    #[serde(default = "default_color_border")]
    pub border: String,
    #[serde(default = "default_color_accent")]
    pub accent: String,
}

impl Default for ColorsConfig {
    fn default() -> Self {
        Self {
            background: default_color_background(),
            search: default_color_search(),
            selected: default_color_selected(),
            text: default_color_text(),
            muted: default_color_muted(),
            border: default_color_border(),
            accent: default_color_accent(),
        }
    }
}

pub fn builtin_themes() -> Vec<(&'static str, ColorsConfig)> {
    let mk = |bg: &str, sr: &str, sel: &str, txt: &str, mut_c: &str, brd: &str, acc: &str| ColorsConfig {
        background: bg.to_string(),
        search: sr.to_string(),
        selected: sel.to_string(),
        text: txt.to_string(),
        muted: mut_c.to_string(),
        border: brd.to_string(),
        accent: acc.to_string(),
    };
    vec![
        ("default", ColorsConfig::default()),
        ("catppuccin-mocha", mk("#1e1e2e", "#181825", "#313244", "#cdd6f4", "#a6adc8", "#45475a", "#89b4fa")),
        ("catppuccin-latte", mk("#eff1f5", "#e6e9ef", "#ccd0da", "#4c4f69", "#6c6f85", "#bcc0cc", "#1e66f5")),
        ("tokyo-night", mk("#1a1b26", "#16161e", "#292e42", "#c0caf5", "#787c99", "#3b4261", "#7aa2f7")),
        ("gruvbox-dark", mk("#282828", "#1d2021", "#3c3836", "#ebdbb2", "#a89984", "#504945", "#83a598")),
        ("nord", mk("#2e3440", "#242933", "#3b4252", "#eceff4", "#9aa5b8", "#4c566a", "#88c0d0")),
        ("dracula", mk("#282a36", "#21222c", "#44475a", "#f8f8f2", "#8b95b5", "#6272a4", "#bd93f9")),
        ("rose-pine", mk("#191724", "#1f1d2e", "#26233a", "#e0def4", "#908caa", "#403d52", "#c4a7e7")),
        ("kanagawa", mk("#1f1f28", "#16161d", "#2a2a37", "#dcd7ba", "#727169", "#363646", "#7e9cd8")),
        ("one-dark", mk("#282c34", "#21252b", "#353b45", "#abb2bf", "#7f848e", "#3e4451", "#61afef")),
        ("everforest-dark", mk("#2d353b", "#232a2e", "#3a454a", "#d3c6aa", "#859289", "#4f585e", "#a7c080")),
        ("solarized-dark", mk("#002b36", "#073642", "#0d4655", "#eee8d5", "#839496", "#2a5763", "#268bd2")),
    ]
}

pub fn resolve_builtin_theme(name: &str) -> Option<ColorsConfig> {
    let norm = name.trim().to_lowercase().replace(['_', ' '], "-");
    builtin_themes()
        .into_iter()
        .find(|(tname, _)| *tname == norm)
        .map(|(_, cols)| cols)
}

fn default_true() -> bool { true }

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CatalogSource {
    pub name: String,
    pub url: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PluginEntry {
    #[serde(default)]
    pub enabled: Option<bool>,
    #[serde(default)]
    pub prefix: Option<String>,
    #[serde(default)]
    pub shortcut: Option<String>,
    #[serde(default)]
    pub inline: Option<bool>,
    #[serde(default)]
    pub inline_priority: Option<i32>,
    #[serde(default)]
    pub config: serde_json::Value,
}

pub type PluginsConfig = HashMap<String, PluginEntry>;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AliasEntry {
    pub id: String,
    pub alias: String,
}

fn default_emoji_columns() -> i32 { 8 }
fn default_emoji_font_size() -> i32 { 32 }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EmojiConfig {
    #[serde(default = "default_emoji_columns")]
    pub columns: i32,
    #[serde(default = "default_emoji_font_size")]
    pub font_size: i32,
}

impl Default for EmojiConfig {
    fn default() -> Self {
        Self {
            columns: default_emoji_columns(),
            font_size: default_emoji_font_size(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct KeybindsConfig {
    #[serde(default)]
    pub standard: HashMap<String, String>,
    #[serde(default)]
    pub menu: HashMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct VimKeybindsConfig {
    #[serde(default)]
    pub normal: HashMap<String, String>,
    #[serde(default)]
    pub insert: HashMap<String, String>,
    #[serde(default)]
    pub visual: HashMap<String, String>,
    #[serde(default)]
    pub command: HashMap<String, String>,
    #[serde(default)]
    pub menu: HashMap<String, String>,
}

fn default_vim_start_mode() -> String { "insert".to_string() }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VimConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_vim_start_mode")]
    pub start_mode: String,
    #[serde(default)]
    pub escape_chord: String,
    #[serde(default = "default_true")]
    pub clipboard_sync: bool,
    #[serde(default = "default_true")]
    pub show_indicator: bool,
    #[serde(default)]
    pub plugin_modes: HashMap<String, String>,
    #[serde(default)]
    pub keybinds: VimKeybindsConfig,
}

impl Default for VimConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            start_mode: default_vim_start_mode(),
            escape_chord: String::new(),
            clipboard_sync: true,
            show_indicator: true,
            plugin_modes: HashMap::new(),
            keybinds: VimKeybindsConfig::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PinentryConfig {
    #[serde(default)]
    pub enabled: bool,
}

fn default_clipboard_backend() -> String { "builtin".to_string() }
fn default_clipboard_max_items() -> usize { 500 }
fn default_clipboard_max_size_mb() -> usize { 32 }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClipboardConfig {
    #[serde(default = "default_clipboard_backend")]
    pub backend: String,
    #[serde(default = "default_clipboard_max_items")]
    pub max_items: usize,
    #[serde(default = "default_clipboard_max_size_mb")]
    pub max_size_mb: usize,
    #[serde(default = "default_true")]
    pub ignore_sensitive: bool,
    #[serde(default = "default_true")]
    pub auto_watch: bool,
}

impl Default for ClipboardConfig {
    fn default() -> Self {
        Self {
            backend: default_clipboard_backend(),
            max_items: default_clipboard_max_items(),
            max_size_mb: default_clipboard_max_size_mb(),
            ignore_sensitive: true,
            auto_watch: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct KiteConfig {
    #[serde(default)]
    pub window: WindowConfig,
    #[serde(default)]
    pub fonts: FontsConfig,
    #[serde(default)]
    pub search: SearchConfig,
    #[serde(default)]
    pub results: ResultsConfig,
    #[serde(default)]
    pub icons: IconsConfig,
    #[serde(default)]
    pub footer: FooterConfig,
    #[serde(default = "default_theme_name")]
    pub theme: String,
    #[serde(default)]
    pub colors: ColorsConfig,
    #[serde(default)]
    pub clipboard: ClipboardConfig,
    #[serde(default)]
    pub emoji: EmojiConfig,
    #[serde(default)]
    pub favorites: Vec<String>,
    #[serde(default)]
    pub aliases: Vec<AliasEntry>,
    #[serde(default)]
    pub keybinds: KeybindsConfig,
    #[serde(default)]
    pub vim: VimConfig,
    #[serde(default)]
    pub pinentry: PinentryConfig,
    #[serde(default)]
    pub plugins: PluginsConfig,
    #[serde(default)]
    pub catalogs: Vec<CatalogSource>,
}

fn merge_yaml(base: &mut serde_yaml::Value, extra: &serde_yaml::Value) {
    match (base, extra) {
        (serde_yaml::Value::Mapping(base_map), serde_yaml::Value::Mapping(extra_map)) => {
            for (k, v) in extra_map {
                if let Some(existing) = base_map.get_mut(k) {
                    merge_yaml(existing, v);
                } else {
                    base_map.insert(k.clone(), v.clone());
                }
            }
        }
        (b, e) => {
            *b = e.clone();
        }
    }
}

pub fn get_config_path() -> PathBuf {
    if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
        PathBuf::from(xdg).join("kite/config.yaml")
    } else if let Some(home) = dirs::home_dir() {
        home.join(".config/kite/config.yaml")
    } else {
        PathBuf::from("/etc/kite/config.yaml")
    }
}

fn apply_legacy_vim_plugin_fallback(cfg: &mut KiteConfig) {
    let Some(entry) = cfg.plugins.get("vim") else {
        return;
    };
    if let Some(enabled) = entry.enabled {
        cfg.vim.enabled = enabled;
    }
    if let Some(obj) = entry.config.as_object() {
        if let Some(s) = obj.get("start_mode").and_then(|v| v.as_str()) {
            cfg.vim.start_mode = s.to_string();
        }
        if let Some(s) = obj.get("escape_chord").and_then(|v| v.as_str()) {
            cfg.vim.escape_chord = s.to_string();
        }
        if let Some(b) = obj.get("clipboard_sync").and_then(|v| v.as_bool()) {
            cfg.vim.clipboard_sync = b;
        }
        if let Some(b) = obj.get("show_indicator").and_then(|v| v.as_bool()) {
            cfg.vim.show_indicator = b;
        }
        if let Some(pm) = obj.get("plugin_modes").and_then(|v| v.as_object()) {
            for (k, v) in pm {
                if let Some(s) = v.as_str() {
                    cfg.vim.plugin_modes.insert(k.clone(), s.to_string());
                }
            }
        }
    }
}

fn apply_theme_and_color_overrides(cfg: &mut KiteConfig, user_val: Option<&serde_yaml::Value>) {
    let Some(base_theme) = resolve_builtin_theme(&cfg.theme) else {
        return;
    };
    let norm_theme = cfg.theme.trim().to_lowercase().replace(['_', ' '], "-");
    if norm_theme == "default" || norm_theme.is_empty() {
        return;
    }

    let defaults = ColorsConfig::default();
    let user_colors = user_val
        .and_then(|v| v.as_mapping())
        .and_then(|m| m.get(serde_yaml::Value::String("colors".to_string())))
        .and_then(|v| v.as_mapping());

    let pick = |key: &str, theme_val: String, def_val: &str| -> String {
        if let Some(s) = user_colors
            .and_then(|m| m.get(serde_yaml::Value::String(key.to_string())))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            if !s.eq_ignore_ascii_case(def_val) {
                return s.to_string();
            }
        }
        theme_val
    };

    cfg.colors = ColorsConfig {
        background: pick("background", base_theme.background, &defaults.background),
        search: pick("search", base_theme.search, &defaults.search),
        selected: pick("selected", base_theme.selected, &defaults.selected),
        text: pick("text", base_theme.text, &defaults.text),
        muted: pick("muted", base_theme.muted, &defaults.muted),
        border: pick("border", base_theme.border, &defaults.border),
        accent: pick("accent", base_theme.accent, &defaults.accent),
    };
}

pub(crate) fn load_config_from_str(user_str: Option<&str>) -> KiteConfig {
    let mut root: serde_yaml::Value = serde_yaml::from_str(DEFAULT_YAML).unwrap_or(serde_yaml::Value::Null);
    let mut has_top_level_vim = false;
    let mut parsed_user: Option<serde_yaml::Value> = None;

    if let Some(raw) = user_str {
        if let Ok(user_val) = serde_yaml::from_str::<serde_yaml::Value>(raw) {
            has_top_level_vim = user_val
                .as_mapping()
                .is_some_and(|m| m.contains_key(serde_yaml::Value::String("vim".to_string())));
            merge_yaml(&mut root, &user_val);
            parsed_user = Some(user_val);
        }
    }

    let mut cfg: KiteConfig = serde_yaml::from_value(root).unwrap_or_default();
    if let Some(u) = parsed_user.as_ref().and_then(|v| v.as_mapping()) {
        let fonts_key = serde_yaml::Value::String("fonts".to_string());
        let search_key = serde_yaml::Value::String("search".to_string());
        let results_key = serde_yaml::Value::String("results".to_string());
        let ff_key = serde_yaml::Value::String("font_family".to_string());
        let mono_key = serde_yaml::Value::String("mono".to_string());
        let custom_mono = u
            .get(&fonts_key)
            .and_then(|v| v.as_mapping())
            .and_then(|m| m.get(&mono_key))
            .and_then(|v| v.as_str())
            .is_some_and(|s| !s.trim().is_empty());
        if custom_mono {
            let has_search_ff = u
                .get(&search_key)
                .and_then(|v| v.as_mapping())
                .is_some_and(|m| m.contains_key(&ff_key));
            let has_results_ff = u
                .get(&results_key)
                .and_then(|v| v.as_mapping())
                .is_some_and(|m| m.contains_key(&ff_key));
            if !has_search_ff {
                cfg.search.font_family = cfg.fonts.mono.clone();
            }
            if !has_results_ff {
                cfg.results.font_family = cfg.fonts.mono.clone();
            }
        }
    }
    apply_theme_and_color_overrides(&mut cfg, parsed_user.as_ref());
    if !has_top_level_vim {
        apply_legacy_vim_plugin_fallback(&mut cfg);
    }
    cfg
}

pub fn load_config() -> KiteConfig {
    let config_path = get_config_path();
    let user_str = if config_path.exists() {
        fs::read_to_string(&config_path).ok()
    } else {
        None
    };
    load_config_from_str(user_str.as_deref())
}

pub fn export_full_config_from(
    user_str: Option<&str>,
    installed_plugins: &[(String, PathBuf)],
    defaults_only: bool,
    as_json: bool,
) -> Result<String, String> {
    let mut doc: serde_yaml::Value =
        serde_yaml::from_str(DEFAULT_YAML).map_err(|e| format!("Invalid DEFAULT_YAML: {}", e))?;

    let cfg = if defaults_only {
        load_config_from_str(None)
    } else {
        if let Some(raw) = user_str {
            if let Ok(user_val) = serde_yaml::from_str::<serde_yaml::Value>(raw) {
                merge_yaml(&mut doc, &user_val);
            }
        }
        load_config_from_str(user_str)
    };

    if let Some(root) = doc.as_mapping_mut() {
        if !defaults_only {
            root.insert(
                serde_yaml::Value::String("theme".to_string()),
                serde_yaml::Value::String(cfg.theme.clone()),
            );
            if let Ok(colors_val) = serde_yaml::to_value(&cfg.colors) {
                root.insert(serde_yaml::Value::String("colors".to_string()), colors_val);
            }
            if let Ok(vim_val) = serde_yaml::to_value(&cfg.vim) {
                root.insert(serde_yaml::Value::String("vim".to_string()), vim_val);
            }
        }

        let plugins_key = serde_yaml::Value::String("plugins".to_string());
        if !root.get(&plugins_key).is_some_and(|v| v.is_mapping()) {
            root.insert(
                plugins_key.clone(),
                serde_yaml::Value::Mapping(serde_yaml::Mapping::new()),
            );
        }
        if let Some(plugins_map) = root.get_mut(&plugins_key).and_then(|v| v.as_mapping_mut()) {
            let cfg_ref = (!defaults_only).then_some(&cfg);
            for (pid, pdir) in installed_plugins {
                let (enabled, mut merged_cfg) = effective_plugin_config(pid, pdir, cfg_ref);
                let schema_fields = crate::catalog::load_plugin_config_schema(pdir, &merged_cfg);
                if let Some(obj) = merged_cfg.as_object_mut() {
                    for f in schema_fields {
                        if !obj.contains_key(&f.key) && !f.default.is_null() {
                            obj.insert(f.key, f.default);
                        }
                    }
                }
                let mut entry_map = serde_yaml::Mapping::new();
                entry_map.insert(
                    serde_yaml::Value::String("enabled".to_string()),
                    serde_yaml::Value::Bool(enabled),
                );
                let yaml_cfg = json_to_yaml_value(&merged_cfg)?;
                entry_map.insert(serde_yaml::Value::String("config".to_string()), yaml_cfg);
                plugins_map.insert(
                    serde_yaml::Value::String(pid.clone()),
                    serde_yaml::Value::Mapping(entry_map),
                );
            }
        }
    }

    if as_json {
        serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())
    } else {
        serde_yaml::to_string(&doc).map_err(|e| e.to_string())
    }
}

pub fn export_full_config(defaults_only: bool, as_json: bool) -> Result<String, String> {
    let config_path = get_config_path();
    let user_str = if !defaults_only && config_path.exists() {
        fs::read_to_string(&config_path).ok()
    } else {
        None
    };
    let installed: Vec<(String, PathBuf)> = crate::catalog::list_installed_plugins()
        .into_iter()
        .map(|p| (p.id, p.path))
        .collect();
    export_full_config_from(user_str.as_deref(), &installed, defaults_only, as_json)
}

pub fn read_plugin_default_yaml(plugin_dir: &std::path::Path) -> Option<String> {
    fs::read_to_string(plugin_dir.join("config.yaml")).ok()
}

pub fn load_plugin_default_config(plugin_dir: &std::path::Path) -> PluginEntry {
    let path = plugin_dir.join("config.yaml");
    if let Ok(content) = fs::read_to_string(path) {
        if let Ok(entry) = serde_yaml::from_str::<PluginEntry>(&content) {
            return entry;
        }
    }
    PluginEntry::default()
}

pub fn merge_json_objects(base: &mut serde_json::Value, overrides: &serde_json::Value) {
    match (base, overrides) {
        (serde_json::Value::Object(bmap), serde_json::Value::Object(omap)) => {
            for (k, v) in omap {
                if let Some(existing) = bmap.get_mut(k) {
                    merge_json_objects(existing, v);
                } else {
                    bmap.insert(k.clone(), v.clone());
                }
            }
        }
        (b, o) => {
            *b = o.clone();
        }
    }
}

pub fn effective_plugin_config(
    plugin_id: &str,
    plugin_dir: &std::path::Path,
    cfg: Option<&KiteConfig>,
) -> (bool, serde_json::Value) {
    let defaults = load_plugin_default_config(plugin_dir);
    let mut enabled = if plugin_id == "vim" {
        false
    } else {
        defaults.enabled.unwrap_or(true)
    };
    let mut merged = if defaults.config.is_object() {
        defaults.config
    } else {
        serde_json::json!({})
    };

    if let Some(c) = cfg {
        if plugin_id == "vim" {
            enabled = c.vim.enabled;
            if let Some(obj) = merged.as_object_mut() {
                obj.insert("start_mode".to_string(), serde_json::json!(c.vim.start_mode));
                obj.insert("escape_chord".to_string(), serde_json::json!(c.vim.escape_chord));
                obj.insert("clipboard_sync".to_string(), serde_json::json!(c.vim.clipboard_sync));
                obj.insert("show_indicator".to_string(), serde_json::json!(c.vim.show_indicator));
            }
            return (enabled, merged);
        }
        if let Some(user_entry) = c.plugins.get(plugin_id) {
            if let Some(user_enabled) = user_entry.enabled {
                enabled = user_enabled;
            }
            if user_entry.config.is_object() {
                merge_json_objects(&mut merged, &user_entry.config);
            }
        }
    }

    (enabled, merged)
}

pub fn ensure_default_config_at(path: &std::path::Path) -> Result<bool, String> {
    if path.exists() {
        return Ok(false);
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Failed to create config dir: {}", e))?;
    }
    fs::write(path, DEFAULT_YAML)
        .map_err(|e| format!("Failed to write {}: {}", path.display(), e))?;
    Ok(true)
}

pub fn ensure_default_config_file() -> Result<bool, String> {
    let path = get_config_path();
    ensure_default_config_at(&path)
}

pub fn save_catalogs_to_user_config(catalogs: &[CatalogSource]) -> Result<(), String> {
    let (path, mut doc) = read_or_init_user_yaml_doc()?;
    let map = doc
        .as_mapping_mut()
        .ok_or_else(|| "Top-level config.yaml must be a mapping".to_string())?;
    let val = serde_yaml::to_value(catalogs).map_err(|e| e.to_string())?;
    map.insert(serde_yaml::Value::String("catalogs".to_string()), val);

    let out = serde_yaml::to_string(&doc).map_err(|e| e.to_string())?;
    fs::write(&path, out).map_err(|e| format!("Failed to write {}: {}", path.display(), e))
}

fn read_or_init_user_yaml_doc() -> Result<(PathBuf, serde_yaml::Value), String> {
    let path = get_config_path();
    let _ = ensure_default_config_at(&path)?;
    let raw = fs::read_to_string(&path).map_err(|e| e.to_string())?;
    let doc: serde_yaml::Value = if raw.trim().is_empty() {
        serde_yaml::from_str(DEFAULT_YAML).unwrap_or_else(|_| serde_yaml::Value::Mapping(serde_yaml::Mapping::new()))
    } else {
        serde_yaml::from_str(&raw).map_err(|e| format!("Invalid config.yaml: {}", e))?
    };
    Ok((path, doc))
}

fn json_to_yaml_value(v: &serde_json::Value) -> Result<serde_yaml::Value, String> {
    let s = serde_json::to_string(v).map_err(|e| e.to_string())?;
    serde_yaml::from_str(&s).map_err(|e| e.to_string())
}

pub fn save_plugin_enabled(plugin_id: &str, enabled: bool) -> Result<(), String> {
    let (path, mut doc) = read_or_init_user_yaml_doc()?;
    let root = doc
        .as_mapping_mut()
        .ok_or_else(|| "Top-level config.yaml must be a mapping".to_string())?;
    let plugins_key = serde_yaml::Value::String("plugins".to_string());
    if !root.get(&plugins_key).is_some_and(|v| v.is_mapping()) {
        root.insert(
            plugins_key.clone(),
            serde_yaml::Value::Mapping(serde_yaml::Mapping::new()),
        );
    }
    let plugins_map = root
        .get_mut(&plugins_key)
        .and_then(|v| v.as_mapping_mut())
        .ok_or_else(|| "plugins must be a mapping".to_string())?;
    let pid_key = serde_yaml::Value::String(plugin_id.to_string());
    if !plugins_map.get(&pid_key).is_some_and(|v| v.is_mapping()) {
        plugins_map.insert(
            pid_key.clone(),
            serde_yaml::Value::Mapping(serde_yaml::Mapping::new()),
        );
    }
    let entry_map = plugins_map
        .get_mut(&pid_key)
        .and_then(|v| v.as_mapping_mut())
        .ok_or_else(|| "plugin entry must be a mapping".to_string())?;
    entry_map.insert(
        serde_yaml::Value::String("enabled".to_string()),
        serde_yaml::Value::Bool(enabled),
    );
    if plugin_id == "vim" {
        let vim_key = serde_yaml::Value::String("vim".to_string());
        if !root.get(&vim_key).is_some_and(|v| v.is_mapping()) {
            root.insert(
                vim_key.clone(),
                serde_yaml::Value::Mapping(serde_yaml::Mapping::new()),
            );
        }
        if let Some(vim_map) = root.get_mut(&vim_key).and_then(|v| v.as_mapping_mut()) {
            vim_map.insert(
                serde_yaml::Value::String("enabled".to_string()),
                serde_yaml::Value::Bool(enabled),
            );
        }
    }

    let out = serde_yaml::to_string(&doc).map_err(|e| e.to_string())?;
    fs::write(&path, out).map_err(|e| format!("Failed to write {}: {}", path.display(), e))
}

pub fn save_plugin_config_overrides(
    plugin_id: &str,
    new_values: &serde_json::Value,
    default_values: &serde_json::Value,
) -> Result<(), String> {
    let (path, mut doc) = read_or_init_user_yaml_doc()?;
    let root = doc
        .as_mapping_mut()
        .ok_or_else(|| "Top-level config.yaml must be a mapping".to_string())?;
    let plugins_key = serde_yaml::Value::String("plugins".to_string());
    if !root.get(&plugins_key).is_some_and(|v| v.is_mapping()) {
        root.insert(
            plugins_key.clone(),
            serde_yaml::Value::Mapping(serde_yaml::Mapping::new()),
        );
    }
    let plugins_map = root
        .get_mut(&plugins_key)
        .and_then(|v| v.as_mapping_mut())
        .ok_or_else(|| "plugins must be a mapping".to_string())?;
    let pid_key = serde_yaml::Value::String(plugin_id.to_string());
    if !plugins_map.get(&pid_key).is_some_and(|v| v.is_mapping()) {
        plugins_map.insert(
            pid_key.clone(),
            serde_yaml::Value::Mapping(serde_yaml::Mapping::new()),
        );
    }
    let entry_map = plugins_map
        .get_mut(&pid_key)
        .and_then(|v| v.as_mapping_mut())
        .ok_or_else(|| "plugin entry must be a mapping".to_string())?;

    let mut diff_obj = serde_json::Map::new();
    if let Some(new_map) = new_values.as_object() {
        let def_map = default_values.as_object();
        for (k, v) in new_map {
            let def_v = def_map.and_then(|m| m.get(k));
            if def_v != Some(v) {
                diff_obj.insert(k.clone(), v.clone());
            }
        }
    }

    let cfg_key = serde_yaml::Value::String("config".to_string());
    if diff_obj.is_empty() {
        entry_map.remove(&cfg_key);
        if entry_map.is_empty() {
            plugins_map.remove(&pid_key);
        }
    } else {
        let yaml_cfg = json_to_yaml_value(&serde_json::Value::Object(diff_obj))?;
        entry_map.insert(cfg_key, yaml_cfg);
    }

    if plugin_id == "vim" {
        let vim_key = serde_yaml::Value::String("vim".to_string());
        if !root.get(&vim_key).is_some_and(|v| v.is_mapping()) {
            root.insert(
                vim_key.clone(),
                serde_yaml::Value::Mapping(serde_yaml::Mapping::new()),
            );
        }
        if let Some(vim_map) = root.get_mut(&vim_key).and_then(|v| v.as_mapping_mut()) {
            if let Some(obj) = new_values.as_object() {
                for key in ["start_mode", "escape_chord", "clipboard_sync", "show_indicator"] {
                    if let Some(val) = obj.get(key) {
                        if let Ok(yv) = json_to_yaml_value(val) {
                            vim_map.insert(serde_yaml::Value::String(key.to_string()), yv);
                        }
                    }
                }
            }
        }
    }

    let out = serde_yaml::to_string(&doc).map_err(|e| e.to_string())?;
    fs::write(&path, out).map_err(|e| format!("Failed to write {}: {}", path.display(), e))
}

pub fn reset_plugin_overrides(plugin_id: &str) -> Result<(), String> {
    save_plugin_config_overrides(plugin_id, &serde_json::json!({}), &serde_json::json!({}))
}

fn is_gui_editor(bin: &str, args: &[&str]) -> bool {
    let base = std::path::Path::new(bin)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(bin);
    if base == "emacs" {
        return !args.iter().any(|a| *a == "-nw" || *a == "--no-window-system");
    }
    matches!(
        base,
        "code"
            | "codium"
            | "zed"
            | "zeditor"
            | "subl"
            | "sublime_text"
            | "kate"
            | "gedit"
            | "gnome-text-editor"
            | "mousepad"
            | "geany"
            | "gvim"
            | "neovide"
    )
}

fn find_terminal_emulator() -> Option<String> {
    if let Ok(term) = std::env::var("TERMINAL") {
        let t = term.trim();
        if !t.is_empty() && crate::catalog::command_exists_in_path(t) {
            return Some(t.to_string());
        }
    }
    [
        "kitty",
        "foot",
        "alacritty",
        "wezterm",
        "ghostty",
        "gnome-terminal",
        "konsole",
        "xfce4-terminal",
        "xterm",
        "x-terminal-emulator",
    ]
    .into_iter()
    .find(|cand| crate::catalog::command_exists_in_path(cand))
    .map(str::to_string)
}

pub fn open_config_in_editor() {
    let _ = ensure_default_config_file();
    let path = get_config_path();
    let path_str = path.to_string_lossy().to_string();
    let editor_raw = std::env::var("EDITOR")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| std::env::var("VISUAL").ok().filter(|s| !s.trim().is_empty()));

    if let Some(raw) = editor_raw {
        let parts: Vec<&str> = raw.split_whitespace().collect();
        if let Some((&bin, rest)) = parts.split_first() {
            if is_gui_editor(bin, rest) {
                if std::process::Command::new(bin)
                    .args(rest)
                    .arg(&path_str)
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .spawn()
                    .is_ok()
                {
                    return;
                }
            } else if let Some(term) = find_terminal_emulator() {
                let term_base = std::path::Path::new(&term)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or(&term);
                let mut cmd = std::process::Command::new(&term);
                match term_base {
                    "wezterm" => {
                        cmd.args(["start", "--"]);
                    }
                    "gnome-terminal" => {
                        cmd.arg("--");
                    }
                    _ => {
                        cmd.arg("-e");
                    }
                }
                cmd.arg(bin).args(rest).arg(&path_str);
                if cmd
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .spawn()
                    .is_ok()
                {
                    return;
                }
            }
        }
    }

    let _ = std::process::Command::new("xdg-open")
        .arg(path)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
}

const KITE_REPLACED_PINENTRY_SUFFIX: &str = " # kite-replaced";

fn is_kite_pinentry_line(trimmed: &str) -> bool {
    if !trimmed.starts_with("pinentry-program") {
        return false;
    }
    let rest = trimmed["pinentry-program".len()..].trim();
    if trimmed.len() == "pinentry-program".len() {
        return false;
    }
    let next_ch = trimmed.as_bytes()["pinentry-program".len()];
    if !next_ch.is_ascii_whitespace() {
        return false;
    }
    rest == "pinentry-kite" || rest.ends_with("/pinentry-kite")
}

fn is_other_pinentry_line(trimmed: &str) -> bool {
    if !trimmed.starts_with("pinentry-program") || is_kite_pinentry_line(trimmed) {
        return false;
    }
    trimmed.len() > "pinentry-program".len()
        && trimmed.as_bytes()["pinentry-program".len()].is_ascii_whitespace()
}

pub fn resolve_pinentry_binary_path() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let cand = dir.join("pinentry-kite");
            if cand.exists() {
                return cand;
            }
        }
    }
    if let Some(home) = dirs::home_dir() {
        return home.join(".local/bin/pinentry-kite");
    }
    PathBuf::from("pinentry-kite")
}

pub fn resolve_gnupg_dir() -> Option<PathBuf> {
    if let Ok(gpghome) = std::env::var("GNUPGHOME") {
        if !gpghome.trim().is_empty() {
            return Some(PathBuf::from(gpghome));
        }
    }
    dirs::home_dir().map(|h| h.join(".gnupg"))
}

pub fn sync_gpg_agent_pinentry_at(
    gnupg_dir: &std::path::Path,
    enabled: bool,
    pinentry_bin: &std::path::Path,
) -> Result<bool, String> {
    let conf_path = gnupg_dir.join("gpg-agent.conf");
    let desired_line = format!("pinentry-program {}", pinentry_bin.display());

    let existing = if conf_path.exists() {
        fs::read_to_string(&conf_path).map_err(|e| format!("Failed to read {}: {}", conf_path.display(), e))?
    } else if !enabled {
        return Ok(false);
    } else {
        String::new()
    };

    let mut out_lines: Vec<String> = Vec::new();
    let mut has_exact_kite = false;
    let mut modified = false;

    if enabled {
        for raw_line in existing.lines() {
            let trimmed = raw_line.trim();
            if is_kite_pinentry_line(trimmed) {
                if trimmed == desired_line && !has_exact_kite {
                    out_lines.push(desired_line.clone());
                    has_exact_kite = true;
                } else {
                    modified = true;
                }
            } else if is_other_pinentry_line(trimmed) {
                out_lines.push(format!("# {}{}", trimmed, KITE_REPLACED_PINENTRY_SUFFIX));
                modified = true;
            } else {
                out_lines.push(raw_line.to_string());
            }
        }
        if !has_exact_kite {
            out_lines.push(desired_line);
            modified = true;
        }
        if !modified {
            return Ok(false);
        }

        if !gnupg_dir.exists() {
            fs::create_dir_all(gnupg_dir)
                .map_err(|e| format!("Failed to create {}: {}", gnupg_dir.display(), e))?;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(gnupg_dir, fs::Permissions::from_mode(0o700));
        }
        let mut content = out_lines.join("\n");
        if !content.is_empty() {
            content.push('\n');
        }
        fs::write(&conf_path, content)
            .map_err(|e| format!("Failed to write {}: {}", conf_path.display(), e))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&conf_path, fs::Permissions::from_mode(0o600));
        }
        Ok(true)
    } else {
        for raw_line in existing.lines() {
            let trimmed = raw_line.trim();
            if is_kite_pinentry_line(trimmed) {
                modified = true;
                continue;
            }
            if let Some(rest) = trimmed.strip_prefix("# ") {
                if let Some(orig) = rest.strip_suffix(KITE_REPLACED_PINENTRY_SUFFIX) {
                    if is_other_pinentry_line(orig.trim()) {
                        out_lines.push(orig.trim().to_string());
                        modified = true;
                        continue;
                    }
                }
            }
            out_lines.push(raw_line.to_string());
        }
        if !modified {
            return Ok(false);
        }
        let has_content = out_lines.iter().any(|l| !l.trim().is_empty());
        if !has_content {
            fs::remove_file(&conf_path)
                .map_err(|e| format!("Failed to remove {}: {}", conf_path.display(), e))?;
        } else {
            let mut content = out_lines.join("\n");
            content.push('\n');
            fs::write(&conf_path, content)
                .map_err(|e| format!("Failed to write {}: {}", conf_path.display(), e))?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = fs::set_permissions(&conf_path, fs::Permissions::from_mode(0o600));
            }
        }
        Ok(true)
    }
}

pub fn resolve_config_home() -> Option<PathBuf> {
    if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
        if !xdg.trim().is_empty() {
            return Some(PathBuf::from(xdg));
        }
    }
    dirs::home_dir().map(|h| h.join(".config"))
}

const PINENTRY_PREEXEC_START: &str = "# >>> kite pinentry";
const PINENTRY_PREEXEC_END: &str = "# <<< kite pinentry";

pub fn sync_pinentry_preexec_at(
    config_home: &std::path::Path,
    enabled: bool,
    pinentry_bin: &std::path::Path,
) -> Result<bool, String> {
    let dir = config_home.join("pinentry");
    let preexec_path = dir.join("preexec");
    let block = format!(
        "{start}\nif [ -n \"$WAYLAND_DISPLAY\" ] || [ -n \"$DISPLAY\" ]; then\n    exec \"{bin}\" \"$@\"\nfi\n{end}\n",
        start = PINENTRY_PREEXEC_START,
        bin = pinentry_bin.display(),
        end = PINENTRY_PREEXEC_END
    );

    let existing = if preexec_path.exists() {
        fs::read_to_string(&preexec_path)
            .map_err(|e| format!("Failed to read {}: {}", preexec_path.display(), e))?
    } else if !enabled {
        return Ok(false);
    } else {
        String::new()
    };

    // Strip any previously managed kite pinentry block
    let mut kept_lines: Vec<&str> = Vec::new();
    let mut inside_block = false;
    let mut had_block = false;
    for line in existing.lines() {
        let t = line.trim();
        if t == PINENTRY_PREEXEC_START {
            inside_block = true;
            had_block = true;
            continue;
        }
        if t == PINENTRY_PREEXEC_END && inside_block {
            inside_block = false;
            continue;
        }
        if !inside_block {
            kept_lines.push(line);
        }
    }

    if enabled {
        let mut next = String::new();
        let kept = kept_lines.join("\n");
        let kept_trimmed = kept.trim();
        if !kept_trimmed.is_empty() {
            next.push_str(kept_trimmed);
            next.push('\n');
        }
        next.push_str(&block);

        if existing == next {
            return Ok(false);
        }
        if !dir.exists() {
            fs::create_dir_all(&dir)
                .map_err(|e| format!("Failed to create {}: {}", dir.display(), e))?;
        }
        fs::write(&preexec_path, next)
            .map_err(|e| format!("Failed to write {}: {}", preexec_path.display(), e))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&preexec_path, fs::Permissions::from_mode(0o755));
        }
        Ok(true)
    } else {
        if !had_block {
            return Ok(false);
        }
        let kept = kept_lines.join("\n");
        let has_remaining = kept.lines().any(|l| {
            let t = l.trim();
            !t.is_empty() && !t.starts_with("#!")
        });
        if !has_remaining {
            fs::remove_file(&preexec_path)
                .map_err(|e| format!("Failed to remove {}: {}", preexec_path.display(), e))?;
            if let Ok(mut rd) = fs::read_dir(&dir) {
                if rd.next().is_none() {
                    let _ = fs::remove_dir(&dir);
                }
            }
        } else {
            let mut next = kept.trim_end().to_string();
            next.push('\n');
            fs::write(&preexec_path, next)
                .map_err(|e| format!("Failed to write {}: {}", preexec_path.display(), e))?;
        }
        Ok(true)
    }
}

pub fn sync_pinentry_config(cfg: &KiteConfig) {
    let pinentry_bin = resolve_pinentry_binary_path();
    if let Some(config_home) = resolve_config_home() {
        let _ = sync_pinentry_preexec_at(&config_home, cfg.pinentry.enabled, &pinentry_bin);
    }
    let Some(gnupg_dir) = resolve_gnupg_dir() else {
        return;
    };
    if matches!(
        sync_gpg_agent_pinentry_at(&gnupg_dir, cfg.pinentry.enabled, &pinentry_bin),
        Ok(true)
    ) {
        let _ = std::process::Command::new("gpgconf")
            .args(["--kill", "gpg-agent"])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_defaults() {
        let cfg = KiteConfig::default();
        assert!(cfg.window.width >= 400);
        assert!((0.2..=1.0).contains(&cfg.window.opacity));
        assert!(cfg.window.blur);
        assert!(cfg.window.should_blur());
        assert!(!cfg.colors.background.is_empty());
        assert!(cfg.footer.visible);

        let loaded = load_config();
        assert!(loaded.window.width >= 400);
        assert!((0.2..=1.0).contains(&loaded.window.opacity));

        let parsed = load_config_from_str(None);
        assert!(parsed.window.blur);
        assert!(!parsed.vim.enabled);
        assert_eq!(parsed.clipboard.backend, "builtin");
        assert!(parsed.clipboard.ignore_sensitive);
        assert!(parsed.clipboard.auto_watch);
        assert_eq!(
            parsed.keybinds.standard.get("ctrl+d").map(String::as_str),
            Some("toggle_favorite")
        );
        assert_eq!(
            parsed.vim.keybinds.normal.get("ctrl+d").map(String::as_str),
            Some("scroll_half_down")
        );
        assert_eq!(
            parsed.vim.keybinds.normal.get("ctrl+shift+d").map(String::as_str),
            Some("toggle_favorite")
        );
        assert_eq!(parsed.catalogs.len(), 1);
        assert_eq!(parsed.catalogs[0].name, "official");
        assert_eq!(parsed.fonts.sans, "Adwaita Sans");
        assert_eq!(parsed.fonts.mono, "JetBrainsMono Nerd Font");
        assert_eq!(parsed.search.font_family, "JetBrainsMono Nerd Font");
        assert_eq!(parsed.results.font_family, "JetBrainsMono Nerd Font");
    }

    #[test]
    fn test_fonts_sans_and_mono_overrides() {
        let parsed = load_config_from_str(Some(
            "fonts:\n  sans: Inter\n  mono: FiraCode Nerd Font\n",
        ));
        assert_eq!(parsed.fonts.sans, "Inter");
        assert_eq!(parsed.fonts.mono, "FiraCode Nerd Font");
        assert_eq!(parsed.search.font_family, "FiraCode Nerd Font");
        assert_eq!(parsed.results.font_family, "FiraCode Nerd Font");

        let explicit = load_config_from_str(Some(
            "fonts:\n  sans: Inter\n  mono: FiraCode Nerd Font\nsearch:\n  font_family: Iosevka\n",
        ));
        assert_eq!(explicit.search.font_family, "Iosevka");
        assert_eq!(explicit.results.font_family, "FiraCode Nerd Font");
    }

    #[test]
    fn test_ensure_default_config_at() {
        let tmp = std::env::temp_dir().join("kite-default-cfg-init-test");
        let _ = fs::remove_dir_all(&tmp);
        let cfg_path = tmp.join("kite/config.yaml");

        assert_eq!(ensure_default_config_at(&cfg_path), Ok(true));
        let written = fs::read_to_string(&cfg_path).unwrap();
        assert_eq!(written, DEFAULT_YAML);

        // Existing config is preserved
        fs::write(&cfg_path, "window:\n  blur: false\n").unwrap();
        assert_eq!(ensure_default_config_at(&cfg_path), Ok(false));
        assert_eq!(fs::read_to_string(&cfg_path).unwrap(), "window:\n  blur: false\n");

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_search_inline_config_defaults_and_overrides() {
        let def = load_config_from_str(None);
        assert!(def.search.inline.enabled);
        assert_eq!(def.search.inline.provider, "");
        assert!(def.search.inline.priority.is_empty());
        assert_eq!(def.search.inline.timeout_ms, 250);

        let custom = load_config_from_str(Some(
            "search:\n  inline:\n    enabled: true\n    provider: calculator\n    priority:\n      - dev-calc\n      - calculator\n    timeout_ms: 150\n",
        ));
        assert!(custom.search.inline.enabled);
        assert_eq!(custom.search.inline.provider, "calculator");
        assert_eq!(custom.search.inline.priority, vec!["dev-calc", "calculator"]);
        assert_eq!(custom.search.inline.timeout_ms, 150);
    }

    #[test]
    fn test_plugin_default_merge_overrides() {
        let tmp = std::env::temp_dir().join("kite-plugin-cfg-test");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        fs::write(
            tmp.join("config.yaml"),
            "enabled: true\nconfig:\n  store: \"default\"\n  timeout: 10\n",
        )
        .unwrap();

        let mut cfg = KiteConfig::default();
        cfg.plugins.insert(
            "demo".to_string(),
            PluginEntry {
                enabled: Some(false),
                config: serde_json::json!({ "store": "work" }),
                ..Default::default()
            },
        );
        let (enabled, merged) = effective_plugin_config("demo", &tmp, Some(&cfg));
        assert!(!enabled);
        assert_eq!(merged["store"], "work");
        assert_eq!(merged["timeout"], 10);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_vim_and_keybinds_config_overrides_and_legacy_fallback() {
        let legacy = load_config_from_str(Some(
            "plugins:\n  vim:\n    enabled: true\n    config:\n      start_mode: normal\n      escape_chord: jk\n",
        ));
        assert!(legacy.vim.enabled);
        assert_eq!(legacy.vim.start_mode, "normal");
        assert_eq!(legacy.vim.escape_chord, "jk");

        let explicit = load_config_from_str(Some(
            "vim:\n  enabled: false\n  start_mode: insert\n  keybinds:\n    normal:\n      ctrl+j: move_down\nkeybinds:\n  standard:\n    ctrl+j: move_down\n  menu:\n    ctrl+m: confirm\nplugins:\n  vim:\n    enabled: true\n    config:\n      start_mode: normal\n",
        ));
        assert!(!explicit.vim.enabled);
        assert_eq!(explicit.vim.start_mode, "insert");
        assert_eq!(
            explicit.vim.keybinds.normal.get("ctrl+j").map(String::as_str),
            Some("move_down")
        );
        assert_eq!(
            explicit.keybinds.standard.get("ctrl+j").map(String::as_str),
            Some("move_down")
        );
        assert_eq!(
            explicit.keybinds.menu.get("ctrl+m").map(String::as_str),
            Some("confirm")
        );
    }

    #[test]
    fn test_pinentry_gpg_agent_sync() {
        let tmp = std::env::temp_dir().join("kite-pinentry-sync-test");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        let conf = tmp.join("gpg-agent.conf");
        let bin = PathBuf::from("/home/user/.local/bin/pinentry-kite");

        // Pre-existing settings + external pinentry
        fs::write(&conf, "default-cache-ttl 600\npinentry-program /usr/bin/pinentry-qt\n").unwrap();

        assert_eq!(sync_gpg_agent_pinentry_at(&tmp, true, &bin), Ok(true));
        let txt1 = fs::read_to_string(&conf).unwrap();
        assert!(txt1.contains("default-cache-ttl 600"));
        assert!(txt1.contains("# pinentry-program /usr/bin/pinentry-qt # kite-replaced"));
        assert!(txt1.contains("pinentry-program /home/user/.local/bin/pinentry-kite"));

        // Second enable sync is idempotent
        assert_eq!(sync_gpg_agent_pinentry_at(&tmp, true, &bin), Ok(false));

        // Disabling removes kite line and restores previous pinentry
        assert_eq!(sync_gpg_agent_pinentry_at(&tmp, false, &bin), Ok(true));
        let txt2 = fs::read_to_string(&conf).unwrap();
        assert_eq!(txt2, "default-cache-ttl 600\npinentry-program /usr/bin/pinentry-qt\n");

        // Second disable sync is idempotent
        assert_eq!(sync_gpg_agent_pinentry_at(&tmp, false, &bin), Ok(false));

        // Fresh directory: enable creates gpg-agent.conf, disable removes empty file
        let _ = fs::remove_file(&conf);
        assert_eq!(sync_gpg_agent_pinentry_at(&tmp, true, &bin), Ok(true));
        assert!(conf.exists());
        assert_eq!(sync_gpg_agent_pinentry_at(&tmp, false, &bin), Ok(true));
        assert!(!conf.exists());

        // Global /usr/bin/pinentry preexec hook sync
        let cfg_home = tmp.join("cfg");
        let preexec = cfg_home.join("pinentry/preexec");
        assert_eq!(sync_pinentry_preexec_at(&cfg_home, true, &bin), Ok(true));
        let ptxt = fs::read_to_string(&preexec).unwrap();
        assert!(ptxt.contains("exec \"/home/user/.local/bin/pinentry-kite\" \"$@\""));
        assert_eq!(sync_pinentry_preexec_at(&cfg_home, true, &bin), Ok(false));
        assert_eq!(sync_pinentry_preexec_at(&cfg_home, false, &bin), Ok(true));
        assert!(!preexec.exists());

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_builtin_themes_and_color_overrides() {
        // Built-in theme applies all palette colors even when default colors exist in YAML
        let themed = load_config_from_str(Some("theme: tokyo-night\n"));
        assert_eq!(themed.theme, "tokyo-night");
        assert_eq!(themed.colors.background, "#1a1b26");
        assert_eq!(themed.colors.accent, "#7aa2f7");

        // Explicit custom colors override the built-in theme
        let overridden = load_config_from_str(Some(
            "theme: tokyo-night\ncolors:\n  background: '#232428'\n  accent: '#ff9e64'\n",
        ));
        assert_eq!(overridden.colors.background, "#1a1b26"); // default value yields to theme
        assert_eq!(overridden.colors.accent, "#ff9e64"); // custom color overrides theme

        // export_full_config_from includes core defaults and installed plugin defaults/overrides
        let tmp = std::env::temp_dir().join("kite-export-cfg-test");
        let _ = fs::remove_dir_all(&tmp);
        let pdir = tmp.join("demo");
        fs::create_dir_all(&pdir).unwrap();
        fs::write(pdir.join("config.yaml"), "enabled: true\nconfig:\n  store: personal\n").unwrap();
        fs::write(
            pdir.join("plugin.json"),
            r#"{"id":"demo","name":"Demo","configuration":[{"key":"timeout","type":"number","default":5}]}"#,
        )
        .unwrap();

        let installed = vec![("demo".to_string(), pdir.clone())];
        let eff_yaml = export_full_config_from(
            Some("theme: nord\nplugins:\n  demo:\n    config:\n      store: work\n"),
            &installed,
            false,
            false,
        )
        .unwrap();
        let eff_doc: serde_yaml::Value = serde_yaml::from_str(&eff_yaml).unwrap();
        assert_eq!(eff_doc["theme"].as_str(), Some("nord"));
        assert_eq!(eff_doc["colors"]["background"].as_str(), Some("#2e3440"));
        assert_eq!(
            eff_doc["plugins"]["demo"]["config"]["store"].as_str(),
            Some("work")
        );
        assert_eq!(
            eff_doc["plugins"]["demo"]["config"]["timeout"].as_i64(),
            Some(5)
        );

        let def_yaml = export_full_config_from(None, &installed, true, false).unwrap();
        let def_doc: serde_yaml::Value = serde_yaml::from_str(&def_yaml).unwrap();
        assert_eq!(def_doc["theme"].as_str(), Some("default"));
        assert_eq!(
            def_doc["plugins"]["demo"]["config"]["store"].as_str(),
            Some("personal")
        );

        let _ = fs::remove_dir_all(&tmp);
    }
}
