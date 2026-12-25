# build は常に build するマシン（amd64）で動かし、arm64 はクロスコンパイルする（QEMU より速い）。
FROM --platform=$BUILDPLATFORM rust:1.99.1-bookworm AS builder

ARG TARGETARCH
# arm64 のときだけ、ring（C とアセンブリ）を build するための gcc と Rust の target を入れる。
RUN set -eux; \
    if [ "$TARGETARCH" = arm64 ]; then \
      apt-get update; \
      apt-get install -y --no-install-recommends gcc-aarch64-linux-gnu libc6-dev-arm64-cross; \
      rm -rf /var/lib/apt/lists/*; \
      rustup target add aarch64-unknown-linux-gnu; \
    fi
ENV CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=aarch64-linux-gnu-gcc \
    CC_aarch64_unknown_linux_gnu=aarch64-linux-gnu-gcc

WORKDIR /app

COPY Cargo.toml Cargo.lock ./

# 依存だけを先にビルドし、レイヤーのキャッシュを効かせる。src や migrations を変えても依存は再ビルドしない。
RUN set -eux; \
    case "$TARGETARCH" in \
      amd64) target=x86_64-unknown-linux-gnu ;; \
      arm64) target=aarch64-unknown-linux-gnu ;; \
      *) echo "unsupported TARGETARCH: $TARGETARCH" >&2; exit 1 ;; \
    esac; \
    mkdir -p src; \
    : > src/lib.rs; \
    echo 'fn main() {}' > src/main.rs; \
    cargo build --release --locked --target "$target"; \
    rm -rf src

COPY src ./src
COPY migrations ./migrations

# COPY は元の mtime を保つので、依存のビルドより古いと cargo が再ビルドしない。触ってからビルドする。
RUN find src migrations -type f -exec touch {} +

RUN set -eux; \
    case "$TARGETARCH" in \
      amd64) target=x86_64-unknown-linux-gnu ;; \
      arm64) target=aarch64-unknown-linux-gnu ;; \
      *) echo "unsupported TARGETARCH: $TARGETARCH" >&2; exit 1 ;; \
    esac; \
    cargo build --release --locked --target "$target"; \
    cp "target/$target/release/market-collector" /app/market-collector-bin

FROM builder AS test
ARG TARGETARCH
# 依存は builder の release ビルドを使い回す（debug で全部コンパイルし直さない）。
RUN set -eux; \
    case "$TARGETARCH" in \
      amd64) target=x86_64-unknown-linux-gnu ;; \
      arm64) target=aarch64-unknown-linux-gnu ;; \
      *) echo "unsupported TARGETARCH: $TARGETARCH" >&2; exit 1 ;; \
    esac; \
    cargo test --release --locked --target "$target"

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY --from=builder /app/market-collector-bin /app/market-collector
# migration は実行時に読む（sqlx の macros feature を使わない）。
COPY migrations ./migrations

CMD ["/app/market-collector"]
