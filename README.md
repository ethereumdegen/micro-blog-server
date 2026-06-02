# micro-blog-server

A tiny, self-contained blog-post API built with [Axum](https://github.com/tokio-rs/axum) and SQLite. No frontend. Designed to be deployed on [Railway](https://railway.com) via Docker.

## Features

- **SQLite** storage (WAL mode), schema auto-created on startup — no separate migration step.
- **Bearer auth** on writes: `POST /posts` requires `Authorization: Bearer $EXTERNAL_API_KEY`. Token comparison is constant-time.
- **Public reads**: `GET /posts` and `GET /posts/:id` need no auth.
- **Rate limiting** on every route (token bucket, per client IP via `X-Forwarded-For`).
- **Pagination + sorting** on the list endpoint.
- Markdown-friendly: `title` and `content` are stored verbatim (the server never renders them).
- Graceful shutdown on SIGTERM/SIGINT.

## Endpoints

| Method | Path         | Auth        | Notes                                   |
|--------|--------------|-------------|-----------------------------------------|
| GET    | `/health`    | none        | Liveness probe, returns `ok`.           |
| GET    | `/agents.json` | none      | Self-describing manifest for agents.    |
| GET    | `/.well-known/agents.json` | none | Alias of `/agents.json`.          |
| GET    | `/posts`     | none        | List posts. Paginated + sortable.       |
| GET    | `/posts/:id` | none        | Fetch one post (404 if missing).        |
| POST   | `/posts`     | **bearer**  | Create a post.                          |

All routes are rate limited.

## Agent integration

The server is **self-describing** so autonomous agents can use it without prior knowledge:

```bash
curl https://your-app.up.railway.app/agents.json
```

This returns a machine-readable manifest (`base_url`, auth scheme, rate-limit behaviour, every endpoint with params + examples). The `base_url` is reconstructed from the request, so it always points back at the host that served it.

A ready-to-load **agent skill** lives in [`agent-skill/SKILL.md`](agent-skill/SKILL.md). Drop that directory into an agent's skills folder (e.g. for `metalcraft-agent`) and the agent learns to read/write posts, authenticate, and back off on rate limits. It only needs `MICRO_BLOG_URL` (and `MICRO_BLOG_TOKEN` for writes).

### `POST /posts`

```bash
curl -X POST https://your-app.up.railway.app/posts \
  -H "Authorization: Bearer $EXTERNAL_API_KEY" \
  -H "Content-Type: application/json" \
  -d '{
        "title": "My first post",
        "author": "andy",
        "content": "# Hello\n\nThis is **markdown**.",
        "created_at": "2026-06-02T12:00:00Z"
      }'
```

- `author` and `content` are required and must be non-empty.
- `title` and `created_at` are optional. If `created_at` is omitted, the server stamps the current UTC time.
- Returns `201 Created` with the stored post (including its assigned `id`).

### `GET /posts`

Query parameters:

| Param      | Default      | Notes                                            |
|------------|--------------|--------------------------------------------------|
| `page`     | `1`          | 1-based page number.                             |
| `per_page` | `20`         | Clamped to `1..=100`.                            |
| `sort`     | `created_at` | One of `created_at`, `author`, `title`, `id`.   |
| `order`    | `desc`       | `asc` or `desc`.                                 |

```bash
curl "https://your-app.up.railway.app/posts?page=1&per_page=10&sort=created_at&order=desc"
```

Response:

```json
{
  "posts": [ { "id": 2, "title": null, "author": "bob", "content": "...", "created_at": "2026-06-02T17:58:03Z" } ],
  "page": 1,
  "per_page": 10,
  "total": 42
}
```

## Configuration (environment variables)

| Variable                | Required | Default               | Purpose                                       |
|-------------------------|----------|-----------------------|-----------------------------------------------|
| `EXTERNAL_API_KEY`      | **yes**  | —                     | Bearer token required to create posts.        |
| `DATABASE_URL`          | no       | `sqlite://data/blog.db` | SQLite location. Use a volume path on Railway. |
| `PORT`                  | no       | `8080`                | Bind port (Railway sets this automatically).  |
| `RATE_LIMIT_PER_SECOND` | no       | `2`                   | Steady token refill rate per IP.              |
| `RATE_LIMIT_BURST`      | no       | `10`                  | Max requests allowed in a burst.              |
| `RUST_LOG`              | no       | `info`                | Tracing filter.                               |

The server refuses to start if `EXTERNAL_API_KEY` is unset or empty.

## Run locally

```bash
cp .env.example .env        # then edit EXTERNAL_API_KEY
set -a; source .env; set +a
cargo run
```

Or with Docker:

```bash
docker build -t micro-blog-server .
docker run --rm -p 8080:8080 \
  -e EXTERNAL_API_KEY=local-dev-secret \
  -v "$PWD/data:/app/data" \
  micro-blog-server
```

## Deploy to Railway

### Steps

1. Create a Railway project from this GitHub repo (or run `railway up`). Railway auto-detects the `Dockerfile` (also pinned in `railway.toml`).
2. **Add a Volume** to the service mounted at **`/app/data`** — without it the SQLite file is wiped on every redeploy (the container filesystem is ephemeral).
3. Set the service variables (see table below).
4. Deploy. Railway provides `PORT`, routes the public domain to it, and uses the `/health` healthcheck preconfigured in `railway.toml`.

### Environment variables

**Required:**

| Variable | Example | Notes |
|----------|---------|-------|
| `EXTERNAL_API_KEY` | output of `openssl rand -hex 32` | Bearer token for `POST /posts`. **The app refuses to start without it.** |

**Recommended (so data survives redeploys):**

| Variable | Value | Notes |
|----------|-------|-------|
| `DATABASE_URL` | `sqlite:///app/data/blog.db` | Must point at the mounted volume. Already the Docker default, so set it only if your volume path differs. |

**Optional (sensible defaults):**

| Variable | Default | Notes |
|----------|---------|-------|
| `PORT` | `8080` | **Railway sets this automatically — do not set it yourself.** |
| `RATE_LIMIT_PER_SECOND` | `2` | Steady token refill rate per client IP. |
| `RATE_LIMIT_BURST` | `10` | Max requests in a burst before `429`. |
| `RUST_LOG` | `info` | Log verbosity. |

> **TL;DR:** in practice you only need to set **`EXTERNAL_API_KEY`** and attach a **volume at `/app/data`**. Everything else has working defaults.

## Notes

- Rate limiting uses the real client IP from `X-Forwarded-For` (set by Railway's edge), falling back to the peer IP.
- The list endpoint's `sort`/`order` are validated against a fixed allow-list before being interpolated into SQL; all values are otherwise bound as parameters, so there is no SQL injection surface.
