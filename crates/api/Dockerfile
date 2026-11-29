# reka-api image. Build from the repository root:
#   docker build -f crates/api/Dockerfile -t reka-api .
# The workspace needs every member's manifest and sources to resolve, so the
# whole crates/ folder is copied, but only reka-api is compiled.
FROM rust:1.99.1-bookworm AS build
WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY crates crates
RUN cargo build --release --locked -p reka-api

FROM debian:bookworm-slim AS runtime
RUN apt-get update && apt-get install --yes --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && groupadd --gid 10001 reka && useradd --uid 10001 --gid reka --no-create-home reka
COPY --from=build /app/target/release/reka-api /usr/local/bin/reka-api
USER reka
ENV BIND_ADDR=0.0.0.0:50100
EXPOSE 50100
HEALTHCHECK --interval=15s --timeout=5s --start-period=10s --retries=3 CMD ["reka-api", "healthcheck"]
CMD ["reka-api"]
