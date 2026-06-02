use std::str::FromStr;
use std::time::Duration;

use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePool, SqlitePoolOptions};

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS posts (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    title      TEXT,
    author     TEXT NOT NULL,
    content    TEXT NOT NULL,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);
CREATE INDEX IF NOT EXISTS idx_posts_created_at ON posts (created_at);
CREATE INDEX IF NOT EXISTS idx_posts_author     ON posts (author);
"#;

/// Open (creating if necessary) the SQLite database, configure it for
/// concurrent web workloads, and ensure the schema exists.
pub async fn init_pool(database_url: &str) -> anyhow::Result<SqlitePool> {
    ensure_parent_dir(database_url)?;

    let connect_opts = SqliteConnectOptions::from_str(database_url)?
        .create_if_missing(true)
        // WAL lets readers and the writer proceed concurrently.
        .journal_mode(SqliteJournalMode::Wal)
        .busy_timeout(Duration::from_secs(5))
        .foreign_keys(true);

    let pool = SqlitePoolOptions::new()
        .max_connections(5)
        .connect_with(connect_opts)
        .await?;

    // Run schema migration on startup (idempotent).
    sqlx::query(SCHEMA).execute(&pool).await?;

    Ok(pool)
}

/// If the database URL points at a file in a subdirectory (e.g. a Railway
/// volume mount like `sqlite://data/blog.db`), make sure that directory exists
/// before SQLite tries to create the file.
fn ensure_parent_dir(database_url: &str) -> anyhow::Result<()> {
    let path = database_url
        .trim_start_matches("sqlite://")
        .trim_start_matches("sqlite:");

    // In-memory and anonymous databases have no parent dir.
    if path.is_empty() || path == ":memory:" || path.starts_with(":memory:") {
        return Ok(());
    }

    if let Some(parent) = std::path::Path::new(path).parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    Ok(())
}
