FROM rust:1.95-alpine AS build
WORKDIR /src
COPY . .
RUN cargo build --locked --release -p fastrust-starter --bin starter

FROM scratch
COPY --from=build /src/target/release/starter /starter
COPY LICENSE /licenses/fastrust-MIT
COPY crates/fastrust/assets/licenses/ /licenses/
USER 65532:65532
ENV LISTEN_ADDR=0.0.0.0:8000 RUST_LOG=info
EXPOSE 8000
ENTRYPOINT ["/starter"]
