# Benchmark image. debian:trixie because the prebuilt fulgur binaries need glibc >= 2.39
# and trixie ships PHP 8.4 and a recent Chromium.
FROM debian:trixie

ARG FULGUR_VERSION=0.41.0
ARG WKHTMLTOPDF_VERSION=0.12.6.1-3
ARG TAILWIND_VERSION=4.3.5
ENV DEBIAN_FRONTEND=noninteractive

RUN apt-get update && apt-get install -y --no-install-recommends \
      php-cli php-xml php-mbstring php-gd php-zip unzip \
      composer chromium poppler-utils imagemagick time \
      fonts-dejavu-core curl ca-certificates procps coreutils \
    && rm -rf /var/lib/apt/lists/*

# Prebuilt fulgur CLI; <arch> is aarch64 or x86_64.
RUN set -eux; \
    arch="$(uname -m)"; \
    mkdir /tmp/fulgur && cd /tmp/fulgur; \
    curl -fsSL "https://github.com/fulgur-rs/fulgur/releases/download/v${FULGUR_VERSION}/fulgur-v${FULGUR_VERSION}-${arch}-unknown-linux-gnu.tar.gz" | tar xz; \
    install -m 0755 "$(find . -type f -name fulgur | head -1)" /usr/local/bin/fulgur; \
    rm -rf /tmp/fulgur; \
    fulgur --version

# wkhtmltopdf: the official patched-Qt build 0.12.6.1-3 from github.com/wkhtmltopdf/packaging (the build
# people run in production through Snappy; Debian's own package is the unpatched-Qt one and lacks
# --footer-* and proper @page support). The release has no trixie package, so the bookworm .deb is
# unpacked by hand: its runtime libraries are installed from trixie (libssl3t64 and libpng16-16t64 are
# the renamed bookworm libssl3 and libpng16-16), and the binary is checked with ldd.
RUN set -eux; \
    apt-get update; \
    apt-get install -y --no-install-recommends fontconfig libfreetype6 libjpeg62-turbo libpng16-16t64 \
      libssl3t64 libx11-6 libxcb1 libxext6 libxrender1 xfonts-75dpi xfonts-base zlib1g; \
    rm -rf /var/lib/apt/lists/*; \
    case "$(uname -m)" in aarch64) deb_arch=arm64 ;; x86_64) deb_arch=amd64 ;; *) echo "unsupported arch" >&2; exit 1 ;; esac; \
    curl -fsSL -o /tmp/wkhtmltox.deb "https://github.com/wkhtmltopdf/packaging/releases/download/${WKHTMLTOPDF_VERSION}/wkhtmltox_${WKHTMLTOPDF_VERSION}.bookworm_${deb_arch}.deb"; \
    dpkg-deb -x /tmp/wkhtmltox.deb /; \
    rm /tmp/wkhtmltox.deb; \
    ! ldd /usr/local/bin/wkhtmltopdf | grep "not found"; \
    wkhtmltopdf --version

# Tailwind CSS v4 standalone CLI (no Node), used by tailwind/build.sh to compile fixtures/assets/tailwind.css.
RUN set -eux; \
    case "$(uname -m)" in aarch64) tw=arm64 ;; x86_64) tw=x64 ;; *) echo "unsupported arch" >&2; exit 1 ;; esac; \
    curl -fsSL -o /usr/local/bin/tailwindcss "https://github.com/tailwindlabs/tailwindcss/releases/download/v${TAILWIND_VERSION}/tailwindcss-linux-${tw}"; \
    chmod +x /usr/local/bin/tailwindcss; \
    tailwindcss --help | head -1

# dompdf is installed here, not at run time, so the image is self-contained.
WORKDIR /opt/bench
COPY composer.json /opt/bench/composer.json
RUN composer install --no-interaction --no-progress --prefer-dist && composer show dompdf/dompdf

# Everything else (fixtures, runners, results) is bind-mounted at /bench.
WORKDIR /bench
