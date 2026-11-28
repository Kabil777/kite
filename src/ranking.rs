use crate::apps::AppItem;
use crate::commands::{command_to_result_item, CommandItem};
use crate::favorites::is_favorite;
use crate::model::ResultItem;
use nucleo_matcher::pattern::{AtomKind, CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Config, Matcher, Utf32Str};
use std::collections::HashSet;

pub fn app_to_result_item(app: &AppItem, is_fav: bool) -> ResultItem {
    ResultItem {
        id: app.id.clone(),
        title: app.name.clone(),
        subtitle: if app.subtitle.is_empty() {
            app.exec.clone()
        } else {
            app.subtitle.clone()
        },
        icon: app.icon.clone(),
        glyph: "".to_string(),
        keywords: app.keywords.clone(),
        expression: "".to_string(),
        type_label: "Application".to_string(),
        action_type: "app".to_string(),
        action_value: app.exec.clone(),
        is_favorite: is_fav,
        is_header: false,
        push: false,
        preview: None,
    }
}

pub fn rank_items(
    query: &str,
    apps: &[AppItem],
    commands: &[CommandItem],
    favorites: &[String],
    limit: usize,
) -> Vec<ResultItem> {
    let q = query.trim();

    // 1. EMPTY QUERY: Root view with Favorites, Plugins, and Applications sections
    if q.is_empty() {
        let mut results = Vec::new();
        let mut added_ids = HashSet::new();

        // 1a. Favorites in their exact configured order
        let mut fav_items = Vec::new();
        for fav_id in favorites {
            let alt_id = if fav_id.starts_with("app:") {
                &fav_id[4..]
            } else {
                fav_id.as_str()
            };

            if let Some(app) = apps.iter().find(|a| a.id == *fav_id || a.id == alt_id || a.id.ends_with(alt_id)) {
                if added_ids.insert(app.id.clone()) {
                    fav_items.push(app_to_result_item(app, true));
                }
            } else if let Some(cmd) = commands.iter().find(|c| c.id == *fav_id) {
                if added_ids.insert(cmd.id.clone()) {
                    fav_items.push(command_to_result_item(cmd, true));
                }
            }
        }

        if !fav_items.is_empty() {
            results.push(ResultItem::new_header("Favorites"));
            results.extend(fav_items);
        }

        // 1b. Plugins section (external plugins + built-in tools not in favorites)
        let mut plugin_items = Vec::new();
        for cmd in commands {
            if added_ids.insert(cmd.id.clone()) {
                let is_fav = is_favorite(&cmd.id, favorites);
                plugin_items.push(command_to_result_item(cmd, is_fav));
            }
        }

        if !plugin_items.is_empty() {
            results.push(ResultItem::new_header("Plugins"));
            results.extend(plugin_items);
        }

        // 1c. Applications section sorted by frecency descending
        let mut app_items = Vec::new();
        for app in apps {
            if added_ids.insert(app.id.clone()) {
                let is_fav = is_favorite(&app.id, favorites);
                app_items.push(app_to_result_item(app, is_fav));
            }
        }

        if !app_items.is_empty() {
            results.push(ResultItem::new_header("Applications"));
            results.extend(app_items);
        }

        return results;
    }

    // 2. SEARCH QUERY: Multithreaded/fast fuzzy matching
    let mut matcher = Matcher::new(Config::DEFAULT);
    let pattern = Pattern::new(q, CaseMatching::Ignore, Normalization::Smart, AtomKind::Fuzzy);

    let mut buf = Vec::new();
    let mut scored_items: Vec<(ResultItem, u32)> = Vec::new();

    // Match apps
    for app in apps {
        let name_score = pattern.score(Utf32Str::new(&app.name, &mut buf), &mut matcher).unwrap_or(0);
        let exec_score = pattern.score(Utf32Str::new(&app.exec, &mut buf), &mut matcher).unwrap_or(0);
        let kw_score = if !app.keywords.is_empty() {
            pattern.score(Utf32Str::new(&app.keywords, &mut buf), &mut matcher).unwrap_or(0) / 2
        } else {
            0
        };

        let max_match = name_score.max(exec_score).max(kw_score);
        if max_match > 0 {
            let is_fav = is_favorite(&app.id, favorites);
            let fav_boost = if is_fav { 1500 } else { 0 };
            let final_score = (max_match as u32 * 10) + (app.frecency.min(500)) + fav_boost;

            scored_items.push((app_to_result_item(app, is_fav), final_score));
        }
    }

    // Match commands and plugins
    for cmd in commands {
        let title_score = pattern.score(Utf32Str::new(&cmd.title, &mut buf), &mut matcher).unwrap_or(0);
        let kw_score = pattern.score(Utf32Str::new(&cmd.keywords, &mut buf), &mut matcher).unwrap_or(0);
        let max_match = title_score.max(kw_score);

        if max_match > 0 {
            let is_fav = is_favorite(&cmd.id, favorites);
            let fav_boost = if is_fav { 1500 } else { 0 };
            let final_score = (max_match as u32 * 10) + 100 + fav_boost;

            scored_items.push((command_to_result_item(cmd, is_fav), final_score));
        }
    }

    scored_items.sort_by(|a, b| b.1.cmp(&a.1));
    scored_items.truncate(limit);

    let mut results = Vec::new();
    if !scored_items.is_empty() {
        results.push(ResultItem::new_header("Results"));
        results.extend(scored_items.into_iter().map(|(item, _)| item));
    }
    results
}

pub fn url_encode_component(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            b' ' => "+".to_string(),
            _ => format!("%{:02X}", b),
        })
        .collect()
}

pub fn make_web_fallback_items(raw_query: &str, include_ddg: bool) -> Vec<ResultItem> {
    let q = raw_query.trim().strip_prefix('?').unwrap_or(raw_query.trim()).trim();
    if q.is_empty() {
        return Vec::new();
    }
    let mut out = vec![ResultItem {
        id: "web:raw".to_string(),
        title: "Search Google".to_string(),
        subtitle: q.to_string(),
        icon: "web-browser".to_string(),
        glyph: "\u{f1a0}".to_string(),
        keywords: q.to_string(),
        expression: String::new(),
        type_label: "Web Search".to_string(),
        action_type: "web".to_string(),
        action_value: q.to_string(),
        is_favorite: false,
        is_header: false,
        push: false,
        preview: None,
    }];
    if include_ddg {
        out.push(ResultItem {
            id: "web:ddg".to_string(),
            title: "Search DuckDuckGo".to_string(),
            subtitle: q.to_string(),
            icon: "web-browser".to_string(),
            glyph: "\u{f002}".to_string(),
            keywords: q.to_string(),
            expression: String::new(),
            type_label: "Open".to_string(),
            action_type: "open".to_string(),
            action_value: format!("https://duckduckgo.com/?q={}", url_encode_component(q)),
            is_favorite: false,
            is_header: false,
            push: false,
            preview: None,
        });
    }
    out
}

pub fn append_web_fallbacks(results: &mut Vec<ResultItem>, raw_query: &str) {
    let q = raw_query.trim().strip_prefix('?').unwrap_or(raw_query.trim()).trim();
    if q.is_empty() || raw_query.trim().starts_with("plugin:") {
        return;
    }
    results.push(ResultItem::new_header(&format!("Use \u{201c}{}\u{201d} with\u{2026}", q)));
    results.extend(make_web_fallback_items(q, true));
}

pub fn dmenu_entry_to_result_item(idx: usize, text: &str) -> ResultItem {
    ResultItem {
        id: format!("dmenu:{}", idx),
        title: text.to_string(),
        subtitle: String::new(),
        icon: String::new(),
        glyph: String::new(),
        keywords: String::new(),
        expression: String::new(),
        type_label: String::new(),
        action_type: "dmenu".to_string(),
        action_value: idx.to_string(),
        is_favorite: false,
        is_header: false,
        push: false,
        preview: None,
    }
}

pub fn rank_dmenu_items(items: &[String], query: &str, limit: usize) -> Vec<ResultItem> {
    let q = query.trim();
    let max_items = limit.max(1);
    if q.is_empty() {
        return items
            .iter()
            .enumerate()
            .take(max_items)
            .map(|(i, text)| dmenu_entry_to_result_item(i, text))
            .collect();
    }

    let mut matcher = Matcher::new(Config::DEFAULT);
    let pattern = Pattern::new(q, CaseMatching::Ignore, Normalization::Smart, AtomKind::Fuzzy);
    let mut buf = Vec::new();
    let mut scored: Vec<(usize, u32)> = items
        .iter()
        .enumerate()
        .filter_map(|(i, text)| {
            let s = pattern.score(Utf32Str::new(text, &mut buf), &mut matcher)?;
            (s > 0).then_some((i, s))
        })
        .collect();

    scored.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    scored.truncate(max_items);
    scored
        .into_iter()
        .map(|(i, _)| dmenu_entry_to_result_item(i, &items[i]))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_favorites_prioritization() {
        let apps = vec![
            AppItem {
                id: "app:firefox.desktop".into(),
                name: "Firefox".into(),
                subtitle: "".into(),
                exec: "firefox".into(),
                icon: "firefox".into(),
                keywords: "".into(),
                frecency: 50,
            },
            AppItem {
                id: "app:kitty.desktop".into(),
                name: "Kitty".into(),
                subtitle: "".into(),
                exec: "kitty".into(),
                icon: "kitty".into(),
                keywords: "".into(),
                frecency: 10,
            },
        ];
        let commands = vec![];
        let favorites = vec!["app:kitty.desktop".to_string()];

        let res = rank_items("", &apps, &commands, &favorites, 10);
        // Res has "Favorites" header at index 0, then kitty at index 1
        assert_eq!(res[0].id, "header:favorites");
        assert_eq!(res[1].id, "app:kitty.desktop");
        assert!(res[1].is_favorite);
    }

    #[test]
    fn test_rank_dmenu_items() {
        let lines = vec![
            "Firefox Web Browser".to_string(),
            "Alacritty Terminal".to_string(),
            "Kitty Terminal".to_string(),
        ];
        let all = rank_dmenu_items(&lines, "", 50);
        assert_eq!(all.len(), 3);
        assert_eq!(all[0].title, "Firefox Web Browser");
        assert_eq!(all[2].action_value, "2");

        let filtered = rank_dmenu_items(&lines, "kit", 50);
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].title, "Kitty Terminal");
        assert_eq!(filtered[0].action_value, "2");
        assert_eq!(filtered[0].action_type, "dmenu");
    }
}
