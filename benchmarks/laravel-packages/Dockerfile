# Laravel-package benchmark image (arm64 or x86_64). debian:trixie like ../Dockerfile: PHP 8.4, Node 20 and a recent Chromium.
# Build context is this directory; run.sh stages the package under ./.stage/rustpdf first.
FROM debian:trixie

# Versions are pinned here (and printed into the results). Bump on purpose.
ARG LARAVEL_FRAMEWORK=12.77.0
ARG DOMPDF_PKG=barryvdh/laravel-dompdf:3.1.2
ARG SNAPPY_PKG=barryvdh/laravel-snappy:1.0.5
ARG BROWSERSHOT_PKG=spatie/browsershot:5.5.4
ARG SPATIE_PDF_PKG=spatie/laravel-pdf:2.14.0
ARG PUPPETEER_VERSION=24.43.0
ARG WKHTMLTOPDF_VERSION=0.12.6.1-3
ENV DEBIAN_FRONTEND=noninteractive

RUN apt-get update && apt-get install -y --no-install-recommends \
      php-cli php-xml php-mbstring php-gd php-zip php-curl php-sqlite3 php-intl php-bcmath unzip git \
      composer nodejs npm chromium poppler-utils imagemagick time \
      fonts-dejavu-core fonts-liberation fonts-noto-core \
      curl ca-certificates procps coreutils \
    && rm -rf /var/lib/apt/lists/*

# wkhtmltopdf: official patched-Qt 0.12.6.1-3 (same recipe as ../Dockerfile; Debian's own package is the unpatched-Qt one).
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

# Puppeteer (what Browsershot drives). Chromium comes from apt, not from Puppeteer's download.
ENV PUPPETEER_SKIP_DOWNLOAD=1
RUN npm install -g "puppeteer@${PUPPETEER_VERSION}" && npm ls -g puppeteer

# The package under test (ours), staged from the repo by run.sh.
COPY .stage/rustpdf /opt/rustpdf
# The htmlpdf binary is copied into the image (not bind-mounted: virtiofs page-in would add ~25 ms per process).
COPY .stage/htmlpdf/ /opt/htmlpdf/

# A fresh Laravel 12 app with the five packages. Dependencies are installed at build time.
RUN composer create-project --no-interaction --no-progress --prefer-dist "laravel/laravel:^12.0" /app
WORKDIR /app
RUN composer config minimum-stability stable \
 && composer config repositories.rustpdf '{"type":"path","url":"/opt/rustpdf","options":{"symlink":false}}' \
 && composer config --no-plugins allow-plugins.php-http/discovery true \
 && composer require --no-interaction --no-progress -W \
      "laravel/framework:${LARAVEL_FRAMEWORK}" "$DOMPDF_PKG" "$SNAPPY_PKG" "$BROWSERSHOT_PKG" "$SPATIE_PDF_PKG" "rustpdf/laravel-rustpdf:@dev" \
 && composer show -i 2>/dev/null | grep -E "^(laravel/framework|barryvdh|spatie|knplabs|dompdf|rustpdf)"

COPY app-overlay/ /app/
RUN composer dump-autoload -o --no-interaction \
 && mkdir -p storage/fonts && touch database/database.sqlite \
 && php artisan --version

ENV RUSTPDF_BINARY=/opt/htmlpdf/htmlpdf-linux-aarch64
CMD ["php", "artisan", "list"]
