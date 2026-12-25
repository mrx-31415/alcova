# What the machines of check.yml start from, so that none of them installs anything. The workflow builds these when a file
# that is copied here has changed, and keeps them in the registry under the sum of those files.
FROM ubuntu:26.04 AS browsers
WORKDIR /setup
COPY scripts/ci-setup.sh scripts/
COPY server/web/package.json server/web/package-lock.json server/web/
RUN scripts/ci-setup.sh browsers chromium firefox webkit && rm -rf server/web/node_modules /var/lib/apt/lists

FROM ubuntu:26.04 AS build
WORKDIR /setup
COPY rust-toolchain.toml ./
COPY scripts/ci-setup.sh scripts/
COPY server/web/package.json server/web/package-lock.json server/web/
RUN scripts/ci-setup.sh program && . /root/.cargo/env && rustup target add x86_64-pc-windows-gnu aarch64-apple-darwin \
  && rm -rf server/web/node_modules /var/lib/apt/lists
