use serde::{Deserialize, Serialize};
use sqlx::FromRow;

/// A blog post as stored and returned by the API.
/// `content` (and usually `title`) are Markdown — the server stores them
/// verbatim and does not render them.
#[derive(Debug, Serialize, FromRow)]
pub struct Post {
    pub id: i64,
    pub title: Option<String>,
    pub author: String,
    pub content: String,
    /// RFC 3339 / ISO 8601 timestamp string (UTC).
    pub created_at: String,
}

/// Request body for creating a blog post (POST /posts).
#[derive(Debug, Deserialize)]
pub struct CreatePost {
    pub title: Option<String>,
    pub author: String,
    pub content: String,
    /// Optional client-supplied creation time. If omitted, the server stamps "now".
    pub created_at: Option<String>,
}

/// Query parameters for listing posts (GET /posts).
#[derive(Debug, Deserialize)]
pub struct ListParams {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    /// One of: created_at | author | title | id. Defaults to created_at.
    pub sort: Option<String>,
    /// asc | desc. Defaults to desc.
    pub order: Option<String>,
}

/// Paginated list response.
#[derive(Debug, Serialize)]
pub struct ListResponse {
    pub posts: Vec<Post>,
    pub page: u32,
    pub per_page: u32,
    pub total: i64,
}
