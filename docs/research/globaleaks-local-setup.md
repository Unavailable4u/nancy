# GlobaLeaks local test instance

**Status: written from the repository's own docs, not yet run.** During Patch 01 the GlobaLeaks source was cloned and read, but no instance was started (running the backend from source was blocked in the research environment). Run these steps once, fix anything that differs, and record the result at the bottom. Patches 05, 12 and 13 reuse this.

**Local test instance only.** Use synthetic data. Never put a real report, a real recipient or a real password you use elsewhere into it.

## What was read

- Repository: `https://github.com/globaleaks/globaleaks-whistleblowing-software`, commit `efa0161` (20 Nov 2026), latest release tag `v5.0.101`.
- Docker instructions: `docker/Readme.md`. First-run wizard: `documentation/setup/initialization.rst`.

## Steps (Docker, from the project's own readme)

1. Make sure Docker works: `docker version`.
2. Start the container. The readme maps host ports 80 and 443 to container ports 8080 and 8443; for a local test use unprivileged host ports:
   ```bash
   docker run -d --name globaleaks-test \
     --platform linux/amd64 \
     -p 8080:8080 -p 8443:8443 \
     -v globaleaks-test-data:/var/globaleaks \
     --tmpfs /run/globaleaks:uid=1000,gid=1000,mode=0700 \
     globaleaks/globaleaks:latest
   ```
   Pin a version once it works, for example `globaleaks/globaleaks:5.0.101` (check that the tag exists on Docker Hub; the repo also has `v5.0.101-docker` style tags).
3. Open the site in a browser (`https://localhost:8443` or `http://localhost:8080`, whichever answers) and run the wizard. Its sections are: language, project name, administrator account, first recipient account, licence acceptance, done. Use throwaway names and passwords.
4. Write down: which URL worked, any browser warning, and the exact image tag.

## Things to check once it runs (feed the answers back into `verified-facts.md`)

1. **Export a questionnaire.** Admin → Questionnaires → the export button next to the default questionnaire. Save the JSON in `~/scratch/nancy-research/` (outside the repo). It comes from `GET /api/admin/questionnaires/<id>?multilang=1`.
2. **Re-import it.** Duplicate or rename the questionnaire in the JSON (change `name`), then use the **Import** button on the same page. The code path is `POST /api/admin/questionnaires?multilang=1`. If it fails, save the exact error; Patch 05 needs it for `globaleaks-import-notes.md`.
3. **Statuses.** Admin → Settings/Statuses: add a custom status and sub-status, reorder them, then change a report's status as the recipient. Then read the audit log (Admin → Audit log) and confirm an `update_report_status` entry appears with the status and sub-status ids.
4. **Roles.** Confirm how a recipient logs in (user name and password, optional 2FA) and that there is no API key page.
5. **Anonymous and identified reporting, custodian approval.** Check whether both modes exist and how a custodian approves identity access (still marked ⚠️ in the facts register).
6. **Spanish.** Switch the interface to Spanish and note any untranslated screens.

## Tear-down

```bash
docker rm -f globaleaks-test
docker volume rm globaleaks-test-data
```

## Run log

_Fill in after the first run: date, image tag, what differed from the steps above._
