# Lucioles image: front (Vite), then Rust, then a small final image without shell.
# Base images pinned by digest, published at least 14 days before being picked.

# 1. Front: node 24.23.0 (alpine 3.24), published 2026-12-01.
FROM node:24.23.0-alpine3.24@sha256:da569d43a16b0fb87cfd57abdbf55e8bf7175a19683ebca4328bbddb68061a4c AS front
WORKDIR /web
COPY web/package.json web/package-lock.json ./
RUN npm ci --no-fund --no-audit
COPY web/ ./
RUN npm run build

# 2. Rust: same toolchain as development (1.99.1), image built 2026-11-05.
FROM rust:1.99.1-slim-trixie@sha256:f6c4a35d21dbb3c89d7a8d056c193e94fc09037f2b58dd858b09c39a47dd02d7 AS build
WORKDIR /src
# Dependencies first, so they stay cached while only the code changes.
COPY Cargo.toml Cargo.lock ./
RUN mkdir src && echo 'fn main() {}' > src/main.rs \
    && cargo build --release --locked \
    && rm -rf src target/release/deps/lucioles-* target/release/lucioles
COPY src ./src
COPY migrations ./migrations
RUN cargo build --release --locked

# 3. Final: distroless (glibc, CA certificates, no shell, no package manager), non-root user 65532.
#    Published 2026-11-08.
FROM gcr.io/distroless/cc-debian13:nonroot@sha256:cc66d222f0a7ec996b78a99fe76a969bc80b539a5016ad866c14d1949bc6d0ab
COPY --from=build /src/target/release/lucioles /usr/local/bin/lucioles
COPY --from=front /web/dist /app/web
USER nonroot
WORKDIR /app
ENV BIND_ADDR=0.0.0.0:8080 \
    STATIC_DIR=/app/web \
    RUST_LOG=lucioles=info,tower_http=info
EXPOSE 8080
HEALTHCHECK --interval=30s --timeout=5s --start-period=30s --retries=3 \
    CMD ["/usr/local/bin/lucioles", "healthcheck"]
ENTRYPOINT ["/usr/local/bin/lucioles"]
CMD ["serve"]
