# One user's wisp (v2), as wisp Grid's boxd runs it (apps/grid/boxd/src/run.rs container_run).
# Build from the repo root:  docker build -f apps/grid/deploy/image/Dockerfile -t wisp-grid-user .
FROM node:22-bookworm-slim

RUN apt-get update \
 && apt-get install -y --no-install-recommends git ca-certificates curl ripgrep python3 openssh-client procps less \
 && rm -rf /var/lib/apt/lists/*

# GitHub CLI: Ship it pushes and opens pull requests with it; each person signs in from Settings → Agents.
RUN curl -fsSL https://cli.github.com/packages/githubcli-archive-keyring.gpg -o /usr/share/keyrings/githubcli-archive-keyring.gpg \
 && echo "deb [arch=$(dpkg --print-architecture) signed-by=/usr/share/keyrings/githubcli-archive-keyring.gpg] https://cli.github.com/packages stable main" > /etc/apt/sources.list.d/github-cli.list \
 && apt-get update && apt-get install -y --no-install-recommends gh && rm -rf /var/lib/apt/lists/*

# The agents. Each person signs in to theirs inside their own wisp (or uses opencode's free models).
# HARNESSES_AT busts Docker's cache from here down: without a new value, a rebuild reuses the last layers and keeps
# old harnesses (the image of 2026-11-25 still had Claude Code 2.1.306 from weeks before). Pass the build's date:
#   docker build --build-arg HARNESSES_AT=$(date +%F) …
ARG HARNESSES_AT=2026-11-25
RUN echo "harnesses as of ${HARNESSES_AT}" \
 && npm install -g @anthropic-ai/claude-code@latest @openai/codex@latest @github/copilot@latest && npm cache clean --force \
 && claude --version && codex --version && copilot --version

# Copilot's npm package is one binary that unpacks itself (~330 MB a version) into ~/.cache/copilot/pkg on its first run,
# whatever COPILOT_AUTO_UPDATE says, and never removes an old version. wisp's detection alone starts it, so every box
# got a copy per version: 26 GB over 34 boxes, and a full disk (2026-12-19).
# So unpack it here, once, and have this `copilot` run that copy (COPILOT_CLI_DIST_DIR). A wrapper, not an ENV:
# a newer Copilot someone installs in their home keeps its own files.
RUN COPILOT_PKG_CACHE_HOME=/opt/copilot copilot --version \
 && ln -s /opt/copilot/pkg/*/* /opt/copilot/dist && test -r /opt/copilot/dist/index.js && chmod -R a+rX /opt/copilot \
 && loader="$(readlink -f /usr/local/bin/copilot)" && rm /usr/local/bin/copilot \
 && printf '#!/bin/sh\nCOPILOT_CLI_DIST_DIR=/opt/copilot/dist exec %s "$@"\n' "$loader" > /usr/local/bin/copilot \
 && chmod 755 /usr/local/bin/copilot \
 && mkdir /tmp/copilot-home && HOME=/tmp/copilot-home copilot --version \
 && test ! -e /tmp/copilot-home/.cache/copilot/pkg && rm -rf /tmp/copilot-home

# opencode v2 ships only as GitHub release binaries: npm's `opencode-ai` is still the 1.x line. A version, never
# GitHub's "latest" (it can point back at a 1.x patch release): refresh-harnesses.sh passes the newest one each day.
# Checked against the release's SHA256SUMS. v2 prints `opencode v2.4.1` (v1 printed a bare `1.19.3`).
ARG OPENCODE_VERSION=2.4.1
RUN arch="$(dpkg --print-architecture | sed 's/amd64/x64/')" && f="opencode-linux-${arch}.tar.gz" && cd /tmp \
 && curl -fsSLO "https://github.com/anomalyco/opencode/releases/download/v${OPENCODE_VERSION}/${f}" \
 && curl -fsSL "https://github.com/anomalyco/opencode/releases/download/v${OPENCODE_VERSION}/SHA256SUMS" | grep "  ${f}\$" | sha256sum -c - \
 && tar xzf "${f}" -C /usr/local/bin opencode && rm "${f}" && chmod 755 /usr/local/bin/opencode \
 && opencode --version | grep -qF "v${OPENCODE_VERSION}"

# Cursor, Grok and Antigravity only ship install scripts that write to $HOME, which is the user's
# own folder at run time. Install them under /opt (read-only for the user) and put them on PATH.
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

# A browser agents drive and you watch (wisp-desktop: Xvfb, Chromium, noVNC on 6080), Playwright's
# MCP server for it (wisp-browser-mcp, the Browser connector in a sandbox), pip, and sudo. sudo only
# works in a sandbox: boxd starts one as root under gVisor (wisp-sandbox-init), whose root helper
# (rootd.mjs) is what this sudo talks to; gVisor doesn't honour setuid binaries. A cloud computer's
# box has no helper, no capabilities and no-new-privileges.
RUN apt-get update \
 && apt-get install -y --no-install-recommends chromium xvfb x11vnc x11-xserver-utils xdotool novnc websockify fonts-liberation fonts-noto-core fonts-wqy-microhei fonts-noto-color-emoji python3-pip python3-venv \
    matchbox-window-manager dbus-x11 at-spi2-core \
 && rm -rf /var/lib/apt/lists/* \
 && mkdir -p /tmp/.X11-unix && chmod 1777 /tmp/.X11-unix
RUN npm install -g @playwright/mcp@0.0.86 && npm cache clean --force && command -v playwright-mcp
# Computer use (wisp.computer, ADR-0127): Cua Driver (MIT, trycua/cua), the version wisp is tested with, checked
# against the release's SHA256SUMS; wisp-computer starts the screen (wisp-desktop: its window manager and the
# accessibility bus too) and the driver on it. The box is the sandbox, so computer use is on here (the browser server
# is ADR-0128's, wisp-browser-mcp on the same Chromium). Never the AGPL perception extension (`cua-driver perception`).
ARG CUA_DRIVER_VERSION=0.62.1
RUN arch="$(dpkg --print-architecture | sed 's/amd64/x86_64/')" && f="cua-driver-rs-${CUA_DRIVER_VERSION}-linux-${arch}-binary.tar.gz" && cd /tmp \
 && curl -fsSLO "https://github.com/trycua/cua/releases/download/cua-driver-rs-v${CUA_DRIVER_VERSION}/${f}" \
 && printf '%s  %s\n' 13a51d303f48c299aac8d504ad2f5c1ec5ca5a7ef92382f9e5d8c46810ac62e9 cua-driver-rs-0.62.1-linux-arm64-binary.tar.gz 2900f9860f62e9d95994243f68695fb08d930800d1e7045ca5d98c16023631c0 cua-driver-rs-0.62.1-linux-x86_64-binary.tar.gz | grep "  ${f}\$" | sha256sum -c - \
 && mkdir -p /opt/cua-driver && tar xzf "${f}" -C /opt/cua-driver && rm "${f}" \
 && ln -sf /opt/cua-driver/cua-driver /usr/local/bin/cua-driver && chmod -R a+rX /opt/cua-driver \
 && cua-driver --version | grep -qF "${CUA_DRIVER_VERSION}"
ENV WISP_COMPUTER=on WISP_COMPUTER_DRIVER=/usr/local/bin/wisp-computer \
    CUA_DRIVER_RS_TELEMETRY_ENABLED=0 CUA_TELEMETRY_ENABLED=0 CUA_DRIVER_RS_UPDATE_CHECK=false
# apt and apt-get remember what a sandbox installs (secure_path puts /usr/local/sbin first under sudo).
COPY apps/grid/deploy/image/sandbox/apt apps/grid/deploy/image/sandbox/apt-get /usr/local/sbin/
COPY apps/grid/deploy/image/sandbox/wisp-desktop apps/grid/deploy/image/sandbox/wisp-browser-mcp apps/grid/deploy/image/sandbox/wisp-computer apps/grid/deploy/image/sandbox/sudo /usr/local/bin/
COPY apps/grid/deploy/image/sandbox/wisp-sandbox-init /usr/local/sbin/
COPY apps/grid/deploy/image/sandbox/rootd.mjs apps/grid/deploy/image/sandbox/on-desktop.mjs /usr/local/lib/wisp/
COPY apps/grid/deploy/image/sandbox/wisp.html /usr/share/novnc/
# What the agent installs without root lands in the home, which stays: npm -g, pip.
# Copilot CLI would otherwise look for newer versions of itself in the home; the image brings the newest every day
# (refresh-harnesses.sh).
ENV COPILOT_AUTO_UPDATE=false
ENV NPM_CONFIG_PREFIX=/home/wisp/.local PIP_USER=1 PIP_BREAK_SYSTEM_PACKAGES=1 PATH=/home/wisp/.local/bin:$PATH

# v2 wisp (the Rust binary, through the npm launcher), on PATH as `wisp`: boxd starts `wisp serve --port <port>` with
# WISP_HOST=0.0.0.0 and WISP_BOX=1. Into /usr/local, not NPM_CONFIG_PREFIX: the user's home is mounted over /home/wisp.
ARG WISP_VERSION=1.0.0-alpha.2
RUN NPM_CONFIG_PREFIX=/usr/local npm install -g "wisp-agents@${WISP_VERSION}" && npm cache clean --force \
 && wisp --version

# uid 1000 (the image's "node" user), home on the user's own folder from the host.
RUN usermod -d /home/wisp node && mkdir -p /home/wisp && chown node:node /home/wisp
USER node
ENV HOME=/home/wisp
WORKDIR /home/wisp
