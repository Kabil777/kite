use rusqlite::{params, Connection};
use std::path::PathBuf;

pub fn get_favorites_db_path() -> PathBuf {
    if let Ok(state) = std::env::var("XDG_STATE_HOME") {
        PathBuf::from(state).join("kite/favorites.sqlite")
    } else if let Some(home) = dirs::home_dir() {
        home.join(".local/state/kite/favorites.sqlite")
    } else {
        PathBuf::from("/tmp/kite-favorites.sqlite")
    }
}

pub fn load_favorites() -> Vec<String> {
    let path = get_favorites_db_path();
    if !path.exists() {
        return Vec::new();
    }
    let conn = match Connection::open(&path) {
        Ok(c) => c,
        Err(_) => return Vec::new(),
    };
    let mut stmt = match conn.prepare("SELECT id FROM favorites ORDER BY position, id") {
        Ok(s) => s,
        Err(_) => return Vec::new(),
    };
    let rows = stmt.query_map([], |row| row.get::<_, String>(0));
    match rows {
        Ok(mapped) => mapped.filter_map(|r| r.ok()).collect(),
        Err(_) => Vec::new(),
    }
}

pub fn toggle_favorite(item_id: &str) -> bool {
    let path = get_favorites_db_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let conn = match Connection::open(&path) {
        Ok(c) => c,
        Err(_) => return false,
    };
    let _ = conn.execute(
        "CREATE TABLE IF NOT EXISTS favorites (id TEXT PRIMARY KEY, position INTEGER NOT NULL)",
        [],
    );
    let exists: bool = conn
        .query_row(
            "SELECT 1 FROM favorites WHERE id = ?1",
            params![item_id],
            |_| Ok(true),
        )
        .unwrap_or(false);

    if exists {
        let _ = conn.execute("DELETE FROM favorites WHERE id = ?1", params![item_id]);
        false
    } else {
        let max_pos: i64 = conn
            .query_row(
                "SELECT COALESCE(MAX(position), -1) + 1 FROM favorites",
                [],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let _ = conn.execute(
            "INSERT OR IGNORE INTO favorites (id, position) VALUES (?1, ?2)",
            params![item_id, max_pos],
        );
        true
    }
}

pub fn is_favorite(item_id: &str, favorites: &[String]) -> bool {
    let alt_id = if item_id.starts_with("app:") {
        item_id[4..].to_string()
    } else {
        format!("app:{}", item_id)
    };
    favorites.iter().any(|f| f == item_id || f == &alt_id)
}
