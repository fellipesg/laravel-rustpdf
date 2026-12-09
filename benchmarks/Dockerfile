# Benchmark image. debian:trixie because the prebuilt fulgur binaries need glibc >= 2.39
# and trixie ships PHP 8.4 and a recent Chromium.
FROM debian:trixie

ARG FULGUR_VERSION=0.41.0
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

# dompdf is installed here, not at run time, so the image is self-contained.
WORKDIR /opt/bench
COPY composer.json /opt/bench/composer.json
RUN composer install --no-interaction --no-progress --prefer-dist && composer show dompdf/dompdf

# Everything else (fixtures, runners, results) is bind-mounted at /bench.
WORKDIR /bench
