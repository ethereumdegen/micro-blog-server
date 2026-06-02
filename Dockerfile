# ---- Build stage ----
FROM rust:1.95-slim-bookworm AS builder
WORKDIR /app

# Cache dependency builds: copy manifests first and build a stub.
COPY Cargo.toml Cargo.lock* ./
RUN mkdir src && echo "fn main() {}" > src/main.rs \
    && cargo build --release \
    && rm -rf src

# Now build the real source.
COPY src ./src
# Touch so cargo notices the changed mtime and rebuilds main.
RUN touch src/main.rs && cargo build --release

# ---- Runtime stage ----
FROM debian:bookworm-slim AS runtime
WORKDIR /app

# sqlite is bundled into the binary (libsqlite3-sys), so we only need
# ca-certificates and a place for the database volume.
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && mkdir -p /app/data

COPY --from=builder /app/target/release/micro-blog-server /usr/local/bin/micro-blog-server

ENV DATABASE_URL=sqlite:///app/data/blog.db
ENV PORT=8080
EXPOSE 8080

CMD ["micro-blog-server"]
