FROM rust:1.95.0-bookworm AS build
WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY src ./src
RUN cargo build --release --locked

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates libssl3 curl && rm -rf /var/lib/apt/lists/*
COPY --from=build /app/target/release/imgproxy-s3-cache-proxy /usr/local/bin/imgproxy-s3-cache-proxy
USER 65532:65532
ENV LISTEN_ADDRESS=0.0.0.0:3000
EXPOSE 3000
CMD ["imgproxy-s3-cache-proxy"]
