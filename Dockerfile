FROM rust:1.100-bookworm AS build
WORKDIR /src
COPY backend/Cargo.toml backend/Cargo.lock backend/
COPY backend/src backend/src
COPY web web
RUN cargo build --locked --release --manifest-path backend/Cargo.toml

FROM debian:bookworm-slim
COPY --from=build /src/backend/target/release/agentboard /usr/local/bin/agentboard
COPY docker/entrypoint.sh /entrypoint.sh
ENV AGENTBOARD_ADDR=0.0.0.0:38741
ENV AGENTBOARD_BIND_PUBLIC=1
EXPOSE 38741
ENTRYPOINT ["/entrypoint.sh"]
CMD ["agentboard", "serve", "0.0.0.0:38741"]
