# GlobaLeaks questionnaire import: what was and was not tested (Patch 05)

`nancy taxonomy build` writes `globaleaks/questionnaire.json`. It is **experimental**. This note says exactly how far it was checked, so nobody reads more into it than is there.

## Checked

- **Shape, against the source.** The key sets of the questionnaire, step, field and option objects were compared with the request validators in GlobaLeaks `backend/globaleaks/rest/requests.py` (`AdminQuestionnaireDescRaw`, `AdminStepDescRaw`, `AdminFieldDescRaw`, `AdminFieldOptionDescRaw`) and with the sample questionnaire `backend/globaleaks/tests/data/questionnaires/valid.json`, at commit `efa0161` (the commit Patch 01 read). The test `questionnaire_keys_match_what_globaleaks_requires` fails if the generator stops producing exactly those keys.
- **Field types.** Only `checkbox` (an axis: several values may apply) and `textarea` (the free-text field) are used; both are in GlobaLeaks' `field_type_regexp`.
- **Ids.** Every id in the file is empty, so GlobaLeaks creates its own on import. This was read from the handler code (`handlers/admin/questionnaire.py`, `step.py`, `field.py`), not observed.
- **No identity field, one free-text field.** Tested in `tests/taxonomy_build.rs`.

## Not checked

- **The file has not been imported into a running GlobaLeaks instance**, and it has not been run through GlobaLeaks' own Python validators. The session that built this patch could not run the GlobaLeaks backend code. The acceptance item "GlobaLeaks questionnaire loads" is therefore **not met yet**; it needs one person to do the import below on a local instance and record the result here.
- Whether the admin UI's import button accepts a file whose ids are empty (the handler code suggests it does; the client code was only skimmed).
- How GlobaLeaks displays 66 options across 10 steps to a reporter, and whether the Spanish text shows when the reporter's language is Spanish.
- The Spanish text, including the warning on the free-text field, has no native-speaker review.

## To finish the check (about 15 minutes)

1. Follow `docs/research/globaleaks-local-setup.md` to start a local GlobaLeaks instance.
2. `cargo run -- taxonomy build --out build`.
3. Sign in as the administrator, open Questionnaires, select Import, choose `build/globaleaks/questionnaire.json`.
4. Open the imported questionnaire. Expect 11 steps: 10 axes (each one checkbox field) and one text step.
5. Attach it to a test context, open the public submission form in English and in Spanish, and fill it in with fake data.
6. Record here: the GlobaLeaks version, whether the import succeeded, and any error text exactly as shown. If it failed, the generator's key sets (see the test above) are the first place to look.

If the import does fail and cannot be fixed quickly, outputs 1 to 3 (schema, docs, Uwazi CSVs) still stand on their own, as Patch 05 says.

## Design choices worth a second look

- One `checkbox` per axis, because a record may carry several values on an axis. If the intake team prefers a single choice for some axes, change that axis's field type to `selectbox` in `globaleaks_questionnaire`.
- No field is required, so a reporter can leave an axis empty ("the record does not say"), as in the incident schema.
- GlobaLeaks does not store the taxonomy term id. A recipient maps an answer back to a term by its label when promoting a record by hand (Patch 13). The compiler refuses a taxonomy whose active labels repeat within an axis, so that mapping is unambiguous.
