# Stage 1: Build Rust binary
FROM rust:1-bookworm AS builder
WORKDIR /app

# Cache dependencies first
COPY Cargo.toml Cargo.lock ./
RUN mkdir src && echo "fn main() {}" > src/main.rs && cargo build --release && rm -rf src

# Build real application
COPY src ./src
RUN touch src/main.rs && cargo build --release

# Stage 2: Minimal runtime image
FROM debian:bookworm-slim
WORKDIR /app

RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && mkdir -p /data

COPY --from=builder /app/target/release/diem-danh /app/diem-danh
COPY web ./web

ENV HOST=0.0.0.0
ENV PORT=3000
ENV DATABASE_PATH=/data/diem_danh.db

EXPOSE 3000
CMD ["/app/diem-danh"]
