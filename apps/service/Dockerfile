# syntax=docker/dockerfile:1

# Build from the repository root so the full Cargo workspace is in context:
#   docker build -f apps/service/Dockerfile .

FROM rust:1.100-slim-bookworm AS builder

RUN apt-get update && \
    apt-get install -y --no-install-recommends pkg-config libssl-dev ca-certificates && \
    rm -rf /var/lib/apt/lists/*

WORKDIR /usr/src/app

COPY Cargo.toml Cargo.lock* rust-toolchain.toml ./
COPY crates/api-contracts/Cargo.toml crates/api-contracts/Cargo.toml
COPY apps/service/Cargo.toml apps/service/Cargo.toml
COPY apps/service/build.rs apps/service/build.rs

COPY crates/ crates/
COPY apps/service/ apps/service/

RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/src/app/target \
    cargo build --release --bin service && \
    cp /usr/src/app/target/release/service /usr/local/bin/service

FROM debian:bookworm-slim AS release

RUN apt-get update && \
    apt-get install -y --no-install-recommends ca-certificates curl && \
    rm -rf /var/lib/apt/lists/* && \
    useradd --create-home --shell /usr/sbin/nologin appuser

WORKDIR /home/appuser/app

COPY --from=builder /usr/local/bin/service /usr/local/bin/service
RUN mkdir -p storage/app storage/logs && chown -R appuser:appuser /home/appuser/app

ENV APP_ENV=production
ENV APP_DEBUG=false
ENV SERVER_HOST=0.0.0.0
ENV SERVER_PORT=3000
ENV LOG_FORMAT=json

USER appuser

EXPOSE 3000

HEALTHCHECK --interval=30s --timeout=3s --start-period=10s --retries=3 \
    CMD curl -fsS "http://127.0.0.1:${SERVER_PORT:-3000}/live" || exit 1

ARG GIT_COMMIT_SHA=""
ARG APP_VERSION=""
ENV GIT_COMMIT_SHA=${GIT_COMMIT_SHA}
ENV APP_VERSION=${APP_VERSION}
LABEL org.opencontainers.image.revision=${GIT_COMMIT_SHA} \
      org.opencontainers.image.version=${APP_VERSION}

CMD ["service"]
