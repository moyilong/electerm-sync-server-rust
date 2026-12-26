# syntax=docker/dockerfile:1
FROM rust:1-bookworm AS builder
ARG TARGETARCH
ENV RUSTUP_DIST_SERVER=https://mirrors.ustc.edu.cn/rust-static \
    RUSTUP_UPDATE_ROOT=https://mirrors.ustc.edu.cn/rust-static/rustup
WORKDIR /app
RUN apt-get update && apt-get install -y --no-install-recommends cmake \
    && rm -rf /var/lib/apt/lists/*
COPY Cargo.toml Cargo.lock ./
COPY .cargo/config.toml ./.cargo/config.toml
COPY src ./src
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,id=electerm-target-${TARGETARCH},target=/app/target \
    cargo build --locked --release \
    && cp target/release/electerm-sync-rust-server /usr/local/bin/electerm-sync-rust-server

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && groupadd --gid 10001 electerm \
    && useradd --uid 10001 --gid electerm --create-home electerm
COPY --from=builder /usr/local/bin/electerm-sync-rust-server /usr/local/bin/electerm-sync-rust-server
USER 10001:10001
WORKDIR /home/electerm
ENV HOST=0.0.0.0 PORT=7837
EXPOSE 7837
ENTRYPOINT ["/usr/local/bin/electerm-sync-rust-server"]
