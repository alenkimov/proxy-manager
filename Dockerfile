# Stage 1: Build embedded React/Vite Web UI
FROM node:22-alpine AS ui-builder
WORKDIR /src/ui
COPY ui/package.json ui/package-lock.json* ./
RUN npm ci --ignore-scripts || npm install
COPY ui/ ./
RUN npm run build

# Stage 2: Build single headless Rust binary (Linux, zero GUI/X11 deps)
FROM rust:1.86-slim-bookworm AS rust-builder
WORKDIR /src
RUN apt-get update && apt-get install -y --no-install-recommends pkg-config && rm -rf /var/lib/apt/lists/*
COPY Cargo.toml Cargo.lock* ./
COPY crates ./crates
COPY --from=ui-builder /src/ui/dist ./ui/dist
RUN cargo build --release --bin proxy-manager

# Stage 3: Minimal runtime image
FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates curl && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY --from=rust-builder /src/target/release/proxy-manager /usr/local/bin/proxy-manager
VOLUME ["/data"]
ENV PM_BIND_PROXY=0.0.0.0:1080
ENV PM_BIND_UI=0.0.0.0:8090
ENV PM_DATA_DIR=/data
ENV PM_HEADLESS=true
EXPOSE 1080 8090
HEALTHCHECK --interval=15s --timeout=3s --start-period=5s --retries=3 \
  CMD curl -fsS http://127.0.0.1:8090/healthz || exit 1
ENTRYPOINT ["/usr/local/bin/proxy-manager"]
