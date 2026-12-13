# syntax=docker/dockerfile:1
#
# Собственный образ opencode на полноценном Linux (Ubuntu 24.04, glibc).
# В отличие от ghcr.io/anomalyco/opencode (урезанный Alpine без git/python/node/...),
# здесь уже стоит базовое окружение для работы с проектами, и его можно расширять
# обычным apt / pip / npm / cargo / go.
#
# Пересборка после правок Dockerfile:
#   docker compose build --no-cache
#   # или сразу поднять с пересборкой: docker compose up -d --build --no-cache
#   # --no-cache нужен, чтобы перекачался свежий opencode (иначе Docker
#   # переиспользует закэшированный слой с бинарником).

FROM ubuntu:24.04

# Версии инструментов (меняйте при необходимости).
# OPENCODE_VERSION=latest ставит самую свежую версию из npm registry;
# для точной воспроизводимости можно задать конкретную (например 2.5.1).
ARG OPENCODE_VERSION=latest
ARG GO_VERSION=1.23.4

# BuildKit подставляет amd64/arm64 автоматически — используем для выбора
# правильного бинарника opencode и каталога JDK.
ARG TARGETARCH

ENV DEBIAN_FRONTEND=noninteractive \
    LANG=C.UTF-8 \
    LC_ALL=C.UTF-8 \
    # Отключает кэш транспилятора Bun (как в официальном образе) — меньше
    # записи на диск во время работы opencode.
    BUN_RUNTIME_TRANSPILER_CACHE_PATH=0

# ---------------------------------------------------------------------------
# Базовые инструменты: git, сборка из исходников, Python, утилиты.
# ---------------------------------------------------------------------------
RUN apt-get update && apt-get install -y --no-install-recommends \
        ca-certificates \
        curl \
        wget \
        gnupg \
        git \
        jq \
        unzip \
        openssh-client \
        build-essential \
        pkg-config \
        libssl-dev \
        zlib1g-dev \
        python3 \
        python3-pip \
        python3-venv \
        python3-dev \
    && rm -rf /var/lib/apt/lists/*

# ---------------------------------------------------------------------------
# JDK 21 — Eclipse Temurin (Adoptium).
# ---------------------------------------------------------------------------
RUN wget -qO- https://packages.adoptium.net/artifactory/api/gpg/key/public \
        | gpg --dearmor -o /usr/share/keyrings/adoptium-archive-keyring.gpg \
    && echo "deb [signed-by=/usr/share/keyrings/adoptium-archive-keyring.gpg] https://packages.adoptium.net/artifactory/deb noble main" \
        > /etc/apt/sources.list.d/adoptium.list \
    && apt-get update \
    && apt-get install -y --no-install-recommends temurin-21-jdk \
    && rm -rf /var/lib/apt/lists/* \
    # Стабильный JAVA_HOME, не зависящий от архитектуры.
    && ln -sfn "/usr/lib/jvm/temurin-21-jdk-${TARGETARCH}" /usr/lib/jvm/temurin-21-jdk

ENV JAVA_HOME="/usr/lib/jvm/temurin-21-jdk"

# ---------------------------------------------------------------------------
# Node.js LTS (NodeSource).
# ---------------------------------------------------------------------------
RUN curl -fsSL https://deb.nodesource.com/setup_22.x | bash - \
    && apt-get install -y --no-install-recommends nodejs \
    && rm -rf /var/lib/apt/lists/*

# ---------------------------------------------------------------------------
# Go.
# ---------------------------------------------------------------------------
RUN curl -fsSL "https://go.dev/dl/go${GO_VERSION}.linux-${TARGETARCH}.tar.gz" -o /tmp/go.tgz \
    && tar -C /usr/local -xzf /tmp/go.tgz \
    && rm -f /tmp/go.tgz

ENV PATH="/usr/local/go/bin:${PATH}" \
    GOPATH="/root/go"

# ---------------------------------------------------------------------------
# Rust (rustup, минимальный профиль: rustc + cargo).
# ---------------------------------------------------------------------------
ENV RUSTUP_HOME="/usr/local/rustup" \
    CARGO_HOME="/usr/local/cargo" \
    PATH="/usr/local/cargo/bin:${PATH}"

RUN curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs \
        | sh -s -- -y --profile minimal --default-toolchain stable

# ---------------------------------------------------------------------------
# Сам opencode: одиночный Bun-бинарник из npm-пакета @opencode/cli-<arch>.
# По умолчанию (OPENCODE_VERSION=latest) спрашиваем у npm registry свежую
# версию (dist-tag "latest") и качаем её tarball.
# ---------------------------------------------------------------------------
RUN set -eux; \
    case "${TARGETARCH}" in \
      amd64) ARCH="x64" ;; \
      arm64) ARCH="arm64" ;; \
      *) echo "Неподдерживаемая архитектура: ${TARGETARCH}" >&2; exit 1 ;; \
    esac; \
    if [ "${OPENCODE_VERSION}" = "latest" ] || [ -z "${OPENCODE_VERSION}" ]; then \
      META="$(curl -fsSL "https://registry.npmjs.org/@opencode/cli-linux-${ARCH}/latest")"; \
      VERSION="$(printf '%s' "$META" | jq -r .version)"; \
      TARBALL="$(printf '%s' "$META" | jq -r .dist.tarball)"; \
    else \
      VERSION="${OPENCODE_VERSION}"; \
      TARBALL="https://registry.npmjs.org/@opencode/cli-linux-${ARCH}/-/cli-linux-${ARCH}-${OPENCODE_VERSION}.tgz"; \
    fi; \
    echo "Устанавливаю opencode ${VERSION} (linux-${ARCH})"; \
    curl -fsSL "$TARBALL" \
        -o /tmp/opencode.tgz; \
    tar -xzf /tmp/opencode.tgz -C /tmp package/bin/opencode; \
    mv /tmp/package/bin/opencode /usr/local/bin/opencode; \
    chmod +x /usr/local/bin/opencode; \
    rm -rf /tmp/opencode.tgz /tmp/package

WORKDIR /workspace
ENTRYPOINT ["opencode"]

# ---------------------------------------------------------------------------
# Самопроверка сборки: печатаем версии. Падение здесь = битый образ.
# ---------------------------------------------------------------------------
RUN opencode --version \
    && git --version \
    && python3 --version \
    && node --version && npm --version \
    && go version \
    && rustc --version && cargo --version \
    && java -version
