# START HERE

Welcome to Nancy. This folder is the build guide. You will work through numbered patches, one branch and one pull request each.

## How to use this starter

```bash
unzip nancy-starter.zip
cd nancy
git init -b main
# create the empty repo "nancy" on GitHub first, then:
git remote add origin git@github.com:<your-user>/nancy.git
make setup && make check
git add . && git commit -m "chore: import Nancy starter"
git push -u origin main
```

Then open [`patches/PATCH-00-bootstrap.md`](patches/PATCH-00-bootstrap.md) and continue in order.

## Reading order

0. `STATUS.md`: what is done, partly done and not started, and the plan for the fellowship. Read this first if you are new.
1. `01-project-brief.md`: what we build and why, and what we deliberately reuse.
2. `02-architecture.md`: components, trust boundaries, data classes.
3. `03-working-agreements.md`: rules for working, including the AI rule.
4. `04-schedule-to-LOI.md`: a day-by-day plan to the Letter of Intent.
5. `research/verified-facts.md`: what was checked, what was not, and what conflicts.
6. `open-questions-for-kamanau.md`: decisions that are not ours to make.
7. `patches/`: the build, in order.

Running Nancy, or taking it over: [`operations/`](operations/README.md), [`guides/users/`](guides/users/README.md), [`handover.md`](handover.md), [`release.md`](release.md).

## Two tracks

- **LOI track (Patches 00 to 10):** a credible prototype on synthetic and public data. Target: your LOI date.
- **Fellowship-year track (Patches 11 to 20):** the rest, mostly after Kamanau input. Do not start these before the LOI is sent.

## Working with your AI assistant

When you are stuck, paste: the patch number, the step, the exact command, and the full error. Ask for design review before you write big pieces of code. Do not ask the assistant to write your LOI answers. See the AI rule in `03-working-agreements.md`.

## What to do when a fact in these docs is wrong

Docs were written from research on 30 Nov 2026. Several items are marked unverified. Patch 01 is a verification sprint. When you find a mismatch, fix `research/verified-facts.md` first, then the docs that depend on it.
