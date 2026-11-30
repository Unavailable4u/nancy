# Uwazi thesaurus CSVs: what was and was not tested (Patch 05)

`nancy taxonomy build` writes one CSV per taxonomy axis under `uwazi/`. This note says how far they were checked.

## Checked

- **Format, against Uwazi's documentation and source.** The Uwazi page "Create and manage a thesaurus" (docs.uwazi.io) says: import from Settings > Thesauri > Edit, the Import button is disabled until the thesaurus has a name, the first row names the languages in full (`English`, `Spanish`), the delimiter is a comma or a semicolon, a hyphen prefix on every cell makes a child row, and the values `null`, `N/A` and `undefined` and empty cells are skipped. The importer source (`app/api/csv/importThesauri.ts`, `app/shared/sanitizationUtils.ts`) and its spec (`app/api/csv/specs/csvLoaderThesauri.spec.ts`) agree, and the spec also shows that values matching an existing one (ignoring case) are not duplicated and that the default-language column supplies the stored label.
- **What the generator does with that.** Header `English,Spanish`; one flat row per active term; a field is quoted when it holds a comma, semicolon, quote or line break (test `csv_quoting_survives_commas_quotes_and_semicolons_in_labels`); every file reads back, with an independent CSV reader, as exactly the active term labels (test `each_axis_gets_a_csv_that_reads_back_as_its_active_term_labels`). The compiler refuses labels that start with a hyphen, read `null`, `undefined` or `N/A`, or repeat within an axis ignoring case, because Uwazi would nest, drop or merge them.

## Not checked

- **No CSV has been imported into a running Uwazi instance.** The acceptance item "Uwazi CSV imported into a test instance" is therefore **not met yet**. Uwazi needs MongoDB and Elasticsearch; the session that built this patch did not stand one up.
- That the Spanish column shows when the instance's language is Spanish.
- The Spanish text has no native-speaker review.

## To finish the check

1. Start a local Uwazi (see Uwazi's own install guide), and turn on English and Spanish.
2. `cargo run -- taxonomy build --out build`.
3. For one axis (try `regime`, whose first label contains a comma): Settings > Thesauri, create a thesaurus, give it a name, select Import, choose `build/uwazi/regime.csv`.
4. Expect 8 values. Compare the English labels with `build/docs/taxonomy.en.md` and switch the interface to Spanish to compare with `taxonomy.es.md`.
5. Import the same file again and confirm nothing is duplicated.
6. Record the Uwazi version and the result here, with any error text exactly as shown.

## Limits worth knowing

- A thesaurus value has no field for the taxonomy term id, so the English label is the link back to the id. That is why the compiler insists that active labels are unique within an axis.
- One thesaurus per axis, each flat. If the case team wants "regime" grouped by country, that is a change to the taxonomy, not to the CSV.
