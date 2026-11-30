# reka-admin image: the admin console pages plus the server that serves them
# and forwards /api/admin/v1 to reka-api. Build from the repository root:
#   docker build -f crates/admin/Dockerfile -t reka-admin .
FROM node:22-bookworm-slim AS pages
WORKDIR /src/crates/admin/frontend
COPY crates/admin/frontend/package.json crates/admin/frontend/package-lock.json ./
RUN npm ci --no-audit --no-fund
COPY design /src/design
COPY crates/admin/frontend/ ./
RUN node build.mjs

FROM rust:1.99.1-bookworm AS build
WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY crates crates
RUN cargo build --release --locked -p reka-admin

FROM debian:bookworm-slim AS runtime
RUN apt-get update && apt-get install --yes --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && groupadd --gid 10001 reka && useradd --uid 10001 --gid reka --no-create-home reka
COPY --from=build /app/target/release/reka-admin /usr/local/bin/reka-admin
COPY --from=pages /src/crates/admin/frontend/dist /app/dist
USER reka
ENV BIND_ADDR=0.0.0.0:50105 STATIC_DIR=/app/dist
EXPOSE 50105
HEALTHCHECK --interval=15s --timeout=5s --start-period=10s --retries=3 CMD ["reka-admin", "healthcheck"]
CMD ["reka-admin"]
