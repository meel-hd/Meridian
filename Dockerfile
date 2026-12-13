# syntax=docker/dockerfile:1.7
ARG RUST_VERSION=1.99
ARG NODE_VERSION=24-bookworm-slim
FROM node:${NODE_VERSION} AS frontend
WORKDIR /build
COPY package.json package-lock.json ./
RUN --mount=type=cache,target=/root/.npm npm ci --no-audit --no-fund
COPY . .
ARG BUILD_INERTIA_SSR=true
RUN mkdir -p bootstrap/ssr && \
    if [ "$BUILD_INERTIA_SSR" = true ]; then npm run build:ssr; \
    else npm run build; fi && \
    test -f public/build/manifest.json && \
    find bootstrap/ssr -type f -name "*.map" -delete

FROM rust:${RUST_VERSION}-bookworm AS backend
WORKDIR /build
ARG CARGO_BUILD_JOBS=1
ARG APP_BINARY=model-index
COPY . .
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    --mount=type=cache,target=/build/target \
    cargo build --release --locked --jobs "$CARGO_BUILD_JOBS" --bin "$APP_BINARY" && \
    install -D -m 0755 "target/release/$APP_BINARY" /out/model-index && \
    strip --strip-unneeded /out/model-index

FROM debian:bookworm-slim AS base
RUN apt-get update && \
    apt-get install --no-install-recommends -y ca-certificates curl libssl3 libstdc++6 tini && \
    rm -rf /var/lib/apt/lists/* && \
    groupadd -g 10001 model-index && useradd -u 10001 -g 10001 -r -s /usr/sbin/nologin model-index && \
    install -d -o 10001 -g 10001 -m 0750 /app /app/storage
WORKDIR /app
COPY --from=backend /out/model-index /usr/local/bin/model-index
COPY --from=frontend --chown=10001:10001 /build/public ./public
COPY --from=frontend --chown=10001:10001 /build/resources/views ./resources/views
ENV APP_ENV=production APP_DEBUG=false APP_BASE_PATH=/app SERVER_HOST=0.0.0.0 SERVER_PORT=8000
EXPOSE 8000
USER 10001:10001
ENTRYPOINT ["/usr/bin/tini", "--", "model-index"]

# Rust-only migration and index worker. Inertia's Node runtime is web-only.
FROM base AS backend-runtime
COPY --chmod=0755 deploy/backend-entrypoint.sh /usr/local/bin/backend-entrypoint
ENTRYPOINT ["/usr/bin/tini", "--", "/usr/local/bin/backend-entrypoint"]

FROM base AS web-runtime
USER root
COPY --from=frontend /usr/local/bin/node /usr/local/bin/node
COPY --from=frontend --chown=10001:10001 /build/bootstrap/ssr ./bootstrap/ssr
COPY --from=frontend --chown=10001:10001 /build/package.json ./package.json
COPY --chmod=0755 deploy/web-entrypoint.sh /usr/local/bin/web-entrypoint
COPY --chmod=0755 deploy/app-health.sh /usr/local/bin/app-health
USER 10001:10001
ENTRYPOINT ["/usr/bin/tini", "--", "/usr/local/bin/web-entrypoint"]
