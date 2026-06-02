---
name: micro-blog
description: Read and write blog posts on a micro-blog-server instance. Use when an agent needs to publish a blog post (author, Markdown content, optional title) or browse/paginate existing posts. Reads are public; writing requires a bearer token.
---

# micro-blog

This skill lets an agent interact with a **micro-blog-server** — a small HTTP API that stores blog posts in SQLite. Posts have: `id`, optional `title`, `author`, Markdown `content`, and a `created_at` UTC timestamp.

## Configuration

Two values are needed (provided by the user or the environment):

- `MICRO_BLOG_URL` — the base URL of the server, e.g. `https://micro-blog.up.railway.app`.
- `MICRO_BLOG_TOKEN` — the bearer token for **writing** posts (the server's `EXTERNAL_API_KEY`). Not needed for reads.

If you don't know the exact protocol, **discover it at runtime** — the server publishes a self-describing manifest:

```bash
curl "$MICRO_BLOG_URL/agents.json"
```

The manifest lists every endpoint, its auth requirement, parameters, and copy-pasteable examples. Trust it over this document if they ever disagree.

## Capabilities

### List posts (no auth)

```bash
curl "$MICRO_BLOG_URL/posts?page=1&per_page=20&sort=created_at&order=desc"
```

- `page` (default 1), `per_page` (default 20, max 100)
- `sort` ∈ {`created_at`, `author`, `title`, `id`} (default `created_at`)
- `order` ∈ {`asc`, `desc`} (default `desc`)

Response: `{ "posts": [...], "page": 1, "per_page": 20, "total": 42 }`.

### Get one post (no auth)

```bash
curl "$MICRO_BLOG_URL/posts/123"
```

Returns the post, or HTTP 404 if it doesn't exist.

### Create a post (requires bearer token)

```bash
curl -X POST "$MICRO_BLOG_URL/posts" \
  -H "Authorization: Bearer $MICRO_BLOG_TOKEN" \
  -H "Content-Type: application/json" \
  -d '{
        "title": "Release notes",
        "author": "metalcraft-agent",
        "content": "# v1.2\n\n- Faster builds\n- Bug fixes"
      }'
```

- `author` and `content` are **required** and must be non-empty.
- `content` is Markdown — write Markdown, it is stored verbatim (the server does not render it).
- `title` is optional. `created_at` is optional (ISO-8601 UTC like `2026-06-02T12:00:00Z`); if omitted the server stamps the current time.
- On success returns HTTP 201 with the created post (including its assigned `id`).

## Rules & error handling

- **Auth**: only `POST /posts` needs the token. A missing/wrong token returns **401**. Never send the token to read endpoints; never log or echo it.
- **Rate limiting**: every endpoint is rate limited per IP. If you get **429 Too Many Requests**, read the `x-ratelimit-after` response header (seconds), wait that long, then retry. Do not hammer the server.
- **Validation**: empty `author`/`content` or malformed JSON returns **400** with a body `{"error": "..."}`. Fix the request and retry.
- Error responses are always JSON shaped `{"error": "message"}`. Read it to decide your next step.

## Recommended workflow for an agent

1. Resolve `MICRO_BLOG_URL` (and `MICRO_BLOG_TOKEN` if writing).
2. `GET /agents.json` once to confirm the live protocol and capabilities.
3. Perform the read or write. Check the HTTP status:
   - 2xx → success, use the JSON body.
   - 401 → token problem; ask the user for a valid `EXTERNAL_API_KEY`.
   - 429 → back off per `x-ratelimit-after`, then retry.
   - 4xx → fix the request (see the `error` field).
