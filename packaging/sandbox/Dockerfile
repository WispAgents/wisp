# The published sandbox image (ADR-0192 §5): what a BYOC sandbox runs on Docker or a cloud. wisp serve as a sandbox
# (WISP_SANDBOX=1, its claim's hash and deadline from the provider, never a secret), with every harness on PATH.
#
#   slim  (:slim)           harnesses, git, gh, Node, Python: no browser
#   full  (:latest)         slim + Chromium, Xvfb, noVNC, Playwright's MCP server and Cua Driver
#
# Build from the repo root:
#   docker build -f packaging/sandbox/Dockerfile --target slim --build-arg WISP_VERSION=<release> -t wisp-sandbox:slim .
# .github/workflows/sandbox-image.yml builds both, multi-arch, on each release and every day (new harnesses).
#
# The grid's own image (apps/grid/deploy/image) is another: boxd starts its command itself, as a grid box.

FROM node:22-bookworm-slim AS slim

# iptables: the entrypoint's fence against this computer on a desktop engine (§3.5); util-linux: setpriv, which
# drops root for good before wisp starts
RUN apt-get update \
 && apt-get install -y --no-install-recommends git ca-certificates curl ripgrep python3 python3-pip python3-venv openssh-client procps less iptables util-linux \
 && rm -rf /var/lib/apt/lists/* \
 && setpriv --version

RUN curl -fsSL https://cli.github.com/packages/githubcli-archive-keyring.gpg -o /usr/share/keyrings/githubcli-archive-keyring.gpg \
 && echo "deb [arch=$(dpkg --print-architecture) signed-by=/usr/share/keyrings/githubcli-archive-keyring.gpg] https://cli.github.com/packages stable main" > /etc/apt/sources.list.d/github-cli.list \
 && apt-get update && apt-get install -y --no-install-recommends gh && rm -rf /var/lib/apt/lists/*

# The harnesses, as the grid's image installs them. HARNESSES_AT busts the cache from here down (the daily build
# passes the date), so a rebuild never keeps last month's.
ARG HARNESSES_AT=2026-12-07
RUN echo "harnesses as of ${HARNESSES_AT}" \
 && npm install -g @anthropic-ai/claude-code@latest @openai/codex@latest @github/copilot@latest && npm cache clean --force \
 && claude --version && codex --version && copilot --version

# Copilot's npm package is one binary that unpacks itself (~330 MB a version) into ~/.cache/copilot/pkg on its first run,
# whatever COPILOT_AUTO_UPDATE says, and never removes an old version. wisp's detection alone starts it, so every sandbox
# would hold a second copy.
# So unpack it here, once, and have this `copilot` run that copy (COPILOT_CLI_DIST_DIR). A wrapper, not an ENV:
# a newer Copilot someone installs in their home keeps its own files.
RUN COPILOT_PKG_CACHE_HOME=/opt/copilot copilot --version \
 && ln -s /opt/copilot/pkg/*/* /opt/copilot/dist && test -r /opt/copilot/dist/index.js && chmod -R a+rX /opt/copilot \
 && loader="$(readlink -f /usr/local/bin/copilot)" && rm /usr/local/bin/copilot \
 && printf '#!/bin/sh\nCOPILOT_CLI_DIST_DIR=/opt/copilot/dist exec %s "$@"\n' "$loader" > /usr/local/bin/copilot \
 && chmod 755 /usr/local/bin/copilot \
 && mkdir /tmp/copilot-home && HOME=/tmp/copilot-home copilot --version \
 && test ! -e /tmp/copilot-home/.cache/copilot/pkg && rm -rf /tmp/copilot-home

ARG OPENCODE_VERSION=2.4.1
RUN arch="$(dpkg --print-architecture | sed 's/amd64/x64/')" && f="opencode-linux-${arch}.tar.gz" && cd /tmp \
 && curl -fsSLO "https://github.com/anomalyco/opencode/releases/download/v${OPENCODE_VERSION}/${f}" \
 && curl -fsSL "https://github.com/anomalyco/opencode/releases/download/v${OPENCODE_VERSION}/SHA256SUMS" | grep "  ${f}\$" | sha256sum -c - \
 && tar xzf "${f}" -C /usr/local/bin opencode && rm "${f}" && chmod 755 /usr/local/bin/opencode \
 && opencode --version | grep -qF "v${OPENCODE_VERSION}"

RUN mkdir -p /opt/agents \
 && HOME=/opt/agents bash -c 'curl -fsSL https://cursor.com/install | bash' \
 && HOME=/opt/agents bash -c 'curl -fsSL https://x.ai/cli/install.sh | bash' \
 && HOME=/opt/agents bash -c 'curl -fsSL https://antigravity.google/cli/install.sh | bash -s -- --dir /opt/agents/bin' \
 && ln -sf "$(readlink -f /opt/agents/.local/bin/cursor-agent)" /usr/local/bin/cursor-agent \
 && ln -sf "$(readlink -f /opt/agents/.grok/bin/grok)" /usr/local/bin/grok \
 && ln -sf /opt/agents/bin/agy /usr/local/bin/agy \
 && rm -rf /opt/agents/.cache /opt/agents/.bashrc /opt/agents/.profile \
 && chmod -R a+rX /opt/agents \
 && cursor-agent --version && grok --version && agy --version

ENV COPILOT_AUTO_UPDATE=false
ENV NPM_CONFIG_PREFIX=/home/wisp/.local PIP_USER=1 PIP_BREAK_SYSTEM_PACKAGES=1 PATH=/home/wisp/.local/bin:$PATH

# wisp itself, the release this image is published as
ARG WISP_VERSION
RUN test -n "${WISP_VERSION}" || { echo "pass --build-arg WISP_VERSION=<release>" >&2; exit 1; } \
 && NPM_CONFIG_PREFIX=/usr/local npm install -g "wisp-agents@${WISP_VERSION}" && npm cache clean --force \
 && wisp --version

COPY packaging/sandbox/wisp-sandbox-entry /usr/local/bin/wisp-sandbox-entry

# uid 1000 (the image's "node" user). The image starts as root only for the entrypoint's fence; it drops to node
# before wisp starts (a provider may also start it as 1000 directly).
RUN usermod -d /home/wisp node && mkdir -p /home/wisp && chown node:node /home/wisp && chmod 755 /usr/local/bin/wisp-sandbox-entry
ENV HOME=/home/wisp WISP_SANDBOX=1
WORKDIR /home/wisp
EXPOSE 4477
ENTRYPOINT ["/usr/local/bin/wisp-sandbox-entry"]

FROM slim AS full
USER root
# A browser agents drive and you watch (Xvfb, Chromium, noVNC on 6080) and Playwright's MCP server for it, as the
# grid's image has them; the scripts are the grid's own.
RUN apt-get update \
 && apt-get install -y --no-install-recommends chromium xvfb x11vnc x11-xserver-utils xdotool novnc websockify fonts-liberation fonts-noto-core fonts-wqy-microhei fonts-noto-color-emoji \
    matchbox-window-manager dbus-x11 at-spi2-core \
 && rm -rf /var/lib/apt/lists/* \
 && mkdir -p /tmp/.X11-unix && chmod 1777 /tmp/.X11-unix
RUN npm install -g @playwright/mcp@0.0.86 && npm cache clean --force && command -v playwright-mcp
ARG CUA_DRIVER_VERSION=0.62.1
RUN arch="$(dpkg --print-architecture | sed 's/amd64/x86_64/')" && f="cua-driver-rs-${CUA_DRIVER_VERSION}-linux-${arch}-binary.tar.gz" && cd /tmp \
 && curl -fsSLO "https://github.com/trycua/cua/releases/download/cua-driver-rs-v${CUA_DRIVER_VERSION}/${f}" \
 && printf '%s  %s\n' 13a51d303f48c299aac8d504ad2f5c1ec5ca5a7ef92382f9e5d8c46810ac62e9 cua-driver-rs-0.62.1-linux-arm64-binary.tar.gz 2900f9860f62e9d95994243f68695fb08d930800d1e7045ca5d98c16023631c0 cua-driver-rs-0.62.1-linux-x86_64-binary.tar.gz | grep "  ${f}\$" | sha256sum -c - \
 && mkdir -p /opt/cua-driver && tar xzf "${f}" -C /opt/cua-driver && rm "${f}" \
 && ln -sf /opt/cua-driver/cua-driver /usr/local/bin/cua-driver && chmod -R a+rX /opt/cua-driver \
 && cua-driver --version | grep -qF "${CUA_DRIVER_VERSION}"
ENV WISP_COMPUTER=on WISP_COMPUTER_DRIVER=/usr/local/bin/wisp-computer \
    CUA_DRIVER_RS_TELEMETRY_ENABLED=0 CUA_TELEMETRY_ENABLED=0 CUA_DRIVER_RS_UPDATE_CHECK=false
COPY apps/grid/deploy/image/sandbox/wisp-desktop apps/grid/deploy/image/sandbox/wisp-browser-mcp apps/grid/deploy/image/sandbox/wisp-computer /usr/local/bin/
COPY apps/grid/deploy/image/sandbox/on-desktop.mjs /usr/local/lib/wisp/
COPY apps/grid/deploy/image/sandbox/wisp.html /usr/share/novnc/
