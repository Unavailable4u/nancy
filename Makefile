.PHONY: setup lint fmt test check doctor clean

setup:
	rustup toolchain install stable --profile minimal --component rustfmt --component clippy
	cargo fetch --locked

lint:
	cargo fmt --all -- --check
	cargo clippy --all-targets --locked -- -D warnings

fmt:
	cargo fmt --all

test:
	cargo test --locked

check: lint test

doctor:
	cargo run --locked --quiet -- doctor

clean:
	cargo clean
	rm -rf build dist
