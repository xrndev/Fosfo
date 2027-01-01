# Build from the root of the repository: docker build -f apps/server/Dockerfile -t lumbra-server .
FROM rust:1.95-alpine AS build
RUN apk add --no-cache musl-dev gcc make cmake perl
WORKDIR /src
COPY . .
RUN cargo build --release --locked -p lumbra-server

FROM alpine:3.22
RUN adduser -D -H -u 10001 lumbra && mkdir -p /data/backups && chown -R lumbra /data
COPY --from=build /src/target/release/lumbra-server /usr/local/bin/
USER lumbra
VOLUME /data
ENV LUMBRA_DB=/data/lumbra.db LUMBRA_COPIAS=/data/backups
EXPOSE 8080
HEALTHCHECK --interval=60s CMD wget -qO- http://127.0.0.1:8080/health || exit 1
CMD ["lumbra-server"]
