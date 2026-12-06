.PHONY: all build release run run-release test fmt fmt-check clippy check clean

RUST_LOG ?= info
export RUST_LOG
ADDR ?= 0.0.0.0:6379

all: build

build:
	cargo build

release:
	cargo build --release

run:
	cargo run -- $(ADDR)

run-release:
	cargo run --release -- $(ADDR)

test:
	cargo nextest run

fmt:
	cargo +nightly fmt

fmt-check:
	cargo +nightly fmt -- --check

clippy:
	cargo clippy --all-targets -- -D warnings

check:
	cargo check --all-targets

clean:
	cargo clean
