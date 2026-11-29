use crate::backend::ClipPreview;
use crate::config::ClipboardConfig;
use crate::model::ResultItem;
use crate::native_plugins::{classify_clipboard_text, sniff_image_mime};
use rusqlite::{params, Connection};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

const INLINE_TEXT_THRESHOLD: usize = 30_720;
const MAX_VIEW_ROWS: usize = 240;

pub fn clipboard_dir() -> PathBuf {
    if let Ok(override_dir) = std::env::var("KITE_CLIPBOARD_DIR") {
        if !override_dir.trim().is_empty() {
            return PathBuf::from(override_dir);
        }
    }
    if let Ok(data) = std::env::var("XDG_DATA_HOME") {
        if !data.trim().is_empty() {
            return PathBuf::from(data).join("kite/clipboard");
        }
    }
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("/tmp"))
        .join("kite/clipboard")
}

fn open_db_at(dir: &Path) -> Result<Connection, String> {
    fs::create_dir_all(dir).map_err(|e| format!("Failed to create clipboard dir: {}", e))?;
    let conn = Connection::open(dir.join("history.sqlite")).map_err(|e| e.to_string())?;
    conn.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA busy_timeout = 3000;
         CREATE TABLE IF NOT EXISTS clipboard_items (
             id INTEGER PRIMARY KEY AUTOINCREMENT,
             content_hash TEXT NOT NULL,
             kind TEXT NOT NULL,
             mime_type TEXT NOT NULL,
             preview TEXT NOT NULL,
             text_content TEXT,
             blob_path TEXT,
             byte_size INTEGER NOT NULL,
             dimensions TEXT NOT NULL DEFAULT '',
             pinned INTEGER NOT NULL DEFAULT 0,
             created_at INTEGER NOT NULL,
             updated_at INTEGER NOT NULL,
             UNIQUE(content_hash, mime_type)
         );
         CREATE INDEX IF NOT EXISTS idx_clipboard_order
             ON clipboard_items(pinned DESC, updated_at DESC, id DESC);",
    )
    .map_err(|e| e.to_string())?;
    Ok(conn)
}

fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];

    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut buf = data.to_vec();
    buf.push(0x80);
    while (buf.len() % 64) != 56 {
        buf.push(0);
    }
    buf.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in buf.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut out = String::with_capacity(64);
    for word in h {
        out.push_str(&format!("{:08x}", word));
    }
    out
}

pub fn parse_image_dimensions(data: &[u8]) -> Option<String> {
    // PNG
    if data.len() >= 24 && data.starts_with(b"\x89PNG\r\n\x1a\n") {
        let w = u32::from_be_bytes([data[16], data[17], data[18], data[19]]);
        let h = u32::from_be_bytes([data[20], data[21], data[22], data[23]]);
        if w > 0 && h > 0 {
            return Some(format!("{} × {}", w, h));
        }
    }
    // GIF
    if data.len() >= 10 && (data.starts_with(b"GIF87a") || data.starts_with(b"GIF89a")) {
        let w = u16::from_le_bytes([data[6], data[7]]);
        let h = u16::from_le_bytes([data[8], data[9]]);
        if w > 0 && h > 0 {
            return Some(format!("{} × {}", w, h));
        }
    }
    // BMP
    if data.len() >= 26 && data.starts_with(b"BM") {
        let w = i32::from_le_bytes([data[18], data[19], data[20], data[21]]).unsigned_abs();
        let h = i32::from_le_bytes([data[22], data[23], data[24], data[25]]).unsigned_abs();
        if w > 0 && h > 0 {
            return Some(format!("{} × {}", w, h));
        }
    }
    // WEBP
    if data.len() >= 30 && &data[0..4] == b"RIFF" && &data[8..12] == b"WEBP" {
        let chunk = &data[12..16];
        if chunk == b"VP8X" {
            let w = 1 + (u32::from_le_bytes([data[24], data[25], data[26], 0]));
            let h = 1 + (u32::from_le_bytes([data[27], data[28], data[29], 0]));
            return Some(format!("{} × {}", w, h));
        } else if chunk == b"VP8L" && data.len() >= 25 {
            let b0 = data[21] as u32;
            let b1 = data[22] as u32;
            let b2 = data[23] as u32;
            let b3 = data[24] as u32;
            let bits = b0 | (b1 << 8) | (b2 << 16) | (b3 << 24);
            let w = (bits & 0x3FFF) + 1;
            let h = ((bits >> 14) & 0x3FFF) + 1;
            return Some(format!("{} × {}", w, h));
        } else if chunk == b"VP8 " && data.len() >= 30 {
            let w = u16::from_le_bytes([data[26], data[27]]) & 0x3FFF;
            let h = u16::from_le_bytes([data[28], data[29]]) & 0x3FFF;
            if w > 0 && h > 0 {
                return Some(format!("{} × {}", w, h));
            }
        }
    }
    // JPEG
    if data.len() >= 4 && data.starts_with(b"\xff\xd8") {
        let mut i = 2;
        while i + 9 < data.len() {
            if data[i] != 0xFF {
                i += 1;
                continue;
            }
            while i < data.len() && data[i] == 0xFF {
                i += 1;
            }
            if i >= data.len() {
                break;
            }
            let marker = data[i];
            i += 1;
            if marker == 0xD9 || marker == 0xDA {
                break;
            }
            if marker == 0x00 || (0xD0..=0xD8).contains(&marker) || marker == 0x01 {
                continue;
            }
            if i + 2 > data.len() {
                break;
            }
            let seg_len = u16::from_be_bytes([data[i], data[i + 1]]) as usize;
            if seg_len < 2 || i + seg_len > data.len() {
                break;
            }
            if matches!(
                marker,
                0xC0 | 0xC1 | 0xC2 | 0xC3 | 0xC5 | 0xC6 | 0xC7 | 0xC9 | 0xCA | 0xCB | 0xCD | 0xCE | 0xCF
            ) && seg_len >= 7
            {
                let h = u16::from_be_bytes([data[i + 3], data[i + 4]]);
                let w = u16::from_be_bytes([data[i + 5], data[i + 6]]);
                if w > 0 && h > 0 {
                    return Some(format!("{} × {}", w, h));
                }
            }
            i += seg_len;
        }
    }
    None
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    match s.char_indices().nth(max_chars) {
        Some((idx, _)) => s[..idx].to_string(),
        None => s.to_string(),
    }
}

fn make_preview_line(text: &str) -> String {
    let single: String = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let base = if single.is_empty() { text } else { &single };
    truncate_chars(base, 240)
}

fn ext_for_mime(mime: &str) -> &'static str {
    match mime {
        "image/png" => "png",
        "image/jpeg" => "jpg",
        "image/gif" => "gif",
        "image/webp" => "webp",
        "image/bmp" => "bmp",
        "image/tiff" => "tiff",
        m if m.starts_with("text/") => "txt",
        _ => "bin",
    }
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (
                (bytes[i + 1] as char).to_digit(16),
                (bytes[i + 2] as char).to_digit(16),
            ) {
                out.push(((hi << 4) | lo) as u8);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

pub fn normalize_uri_list(raw: &str) -> String {
    let mut lines = Vec::new();
    for line in raw.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        if let Some(rest) = t.strip_prefix("file://") {
            let path_part = rest.strip_prefix("localhost").unwrap_or(rest);
            lines.push(percent_decode(path_part));
        } else {
            lines.push(t.to_string());
        }
    }
    lines.join("\n")
}

fn blobs_dir_at(dir: &Path) -> PathBuf {
    dir.join("blobs")
}

fn watch_lock_path() -> PathBuf {
    if let Ok(rt) = std::env::var("XDG_RUNTIME_DIR") {
        if !rt.trim().is_empty() {
            return PathBuf::from(rt).join("kite-clipboard-watch.pid");
        }
    }
    clipboard_dir().join("watch.pid")
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn maybe_remove_orphan_blob_at(dir: &Path, conn: &Connection, blob_rel: &str) {
    if blob_rel.is_empty() {
        return;
    }
    let count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM clipboard_items WHERE blob_path = ?1",
            params![blob_rel],
            |r| r.get(0),
        )
        .unwrap_or(1);
    if count == 0 {
        let p = blobs_dir_at(dir).join(blob_rel);
        let _ = fs::remove_file(p);
    }
}

fn prune_excess_at(dir: &Path, conn: &Connection, max_items: usize) {
    let cap = max_items.clamp(10, 10_000) as i64;
    let mut stmt = match conn.prepare(
        "SELECT id, COALESCE(blob_path, '') FROM clipboard_items
         WHERE pinned = 0
         ORDER BY updated_at DESC, id DESC
         LIMIT -1 OFFSET ?1",
    ) {
        Ok(s) => s,
        Err(_) => return,
    };
    let rows: Vec<(i64, String)> = stmt
        .query_map(params![cap], |r| Ok((r.get(0)?, r.get(1)?)))
        .ok()
        .map(|it| it.filter_map(|r| r.ok()).collect())
        .unwrap_or_default();
    drop(stmt);

    for (id, blob_rel) in rows {
        let _ = conn.execute("DELETE FROM clipboard_items WHERE id = ?1", params![id]);
        maybe_remove_orphan_blob_at(dir, conn, &blob_rel);
    }
}

pub fn store_bytes_at(
    dir: &Path,
    data: &[u8],
    mime_hint: Option<&str>,
    cfg: &ClipboardConfig,
) -> Result<Option<i64>, String> {
    let max_bytes = cfg.max_size_mb.clamp(1, 256) * 1024 * 1024;
    if data.is_empty() || data.len() > max_bytes {
        return Ok(None);
    }

    let hash = sha256_hex(data);
    let img_mime = sniff_image_mime(data);
    let (kind, mime_type, preview, text_content, blob_data, dimensions): (
        String,
        String,
        String,
        Option<String>,
        Option<&[u8]>,
        String,
    ) = if let Some(im) = img_mime {
        let dims = parse_image_dimensions(data).unwrap_or_default();
        let prev = if dims.is_empty() {
            "Image".to_string()
        } else {
            format!("Image ({})", dims)
        };
        (
            "Image".to_string(),
            im.to_string(),
            prev,
            None,
            Some(data),
            dims,
        )
    } else if let Ok(text) = std::str::from_utf8(data) {
        if text.is_empty() {
            return Ok(None);
        }
        let kind = classify_clipboard_text(text).to_string();
        let mime = mime_hint
            .filter(|m| !m.trim().is_empty())
            .unwrap_or("text/plain;charset=utf-8")
            .to_string();
        let prev = make_preview_line(text);
        if data.len() < INLINE_TEXT_THRESHOLD {
            (
                kind,
                mime,
                prev,
                Some(text.to_string()),
                None,
                String::new(),
            )
        } else {
            (kind, mime, prev, None, Some(data), String::new())
        }
    } else {
        let mime = mime_hint
            .filter(|m| !m.trim().is_empty())
            .unwrap_or("application/octet-stream")
            .to_string();
        (
            "Binary".to_string(),
            mime,
            format!("Binary ({} bytes)", data.len()),
            None,
            Some(data),
            String::new(),
        )
    };

    let blob_rel = if let Some(bytes) = blob_data {
        let bdir = blobs_dir_at(dir);
        fs::create_dir_all(&bdir).map_err(|e| format!("Failed to create blobs dir: {}", e))?;
        let fname = format!("{}.{}", hash, ext_for_mime(&mime_type));
        let full = bdir.join(&fname);
        if !full.exists() {
            fs::write(&full, bytes).map_err(|e| format!("Failed to write blob: {}", e))?;
        }
        Some(fname)
    } else {
        None
    };

    let conn = open_db_at(dir)?;
    let ts = now_ms();
    conn.execute(
        "INSERT INTO clipboard_items
            (content_hash, kind, mime_type, preview, text_content, blob_path, byte_size, dimensions, pinned, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 0, ?9, ?9)
         ON CONFLICT(content_hash, mime_type) DO UPDATE SET
            kind = excluded.kind,
            preview = excluded.preview,
            text_content = excluded.text_content,
            blob_path = excluded.blob_path,
            byte_size = excluded.byte_size,
            dimensions = excluded.dimensions,
            updated_at = excluded.updated_at",
        params![
            hash,
            kind,
            mime_type,
            preview,
            text_content,
            blob_rel,
            data.len() as i64,
            dimensions,
            ts
        ],
    )
    .map_err(|e| e.to_string())?;

    let row_id: i64 = conn
        .query_row(
            "SELECT id FROM clipboard_items WHERE content_hash = ?1 AND mime_type = ?2",
            params![hash, mime_type],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;

    prune_excess_at(dir, &conn, cfg.max_items);
    Ok(Some(row_id))
}

pub fn store_bytes(
    data: &[u8],
    mime_hint: Option<&str>,
    cfg: &ClipboardConfig,
) -> Result<Option<i64>, String> {
    store_bytes_at(&clipboard_dir(), data, mime_hint, cfg)
}

fn glyph_for_kind(kind: &str) -> &'static str {
    match kind {
        "Image" => "\u{f03e}",
        "Link" => "\u{f0c1}",
        "File Path" => "\u{f07b}",
        "Color" => "\u{f1fc}",
        "Binary" => "\u{f471}",
        _ => "\u{f15c}",
    }
}

pub fn list_items_at(
    dir: &Path,
    subquery: &str,
    _cfg: &ClipboardConfig,
) -> Result<Vec<ResultItem>, String> {
    let conn = open_db_at(dir)?;
    let q_low = subquery.trim().to_lowercase();

    let mut stmt = conn
        .prepare(
            "SELECT id, kind, preview, COALESCE(text_content, preview), pinned
             FROM clipboard_items
             ORDER BY pinned DESC, updated_at DESC, id DESC
             LIMIT 500",
        )
        .map_err(|e| e.to_string())?;

    let rows = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, i64>(4)? != 0,
            ))
        })
        .map_err(|e| e.to_string())?;

    let mut out = Vec::new();
    for row in rows.flatten() {
        let (id, kind, preview, searchable, pinned) = row;
        if !q_low.is_empty()
            && !preview.to_lowercase().contains(&q_low)
            && !searchable.to_lowercase().contains(&q_low)
        {
            continue;
        }
        let subtitle = if pinned {
            format!("Pinned · {}", kind)
        } else {
            kind.clone()
        };
        out.push(ResultItem {
            id: format!("clip:{}", id),
            title: preview,
            subtitle,
            icon: String::new(),
            glyph: glyph_for_kind(&kind).to_string(),
            keywords: truncate_chars(&searchable, 2000),
            expression: String::new(),
            type_label: "Clipboard".to_string(),
            action_type: "clip".to_string(),
            action_value: id.to_string(),
            is_favorite: pinned,
            is_header: false,
            push: false,
            preview: None,
        });
        if out.len() >= MAX_VIEW_ROWS {
            break;
        }
    }
    Ok(out)
}

pub fn list_items(subquery: &str, cfg: &ClipboardConfig) -> Result<Vec<ResultItem>, String> {
    list_items_at(&clipboard_dir(), subquery, cfg)
}

/// Returns up to `limit` most recent non-empty text entries (newest first) without creating a DB.
pub fn recent_text_entries_at(dir: &Path, limit: usize) -> Vec<String> {
    if limit == 0 || !dir.join("history.sqlite").is_file() {
        return Vec::new();
    }
    let Ok(conn) = open_db_at(dir) else {
        return Vec::new();
    };
    let Ok(mut stmt) = conn.prepare(
        "SELECT text_content
         FROM clipboard_items
         WHERE text_content IS NOT NULL AND text_content != ''
         ORDER BY updated_at DESC, id DESC
         LIMIT ?1",
    ) else {
        return Vec::new();
    };
    stmt.query_map(params![limit as i64], |r| r.get::<_, String>(0))
        .ok()
        .map(|rows| rows.filter_map(|r| r.ok()).collect())
        .unwrap_or_default()
}

pub fn recent_text_entries(limit: usize) -> Vec<String> {
    recent_text_entries_at(&clipboard_dir(), limit)
}

fn load_entry_bytes_at(
    dir: &Path,
    conn: &Connection,
    row_id: i64,
) -> Result<(String, String, String, Vec<u8>), String> {
    let (kind, mime, dims, text_opt, blob_opt): (
        String,
        String,
        String,
        Option<String>,
        Option<String>,
    ) = conn
        .query_row(
            "SELECT kind, mime_type, dimensions, text_content, blob_path FROM clipboard_items WHERE id = ?1",
            params![row_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .map_err(|_| "Clipboard entry not found".to_string())?;

    let bytes = if let Some(txt) = text_opt {
        txt.into_bytes()
    } else if let Some(rel) = blob_opt {
        let full = blobs_dir_at(dir).join(&rel);
        fs::read(&full).map_err(|e| format!("Failed to read clipboard blob: {}", e))?
    } else {
        Vec::new()
    };
    Ok((kind, mime, dims, bytes))
}

pub fn preview_item_at(dir: &Path, clip_id: &str) -> Result<ClipPreview, String> {
    let row_id = clip_id
        .trim()
        .parse::<i64>()
        .map_err(|_| "Invalid clipboard item id".to_string())?;
    let conn = open_db_at(dir)?;
    let (kind, _mime, dims, data) = load_entry_bytes_at(dir, &conn, row_id)?;
    let size = data.len();

    if sniff_image_mime(&data).is_some() {
        let dimensions = if dims.is_empty() {
            parse_image_dimensions(&data)
        } else {
            Some(dims)
        };
        return Ok(ClipPreview {
            content_type: "Image".to_string(),
            preview_text: String::new(),
            image_png: Some(data),
            dimensions,
            size,
        });
    }

    match std::str::from_utf8(&data) {
        Ok(text) => Ok(ClipPreview {
            content_type: kind,
            preview_text: truncate_chars(text, 12_000),
            image_png: None,
            dimensions: None,
            size,
        }),
        Err(_) => Ok(ClipPreview {
            content_type: "Binary".to_string(),
            preview_text: "Binary content — no preview available".to_string(),
            image_png: None,
            dimensions: None,
            size,
        }),
    }
}

pub fn preview_item(clip_id: &str) -> Result<ClipPreview, String> {
    preview_item_at(&clipboard_dir(), clip_id)
}

pub fn copy_item(clip_id: &str) -> Result<(), String> {
    let row_id = clip_id
        .trim()
        .parse::<i64>()
        .map_err(|_| "Invalid clipboard item id".to_string())?;
    let dir = clipboard_dir();
    let conn = open_db_at(&dir)?;
    let (_kind, mime, _dims, data) = load_entry_bytes_at(&dir, &conn, row_id)?;

    if let Ok(mut child) = Command::new("wl-copy")
        .args(["--type", &mime])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(&data);
        }
        let status = child.wait().map_err(|e| e.to_string())?;
        if status.success() {
            let _ = conn.execute(
                "UPDATE clipboard_items SET updated_at = ?1 WHERE id = ?2",
                params![now_ms(), row_id],
            );
            return Ok(());
        }
        return Err("wl-copy failed to restore clipboard entry".to_string());
    }

    if let Ok(mut child) = Command::new("xclip")
        .args(["-selection", "clipboard", "-in", "-target", &mime])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(&data);
        }
        let status = child.wait().map_err(|e| e.to_string())?;
        if status.success() {
            let _ = conn.execute(
                "UPDATE clipboard_items SET updated_at = ?1 WHERE id = ?2",
                params![now_ms(), row_id],
            );
            return Ok(());
        }
    }

    Err("Wayland copying requires wl-copy (or xclip on X11).".to_string())
}

pub fn toggle_pin_at(dir: &Path, clip_id: &str) -> Result<bool, String> {
    let row_id = clip_id
        .trim()
        .parse::<i64>()
        .map_err(|_| "Invalid clipboard item id".to_string())?;
    let conn = open_db_at(dir)?;
    let cur: i64 = conn
        .query_row(
            "SELECT pinned FROM clipboard_items WHERE id = ?1",
            params![row_id],
            |r| r.get(0),
        )
        .map_err(|_| "Clipboard entry not found".to_string())?;
    let next = if cur == 0 { 1 } else { 0 };
    conn.execute(
        "UPDATE clipboard_items SET pinned = ?1 WHERE id = ?2",
        params![next, row_id],
    )
    .map_err(|e| e.to_string())?;
    Ok(next == 1)
}

pub fn toggle_pin(clip_id: &str) -> Result<bool, String> {
    toggle_pin_at(&clipboard_dir(), clip_id)
}

pub fn delete_item_at(dir: &Path, clip_id: &str) -> Result<(), String> {
    let row_id = clip_id
        .trim()
        .parse::<i64>()
        .map_err(|_| "Invalid clipboard item id".to_string())?;
    let conn = open_db_at(dir)?;
    let blob_rel: String = conn
        .query_row(
            "SELECT COALESCE(blob_path, '') FROM clipboard_items WHERE id = ?1",
            params![row_id],
            |r| r.get(0),
        )
        .unwrap_or_default();
    conn.execute("DELETE FROM clipboard_items WHERE id = ?1", params![row_id])
        .map_err(|e| e.to_string())?;
    maybe_remove_orphan_blob_at(dir, &conn, &blob_rel);
    Ok(())
}

pub fn delete_item(clip_id: &str) -> Result<(), String> {
    delete_item_at(&clipboard_dir(), clip_id)
}

pub fn clear_history_at(dir: &Path, include_pinned: bool) -> Result<usize, String> {
    let conn = open_db_at(dir)?;
    let sql = if include_pinned {
        "SELECT id, COALESCE(blob_path, '') FROM clipboard_items"
    } else {
        "SELECT id, COALESCE(blob_path, '') FROM clipboard_items WHERE pinned = 0"
    };
    let mut stmt = conn.prepare(sql).map_err(|e| e.to_string())?;
    let rows: Vec<(i64, String)> = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(|e| e.to_string())?
        .filter_map(|r| r.ok())
        .collect();
    drop(stmt);

    let count = rows.len();
    if include_pinned {
        conn.execute("DELETE FROM clipboard_items", [])
            .map_err(|e| e.to_string())?;
    } else {
        conn.execute("DELETE FROM clipboard_items WHERE pinned = 0", [])
            .map_err(|e| e.to_string())?;
    }
    for (_id, blob_rel) in rows {
        maybe_remove_orphan_blob_at(dir, &conn, &blob_rel);
    }
    Ok(count)
}

pub fn clear_history(include_pinned: bool) -> Result<usize, String> {
    clear_history_at(&clipboard_dir(), include_pinned)
}

fn offered_mime_types() -> Vec<String> {
    let Ok(out) = Command::new("wl-paste").arg("--list-types").output() else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect()
}

fn is_sensitive_offered(types: &[String]) -> bool {
    if types.iter().any(|t| {
        t.eq_ignore_ascii_case("application/x-password")
            || t.eq_ignore_ascii_case("x-kde-passwordManagerHint")
    }) {
        if let Ok(out) = Command::new("wl-paste")
            .args(["--type", "x-kde-passwordManagerHint"])
            .output()
        {
            let val = String::from_utf8_lossy(&out.stdout).trim().to_lowercase();
            if val == "secret" || !val.is_empty() {
                return true;
            }
        }
        return types
            .iter()
            .any(|t| t.eq_ignore_ascii_case("application/x-password"));
    }
    false
}

fn read_wl_paste_type(mime: &str, max_bytes: usize) -> Option<Vec<u8>> {
    let mut child = Command::new("wl-paste")
        .args(["--no-newline", "--type", mime])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut buf = Vec::new();
    if let Some(mut stdout) = child.stdout.take() {
        let _ = stdout.by_ref().take((max_bytes + 1) as u64).read_to_end(&mut buf);
    }
    let status = child.wait().ok()?;
    if !status.success() || buf.is_empty() || buf.len() > max_bytes {
        return None;
    }
    Some(buf)
}

pub fn handle_watch_event(kind: &str, cfg: &ClipboardConfig) -> Result<(), String> {
    if let Ok(state) = std::env::var("CLIPBOARD_STATE") {
        let s = state.trim().to_lowercase();
        if !s.is_empty() && s != "data" {
            return Ok(());
        }
    }

    let max_bytes = cfg.max_size_mb.clamp(1, 256) * 1024 * 1024;
    let types = offered_mime_types();
    if cfg.ignore_sensitive && is_sensitive_offered(&types) {
        return Ok(());
    }

    if kind == "image" {
        let mut buf = Vec::new();
        let _ = std::io::stdin()
            .take((max_bytes + 1) as u64)
            .read_to_end(&mut buf);
        if buf.len() > max_bytes {
            return Ok(());
        }
        if buf.is_empty() {
            for cand in [
                "image/png",
                "image/jpeg",
                "image/webp",
                "image/gif",
                "image/bmp",
            ] {
                if types.iter().any(|t| t.eq_ignore_ascii_case(cand)) {
                    if let Some(read_bytes) = read_wl_paste_type(cand, max_bytes) {
                        buf = read_bytes;
                        break;
                    }
                }
            }
        }
        if !buf.is_empty() {
            let _ = store_bytes(&buf, Some("image/png"), cfg)?;
        }
        return Ok(());
    }

    // Text mode: skip if clipboard only offers image/* (plus optional html wrapper) so image watcher handles it
    let has_image = types.iter().any(|t| t.starts_with("image/"));
    let has_plain = types
        .iter()
        .any(|t| t.starts_with("text/plain") || t == "UTF8_STRING" || t == "STRING" || t == "TEXT");
    let has_uri = types.iter().any(|t| t == "text/uri-list");

    if has_uri && !has_image {
        if let Some(uri_bytes) = read_wl_paste_type("text/uri-list", max_bytes) {
            let normalized = normalize_uri_list(&String::from_utf8_lossy(&uri_bytes));
            if !normalized.trim().is_empty() {
                let _ = store_bytes(normalized.as_bytes(), Some("text/plain;charset=utf-8"), cfg)?;
                return Ok(());
            }
        }
    }

    if has_image && !has_plain && !has_uri {
        return Ok(());
    }

    let mut buf = Vec::new();
    let _ = std::io::stdin()
        .take((max_bytes + 1) as u64)
        .read_to_end(&mut buf);
    if buf.is_empty() || buf.len() > max_bytes {
        return Ok(());
    }
    if sniff_image_mime(&buf).is_some() {
        return Ok(());
    }
    let _ = store_bytes(&buf, Some("text/plain;charset=utf-8"), cfg)?;
    Ok(())
}

fn is_pid_watching(pid: u32) -> bool {
    let cmdline = PathBuf::from(format!("/proc/{}/cmdline", pid));
    let Ok(bytes) = fs::read(cmdline) else {
        return false;
    };
    let text = String::from_utf8_lossy(&bytes);
    text.contains("clipboard-watch")
}

pub fn is_watcher_running() -> bool {
    let lp = watch_lock_path();
    let Ok(raw) = fs::read_to_string(&lp) else {
        return false;
    };
    let Ok(pid) = raw.trim().parse::<u32>() else {
        return false;
    };
    is_pid_watching(pid)
}

fn resolve_kite_cli_exe() -> Option<PathBuf> {
    if let Ok(exe) = std::env::current_exe() {
        if exe.file_name().and_then(|n| n.to_str()) == Some("kite") {
            return Some(exe);
        }
        if let Some(dir) = exe.parent() {
            let cand = dir.join("kite");
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    dirs::home_dir()
        .map(|h| h.join(".local/bin/kite"))
        .filter(|p| p.is_file())
}

pub fn ensure_watcher_running(cfg: &ClipboardConfig) {
    if !cfg.backend.eq_ignore_ascii_case("builtin") || !cfg.auto_watch {
        return;
    }
    if std::env::var_os("WAYLAND_DISPLAY").is_none() {
        return;
    }
    if !crate::catalog::command_exists_in_path("wl-paste") {
        return;
    }
    if is_watcher_running() {
        return;
    }
    let Some(kite_bin) = resolve_kite_cli_exe() else {
        return;
    };
    let _ = Command::new(kite_bin)
        .arg("clipboard-watch")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

pub fn run_watch_daemon() -> Result<(), String> {
    if !crate::catalog::command_exists_in_path("wl-paste") {
        return Err("wl-paste (wl-clipboard) is required for built-in clipboard watching".to_string());
    }
    if is_watcher_running() {
        return Ok(());
    }
    let self_exe = resolve_kite_cli_exe()
        .ok_or_else(|| "Unable to locate 'kite' executable".to_string())?;
    let lp = watch_lock_path();
    if let Some(parent) = lp.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(&lp, format!("{}\n", std::process::id()));

    let exe_str = self_exe.to_string_lossy().to_string();
    let spawn_kind = |kind: &'static str| {
        let exe = exe_str.clone();
        std::thread::spawn(move || loop {
            if std::env::var_os("WAYLAND_DISPLAY").is_none() {
                break;
            }
            let mut cmd = Command::new("wl-paste");
            if kind == "text" {
                cmd.args(["--no-newline", "--type", "text", "--watch", &exe, "clipboard-store", "--kind", "text"]);
            } else {
                cmd.args(["--type", "image", "--watch", &exe, "clipboard-store", "--kind", "image"]);
            }
            let status = cmd
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
            match status {
                Ok(st) if st.success() => break,
                Ok(_) => std::thread::sleep(std::time::Duration::from_secs(2)),
                Err(_) => break,
            }
        })
    };

    let t_text = spawn_kind("text");
    let t_img = spawn_kind("image");
    let _ = t_text.join();
    let _ = t_img.join();
    let _ = fs::remove_file(&lp);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_builtin_clipboard_store_dedup_pin_delete_clear() {
        let tmp = std::env::temp_dir().join("kite-builtin-clip-test");
        let _ = fs::remove_dir_all(&tmp);

        let mut cfg = ClipboardConfig::default();
        cfg.max_items = 20;

        let id1 = store_bytes_at(&tmp, b"https://github.com/typecraft-dev/oma-cast", None, &cfg)
            .unwrap()
            .unwrap();
        let id2 = store_bytes_at(&tmp, b"#8fb9ff", None, &cfg).unwrap().unwrap();
        assert_ne!(id1, id2);

        // Duplicate bumps updated_at without creating a new row
        let id1_dup = store_bytes_at(&tmp, b"https://github.com/typecraft-dev/oma-cast", None, &cfg)
            .unwrap()
            .unwrap();
        assert_eq!(id1, id1_dup);

        // Pin id2 and verify it sorts first
        assert!(toggle_pin_at(&tmp, &id2.to_string()).unwrap());
        let items = list_items_at(&tmp, "", &cfg).unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].action_value, id2.to_string());
        assert!(items[0].is_favorite);
        assert_eq!(items[0].subtitle, "Pinned · Color");
        assert_eq!(items[1].subtitle, "Link");

        let recent = recent_text_entries_at(&tmp, 9);
        assert_eq!(
            recent,
            vec![
                "https://github.com/typecraft-dev/oma-cast".to_string(),
                "#8fb9ff".to_string()
            ]
        );

        // Preview works
        let prev = preview_item_at(&tmp, &id1.to_string()).unwrap();
        assert_eq!(prev.content_type, "Link");
        assert!(prev.preview_text.contains("oma-cast"));

        // Clear unpinned keeps pinned item
        let cleared = clear_history_at(&tmp, false).unwrap();
        assert_eq!(cleared, 1);
        let after_clear = list_items_at(&tmp, "", &cfg).unwrap();
        assert_eq!(after_clear.len(), 1);
        assert_eq!(after_clear[0].action_value, id2.to_string());

        // Delete pinned item
        delete_item_at(&tmp, &id2.to_string()).unwrap();
        assert!(list_items_at(&tmp, "", &cfg).unwrap().is_empty());

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_png_dimensions_and_uri_normalization() {
        // Minimal 24-byte PNG header with 1920x1080 dimensions
        let mut png = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        png.extend_from_slice(&[0, 0, 0, 13]);
        png.extend_from_slice(b"IHDR");
        png.extend_from_slice(&1920u32.to_be_bytes());
        png.extend_from_slice(&1080u32.to_be_bytes());
        assert_eq!(parse_image_dimensions(&png).as_deref(), Some("1920 × 1080"));

        let uris = normalize_uri_list("# comment\nfile:///home/kabil/My%20File.txt\n");
        assert_eq!(uris, "/home/kabil/My File.txt");
    }
}
