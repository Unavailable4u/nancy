// SPDX-License-Identifier: AGPL-3.0-or-later
//! `nancy aggregate ...` end to end: the compiled binary, real files, real exit codes. Synthetic
//! records only. The records are promoted through the library; the commands under test run as
//! the binary, with the KEK in a file of its own, as in use.

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use common::scratch;
use nancy::ledger::{ActorRole, CaseId, EventType, Ledger};
use nancy::lifecycle::record_transition;
use nancy::promotion::{Form, Gate};
use nancy::shred::{Kek, KeyStore, PayloadStore};
use nancy::taxonomy::build::{compile, CompiledTaxonomy};
use serde_json::{json, Value};

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_nancy"))
        .args(args)
        .output()
        .unwrap()
}

fn text(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

fn root(path: &str) -> String {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(path)
        .to_str()
        .unwrap()
        .to_string()
}

struct Rig {
    dir: tempfile::TempDir,
    ledger: PathBuf,
    keystore: PathBuf,
    payloads: PathBuf,
    kek: PathBuf,
    taxonomy: CompiledTaxonomy,
}

impl Rig {
    fn new() -> Rig {
        let dir = scratch();
        let ledger = dir.path().join("t.ledger.jsonl");
        let kek_dir = dir.path().join("kek");
        fs::create_dir(&kek_dir).unwrap();
        let rig = Rig {
            ledger,
            keystore: dir.path().join("keys"),
            payloads: dir.path().join("payloads"),
            kek: kek_dir.join("t.kek"),
            taxonomy: compile(Path::new("taxonomy/v0")).unwrap(),
            dir,
        };
        assert!(run(&["ledger", "init", rig.ledger.to_str().unwrap()])
            .status
            .success());
        let mut init = vec!["shred", "init"];
        init.extend(rig.stores());
        assert!(run(&init).status.success());
        rig
    }

    fn stores(&self) -> Vec<&str> {
        vec![
            "--keystore",
            self.keystore.to_str().unwrap(),
            "--payloads",
            self.payloads.to_str().unwrap(),
            "--kek",
            self.kek.to_str().unwrap(),
        ]
    }

    /// Promote `n` synthetic records through the library.
    fn promote(&self, n: usize) {
        let ledger = Ledger::open(&self.ledger);
        let keys = KeyStore::open(&self.keystore, Kek::load(&self.kek).unwrap()).unwrap();
        let payloads = PayloadStore::open(&self.payloads).unwrap();
        let gate = Gate::new(&ledger, &keys, &payloads, &self.taxonomy);
        for i in 0..n {
            let case = CaseId::random().unwrap();
            for event in [EventType::Reported, EventType::Triaged] {
                record_transition(&ledger, &keys, &payloads, case, event, ActorRole::Custodian)
                    .unwrap();
            }
            let (harm, context, group) = match i % 4 {
                0 | 1 => ("surveillance", "workplace", "worker"),
                2 => ("commercialization", "research", "adult_consumer"),
                _ => ("breach_or_hacking", "education", "minor"),
            };
            let promoted = [
                json!({}),
                json!({"overrides": ["rare_combination"]}),
                json!({"acknowledged": ["minor"]}),
                json!({"acknowledged": ["minor"], "overrides": ["rare_combination"]}),
            ]
            .into_iter()
            .any(|mut decision| {
                decision["second_approval"] = json!({"role": "custodian"});
                let value = json!({
                    "occurred_period": "2026-03", "affected_group": [group],
                    "consent_quality": ["bundled_in_terms"], "context": [context],
                    "data_layer": ["derived_metric"], "harm_status": ["realized"],
                    "harm_type": [harm], "permanence": ["functional"], "regime": ["law_19628"],
                    "remedy_status": ["none_sought"], "right_affected": ["mental_privacy"],
                    "checklist": {"public_matter": "no", "small_employer": "no",
                                  "unique_public_timing": "no"},
                    "decision": decision
                });
                let parsed = Form::parse(&self.taxonomy, &value).unwrap();
                gate.promote(case, ActorRole::Recipient, &parsed).is_ok()
            });
            assert!(promoted, "record {i} could not be promoted");
        }
    }

    fn out(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    fn build(&self, out: &Path, extra: &[&str]) -> Output {
        let tax = root("taxonomy/v0");
        let mut args = vec!["aggregate", "build", self.ledger.to_str().unwrap()];
        args.extend(self.stores());
        args.extend(["--taxonomy", &tax, "--out", out.to_str().unwrap()]);
        args.extend(extra);
        run(&args)
    }
}

fn release(path: &Path) -> Value {
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn a_small_dataset_publishes_nothing_and_says_so() {
    let rig = Rig::new();
    rig.promote(6);
    let out = rig.out("r.json");
    let result = rig.build(&out, &[]);
    assert!(result.status.success(), "{}", text(&result));
    let r = release(&out);
    assert!(r["records"].is_null(), "fewer than k records: no total");
    assert!(r["axes"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|a| a["cells"].as_array().unwrap())
        .all(|c| c["count"].is_null()));
    assert!(text(&result).contains("DRAFT"));
}

#[test]
fn a_release_has_no_cell_below_k_is_a_draft_and_repeats_byte_for_byte() {
    let rig = Rig::new();
    rig.promote(60);
    let (a, b) = (rig.out("a.json"), rig.out("b.json"));
    let first = rig.build(&a, &[]);
    assert!(first.status.success(), "{}", text(&first));
    assert!(rig.build(&b, &[]).status.success());
    assert_eq!(fs::read(&a).unwrap(), fs::read(&b).unwrap());

    let r = release(&a);
    assert_eq!(r["publishable"], json!(false));
    assert_eq!(r["records"], json!(60));
    let k = r["k"].as_u64().unwrap();
    let mut shown = 0;
    for cell in r["axes"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|a| a["cells"].as_array().unwrap())
    {
        if let Some(n) = cell["count"].as_u64() {
            shown += 1;
            assert!(n >= k, "a published cell is below k");
        }
    }
    assert!(shown > 0, "60 records should publish something");
    let all = fs::read_to_string(&a).unwrap();
    assert!(!all.contains('%') && !all.contains("percent"));
    assert!(text(&first).contains("DRAFT"));
}

#[test]
fn k_can_be_raised_and_not_lowered() {
    let rig = Rig::new();
    rig.promote(60);
    let (low, high) = (rig.out("low.json"), rig.out("high.json"));
    assert!(rig.build(&low, &["--k", "2"]).status.success());
    assert!(rig.build(&high, &["--k", "15"]).status.success());
    assert_eq!(
        release(&low)["k"],
        json!(10),
        "--k 2 must not lower the default"
    );
    assert_eq!(release(&high)["k"], json!(15));
}

#[test]
fn a_release_that_would_undo_an_earlier_one_is_refused_and_nothing_is_written() {
    let rig = Rig::new();
    rig.promote(60);
    let (first, second) = (rig.out("first.json"), rig.out("second.json"));
    assert!(rig.build(&first, &[]).status.success());
    rig.promote(3);
    let refused = rig.build(&second, &["--previous", first.to_str().unwrap()]);
    assert_eq!(refused.status.code(), Some(1), "{}", text(&refused));
    assert!(text(&refused).contains("refused"));
    assert!(!second.exists(), "a refused release wrote a file");
    // The same refusal from the standalone check.
    assert!(rig.build(&second, &[]).status.success());
    let check = run(&[
        "aggregate",
        "check",
        first.to_str().unwrap(),
        second.to_str().unwrap(),
    ]);
    assert_eq!(check.status.code(), Some(1), "{}", text(&check));
    // A release against itself is fine.
    let same = run(&[
        "aggregate",
        "check",
        first.to_str().unwrap(),
        first.to_str().unwrap(),
    ]);
    assert!(same.status.success(), "{}", text(&same));
}

#[test]
fn a_file_that_is_not_a_release_is_refused_without_quoting_it() {
    let rig = Rig::new();
    let bad = rig.out("bad.json");
    fs::write(&bad, "{\"secret\": \"marker-text\"}").unwrap();
    let out = run(&[
        "aggregate",
        "check",
        bad.to_str().unwrap(),
        bad.to_str().unwrap(),
    ]);
    assert_eq!(out.status.code(), Some(1));
    assert!(!text(&out).contains("marker-text"));
}

#[test]
fn the_report_is_a_bilingual_draft_with_limits_and_public_cases() {
    let rig = Rig::new();
    rig.promote(60);
    let release_path = rig.out("r.json");
    assert!(rig.build(&release_path, &[]).status.success());
    let out_dir = rig.out("report");
    let result = run(&[
        "aggregate",
        "report",
        release_path.to_str().unwrap(),
        "--taxonomy",
        &root("taxonomy/v0"),
        "--regime",
        &root("regime"),
        "--cases",
        &root("cases/public"),
        "--out",
        out_dir.to_str().unwrap(),
    ]);
    assert!(result.status.success(), "{}", text(&result));
    let en = fs::read_to_string(out_dir.join("report.draft.en.md")).unwrap();
    let es = fs::read_to_string(out_dir.join("report.draft.es.md")).unwrap();
    for (page, words) in [
        (
            &en,
            [
                "DRAFT. NOT FOR PUBLICATION.",
                "Findings",
                "Method",
                "Limits",
                "Gaps by regime",
                "Recommendations",
                "Appendix",
            ],
        ),
        (
            &es,
            [
                "BORRADOR. NO PUBLICAR.",
                "Hallazgos",
                "Método",
                "Límites",
                "Vacíos por régimen",
                "Recomendaciones",
                "Apéndice",
            ],
        ),
    ] {
        for word in words {
            assert!(page.contains(word), "missing {word}");
        }
        assert!(!page.contains('%'), "a percentage in the report");
    }
    assert!(es.contains("ningún lector nativo"));
    // No regime row is reviewed, so no gap is listed, and the report says why.
    assert!(en.contains("No row of the Chile regime map has been reviewed"));
    // The public cases are listed.
    assert!(en.contains("emotiv-insight-neural-data"));
    // The same release gives the same report.
    let again = rig.out("report2");
    assert!(run(&[
        "aggregate",
        "report",
        release_path.to_str().unwrap(),
        "--taxonomy",
        &root("taxonomy/v0"),
        "--regime",
        &root("regime"),
        "--cases",
        &root("cases/public"),
        "--out",
        again.to_str().unwrap(),
    ])
    .status
    .success());
    assert_eq!(
        fs::read(again.join("report.draft.en.md")).unwrap(),
        en.as_bytes()
    );
}

#[test]
fn a_report_is_refused_for_a_release_that_publishes_a_small_cell() {
    let rig = Rig::new();
    let forged = rig.out("forged.json");
    let tax = compile(Path::new("taxonomy/v0")).unwrap();
    let mut r = nancy::aggregate::release(&nancy::aggregate::count(&tax, &[]), &tax.version, 10);
    r.axes[0].cells[0].count = Some(3);
    fs::write(&forged, r.to_json()).unwrap();
    let out = run(&[
        "aggregate",
        "report",
        forged.to_str().unwrap(),
        "--taxonomy",
        &root("taxonomy/v0"),
        "--regime",
        &root("regime"),
        "--cases",
        &root("cases/public"),
        "--out",
        rig.out("never").to_str().unwrap(),
    ]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    assert!(!rig.out("never").exists());
}
