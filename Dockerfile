# syntax=docker/dockerfile:1
FROM debian:bookworm-slim
ARG TARGETARCH
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/* \
    && groupadd --gid 10001 electerm \
    && useradd --uid 10001 --gid electerm --create-home electerm
COPY --chmod=755 dist/${TARGETARCH}/electerm-sync-rust-server /usr/local/bin/electerm-sync-rust-server
USER 10001:10001
WORKDIR /home/electerm
ENV HOST=0.0.0.0 PORT=7837
EXPOSE 7837
HEALTHCHECK --interval=30s --timeout=5s --start-period=30s --retries=3 \
    CMD curl --fail --silent --show-error --output /dev/null "http://127.0.0.1:${PORT}/test" || exit 1
ENTRYPOINT ["/usr/local/bin/electerm-sync-rust-server"]
