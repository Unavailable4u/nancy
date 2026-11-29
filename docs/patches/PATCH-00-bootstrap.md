# PATCH 00: Bootstrap

**Track:** LOI · **Estimate:** 0.5 day · **Depends on:** none · **Branch:** `main` (first commit), then `patch/00-license`

## Goal
A clean repo on GitHub with working tooling, green CI and a chosen licence.

## Why it matters
Reviewers look at repo hygiene first. Every later patch relies on `make check` and CI.

## Steps

1. Install system packages (Ubuntu 22.04 or 24.04):
   ```bash
   sudo apt update
   sudo apt install -y git python3 python3-venv python3-pip build-essential jq curl
   python3 --version        # need 3.11 or newer; Ubuntu 24.04 gives 3.12
   ```
2. Unzip, init and push (see `docs/00-START-HERE.md`). Create the GitHub repo empty (no README) so the first push is clean.
3. Create the environment and run checks:
   ```bash
   make setup
   source .venv/bin/activate
   make check
   nancy doctor
   ```
4. Install pre-commit hooks:
   ```bash
   pre-commit install
   pre-commit autoupdate      # refresh pins
   pre-commit run --all-files
   ```
5. Set up SSH key for GitHub if needed (`ssh-keygen -t ed25519`, add the public key in GitHub settings).
6. Confirm CI is green on the first push (Actions tab).
7. Branch `patch/00-license`. Read `docs/decisions/ADR-0001-licensing.md`, decide, fill in the Decision section, and add:
   - `LICENSE` (code) and `LICENSE-CONTENT` (taxonomy and docs), using the official texts from the licence websites.
   - A `license` field in `pyproject.toml` (SPDX identifier).
   - An SPDX header line in each `.py` file.
8. Add a branch rule on `main` if you like: require PR and passing CI.
9. Create a `docs/research/third-party-licenses.md` listing each dependency and its licence (start with the five in `pyproject.toml`).
10. Set a real contact in `SECURITY.md` (a dedicated address).

## Deliverables
- Repo live with CI green.
- ADR-0001 accepted; licence files in place.
- Pre-commit working locally.

## Acceptance checklist
- [ ] `make check` passes locally and in CI
- [ ] `pre-commit run --all-files` passes
- [ ] ADR-0001 has a Decision and date
- [ ] `LICENSE` and `LICENSE-CONTENT` exist; `pyproject.toml` has a licence
- [ ] No secrets or personal data committed (`git log -p | grep -i key` finds nothing real)

## Tests to write
None new. Keep `tests/test_cli.py` passing.

## Commit and PR
`chore: bootstrap repo and tooling`, then `docs: accept ADR-0001 licensing`.

## Pitfalls
- Do not copy GlobaLeaks or Open Terms Archive code into the repo before the licence decision is made and compatibility checked.
- If `python3 -m venv` fails on Ubuntu, install `python3-venv`.

## If you are stuck
Paste the failing command and the full output.
