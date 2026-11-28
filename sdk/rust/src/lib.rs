use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::{self, BufRead, Write};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Layout {
    List,
    Grid,
    Strip,
    ListDetail,
    EmojiGrid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SelectionStyle {
    Border,
    Fill,
    Zoom,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Catalog {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout: Option<Layout>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub placeholder: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub empty: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub columns: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub card_width: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub card_height: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spacing: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show_search: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show_footer: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selection_style: Option<SelectionStyle>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub filters: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Node {
    #[serde(rename = "type")]
    pub node_type: String,
    pub id: String,
    #[serde(default, skip_serializing_if = "serde_json::Value::is_null")]
    pub props: serde_json::Value,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<Node>,
    #[serde(default, skip_serializing_if = "serde_json::Value::is_null")]
    pub events: serde_json::Value,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub accessibility_label: String,
}

impl Node {
    pub fn new(node_type: impl Into<String>, id: impl Into<String>, props: serde_json::Value) -> Self {
        Self {
            node_type: node_type.into(),
            id: id.into(),
            props,
            children: Vec::new(),
            events: serde_json::Value::Null,
            accessibility_label: String::new(),
        }
    }

    pub fn markdown(id: impl Into<String>, text: impl Into<String>) -> Self {
        Self::new("markdown", id, serde_json::json!({ "text": text.into() }))
    }

    pub fn label(id: impl Into<String>, text: impl Into<String>) -> Self {
        Self::new("label", id, serde_json::json!({ "text": text.into(), "wrap": true }))
    }

    pub fn image_preview(id: impl Into<String>, source: impl Into<String>, alt: impl Into<String>) -> Self {
        Self::new(
            "image_preview",
            id,
            serde_json::json!({ "source": source.into(), "alt": alt.into() }),
        )
    }

    pub fn text_input(
        id: impl Into<String>,
        text: impl Into<String>,
        placeholder: impl Into<String>,
        password: bool,
    ) -> Self {
        Self::new(
            "text_input",
            id,
            serde_json::json!({
                "text": text.into(),
                "placeholder": placeholder.into(),
                "password": password,
            }),
        )
    }

    pub fn select(id: impl Into<String>, options: Vec<String>, value: impl Into<String>) -> Self {
        Self::new(
            "select",
            id,
            serde_json::json!({ "options": options, "value": value.into() }),
        )
    }

    pub fn form(
        id: impl Into<String>,
        title: impl Into<String>,
        description: impl Into<String>,
        submit_text: impl Into<String>,
        children: Vec<Node>,
    ) -> Self {
        Self {
            node_type: "form".to_string(),
            id: id.into(),
            props: serde_json::json!({
                "title": title.into(),
                "description": description.into(),
                "submit_text": submit_text.into(),
            }),
            children,
            events: serde_json::json!({ "submit": {} }),
            accessibility_label: String::new(),
        }
    }

    pub fn button(id: impl Into<String>, text: impl Into<String>, variant: impl Into<String>) -> Self {
        Self {
            node_type: "button".to_string(),
            id: id.into(),
            props: serde_json::json!({ "text": text.into(), "variant": variant.into() }),
            children: Vec::new(),
            events: serde_json::json!({ "activate": {} }),
            accessibility_label: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResultItem {
    pub id: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub subtitle: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub icon: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub glyph: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub keywords: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub expression: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub value: serde_json::Value,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub tag: String,
    #[serde(default)]
    pub push: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview: Option<Node>,
}

impl Default for ResultItem {
    fn default() -> Self {
        Self {
            id: String::new(),
            title: String::new(),
            subtitle: String::new(),
            icon: "application-x-executable".to_string(),
            glyph: String::new(),
            keywords: String::new(),
            expression: String::new(),
            kind: "copy".to_string(),
            value: serde_json::Value::Null,
            tag: String::new(),
            push: false,
            preview: None,
        }
    }
}

impl ResultItem {
    fn scoped_id(raw_id: &str) -> String {
        let pid = std::env::var("KITE_PLUGIN_ID").unwrap_or_else(|_| "plugin".to_string());
        if raw_id.starts_with("plugin:") {
            raw_id.to_string()
        } else {
            format!("plugin:{}:{}", pid, raw_id)
        }
    }

    pub fn copy(id: impl Into<String>, title: impl Into<String>, value: impl Into<String>) -> Self {
        let raw = id.into();
        Self {
            id: Self::scoped_id(&raw),
            title: title.into(),
            icon: "edit-copy".to_string(),
            kind: "copy".to_string(),
            value: serde_json::Value::String(value.into()),
            ..Default::default()
        }
    }

    pub fn exec(id: impl Into<String>, title: impl Into<String>, argv: Vec<String>) -> Self {
        let raw = id.into();
        Self {
            id: Self::scoped_id(&raw),
            title: title.into(),
            icon: "utilities-terminal".to_string(),
            kind: "exec".to_string(),
            value: serde_json::Value::Array(argv.into_iter().map(serde_json::Value::String).collect()),
            ..Default::default()
        }
    }

    pub fn activate(
        id: impl Into<String>,
        title: impl Into<String>,
        value: serde_json::Value,
        push: bool,
    ) -> Self {
        let raw = id.into();
        Self {
            id: Self::scoped_id(&raw),
            title: title.into(),
            icon: "application-x-executable".to_string(),
            kind: "plugin_action".to_string(),
            value: serde_json::json!({ "result_id": raw, "value": value }),
            push,
            ..Default::default()
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MenuAction {
    pub id: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub glyph: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub shortcut: String,
    pub action_type: String,
    #[serde(default)]
    pub action_value: serde_json::Value,
    #[serde(default)]
    pub push: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct View {
    #[serde(default)]
    pub results: Vec<ResultItem>,
    #[serde(default)]
    pub nodes: Vec<Node>,
    #[serde(default)]
    pub actions: Vec<MenuAction>,
    #[serde(default)]
    pub filters: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub catalog: Option<Catalog>,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub toast: Option<String>,
}

#[derive(Debug, Clone)]
pub enum EventOutcome {
    Ok,
    View(View),
    Toast { title: String, body: String, is_error: bool },
}

#[derive(Debug, Clone, Deserialize)]
pub struct Request {
    #[serde(default)]
    pub op: String,
    #[serde(default)]
    pub query: String,
    #[serde(default)]
    pub result_id: String,
    #[serde(default)]
    pub event: String,
    #[serde(default)]
    pub value: serde_json::Value,
    #[serde(default)]
    pub inputs: HashMap<String, String>,
    #[serde(default)]
    pub settings: serde_json::Value,
}

pub struct Host<'a> {
    pub plugin_id: &'a str,
    pub settings: &'a serde_json::Value,
}

pub struct Event<'a> {
    pub node_id: &'a str,
    pub name: &'a str,
    pub value: &'a serde_json::Value,
    pub inputs: &'a HashMap<String, String>,
    pub query: &'a str,
}

/// Serve a KITE API v2 plugin over stdin/stdout NDJSON.
///
/// Note: `stdout` is reserved exclusively for protocol NDJSON lines; write logs to `stderr` (`eprintln!`).
pub fn serve<S, E>(mut on_search: S, mut on_event: E)
where
    S: FnMut(&str, &Host<'_>) -> View,
    E: FnMut(&Event<'_>, &Host<'_>) -> EventOutcome,
{
    let plugin_id = std::env::var("KITE_PLUGIN_ID").unwrap_or_else(|_| "plugin".to_string());
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = stdout.lock();

    for line_res in stdin.lock().lines() {
        let Ok(line) = line_res else { break };
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let resp_val = match serde_json::from_str::<Request>(trimmed) {
            Ok(req) => {
                let host = Host {
                    plugin_id: &plugin_id,
                    settings: &req.settings,
                };
                if req.op == "event" {
                    let ev_name = if req.event.is_empty() {
                        if req.result_id == "catalog" { "filter" } else { "activate" }
                    } else {
                        req.event.as_str()
                    };
                    let ev = Event {
                        node_id: &req.result_id,
                        name: ev_name,
                        value: &req.value,
                        inputs: &req.inputs,
                        query: &req.query,
                    };
                    match on_event(&ev, &host) {
                        EventOutcome::Ok => serde_json::json!({ "type": "ok" }),
                        EventOutcome::Toast { title, body, is_error } => serde_json::json!({
                            "type": "toast",
                            "title": title,
                            "body": body,
                            "is_error": is_error,
                        }),
                        EventOutcome::View(view) => {
                            let filters = view
                                .catalog
                                .as_ref()
                                .map(|c| c.filters.clone())
                                .filter(|f| !f.is_empty())
                                .unwrap_or(view.filters);
                            serde_json::json!({
                                "type": "view",
                                "results": view.results,
                                "nodes": view.nodes,
                                "actions": view.actions,
                                "filters": filters,
                                "catalog": view.catalog,
                                "error": view.error,
                                "toast": view.toast,
                            })
                        }
                    }
                } else {
                    let view = on_search(&req.query, &host);
                    let filters = view
                        .catalog
                        .as_ref()
                        .map(|c| c.filters.clone())
                        .filter(|f| !f.is_empty())
                        .unwrap_or(view.filters);
                    serde_json::json!({
                        "status": "ok",
                        "results": view.results,
                        "nodes": view.nodes,
                        "actions": view.actions,
                        "filters": filters,
                        "catalog": view.catalog,
                        "error": view.error,
                        "toast": view.toast,
                    })
                }
            }
            Err(err) => serde_json::json!({
                "status": "error",
                "type": "toast",
                "title": "Plugin Error",
                "body": err.to_string(),
                "is_error": true,
                "error": err.to_string(),
            }),
        };
        let _ = writeln!(out, "{}", resp_val);
        let _ = out.flush();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_compile_time_serde_types() {
        let mut item = ResultItem::copy("r1", "Title", "val");
        item.preview = Some(Node::markdown("p1", "# Preview"));
        let view = View {
            catalog: Some(Catalog {
                layout: Some(Layout::ListDetail),
                selection_style: Some(SelectionStyle::Zoom),
                ..Default::default()
            }),
            results: vec![item],
            nodes: vec![Node::form(
                "f1",
                "Form",
                "Desc",
                "Save",
                vec![Node::text_input("name", "", "Name", false)],
            )],
            ..Default::default()
        };
        let json = serde_json::to_value(&view).unwrap();
        assert_eq!(json["catalog"]["layout"], "list_detail");
        assert_eq!(json["catalog"]["selection_style"], "zoom");
        assert_eq!(json["results"][0]["preview"]["type"], "markdown");
        assert_eq!(json["nodes"][0]["type"], "form");
    }
}
