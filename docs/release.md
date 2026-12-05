# Release and archive procedure

For the maintainer. [`scripts/make-release.sh`](../scripts/make-release.sh) builds the files; **a person does everything that publishes**. Written in Patch 20.

> **Status: no release has been tagged, published or archived, and there is no DOI.**

## 1. Before the first release

- [ ] **Turn on private vulnerability reporting.** A repository owner or administrator does this in the repository's settings ([GitHub's instructions](https://docs.github.com/en/code-security/how-tos/report-and-fix-vulnerabilities/configure-vulnerability-reporting/configure-for-a-repository)). Then, from a **different** account, open the link in [SECURITY.md](../SECURITY.md), send a test report, and check that the security contact is notified. Only after this is the disclosure policy "live with a real contact".
- [ ] Name the security contact and a deputy in the [role register](operations/README.md#role-register-copy-this-fill-it-in-keep-it-outside-git), and have them watch the repository's security alerts.
- [ ] Require pull requests and passing CI on `main`.
- [ ] **Permission to publish** (open questions 13 and 65). An archived dataset cannot be reliably recalled. Two of the three public cases involve a minor (not named). Kamanau and a lawyer decide whether each case goes in.
- [ ] Authors: add people to `CITATION.cff` only with their agreement.
- [ ] Decide whether to wait for the [independent review](security/independent-review.md). A release before it must say, as the notes below do, that none has taken place.

## 2. Reserve the DOI
On [Zenodo](https://zenodo.org) (or another stable repository the host prefers), under an account the **host** controls, start a new upload and [reserve a DOI](https://help.zenodo.org/docs/deposit/describe-records/reserve-doi). Keep the draft: [deleting it loses the reserved DOI](https://help.zenodo.org/docs/deposit/create-new-upload/). Practise on Zenodo's sandbox first if this is new to you.

## 3. Prepare the commit
On a branch, through a pull request:
1. Set the version in `Cargo.toml` (then `cargo build` to update `Cargo.lock`) and in `CITATION.cff`.
2. Add `doi:` (the reserved one) and `date-released:` to `CITATION.cff`.
3. Finish the release notes in `docs/releases/vX.Y.Z.md`.
4. `make check` passes; `make demo` ends with `PASS`.

## 4. Build and check
On the merged commit, in a clean checkout:
```bash
bash scripts/make-release.sh               # writes dist/; refuses a changed tree or a used folder
cd dist && sha256sum -c SHA256SUMS
```
The script writes a source archive, a data archive (public cases, taxonomy, schemas, built files, licence, checksums) and `SHA256SUMS`. Unpack both and read the file lists: nothing private, no key or ledger file. Unpack the source archive on a clean machine and run `make setup && make demo`.

## 5. Tag
```bash
git tag -s v0.1.0 -m "Nancy 0.1.0"     # -a instead of -s if you have no signing key
git push origin v0.1.0
gh release create v0.1.0 dist/* --prerelease --title "Nancy 0.1.0" --notes-file docs/releases/v0.1.0.md
```
Never move or delete a published tag. A mistake gets a new version.

## 6. Archive
In the Zenodo draft: upload the **three files from `dist/`**; state both licences (code AGPL-3.0-or-later; taxonomy, cases and documentation CC BY 4.0); title and authors as in `CITATION.cff`; link the repository and the tag; paste the limits from the release notes into the description. Read it all, then publish. According to Zenodo's help pages, an owner can [delete a published record only for a limited time](https://help.zenodo.org/docs/deposit/manage-records) (30 days when read on 5 December 2026), so check before, not after.

If you use Zenodo's GitHub integration instead, note that a `.zenodo.json` file would [take the place of `CITATION.cff`](https://help.zenodo.org/docs/github/describe-software); the repository ships none on purpose.

## 7. After
- [ ] The DOI resolves; downloaded files match `SHA256SUMS`.
- [ ] Add the DOI to the README.
- [ ] Record version, commit, DOI and checksums in the operations log.
- [ ] Tick the Patch 20 box "Release archived with a DOI", with the DOI beside it.

## Later releases
A new version of the same Zenodo record, so one DOI covers all versions and each has its own. Before each: the [small-count re-check](security/data-protection-design.md#4-small-count-and-rare-case-rules) and the promotion overrides.
