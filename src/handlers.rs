use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::Json;
use chrono::Utc;

use crate::auth::RequireApiKey;
use crate::error::AppError;
use crate::models::{CreatePost, ListParams, ListResponse, Post};
use crate::AppState;

/// Liveness probe. Used by Railway / load balancers; no auth, but still
/// subject to the global rate limiter.
pub async fn health() -> &'static str {
    "ok"
}

/// POST /posts — create a blog post. Requires a valid bearer token.
pub async fn create_post(
    _auth: RequireApiKey,
    State(state): State<AppState>,
    Json(body): Json<CreatePost>,
) -> Result<(StatusCode, Json<Post>), AppError> {
    let author = body.author.trim();
    if author.is_empty() {
        return Err(AppError::BadRequest("author must not be empty".into()));
    }
    if body.content.trim().is_empty() {
        return Err(AppError::BadRequest("content must not be empty".into()));
    }

    // Honour a client-supplied timestamp if present, otherwise stamp "now" (UTC).
    let created_at = body
        .created_at
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string());

    let post = sqlx::query_as::<_, Post>(
        r#"
        INSERT INTO posts (title, author, content, created_at)
        VALUES (?, ?, ?, ?)
        RETURNING id, title, author, content, created_at
        "#,
    )
    .bind(body.title.map(|t| t.trim().to_string()).filter(|t| !t.is_empty()))
    .bind(author)
    .bind(body.content)
    .bind(created_at)
    .fetch_one(&state.pool)
    .await?;

    Ok((StatusCode::CREATED, Json(post)))
}

/// GET /posts — list blog posts. No auth. Supports pagination and sorting.
///
/// Query params: `page` (1-based), `per_page` (1..=100), `sort`
/// (created_at|author|title|id), `order` (asc|desc).
pub async fn list_posts(
    State(state): State<AppState>,
    Query(params): Query<ListParams>,
) -> Result<Json<ListResponse>, AppError> {
    let per_page = params.per_page.unwrap_or(20).clamp(1, 100);
    let page = params.page.unwrap_or(1).max(1);
    let offset = (page - 1) * per_page;

    // Column and direction are interpolated, so they MUST come from a fixed
    // allow-list — never from raw user input — to avoid SQL injection.
    let sort_column = match params.sort.as_deref() {
        Some("author") => "author",
        Some("title") => "title",
        Some("id") => "id",
        _ => "created_at",
    };
    let order = match params.order.as_deref().map(str::to_ascii_lowercase).as_deref() {
        Some("asc") => "ASC",
        _ => "DESC",
    };

    let query = format!(
        "SELECT id, title, author, content, created_at \
         FROM posts ORDER BY {sort_column} {order} LIMIT ? OFFSET ?"
    );

    let posts = sqlx::query_as::<_, Post>(&query)
        .bind(per_page)
        .bind(offset)
        .fetch_all(&state.pool)
        .await?;

    let total: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM posts")
        .fetch_one(&state.pool)
        .await?;

    Ok(Json(ListResponse {
        posts,
        page,
        per_page,
        total,
    }))
}

/// GET /posts/:id — fetch a single post. No auth.
pub async fn get_post(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<Post>, AppError> {
    let post = sqlx::query_as::<_, Post>(
        "SELECT id, title, author, content, created_at FROM posts WHERE id = ?",
    )
    .bind(id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or(AppError::NotFound)?;

    Ok(Json(post))
}
