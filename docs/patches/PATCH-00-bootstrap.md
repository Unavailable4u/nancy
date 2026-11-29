# PATCH 00: Bootstrap

**Track:** LOI · **Estimate:** 0.5 day · **Depends on:** none · **Branch:** `main` (first commit), then `patch/00-license`

## Goal
A clean repo on GitHub with working tooling, green CI and a chosen licence.

## Why it matters
Reviewers look at repo hygiene first. Every later patch relies on `make check` and CI.

## Steps

1. Install system packages and Rust (Ubuntu 22.04 or 24.04, including WSL2):
   ```bash
   sudo apt update
   sudo apt install -y git build-essential jq curl
   curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh   # accept defaults, then restart the shell
   rustc --version && cargo --version
   ```
   Do not use the `rustc`/`cargo` apt packages: they lag behind and current crates will not build with them.
2. Unzip, init and push (see `docs/00-START-HERE.md`). Create the GitHub repo empty (no README) so the first push is clean.
3. Install the toolchain and run checks:
   ```bash
   make setup
   make check
   cargo run -- doctor
   ```
4. Install pre-commit hooks (pre-commit is a standalone dev tool, not project code):
   ```bash
   sudo apt install -y pre-commit      # or: pipx install pre-commit
   pre-commit install
   pre-commit autoupdate      # refresh pins
   pre-commit run --all-files
   ```
5. Set up SSH key for GitHub if needed (`ssh-keygen -t ed25519`, add the public key in GitHub settings).
6. Confirm CI is green on the first push (Actions tab).
7. Branch `patch/00-license`. Read `docs/decisions/ADR-0001-licensing.md`, decide, fill in the Decision section, and add:
   - `LICENSE` (code) and `LICENSE-CONTENT` (taxonomy and docs), using the official texts from the licence websites.
   - A `license` field in `Cargo.toml` (SPDX identifier).
   - An SPDX header line in each `.rs` file.
8. Add a branch rule on `main` if you like: require PR and passing CI.
9. Create a `docs/research/third-party-licenses.md` listing each dependency and its licence (start with the direct dependencies in `Cargo.toml`; `cargo tree --depth 1` lists them, and `cargo deny check licenses` can audit the full tree).
10. Set a real contact in `SECURITY.md` (a dedicated address).

## Deliverables
- Repo live with CI green.
- ADR-0001 accepted; licence files in place.
- Pre-commit working locally.

## Acceptance checklist
- [ ] `make check` passes locally and in CI
- [ ] `pre-commit run --all-files` passes
- [ ] ADR-0001 has a Decision and date
- [ ] `LICENSE` and `LICENSE-CONTENT` exist; `Cargo.toml` has a licence
- [ ] No secrets or personal data committed (`git log -p | grep -i key` finds nothing real)

## Tests to write
None new. Keep `tests/cli.rs` and the unit tests in `src/cli.rs` passing.

## Commit and PR
`chore: bootstrap repo and tooling`, then `docs: accept ADR-0001 licensing`.

## Pitfalls
- Do not copy GlobaLeaks or Open Terms Archive code into the repo before the licence decision is made and compatibility checked.
- If linking fails with `linker 'cc' not found`, install `build-essential`.
- Commit `Cargo.lock` and keep using `--locked`; an unlocked build can silently pick newer dependency versions.

## If you are stuck
Paste the failing command and the full output.
