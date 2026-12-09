#!/usr/bin/env bash
# Reproduces the hands-on probe from docs/engine-evaluation.md.
#
#   docker volume create rustpdf-cargo
#   docker run --rm -v "$PWD/docs/engine-evaluation:/work" -v rustpdf-cargo:/usr/local/cargo \
#     rust:1-trixie bash /work/run.sh
#
# rust:1-trixie because the fulgur arm64/x64 gnu binaries need glibc >= 2.39.
set -u
ARCH=$(uname -m)
apt-get update -qq && apt-get install -y -qq poppler-utils time curl >/dev/null 2>&1
curl -sL "https://github.com/fulgur-rs/fulgur/releases/download/v0.41.0/fulgur-v0.41.0-${ARCH}-unknown-linux-gnu.tar.gz" | tar xz -C /tmp
command -v ironpress >/dev/null || cargo install ironpress --version 1.7.0 --locked -q

cd /work && mkdir -p out
# big.html: probe.html with its 120 rows replaced by 20,000.
awk 'BEGIN{skip=0}
  /<tbody>/{print; for(i=1;i<=20000;i++) printf "<tr><td>%d</td><td>Serviço de manutenção nº %d</td><td>%d</td><td>R$ %.2f</td></tr>\n", i, i, i%7+1, i*3.5; skip=1; next}
  /<\/tbody>/{skip=0}
  !skip' probe.html > out/big.html

T='/usr/bin/time -f wall=%es_maxrss=%MKB'
for f in minimal.html probe.html out/big.html; do
  n=$(basename "$f" .html)
  echo "== fulgur $n";    $T /tmp/fulgur render -o "out/fulgur-$n.pdf" "$f" 2>&1 | tail -2
  echo "== ironpress $n"; $T ironpress "$f" "out/ironpress-$n.pdf" 2>&1 | tail -1
done
for p in out/*.pdf; do echo "$p pages=$(pdfinfo "$p" | awk '/Pages/{print $2}') last_row=$(pdftotext "$p" - | grep -o 'nº [0-9]*' | tail -1)"; done
