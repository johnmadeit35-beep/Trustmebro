# syntax=docker/dockerfile:1
FROM node:24-slim AS web
WORKDIR /src/web
COPY web/package.json web/package-lock.json ./
RUN npm ci --no-fund --no-audit
COPY web/ ./
RUN npm run build

FROM rust:1-slim-trixie AS build
WORKDIR /src
RUN apt-get update && apt-get install -y --no-install-recommends build-essential cmake && rm -rf /var/lib/apt/lists/*
COPY Cargo.toml Cargo.lock ./
COPY crates crates
COPY prompts prompts
COPY assets assets
COPY --from=web /src/web/dist web/dist
# Hosting services stop builds after 10 to 20 minutes. These two halve the time for a slightly larger program.
ENV CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
RUN cargo build --release --locked -p trustmebro && cp target/release/TrustMeBro /TrustMeBro

FROM debian:trixie-slim
ARG TARGETARCH
RUN apt-get update \
 && apt-get install -y --no-install-recommends ffmpeg ca-certificates curl tini \
 && rm -rf /var/lib/apt/lists/* \
 && cd /tmp \
 && f=$([ "$TARGETARCH" = arm64 ] && echo yt-dlp_linux_aarch64 || echo yt-dlp_linux) \
 && curl -fsSLO "https://github.com/yt-dlp/yt-dlp/releases/latest/download/$f" \
 && curl -fsSL https://github.com/yt-dlp/yt-dlp/releases/latest/download/SHA2-256SUMS | grep " $f\$" | sha256sum -c - \
 && install -m 755 "$f" /usr/local/bin/yt-dlp && rm "$f" \
 && useradd --system --user-group --uid 10001 --home-dir /data --create-home trustmebro
COPY --from=build /TrustMeBro /usr/local/bin/TrustMeBro
USER trustmebro
ENV TMB_HOME=/data TMB_DATA=/data TMB_HOST=0.0.0.0 TMB_PORT=3000
EXPOSE 3000
HEALTHCHECK --interval=30s --timeout=5s --start-period=20s CMD curl -fsS http://127.0.0.1:3000/health || exit 1
# Some hosting services mount the data folder as root and start the container as root because of that.
# Then the folder is handed over first and the bot still runs without root rights.
ENTRYPOINT ["tini", "--", "sh", "-c", "[ $(id -u) = 0 ] || exec TrustMeBro \"$@\"; chown -R trustmebro:trustmebro /data && exec setpriv --reuid=trustmebro --regid=trustmebro --clear-groups TrustMeBro \"$@\"", "sh"]
CMD ["run"]
