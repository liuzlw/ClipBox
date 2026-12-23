use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ItemPreview {
    pub id: i64,
    pub kind: String,
    pub preview: String,
    pub thumb_path: Option<String>,
    pub source_app: Option<String>,
    pub source_title: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub size_bytes: Option<i64>,
    pub pinned: bool,
    pub topped: bool,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ItemDetail {
    #[serde(flatten)]
    pub base: ItemPreview,
    pub content: Option<String>,
    pub image_path: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ItemRich {
    pub html: Option<Vec<u8>>,
    pub rtf: Option<Vec<u8>>,
}

#[derive(Debug, Clone)]
pub struct NewItem {
    pub kind: String,
    pub content: Option<String>,
    pub image_path: Option<String>,
    pub thumb_path: Option<String>,
    pub hash: String,
    pub source_app: Option<String>,
    pub source_title: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub size_bytes: Option<i64>,
    pub html: Option<Vec<u8>>,
    pub rtf: Option<Vec<u8>>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ListFilter {
    pub query: Option<String>,
    pub kind: Option<String>,
    pub source: Option<String>,
    pub pinned_only: bool,
    pub exclude_pinned: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemPage {
    pub items: Vec<ItemPreview>,
    pub total: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceCount {
    pub source: String,
    pub count: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    pub total: i64,
    pub text_count: i64,
    pub image_count: i64,
    pub pinned_count: i64,
    pub disk_bytes: u64,
}

#[derive(Debug, Clone)]
pub struct DeletedFiles {
    pub image_path: Option<String>,
    pub thumb_path: Option<String>,
}
