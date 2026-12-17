# The whole of Alcova in one image: the web app is inside the program, and ffmpeg's libraries are beside it.
FROM node:22-slim AS web
WORKDIR /src/server/web
COPY server/web/package.json server/web/package-lock.json ./
RUN npm ci --no-audit --no-fund
COPY server/web ./
RUN npm run build

FROM ubuntu:26.04 AS program
RUN apt-get update -q && apt-get install -qy --no-install-recommends build-essential ca-certificates curl \
    libavcodec-dev libavformat-dev libavutil-dev libswresample-dev libswscale-dev
RUN curl -sSf https://sh.rustup.rs | sh -s -- -qy --profile minimal --default-toolchain none
ENV PATH=/root/.cargo/bin:$PATH
WORKDIR /src
COPY rust-toolchain.toml ./
RUN rustup toolchain install
COPY . .
COPY --from=web /src/server/web/dist server/web/dist
RUN cargo build --release --locked -p alcova

FROM ubuntu:26.04
RUN apt-get update -q && apt-get install -qy --no-install-recommends ca-certificates libavcodec62 libavformat62 libavutil60 libswresample6 libswscale9 \
    && rm -rf /var/lib/apt/lists/* && install -d -o 1000 -g 1000 -m 700 /data
COPY --from=program /src/target/release/alcova /usr/local/bin/alcova
USER 1000:1000
VOLUME /data
EXPOSE 8600
ENV ALCOVA_DATA=/data
ENTRYPOINT ["alcova"]
CMD ["serve", "--listen", "0.0.0.0:8600"]
