# The program, with the web app and ffmpeg inside, and a small image around it. The same file is in both, so
# `docker build --target program` is also how the plain Linux program is made.
FROM node:22-slim AS web
WORKDIR /src/server/web
COPY server/web/package.json server/web/package-lock.json ./
RUN npm ci --no-audit --no-fund
COPY server/web ./
RUN npm run build

# The oldest system that is still looked after: what is built here runs on every newer one.
FROM ubuntu:22.04 AS program
RUN apt-get update -q && DEBIAN_FRONTEND=noninteractive apt-get install -qy --no-install-recommends \
    build-essential ca-certificates curl git meson nasm ninja-build pkg-config xz-utils
COPY scripts/ffmpeg.sh /ffmpeg.sh
RUN /ffmpeg.sh /ffmpeg
RUN curl -sSf https://sh.rustup.rs | sh -s -- -qy --profile minimal --default-toolchain none
ENV PATH=/root/.cargo/bin:$PATH ALCOVA_FFMPEG=/ffmpeg
WORKDIR /src
COPY rust-toolchain.toml ./
RUN rustup toolchain install
COPY . .
COPY --from=web /src/server/web/dist server/web/dist
RUN cargo build --release --locked -p alcova && strip -o /alcova target/release/alcova

FROM debian:13-slim
RUN install -d -o 1000 -g 1000 -m 700 /data
COPY --from=program /alcova /usr/local/bin/alcova
COPY LICENSE THIRD-PARTY.md /usr/share/doc/alcova/
USER 1000:1000
ENV ALCOVA_DATA=/data
VOLUME /data
EXPOSE 8600
ENTRYPOINT ["alcova"]
CMD ["serve", "--listen", "0.0.0.0:8600"]
