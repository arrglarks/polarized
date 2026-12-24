# The Linux toolchain of CI's `end-to-end` job (.github/workflows/ci.yml),
# for running the e2e suite from a Mac. scripts/e2e-linux.sh builds and runs
# it; see that script for how the checkout gets in.
#
# Keep it in step with ci.yml: the apt packages below are the `end-to-end`
# job's list, and ci.yml's lists point back here. It builds for the host's
# architecture (aarch64 under OrbStack on Apple silicon); CI builds x86_64.

# What ubuntu-latest is on GitHub's runners (26.04 since late 2026). Move
# with it: package names differ between releases (24.04 calls
# webkitgtk-webdriver webkit2gtk-driver).
FROM ubuntu:26.04

# scripts/e2e-linux.sh passes the ISO week, so the apt packages and Rust's
# stable toolchain are refreshed weekly, like CI's floating `stable`.
ARG REFRESH=unset

ENV DEBIAN_FRONTEND=noninteractive
# Same list as the `end-to-end` job in .github/workflows/ci.yml, plus
# ca-certificates and rsync, which the image itself needs. Recommends too, as
# in CI: xvfb-run needs xauth, which xvfb only recommends.
RUN echo "refresh: $REFRESH" && apt-get update && apt-get install -y \
      libwebkit2gtk-4.1-dev build-essential curl wget file \
      libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev libasound2-dev \
      xvfb webkitgtk-webdriver dbus \
      ca-certificates rsync \
    && rm -rf /var/lib/apt/lists/*

# Node 24, as in ci.yml's setup-node.
COPY --from=node:24-bookworm-slim /usr/local/bin/node /usr/local/bin/node
COPY --from=node:24-bookworm-slim /usr/local/lib/node_modules /usr/local/lib/node_modules
RUN ln -s ../lib/node_modules/npm/bin/npm-cli.js /usr/local/bin/npm \
    && ln -s ../lib/node_modules/npm/bin/npx-cli.js /usr/local/bin/npx \
    && node --version && npm --version

# Stable Rust with clippy (the `end-to-end` job) and rustfmt (the `check`
# job, which `scripts/ci.sh` also runs).
ENV RUSTUP_HOME=/usr/local/rustup CARGO_HOME=/usr/local/cargo PATH=/usr/local/cargo/bin:$PATH
RUN curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs \
      | sh -s -- -y --no-modify-path --profile minimal --default-toolchain stable \
         --component clippy,rustfmt \
    && rustc --version

# As in ci.yml's `end-to-end` job.
RUN cargo install tauri-driver --version 2.1.0 --locked \
    && rm -rf "$CARGO_HOME/registry" "$CARGO_HOME/git"

# As in ci.yml's top-level `env`. Line tables only: full debug info for
# Arti's dependency tree is huge.
ENV CARGO_TERM_COLOR=always CARGO_PROFILE_DEV_DEBUG=line-tables-only
