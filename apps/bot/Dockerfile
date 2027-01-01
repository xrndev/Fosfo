# Build from the root of the repository: docker build -f apps/bot/Dockerfile -t fosfo-bot .
FROM rust:1.95-alpine AS build
RUN apk add --no-cache musl-dev gcc make cmake perl
WORKDIR /src
COPY . .
RUN cargo build --release --locked -p fosfo-bot

FROM alpine:3.22
RUN adduser -D -H -u 10001 fosfo && mkdir /data && chown fosfo /data
COPY --from=build /src/target/release/fosfo-bot /usr/local/bin/
USER fosfo
VOLUME /data
ENV BOT_DATA=/data/bot.json
CMD ["fosfo-bot"]
