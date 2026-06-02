use axum::http::header::HOST;
use axum::http::HeaderMap;
use axum::Json;
use serde_json::{json, Value};

/// Serve a machine-readable description of this API so that autonomous agents
/// can discover how to talk to it at runtime, without prior knowledge.
///
/// Published at `GET /agents.json` and `GET /.well-known/agents.json`.
///
/// The `base_url` is reconstructed from the incoming request's forwarding
/// headers, so the manifest an agent fetches always points back at the host it
/// fetched it from (including behind Railway's proxy).
pub async fn agents_json(headers: HeaderMap) -> Json<Value> {
    let base_url = derive_base_url(&headers);
    Json(build_manifest(&base_url))
}

fn derive_base_url(headers: &HeaderMap) -> String {
    let scheme = headers
        .get("x-forwarded-proto")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.split(',').next().unwrap_or(s).trim().to_string())
        .unwrap_or_else(|| "http".to_string());

    let host = headers
        .get("x-forwarded-host")
        .or_else(|| headers.get(HOST))
        .and_then(|v| v.to_str().ok())
        .unwrap_or("localhost");

    format!("{scheme}://{host}")
}

fn build_manifest(base_url: &str) -> Value {
    json!({
        "schema_version": "1.0",
        "name": "micro-blog-server",
        "description": "A tiny blog-post API. Reads are public; writes require a bearer token. \
                        Posts have an author, optional title, Markdown content, and a creation timestamp.",
        "base_url": base_url,
        "auth": {
            "type": "bearer",
            "description": "Write endpoints require an HTTP header `Authorization: Bearer <token>`. \
                            The token is provisioned out-of-band as the server's EXTERNAL_API_KEY. \
                            Read endpoints require no auth.",
            "header": "Authorization",
            "scheme": "Bearer",
            "applies_to": ["POST /posts"]
        },
        "rate_limiting": {
            "description": "Every endpoint is rate limited per client IP using a token bucket. \
                            Exceeding the limit returns HTTP 429 with an `x-ratelimit-after` header \
                            indicating seconds to wait. Back off and retry.",
            "status_code_when_exceeded": 429,
            "retry_header": "x-ratelimit-after"
        },
        "objects": {
            "Post": {
                "id": { "type": "integer", "description": "Server-assigned unique id." },
                "title": { "type": "string|null", "description": "Optional title (often Markdown)." },
                "author": { "type": "string", "description": "Required, non-empty." },
                "content": { "type": "string", "description": "Required, non-empty. Typically Markdown; stored verbatim, not rendered." },
                "created_at": { "type": "string", "description": "UTC timestamp, ISO-8601 e.g. 2026-06-02T17:58:03Z." }
            }
        },
        "errors": {
            "description": "Errors return a JSON body shaped like {\"error\": \"message\"} with an appropriate HTTP status.",
            "401": "Missing or invalid bearer token on a write.",
            "400": "Invalid request body (e.g. empty author/content, malformed JSON).",
            "404": "Post not found.",
            "429": "Rate limit exceeded.",
            "500": "Internal server error."
        },
        "endpoints": [
            {
                "name": "health",
                "method": "GET",
                "path": "/health",
                "auth_required": false,
                "description": "Liveness probe. Returns the string \"ok\".",
                "example": format!("curl {base_url}/health")
            },
            {
                "name": "list_posts",
                "method": "GET",
                "path": "/posts",
                "auth_required": false,
                "description": "List posts with pagination and sorting. Returns {posts, page, per_page, total}.",
                "query_params": {
                    "page": { "type": "integer", "default": 1, "description": "1-based page number." },
                    "per_page": { "type": "integer", "default": 20, "description": "Items per page, clamped to 1..=100." },
                    "sort": { "type": "string", "default": "created_at", "enum": ["created_at", "author", "title", "id"] },
                    "order": { "type": "string", "default": "desc", "enum": ["asc", "desc"] }
                },
                "example": format!("curl \"{base_url}/posts?page=1&per_page=20&sort=created_at&order=desc\"")
            },
            {
                "name": "get_post",
                "method": "GET",
                "path": "/posts/{id}",
                "auth_required": false,
                "description": "Fetch a single post by id. Returns the Post object, or 404 if it does not exist.",
                "path_params": {
                    "id": { "type": "integer", "description": "The post id." }
                },
                "example": format!("curl {base_url}/posts/1")
            },
            {
                "name": "create_post",
                "method": "POST",
                "path": "/posts",
                "auth_required": true,
                "description": "Create a new blog post. Returns the created Post with status 201.",
                "request_body": {
                    "content_type": "application/json",
                    "schema": {
                        "title": { "type": "string", "required": false, "description": "Optional, dropped if blank." },
                        "author": { "type": "string", "required": true, "description": "Must be non-empty." },
                        "content": { "type": "string", "required": true, "description": "Markdown, must be non-empty." },
                        "created_at": { "type": "string", "required": false, "description": "Optional ISO-8601 UTC; defaults to now if omitted." }
                    }
                },
                "example": format!(
                    "curl -X POST {base_url}/posts \\\n  \
                     -H 'Authorization: Bearer $EXTERNAL_API_KEY' \\\n  \
                     -H 'Content-Type: application/json' \\\n  \
                     -d '{{\"title\":\"Hello\",\"author\":\"andy\",\"content\":\"# Hi\\n\\nMarkdown here.\"}}'"
                )
            }
        ]
    })
}
