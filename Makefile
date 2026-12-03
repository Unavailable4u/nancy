.PHONY: setup lint fmt test guard crosswalk regime check demo doctor clean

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

# Red lines 6, 12, 13, 14 and 16: see docs/security/red-lines.md.
# cargo-deny: `cargo install cargo-deny --locked` (needs a recent stable Rust).
guard:
	bash scripts/check-no-forbidden-files.sh
	bash scripts/claims-lint.sh
	@command -v cargo-deny >/dev/null || { echo "cargo-deny is not installed: cargo install cargo-deny --locked"; exit 1; }
	cargo deny check

# Offline: every id a crosswalk refers to must exist (docs/crosswalks.md).
crosswalk:
	cargo run --locked --quiet -- taxonomy crosswalk-check

# Offline: the Chile regime map must validate (Patch 17).
regime:
	cargo run --locked --quiet -- regime validate

check: lint test crosswalk regime guard

# Every synthetic demo, built from this checkout. Fails if any of them stops working,
# including if shredding stops working (Patch 07).
demo:
	cargo build --locked --quiet
	NANCY=./target/debug/nancy bash examples/demo_all.sh

doctor:
	cargo run --locked --quiet -- doctor

clean:
	cargo clean
	rm -rf build dist
