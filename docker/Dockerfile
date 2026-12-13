# syntax=docker/dockerfile:1
#
# WinCC OA 3.21 test project with the rsmqtt driver (Linux build), based on
# the DemoApplication of the WinCC OA Debian packages. See docker/README.md.
#
# The WinCC OA packages are not part of the repository: pass their folder
# (the Debian download with codemeter-lite_*.deb, WinCCOA-3.21.*-*.deb) as the
# build context "oa-packages", and the WCCOArsDriver repository (generic
# driver parts, next to this one) as "wccoars":
#
#   docker build -f docker/Dockerfile --build-context oa-packages=<folder> --build-context wccoars=../WCCOArsDriver -t rsmqtt-winccoa .
#
# or use docker/compose.yaml (OA_PACKAGES=<folder>).

ARG BASE_IMAGE=debian:bookworm-slim

# ---------------------------------------------------------------------------
# WinCC OA runtime: CodeMeter, Base, BaseServer, JavaScript, BaseUI (UI manager
# for ULC UX; no help, no video)
FROM ${BASE_IMAGE} AS oa

ARG USER=winccoa
ARG USER_ID=1000
ARG USER_GID=1000

RUN apt-get update \
 && apt-get install -y --no-install-recommends sudo unzip locales locales-all procps \
 && rm -rf /var/lib/apt/lists/*

ENV LANG=en_US.UTF-8
ENV LANGUAGE=en_US:en
ENV LC_ALL=en_US.UTF-8

# CodeMeter is started with sudo by the entrypoint (as in the vendor image)
RUN groupadd --gid "$USER_GID" "$USER" \
 && useradd --uid "$USER_ID" --gid "$USER_GID" -m --home-dir "/home/$USER" "$USER" \
 && echo "$USER ALL=(ALL) NOPASSWD:ALL" >> /etc/sudoers

RUN --mount=type=bind,from=oa-packages,target=/deb \
    apt-get update \
 && apt-get install -y --no-install-recommends \
      /deb/codemeter-lite_*_amd64.deb \
      /deb/WinCCOA-3.21.*-Base-debian.amd64.deb \
      /deb/WinCCOA-3.21.*-BaseServer-debian.amd64.deb \
      /deb/nodejs_*_amd64.deb \
      /deb/WinCCOA-3.21.*-JavaScriptEnv-debian.amd64.deb \
      /deb/WinCCOA-3.21.*-BaseUI-debian.amd64.deb \
 && rm -rf /var/lib/apt/lists/*

ENV OAINST=/opt/WinCC_OA/3.21

# ---------------------------------------------------------------------------
# Driver build: C++ API, compiler, Rust
FROM oa AS build

RUN --mount=type=bind,from=oa-packages,target=/deb \
    apt-get update \
 && apt-get install -y --no-install-recommends \
      /deb/WinCCOA-3.21.*-APIcpp-debian.amd64.deb \
      build-essential cmake curl ca-certificates git pkg-config \
 && rm -rf /var/lib/apt/lists/*

ENV RUSTUP_HOME=/usr/local/rustup
ENV CARGO_HOME=/usr/local/cargo
ENV PATH=/usr/local/cargo/bin:$PATH
RUN curl -sSfL --retry 3 -o /tmp/rustup-init \
      https://static.rust-lang.org/rustup/dist/x86_64-unknown-linux-gnu/rustup-init \
 && chmod +x /tmp/rustup-init \
 && /tmp/rustup-init -y --profile minimal --default-toolchain stable --no-modify-path \
 && rm /tmp/rustup-init

# the repositories side by side, as the cargo path and WCCOARS_ROOT expect
WORKDIR /src/WCCOArsDriver
COPY --from=wccoars Cargo.toml ./
COPY --from=wccoars src src
COPY --from=wccoars examples examples
COPY --from=wccoars include include
COPY --from=wccoars cpp cpp
COPY --from=wccoars cmake cmake

WORKDIR /src/rust_mqtt
COPY Cargo.toml Cargo.lock ./
COPY crates crates
COPY driver driver

ENV API_ROOT=/opt/WinCC_OA/3.21/api
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    --mount=type=cache,target=/src/rust_mqtt/target \
    cmake -S driver -B /tmp/build -DCMAKE_BUILD_TYPE=RelWithDebInfo \
 && cmake --build /tmp/build -j "$(nproc)" \
 && cmake --install /tmp/build --prefix /out

# ---------------------------------------------------------------------------
# DemoApplication_3.21 from the Applications package, without installing it
# (that package pulls in the whole UI)
FROM ${BASE_IMAGE} AS demoapp
RUN --mount=type=bind,from=oa-packages,target=/deb \
    dpkg-deb -x /deb/WinCCOA-3.21.*-Applications-debian.amd64.deb /x \
 && mv /x/opt/WinCC_OA/3.21/DemoApplication_3.21 /DemoApplication_3.21 \
 && rm -rf /x

# ---------------------------------------------------------------------------
# WinCC OA MCP server (npm @etm-professional-control/winccoa-mcp-server) as a
# JavaScript manager of the sub project; its postinstall copies the server
# files next to package.json. Started when MCP_API_TOKEN is set.
FROM oa AS mcp
ARG MCP_VERSION=1.5.3
WORKDIR /opt/rsmqtt/project/javascript/mcpWinCCOA
RUN printf '{ "private": true, "type": "module", "dependencies": {\n  "@etm-professional-control/winccoa-mcp-server": "%s",\n  "winccoa-manager": "file:/opt/WinCC_OA/3.21/javascript/winccoa-manager" } }\n' "$MCP_VERSION" > package.json \
 && npm install --no-audit --no-fund \
 && test -f index_http.js

# ---------------------------------------------------------------------------
FROM oa

ARG USER=winccoa

# The driver goes into the installation and driver/project into a sub project
# (both part of the image), so a rebuilt image updates them while the project
# itself (database, config) stays in its volume.
COPY --from=build /out/bin/WCCOArsmqtt $OAINST/bin/WCCOArsmqtt
COPY --from=demoapp /DemoApplication_3.21 /opt/rsmqtt/DemoApplication_3.21
COPY driver/project /opt/rsmqtt/project
COPY docker/project /opt/rsmqtt/project
COPY --from=mcp /opt/rsmqtt/project/javascript /opt/rsmqtt/project/javascript
COPY tests/winccoa /opt/rsmqtt/project/scripts/tests
COPY --chmod=755 docker/rsmqtt-entrypoint.sh docker/rsmqtt-healthcheck.sh /usr/local/bin/

# healthy = datapoints created and every "always" manager running
HEALTHCHECK --interval=10s --timeout=10s --start-period=300s --start-interval=3s --retries=3 \
  CMD ["rsmqtt-healthcheck.sh"]

USER $USER
ENV OAPROJ=/home/$USER/oaproj
ENV LICENSESERVER=
RUN mkdir -p "$OAPROJ"
VOLUME /home/$USER/oaproj

CMD ["rsmqtt-entrypoint.sh"]
