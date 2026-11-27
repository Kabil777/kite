use crate::config::KiteConfig;
use gtk4::gdk;
use gtk4::CssProvider;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::OnceLock;

thread_local! {
    static CURRENT_PROVIDER: RefCell<Option<CssProvider>> = const { RefCell::new(None) };
}

fn gtk_supports_backdrop_filter() -> bool {
    if !gtk4::is_initialized() {
        return true;
    }
    static SUPPORTED: OnceLock<bool> = OnceLock::new();
    *SUPPORTED.get_or_init(|| {
        let probe = CssProvider::new();
        let has_err = Rc::new(Cell::new(false));
        let err_flag = Rc::clone(&has_err);
        probe.connect_parsing_error(move |_, _, _| err_flag.set(true));
        probe.load_from_data("* { backdrop-filter: blur(8px); }");
        !has_err.get()
    })
}

fn parse_hex_rgb_u8(hex: &str, fallback: (u8, u8, u8)) -> (u8, u8, u8) {
    let clean = hex.trim_start_matches('#');
    if clean.len() < 6 {
        return fallback;
    }
    let r = u8::from_str_radix(&clean[0..2], 16).unwrap_or(fallback.0);
    let g = u8::from_str_radix(&clean[2..4], 16).unwrap_or(fallback.1);
    let b = u8::from_str_radix(&clean[4..6], 16).unwrap_or(fallback.2);
    (r, g, b)
}

pub fn build_css(cfg: &KiteConfig) -> String {
    let c = &cfg.colors;
    let w = &cfg.window;
    let s = &cfg.search;
    let r = &cfg.results;
    let f = &cfg.footer;

    let (bgr, bgg, bgb) = parse_hex_rgb_u8(&c.background, (35, 36, 40));
    let (sbr, sbg, sbb) = parse_hex_rgb_u8(&c.search, (42, 43, 48));
    let (bdr, bdg, bdb) = parse_hex_rgb_u8(&c.border, (65, 67, 75));
    let (tr, tg, tb) = parse_hex_rgb_u8(&c.text, (241, 242, 245));
    let (sr, sg, sb) = parse_hex_rgb_u8(&c.selected, (55, 57, 64));
    let (ar, ag, ab) = parse_hex_rgb_u8(&c.accent, (255, 108, 107));

    let panel_alpha = w.effective_opacity();
    let pop_alpha = (panel_alpha + 0.05).clamp(0.80, 1.0);
    let border_alpha = (panel_alpha * 0.90 + 0.10).clamp(0.30, 1.0);
    let card_alpha = (panel_alpha * 0.92).clamp(0.20, 1.0);
    let panel_bg = format!("rgba({bgr}, {bgg}, {bgb}, {panel_alpha:.3})");
    let pop_bg = format!("rgba({bgr}, {bgg}, {bgb}, {pop_alpha:.3})");
    let border_col = format!("rgba({bdr}, {bdg}, {bdb}, {border_alpha:.3})");
    let card_bg = format!("rgba({sbr}, {sbg}, {sbb}, {card_alpha:.3})");
    let panel_backdrop_css = if w.should_blur() && gtk_supports_backdrop_filter() {
        "    backdrop-filter: blur(16px);\n"
    } else {
        ""
    };

    format!(
        r#"
window,
window.background {{
    background-color: transparent;
}}

/* Main panel — Raycast-style translucent surface controlled by window.opacity & window.blur */
.main-panel {{
    background-color: {panel_bg};
{panel_backdrop_css}    border: 2px solid {border_col};
    border-radius: {radius}px;
    font-family: "{res_font}", sans-serif;
    color: {text};
}}

/* Search bar — transparent so .main-panel opacity applies uniformly without double-alpha */
.search-container {{
    background-color: transparent;
    border: none;
    border-bottom: 1px solid rgba({tr}, {tg}, {tb}, 0.118);
    border-top-left-radius: {radius}px;
    border-top-right-radius: {radius}px;
    min-height: {search_h}px;
    padding: 0 {search_pad_right}px 0 {search_pad}px;
}}

/* Search lead button — matches QPushButton#searchLead */
button.search-lead-btn {{
    background: transparent;
    background-image: none;
    border: none;
    box-shadow: none;
    padding: 0;
    margin: 0;
    min-width: 28px;
    min-height: 28px;
}}

button.search-lead-btn:hover,
button.search-lead-btn:active {{
    background: transparent;
    background-image: none;
    box-shadow: none;
}}

button.search-lead-btn.lead-back {{
    background: transparent;
    border: none;
    border-radius: 6px;
}}

button.search-lead-btn.lead-back:hover {{
    background-color: rgba({tr}, {tg}, {tb}, 0.08);
}}

button.search-lead-btn.lead-back .search-icon {{
    color: {muted};
    font-size: {search_icon_size}px;
}}

button.search-lead-btn.lead-back:hover .search-icon {{
    color: {text};
}}

button.search-lead-btn.lead-back.lead-detail {{
    background: transparent;
    border: none;
    border-radius: 6px;
}}

button.search-lead-btn.lead-back.lead-detail:hover {{
    background-color: rgba({tr}, {tg}, {tb}, 0.10);
}}

button.search-lead-btn.lead-back.lead-detail .search-icon {{
    color: {muted};
    font-size: {search_icon_size}px;
}}

button.search-lead-btn.lead-back.lead-detail:hover .search-icon {{
    color: {text};
}}

.search-icon {{
    color: {muted};
    font-family: "JetBrainsMono Nerd Font Propo", "JetBrainsMono Nerd Font", "JetBrainsMono NF", "Symbols Nerd Font", monospace;
    font-size: {search_icon_size}px;
}}

/* Loading progress bar — animated 2px indeterminate bar at bottom of search bar */
progressbar.search-progress {{
    min-height: 2px;
    background: transparent;
    border: none;
    padding: 0;
    margin: 0;
}}

progressbar.search-progress > trough {{
    min-height: 2px;
    background: transparent;
    border: none;
    border-radius: 0;
    padding: 0;
}}

progressbar.search-progress > trough > progress {{
    min-height: 2px;
    min-width: 100px;
    background-color: {accent};
    background-image: none;
    border: none;
    border-radius: 0;
}}

/* QLineEdit — transparent, no Adwaita min-height/padding/border */
entry.search-entry {{
    background: transparent;
    background-color: transparent;
    background-image: none;
    border: none;
    box-shadow: none;
    outline: none;
    color: {text};
    font-family: "{search_font}", sans-serif;
    font-size: {search_size}px;
    font-weight: 500;
    caret-color: {accent};
    min-height: 0;
    padding: 0;
    margin: 0;
}}

entry.search-entry.detail-readonly {{
    caret-color: transparent;
}}

entry.search-entry.input-cursor-block,
entry.search-entry.input-cursor-selection {{
    caret-color: transparent;
}}

/* Block cursor mode: subtle translucent light rectangular block cursor */
entry.search-entry.input-cursor-block > text > selection {{
    background-color: rgba({tr}, {tg}, {tb}, 0.28);
    color: {text};
    border-radius: 0;
}}

/* Selection cursor mode: lighter subtle selection highlight */
entry.search-entry.input-cursor-selection > text > selection {{
    background-color: rgba({tr}, {tg}, {tb}, 0.16);
    color: {text};
    border-radius: 0;
}}

entry.search-entry:focus,
entry.search-entry:focus-within {{
    box-shadow: none;
    border: none;
    outline: none;
}}

entry.search-entry > text {{
    background: transparent;
    padding: 0;
    margin: 0;
}}

entry.search-entry > text > placeholder {{
    color: rgba({tr}, {tg}, {tb}, 0.45);
}}

/* Results scroll & list — strip all Adwaita list chrome */
scrolledwindow.results-scroll {{
    background: transparent;
    border: none;
}}

scrolledwindow.results-scroll > scrollbar {{
    opacity: 0;
    min-width: 0;
}}

list.results-list {{
    background: transparent;
    background-color: transparent;
    background-image: none;
    border: none;
    padding: 4px {win_pad}px;
}}

list.results-list > row {{
    background: transparent;
    background-image: none;
    border: none;
    outline: none;
    box-shadow: none;
}}

/* Section headers — 32px height, 12px DemiBold, rgba(text, 0.5), AlignBottom -6px */
list.results-list > row.section-header-row {{
    background: transparent;
    padding: 0 12px 6px 12px;
    margin: 0;
    min-height: 32px;
}}

list.results-list > row.section-header-row:hover {{
    background: transparent;
}}

.section-header-label {{
    color: rgba({tr}, {tg}, {tb}, 0.62);
    font-family: "{res_font}", sans-serif;
    font-size: 13px;
    font-weight: 700;
    letter-spacing: 0.4px;
}}

/* Result rows — border-radius 6px, padding: 0 results.padding, height row_height */
list.results-list > row.result-row {{
    border-radius: 6px;
    padding: 0 {res_pad}px;
    margin: {res_gap}px 0;
    min-height: {row_height}px;
}}

list.results-list > row.result-row:selected {{
    background-color: {selected};
    color: {text};
}}

list.results-list > row.result-row:hover:not(:selected) {{
    background-color: rgba({sr}, {sg}, {sb}, 0.65);
}}

/* Calculator card — 118px two-column card matching ResultDelegate math painter */
list.results-list > row.math-card-row {{
    border-radius: 6px;
    padding: 0;
    margin: 2px 0;
    min-height: 118px;
    background-color: rgba({tr}, {tg}, {tb}, 0.04);
    border: 1px solid rgba({tr}, {tg}, {tb}, 0.08);
}}

list.results-list > row.math-card-row:selected {{
    background-color: {selected};
    border-color: transparent;
}}

list.results-list > row.math-card-row:hover:not(:selected) {{
    background-color: rgba({sr}, {sg}, {sb}, 0.65);
}}

.math-expr {{
    color: {text};
    font-family: "{res_font}", sans-serif;
    font-size: 24px;
    font-weight: 500;
}}

.math-ans {{
    color: {accent};
    font-family: "{res_font}", sans-serif;
    font-size: 24px;
    font-weight: 600;
}}

.math-pill {{
    background-color: rgba({tr}, {tg}, {tb}, 0.08);
    color: rgba({tr}, {tg}, {tb}, 0.7);
    font-family: "{res_font}", sans-serif;
    font-size: 11px;
    font-weight: 500;
    border-radius: 999px;
    padding: 3px 8px;
}}

.math-arrow {{
    background-color: rgba({tr}, {tg}, {tb}, 0.08);
    color: rgba({tr}, {tg}, {tb}, 0.7);
    font-family: "{res_font}", sans-serif;
    font-size: 12px;
    border-radius: 999px;
    min-width: 28px;
    min-height: 28px;
}}

/* Emoji & Wallpaper FlowBox Grids — matches QListWidget IconMode */
flowbox.results-grid {{
    background: transparent;
    border: none;
    padding: 4px {win_pad}px;
}}

flowbox.results-grid > flowboxchild {{
    background: transparent;
    border: none;
    outline: none;
    box-shadow: none;
    padding: 0;
    margin: 0;
}}

flowbox.results-grid > flowboxchild.emoji-tile {{
    margin: 4px;
    border-radius: 8px;
    background-color: {card_bg};
    border: 1px solid transparent;
}}

flowbox.results-grid > flowboxchild.emoji-tile:selected {{
    background-color: {selected};
    border: 1px solid {text};
}}

flowbox.results-grid > flowboxchild.emoji-tile:hover:not(:selected) {{
    background-color: rgba({sr}, {sg}, {sb}, 0.65);
}}

.emoji-glyph {{
    font-family: "Noto Color Emoji", sans-serif;
    font-size: {emoji_size}px;
    color: {text};
}}

/* Wallpaper gallery card — matches gallery card painter in launcher.py */
flowbox.results-grid > flowboxchild.gallery-card {{
    margin: 5px;
    border-radius: 8px;
    background-color: {card_bg};
    border: 1px solid rgba({tr}, {tg}, {tb}, 0.08);
}}

flowbox.results-grid > flowboxchild.gallery-card:selected {{
    background-color: {selected};
}}

flowbox.results-grid > flowboxchild.gallery-card:hover:not(:selected) {{
    background-color: rgba({sr}, {sg}, {sb}, 0.75);
}}

.gallery-thumb {{
    border-radius: 6px;
    background-color: {panel_bg};
    border: 1px solid rgba({tr}, {tg}, {tb}, 0.08);
}}

.gallery-title {{
    color: {text};
    font-family: "{res_font}", sans-serif;
    font-size: 11px;
    font-weight: 500;
}}

flowboxchild.gallery-card:selected .gallery-title {{
    font-weight: 600;
}}

/* Icon — matches icons.size */
.result-icon {{
    min-width: {icon_size}px;
    min-height: {icon_size}px;
}}

/* Nerd font glyph — matches paint_icon size=19, color = #f1f2f5 ({text}) */
.result-glyph {{
    color: {text};
    font-family: "JetBrainsMono Nerd Font Propo", "JetBrainsMono Nerd Font", "JetBrainsMono NF", "Symbols Nerd Font", monospace;
    font-size: 19px;
    min-width: {icon_size}px;
    min-height: {icon_size}px;
}}

.result-emoji {{
    color: {text};
    font-family: "Noto Color Emoji", sans-serif;
    font-size: 17px;
    min-width: {icon_size}px;
    min-height: {icon_size}px;
}}

/* Title — DemiBold 16px, full text color */
.result-title {{
    color: {text};
    font-family: "{res_font}", sans-serif;
    font-size: {res_size}px;
    font-weight: 600;
}}

/* Subtitle (inline) — Medium 14px, rgba(text, 0.5), 8px gap after title */
.result-subtitle {{
    color: rgba({tr}, {tg}, {tb}, 0.5);
    font-family: "{res_font}", sans-serif;
    font-size: 14px;
    font-weight: 500;
    margin-left: 8px;
}}

/* Subtitle (stacked) — Medium 14px, muted */
.result-subtitle-stacked {{
    color: {muted};
    font-family: "{res_font}", sans-serif;
    font-size: 14px;
    font-weight: 500;
}}

/* Type label — right-aligned, 13px SemiBold, muted color, NO background/border */
.type-label {{
    color: {muted};
    font-family: "{res_font}", sans-serif;
    font-size: 13px;
    font-weight: 600;
    background: transparent;
    border: none;
    padding: 0;
}}

/* Favorite star icon — nerd font \uf005, #f1f2f5 */
.favorite-icon {{
    color: {text};
    font-family: "JetBrainsMono Nerd Font Propo", "JetBrainsMono Nerd Font", "JetBrainsMono NF", "Symbols Nerd Font", monospace;
    font-size: 14px;
}}

.empty-state {{
    color: {muted};
    font-family: "{res_font}", sans-serif;
    font-size: 14px;
    font-weight: 500;
    padding: 32px 16px;
}}

/* Footer bar — matches QFrame#footerbar: border-top rgba(rgb,30), bg rgba(rgb,10) */
.footer-bar {{
    border-top: 1px solid rgba({tr}, {tg}, {tb}, 0.118);
    background-color: rgba({tr}, {tg}, {tb}, 0.039);
    border-bottom-left-radius: {radius}px;
    border-bottom-right-radius: {radius}px;
    padding: 0 14px 0 16px;
    min-height: {footer_height}px;
}}

.brand-logo {{
    margin: 0;
}}

/* Footer text — QLabel#footer: rgba(rgb, 179) = 70%, 12px Medium */
.footer-details {{
    color: rgba({tr}, {tg}, {tb}, 0.702);
    font-family: "{res_font}", sans-serif;
    font-size: 12px;
    font-weight: 500;
}}

/* Footer buttons — strip Adwaita button min-height/min-width/background-image */
button.footer-button {{
    background: transparent;
    background-image: none;
    border: none;
    box-shadow: none;
    border-radius: 6px;
    min-height: 0;
    min-width: 0;
    padding: 4px 7px;
    margin: 0;
    transition: background-color 100ms ease-out;
}}

button.footer-button:hover {{
    background-color: rgba({tr}, {tg}, {tb}, 0.08);
    background-image: none;
}}

button.footer-button:active {{
    background-color: {selected};
}}

/* QPushButton#footerButton QLabel: rgba(rgb, 210) */
.footer-btn-label {{
    font-family: "{res_font}", sans-serif;
    font-size: 12px;
    font-weight: 500;
    color: rgba({tr}, {tg}, {tb}, 0.824);
    background: transparent;
}}

/* QPushButton#footerButton QLabel#primaryLabel: full text color */
.footer-btn-primary-label {{
    font-family: "{res_font}", sans-serif;
    font-size: 12px;
    font-weight: 600;
    color: {text};
    background: transparent;
}}

/* Key badges — ShortcutHint */
.key-badge {{
    background-color: rgba({tr}, {tg}, {tb}, 0.09);
    color: rgba({tr}, {tg}, {tb}, 0.88);
    border: 1px solid rgba({tr}, {tg}, {tb}, 0.12);
    border-radius: 5px;
    padding: 2px 6px;
    font-family: "{res_font}", monospace;
    font-size: 11px;
    font-weight: 600;
    min-width: 10px;
}}

/* Footer mode indicator — uniform neutral .key-badge styling across all modes */
.key-badge.footer-mode-badge {{
    min-width: 14px;
    padding: 2px 6px;
    font-weight: 700;
}}

/* Footer divider — QFrame#footerDivider: 1x14px rgba(rgb, 51) */
separator.footer-divider {{
    background-color: rgba({tr}, {tg}, {tb}, 0.200);
    min-width: 1px;
    min-height: 14px;
    margin: 0;
    padding: 0;
}}

/* ── Action Panel (Ctrl+K) — matches QFrame#actionPanel ──────────────────── */
.action-palette {{
    background-color: {pop_bg};
    border: 1px solid rgba({tr}, {tg}, {tb}, 0.149);
    border-radius: 8px;
    box-shadow: 0 12px 32px rgba(0, 0, 0, 0.65);
    padding: 5px 5px 0 5px;
}}

scrolledwindow.action-scroll {{
    background: transparent;
    border: none;
}}

scrolledwindow.action-scroll > scrollbar {{
    opacity: 0;
    min-width: 0;
}}

list.action-list {{
    background: transparent;
    background-color: transparent;
    background-image: none;
    border: none;
    padding: 0;
    margin: 0;
}}

list.action-list > row {{
    background: transparent;
    background-image: none;
    border: none;
    outline: none;
    box-shadow: none;
    margin: 0;
}}

list.action-list > row.action-row {{
    border-radius: 6px;
    padding: 0 8px 0 10px;
    min-height: 38px;
}}

list.action-list > row.action-row:selected,
list.action-list > row.action-row:hover {{
    background-color: {selected};
    color: {text};
}}

list.action-list > row.action-separator-row {{
    background: transparent;
    padding: 0;
    min-height: 9px;
}}

list.action-list > row.action-separator-row:hover {{
    background: transparent;
}}

separator.action-list-divider {{
    background-color: rgba({tr}, {tg}, {tb}, 0.098);
    min-height: 1px;
    margin: 0 8px;
}}

.action-title {{
    font-family: "{res_font}", sans-serif;
    font-size: 14px;
    font-weight: 500;
    color: {text};
}}

.action-empty-label {{
    font-family: "{res_font}", sans-serif;
    font-size: 14px;
    font-weight: 500;
    color: rgba({tr}, {tg}, {tb}, 0.5);
}}

/* Action glyph — nerd font 15px, #f1f2f5 */
.action-glyph {{
    font-family: "JetBrainsMono Nerd Font Propo", "JetBrainsMono Nerd Font", "JetBrainsMono NF", "Symbols Nerd Font", monospace;
    font-size: 15px;
    color: {text};
    min-width: 20px;
}}

/* Bottom action divider — QFrame#actionDivider: rgba(rgb, 25) */
separator.action-divider {{
    background-color: rgba({tr}, {tg}, {tb}, 0.098);
    min-height: 1px;
    margin: 6px 0 0 0;
    padding: 0;
}}

/* Action search bar — 38px height */
.action-search-bar {{
    min-height: 38px;
    padding: 0 8px;
    background: transparent;
}}

entry.action-search {{
    background: transparent;
    background-color: transparent;
    background-image: none;
    border: none;
    box-shadow: none;
    outline: none;
    font-family: "{res_font}", sans-serif;
    font-size: 14px;
    font-weight: 500;
    color: {text};
    caret-color: {accent};
    min-height: 0;
    padding: 0;
    margin: 0;
}}

entry.action-search:focus,
entry.action-search:focus-within {{
    box-shadow: none;
    border: none;
    outline: none;
}}

entry.action-search > text {{
    background: transparent;
    padding: 0;
    margin: 0;
}}

entry.action-search > text > placeholder {{
    color: rgba({tr}, {tg}, {tb}, 0.45);
}}

/* Detail Panel & Clipboard List-Detail Preview — matches clipDetailPanel */
.detail-panel {{
    background-color: rgba({tr}, {tg}, {tb}, 0.031);
    border-left: 1px solid rgba({tr}, {tg}, {tb}, 0.118);
    padding: 0;
}}

.clip-preview-area {{
    padding: 14px;
}}

.clip-preview-msg {{
    color: {muted};
    font-family: "{res_font}", sans-serif;
    font-size: 14px;
}}

.clip-color-swatch {{
    border-radius: 999px;
    border: 1px solid rgba({tr}, {tg}, {tb}, 0.25);
}}

.clip-color-hex {{
    color: {text};
    font-family: "{res_font}", monospace;
    font-size: 14px;
    font-weight: 500;
}}

scrolledwindow.clip-text-scroll {{
    background: transparent;
    border: none;
}}

textview.clip-text {{
    background: transparent;
    background-color: transparent;
    color: {text};
    font-family: "{res_font}", monospace;
    font-size: 14px;
}}

textview.clip-text > text {{
    background: transparent;
    color: {text};
}}

/* In-window Markdown HOWTO Viewer */
scrolledwindow.markdown-scroll {{
    background: transparent;
    border: none;
}}

scrolledwindow.markdown-scroll > scrollbar {{
    background: transparent;
    min-width: 6px;
}}

scrolledwindow.markdown-scroll > scrollbar slider {{
    background-color: rgba({tr}, {tg}, {tb}, 0.22);
    border-radius: 999px;
    min-width: 4px;
    min-height: 24px;
}}

scrolledwindow.markdown-scroll > scrollbar slider:hover {{
    background-color: rgba({tr}, {tg}, {tb}, 0.40);
}}

textview.markdown-view {{
    background: transparent;
    background-color: transparent;
    color: {text};
    font-family: "{search_font}", sans-serif;
    font-size: 14px;
}}

textview.markdown-view > text {{
    background: transparent;
    color: {text};
}}

.clip-information {{
    background-color: rgba({tr}, {tg}, {tb}, 0.031);
    border-top: 1px solid rgba({tr}, {tg}, {tb}, 0.08);
    padding: 10px 16px;
}}

.clip-type-header {{
    color: {text};
    font-family: "{res_font}", sans-serif;
    font-size: 13px;
    font-weight: 700;
}}

.clip-meta-row {{
    min-height: 28px;
}}

.clip-meta-key {{
    color: {muted};
    font-family: "{res_font}", sans-serif;
    font-size: 13px;
}}

.clip-meta-val {{
    color: {text};
    font-family: "{res_font}", sans-serif;
    font-size: 13px;
}}

/* Filter & settings dropdown — QPushButton#clipFilter */
dropdown.clip-filter > button {{
    background-color: rgba({tr}, {tg}, {tb}, 0.05);
    background-image: none;
    border: 1px solid rgba({tr}, {tg}, {tb}, 0.14);
    border-radius: 7px;
    box-shadow: none;
    color: {text};
    font-family: "{res_font}", sans-serif;
    font-size: 12px;
    font-weight: 600;
    min-height: 32px;
    padding: 0 11px;
    transition: all 120ms ease-out;
}}

dropdown.clip-filter.mp-dropdown > button {{
    min-height: 30px;
    font-family: "{search_font}", sans-serif;
}}

dropdown.clip-filter > button:hover {{
    background-color: rgba({tr}, {tg}, {tb}, 0.09);
    border-color: rgba({tr}, {tg}, {tb}, 0.24);
}}

dropdown.clip-filter > button:focus,
dropdown.clip-filter > button:checked {{
    border-color: {accent};
    background-color: rgba({ar}, {ag}, {ab}, 0.10);
}}

dropdown.clip-filter popover > contents {{
    background-color: {pop_bg};
    border: 1px solid rgba({tr}, {tg}, {tb}, 0.16);
    border-radius: 9px;
    padding: 5px;
}}

dropdown.clip-filter popover listview {{
    background: transparent;
}}

dropdown.clip-filter popover listview > row {{
    border-radius: 6px;
    min-height: 32px;
    padding: 0 10px;
    color: {text};
    font-family: "{res_font}", sans-serif;
    font-size: 13px;
    font-weight: 500;
}}

dropdown.clip-filter.mp-dropdown popover listview > row {{
    font-family: "{search_font}", sans-serif;
}}

dropdown.clip-filter popover listview > row:selected,
dropdown.clip-filter popover listview > row:hover {{
    background-color: {selected};
}}

.clip-row-swatch {{
    border-radius: 999px;
    border: 1px solid rgba(255, 255, 255, 0.25);
}}

.detail-picture {{
    border-radius: 6px;
}}

.detail-title {{
    color: {text};
    font-family: "{res_font}", sans-serif;
    font-size: 15px;
    font-weight: 600;
}}

.detail-subtitle {{
    color: rgba({tr}, {tg}, {tb}, 0.58);
    font-family: "{res_font}", sans-serif;
    font-size: 12px;
    font-weight: 500;
}}

/* Marketplace & Plugin Configuration Panel */
.mp-detail-hero {{
    padding: 20px 24px 18px 24px;
}}

.mp-detail-icon {{
    background: transparent;
    border: none;
    color: {text};
    font-family: "JetBrainsMono Nerd Font Propo", "JetBrainsMono Nerd Font", "JetBrainsMono NF", "Symbols Nerd Font", monospace;
    font-size: 30px;
}}

.mp-detail-title {{
    color: {text};
    font-family: "{res_font}", sans-serif;
    font-size: 19px;
    font-weight: 700;
}}

.mp-detail-meta {{
    color: rgba({tr}, {tg}, {tb}, 0.62);
    font-family: "{search_font}", "JetBrainsMono Nerd Font Propo", "JetBrainsMono Nerd Font", "Symbols Nerd Font", sans-serif;
    font-size: 13px;
    font-weight: 500;
}}

.mp-store-badge-installed {{
    background-color: rgba(120, 200, 130, 0.14);
    border: 1px solid rgba(120, 200, 130, 0.42);
    color: #8ce09a;
    font-family: "{search_font}", "JetBrainsMono Nerd Font Propo", "JetBrainsMono Nerd Font", "Symbols Nerd Font", sans-serif;
    font-size: 12px;
    font-weight: 600;
    border-radius: 7px;
    padding: 4px 11px;
}}

.mp-store-badge-disabled {{
    background-color: rgba({tr}, {tg}, {tb}, 0.06);
    border: 1px solid rgba({tr}, {tg}, {tb}, 0.14);
    color: {muted};
    font-family: "{search_font}", "JetBrainsMono Nerd Font Propo", "JetBrainsMono Nerd Font", "Symbols Nerd Font", sans-serif;
    font-size: 12px;
    font-weight: 600;
    border-radius: 7px;
    padding: 4px 11px;
}}

.mp-col-heading {{
    color: rgba({tr}, {tg}, {tb}, 0.56);
    font-family: "{res_font}", sans-serif;
    font-size: 13px;
    font-weight: 700;
}}

.mp-detail-desc {{
    color: {text};
    font-family: "{search_font}", sans-serif;
    font-size: 14px;
    font-weight: 400;
}}

.mp-cmd-row {{
    background: transparent;
    border: none;
    border-radius: 6px;
    padding: 6px 4px;
}}

.mp-cmd-icon {{
    background: transparent;
    border: none;
    color: {text};
    font-family: "JetBrainsMono Nerd Font Propo", "JetBrainsMono Nerd Font", "JetBrainsMono NF", "Symbols Nerd Font", monospace;
    font-size: 16px;
}}

.mp-vsep {{
    background-color: rgba({tr}, {tg}, {tb}, 0.10);
    min-width: 1px;
}}

.mp-meta-val {{
    color: {text};
    font-family: "{search_font}", sans-serif;
    font-size: 13px;
    font-weight: 500;
}}

.mp-req-missing {{
    color: #f28b82;
    font-family: "{search_font}", sans-serif;
    font-size: 13px;
    font-weight: 500;
}}

.mp-glyph-muted {{
    background: transparent;
    border: none;
    color: {muted};
    font-family: "JetBrainsMono Nerd Font Propo", "JetBrainsMono Nerd Font", "JetBrainsMono NF", "Symbols Nerd Font", monospace;
    font-size: 13px;
}}

.mp-header-card {{
    background-color: rgba({tr}, {tg}, {tb}, 0.04);
    border: 1px solid rgba({tr}, {tg}, {tb}, 0.11);
    border-radius: 10px;
    padding: 14px 16px;
}}

.mp-hero-icon {{
    background-color: rgba({ar}, {ag}, {ab}, 0.14);
    border: 1px solid rgba({ar}, {ag}, {ab}, 0.28);
    border-radius: 10px;
    color: {accent};
    font-family: "JetBrainsMono Nerd Font Propo", "JetBrainsMono Nerd Font", "JetBrainsMono NF", "Symbols Nerd Font", monospace;
    font-size: 18px;
}}

.mp-title {{
    color: {text};
    font-family: "{res_font}", sans-serif;
    font-size: 16px;
    font-weight: 700;
}}

.mp-subtitle {{
    color: rgba({tr}, {tg}, {tb}, 0.56);
    font-family: "{search_font}", sans-serif;
    font-size: 12px;
    font-weight: 500;
}}

.mp-section-title {{
    color: {text};
    font-family: "{res_font}", sans-serif;
    font-size: 13px;
    font-weight: 600;
}}

.mp-caption {{
    background: transparent;
    border: none;
    color: rgba({tr}, {tg}, {tb}, 0.42);
    font-family: "{search_font}", sans-serif;
    font-size: 11.5px;
    font-weight: 500;
    padding: 0;
}}

.mp-desc {{
    color: rgba({tr}, {tg}, {tb}, 0.88);
    font-family: "{search_font}", sans-serif;
    font-size: 13px;
}}

.mp-help {{
    color: rgba({tr}, {tg}, {tb}, 0.50);
    font-family: "{search_font}", sans-serif;
    font-size: 12px;
}}

.mp-pill {{
    background-color: rgba({tr}, {tg}, {tb}, 0.07);
    border: 1px solid rgba({tr}, {tg}, {tb}, 0.11);
    color: rgba({tr}, {tg}, {tb}, 0.72);
    font-family: "{search_font}", sans-serif;
    font-size: 11px;
    font-weight: 600;
    border-radius: 999px;
    padding: 2px 9px;
}}

.mp-pill-accent,
.mp-badge-enabled {{
    background-color: rgba({ar}, {ag}, {ab}, 0.16);
    border: 1px solid rgba({ar}, {ag}, {ab}, 0.34);
    color: {accent};
    font-family: "{search_font}", sans-serif;
    font-size: 11px;
    font-weight: 600;
    border-radius: 999px;
    padding: 2px 9px;
}}

.mp-modified-tag {{
    color: {accent};
    font-family: "{search_font}", sans-serif;
    font-size: 11px;
    font-weight: 600;
}}

.mp-badge-disabled {{
    background-color: rgba({tr}, {tg}, {tb}, 0.05);
    border: 1px solid rgba({tr}, {tg}, {tb}, 0.10);
    color: {muted};
    font-family: "{search_font}", sans-serif;
    font-size: 11px;
    font-weight: 600;
    border-radius: 999px;
    padding: 2px 9px;
}}

.mp-group-title {{
    color: rgba({tr}, {tg}, {tb}, 0.78);
    font-family: "{res_font}", sans-serif;
    font-size: 13px;
    font-weight: 600;
    margin-top: 14px;
    margin-bottom: 4px;
}}

.mp-field-row {{
    background: transparent;
    border: none;
    border-radius: 6px;
    padding: 10px 4px;
    transition: background-color 100ms ease-out;
}}

.mp-field-row:hover {{
    background-color: rgba({tr}, {tg}, {tb}, 0.03);
}}

.mp-row-sep {{
    background-color: rgba({tr}, {tg}, {tb}, 0.06);
    min-height: 1px;
}}

.mp-field-label {{
    color: {text};
    font-family: "{search_font}", sans-serif;
    font-size: 14px;
    font-weight: 600;
}}

.mp-path-row {{
    background-color: rgba({tr}, {tg}, {tb}, 0.04);
    border: 1px solid rgba({tr}, {tg}, {tb}, 0.08);
    border-radius: 6px;
    padding: 3px 4px 3px 10px;
}}

.mp-path-chip {{
    color: rgba({tr}, {tg}, {tb}, 0.88);
    background: transparent;
    border: none;
    padding: 0;
    font-family: "{search_font}", sans-serif;
    font-size: 12px;
}}

button.mp-btn-ghost-icon {{
    background: transparent;
    background-image: none;
    border: none;
    box-shadow: none;
    color: rgba({tr}, {tg}, {tb}, 0.50);
    min-width: 24px;
    min-height: 24px;
    padding: 0;
    border-radius: 5px;
    font-size: 14px;
    font-weight: 600;
}}

button.mp-btn-ghost-icon:hover {{
    background-color: rgba(235, 95, 85, 0.14);
    color: #f28b82;
}}

entry.mp-entry {{
    background-color: rgba({tr}, {tg}, {tb}, 0.05);
    background-image: none;
    color: {text};
    border: 1px solid rgba({tr}, {tg}, {tb}, 0.14);
    border-radius: 7px;
    font-family: "{search_font}", sans-serif;
    font-size: 13px;
    caret-color: {accent};
    padding: 4px 10px;
    min-height: 30px;
    transition: border-color 120ms ease-out, background-color 120ms ease-out;
}}

entry.mp-entry:focus {{
    border-color: {accent};
    background-color: rgba({ar}, {ag}, {ab}, 0.07);
    box-shadow: none;
}}

button.mp-btn,
button.mp-btn-subtle,
button.mp-btn-primary,
button.mp-btn-danger,
button.mp-btn-icon {{
    background-image: none;
    box-shadow: none;
    outline: none;
    border-radius: 6px;
    font-family: "{search_font}", sans-serif;
    font-size: 12px;
    font-weight: 600;
    padding: 5px 13px;
    min-height: 28px;
    transition: background-color 120ms ease-out, border-color 120ms ease-out, color 120ms ease-out;
}}

button.mp-btn {{
    background-color: rgba({tr}, {tg}, {tb}, 0.06);
    color: {text};
    border: 1px solid rgba({tr}, {tg}, {tb}, 0.14);
}}

button.mp-btn:hover {{
    background-color: rgba({tr}, {tg}, {tb}, 0.12);
    border-color: rgba({tr}, {tg}, {tb}, 0.24);
}}

button.mp-btn:active {{
    background-color: {selected};
}}

button.mp-btn-subtle {{
    background-color: rgba({tr}, {tg}, {tb}, 0.04);
    color: rgba({tr}, {tg}, {tb}, 0.80);
    border: 1px solid rgba({tr}, {tg}, {tb}, 0.12);
    padding: 4px 11px;
    min-height: 28px;
}}

button.mp-btn-subtle:hover {{
    background-color: rgba({tr}, {tg}, {tb}, 0.10);
    border-color: rgba({tr}, {tg}, {tb}, 0.22);
    color: {text};
}}

button.mp-btn-subtle:active {{
    background-color: {selected};
}}

button.mp-btn-primary {{
    background-color: rgba({tr}, {tg}, {tb}, 0.11);
    color: {text};
    border: 1px solid rgba({tr}, {tg}, {tb}, 0.24);
    font-weight: 600;
    padding: 5px 15px;
}}

button.mp-btn-primary:hover {{
    background-color: rgba({ar}, {ag}, {ab}, 0.14);
    border-color: rgba({ar}, {ag}, {ab}, 0.48);
    color: {text};
}}

button.mp-btn-primary:active {{
    background-color: {selected};
}}

button.mp-btn-danger {{
    background-color: rgba({tr}, {tg}, {tb}, 0.04);
    color: rgba({tr}, {tg}, {tb}, 0.78);
    border: 1px solid rgba({tr}, {tg}, {tb}, 0.14);
}}

button.mp-btn-danger:hover {{
    background-color: rgba(235, 95, 85, 0.14);
    border-color: rgba(235, 95, 85, 0.42);
    color: #f28b82;
}}

button.mp-btn-danger:active {{
    background-color: rgba(235, 95, 85, 0.22);
}}

button.mp-btn-icon {{
    min-width: 26px;
    min-height: 26px;
    padding: 0;
    border-radius: 6px;
    font-size: 14px;
    font-weight: 600;
}}

.mp-sep {{
    background-color: rgba({tr}, {tg}, {tb}, 0.10);
    min-height: 1px;
}}

checkbutton.mp-adv-toggle {{
    color: rgba({tr}, {tg}, {tb}, 0.65);
    font-family: "{search_font}", sans-serif;
    font-size: 12px;
    font-weight: 500;
}}

checkbutton.mp-adv-toggle:hover {{
    color: {text};
}}
"#,
        panel_bg = panel_bg,
        pop_bg = pop_bg,
        card_bg = card_bg,
        border_col = border_col,
        radius = w.radius,
        win_pad = w.padding,
        search_h = s.height,
        search_pad = s.padding,
        search_pad_right = s.padding + 2,
        search_font = s.font_family,
        search_size = s.font_size,
        search_icon_size = cfg.icons.search_size,
        emoji_size = cfg.emoji.font_size,
        accent = c.accent,
        text = c.text,
        muted = c.muted,
        selected = c.selected,
        tr = tr,
        tg = tg,
        tb = tb,
        sr = sr,
        sg = sg,
        sb = sb,
        ar = ar,
        ag = ag,
        ab = ab,
        res_pad = r.padding,
        res_gap = r.gap,
        row_height = r.row_height,
        icon_size = cfg.icons.size,
        res_font = r.font_family,
        res_size = r.font_size,
        footer_height = f.height,
        panel_backdrop_css = panel_backdrop_css,
    )
}

pub fn apply_theme(cfg: &KiteConfig) {
    let css = build_css(cfg);
    let display = match gdk::Display::default() {
        Some(d) => d,
        None => return,
    };

    CURRENT_PROVIDER.with(|cell| {
        let mut guard = cell.borrow_mut();
        if let Some(old_provider) = guard.take() {
            gtk4::style_context_remove_provider_for_display(&display, &old_provider);
        }

        let provider = CssProvider::new();
        provider.load_from_data(&css);
        gtk4::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
        *guard = Some(provider);
    });
}

#[cfg(test)]
mod tests {
    use super::build_css;
    use crate::config::KiteConfig;

    #[test]
    fn test_window_blur_css_toggle() {
        let mut cfg = KiteConfig::default();
        cfg.window.opacity = 0.85;
        cfg.window.blur = true;
        assert!(build_css(&cfg).contains("backdrop-filter: blur(16px);"));

        cfg.window.blur = false;
        assert!(!build_css(&cfg).contains("backdrop-filter:"));

        cfg.window.blur = true;
        cfg.window.opacity = 1.0;
        assert!(!build_css(&cfg).contains("backdrop-filter:"));
    }
}
