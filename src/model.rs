use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResultItem {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub subtitle: String,
    #[serde(default)]
    pub icon: String,
    #[serde(default)]
    pub glyph: String,
    #[serde(default)]
    pub keywords: String,
    #[serde(default)]
    pub expression: String,
    #[serde(default)]
    pub type_label: String,
    #[serde(default)]
    pub action_type: String,
    #[serde(default)]
    pub action_value: String,
    #[serde(default)]
    pub is_favorite: bool,
    #[serde(default)]
    pub is_header: bool,
    #[serde(default)]
    pub push: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview: Option<serde_json::Value>,
}

impl ResultItem {
    pub fn new_header(title: &str) -> Self {
        Self {
            id: format!("header:{}", title.to_lowercase()),
            title: title.to_string(),
            subtitle: String::new(),
            icon: String::new(),
            glyph: String::new(),
            keywords: String::new(),
            expression: String::new(),
            type_label: String::new(),
            action_type: "header".to_string(),
            action_value: String::new(),
            is_favorite: false,
            is_header: true,
            push: false,
            preview: None,
        }
    }
}
