# The htmlpdf binary as an image, for apps to copy into their own:
#
#   COPY --from=ghcr.io/fellipesg/htmlpdf:0.3 /htmlpdf /usr/local/bin/htmlpdf
#
# Static musl build (see Dockerfile.build), so it runs on Debian, Ubuntu and Alpine bases
# alike. Build: docker build -t htmlpdf rust/   (the host's architecture; buildx for others)
FROM rust:1-alpine AS build
RUN apk add --no-cache musl-dev build-base python3
WORKDIR /src
COPY . .
RUN cargo build --release --locked && strip target/release/htmlpdf

FROM scratch
COPY --from=build /src/target/release/htmlpdf /htmlpdf
COPY LICENSE THIRD_PARTY_NOTICES.md assets/fonts/dejavu/LICENSE-DejaVu.txt assets/fonts/liberation/LICENSE-Liberation.txt /licenses/
ENTRYPOINT ["/htmlpdf"]
