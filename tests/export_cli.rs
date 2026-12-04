// SPDX-License-Identifier: AGPL-3.0-or-later
//! `nancy export` (Patch 19). The case records are the shipped public ones. Every value a person
//! would write is SYNTHETIC test text and says so; none of it is a finding about those cases.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::Value;
use tempfile::TempDir;

const CASES: [(&str, &str); 3] = [
    ("emotiv-insight-neural-data", "hazard"),
    ("roblox-persona-facial-age-check", "other"),
    ("worldcoin-iris-scan-17-year-old", "incident"),
];

fn nancy(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_nancy"))
        .args(args)
        .output()
        .unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn sheet(case: &str, severity: &str) -> String {
    format!(
        "case: {case}\n\
         ai_system_involved: involved\n\
         title: SYNTHETIC title\n\
         description: SYNTHETIC description\n\
         ai_relation: SYNTHETIC relation\n\
         severity: {{ value: {severity}, specify: SYNTHETIC reason }}\n\
         harm_types:\n  - {{ value: human_or_fundamental_rights }}\n"
    )
}

struct Rig {
    dir: TempDir,
    export: PathBuf,
}

impl Rig {
    /// A copy of the shipped mapping, with filled synthetic sheets and submitter.
    fn new() -> Rig {
        let dir = tempfile::tempdir().unwrap();
        let export = dir.path().join("export");
        fs::create_dir_all(export.join("records")).unwrap();
        fs::copy("export/oecd/mapping.yaml", export.join("mapping.yaml")).unwrap();
        fs::write(
            export.join("submitter.yaml"),
            "organisation: SYNTHETIC organisation\nrole: SYNTHETIC role\n",
        )
        .unwrap();
        let rig = Rig { dir, export };
        for (case, severity) in CASES {
            rig.write_sheet(case, &sheet(case, severity));
        }
        rig
    }

    fn write_sheet(&self, case: &str, yaml: &str) {
        fs::write(self.export.join(format!("records/{case}.yaml")), yaml).unwrap();
    }

    fn path(&self, name: &str) -> String {
        self.dir.path().join(name).display().to_string()
    }

    fn run(&self, args: &[&str]) -> Output {
        let mut all = vec!["export"];
        all.extend_from_slice(args);
        all.extend_from_slice(&["--export", self.export.to_str().unwrap()]);
        nancy(&all)
    }

    fn ledger(&self) -> String {
        let ledger = self.path("approvals.ledger.jsonl");
        if !Path::new(&ledger).exists() {
            assert!(nancy(&["ledger", "init", &ledger]).status.success());
        }
        ledger
    }

    fn digest(&self, case: &str) -> String {
        let out = self.run(&["preview", case]);
        assert!(out.status.success(), "{}", text(&out.stderr));
        let err = text(&out.stderr);
        err.split("--digest ").nth(1).unwrap().trim().to_string()
    }

    fn approve(&self, case: &str, role: &str, digest: &str, out: &str) -> Output {
        let ledger = self.ledger();
        self.run(&[
            "approve", case, "--ledger", &ledger, "--role", role, "--digest", digest, "--out", out,
        ])
    }

    fn write(&self, case: &str, approval: &str, out: &str) -> Output {
        let ledger = self.ledger();
        self.run(&[
            "write",
            case,
            "--ledger",
            &ledger,
            "--approval",
            approval,
            "--out",
            out,
        ])
    }

    /// The `value` of each criterion in a preview.
    fn criteria(&self, case: &str) -> Value {
        let out = self.run(&["preview", case]);
        assert!(out.status.success(), "{}", text(&out.stderr));
        let value: Value = serde_json::from_slice(&out.stdout).unwrap();
        value["record"]["criteria"].clone()
    }
}

#[test]
fn every_public_case_exports_to_a_record_that_fits_the_field_list() {
    let rig = Rig::new();
    let ledger_file = rig.ledger();
    // If a case is added to the public set, this test must learn about it.
    let public = fs::read_dir("cases/public")
        .unwrap()
        .filter(|e| e.as_ref().unwrap().path().extension() == Some("yaml".as_ref()))
        .count();
    assert_eq!(public, CASES.len());

    for (case, _) in CASES {
        let approval = rig.path(&format!("{case}.approval.json"));
        let record = rig.path(&format!("{case}.json"));
        let out = rig.approve(case, "lawyer", &rig.digest(case), &approval);
        assert!(out.status.success(), "{}", text(&out.stderr));
        let out = rig.write(case, &approval, &record);
        assert!(out.status.success(), "{}", text(&out.stderr));
        let out = rig.run(&["validate", &record]);
        assert!(out.status.success(), "{}", text(&out.stderr));

        let value: Value = serde_json::from_slice(&fs::read(&record).unwrap()).unwrap();
        for id in ["c01", "c02", "c03", "c04", "c07", "c10", "c11"] {
            assert_eq!(value["record"]["criteria"][id]["mandatory"], true, "{id}");
        }
        assert_eq!(
            value["record"]["framework"]["list_verification"],
            "secondary"
        );
        assert_eq!(value["approval"]["approver_role"], "lawyer");
    }
    // Three approvals are in the ledger and it still verifies, by both verifiers' rules.
    let ledger = fs::read_to_string(&ledger_file).unwrap();
    assert_eq!(ledger.matches("\"export_approved\"").count(), 3);
    assert!(nancy(&["ledger", "verify", &ledger_file]).status.success());
}

#[test]
fn extension_fields_and_caveats_travel_as_additional_information() {
    let rig = Rig::new();
    let criteria = rig.criteria("roblox-persona-facial-age-check");
    let extra = &criteria["c29"]["value"];
    for axis in [
        "data_layer",
        "permanence",
        "consent_quality",
        "regime",
        "remedy_status",
    ] {
        assert!(extra["nancy_extension_fields"][axis].is_object(), "{axis}");
    }
    assert_eq!(extra["information_level"], "limited");
    assert_eq!(
        extra["nancy_coding_behind_other_criteria"]["harm_type"]["note"],
        "As alleged in the petition, not a finding."
    );
    assert!(!extra["open_questions"].as_array().unwrap().is_empty());
    assert_eq!(criteria["c14"]["value"][0]["id"], "children");
    assert_eq!(criteria["c07"]["value"].as_array().unwrap().len(), 2);
}

#[test]
fn each_missing_mandatory_value_blocks_with_a_message_that_names_it() {
    let rig = Rig::new();
    let case = "emotiv-insight-neural-data";
    let full = sheet(case, "hazard");
    for (field, criterion) in [
        ("title:", "c01"),
        ("description:", "c02"),
        ("ai_relation:", "c03"),
        ("severity:", "c10"),
    ] {
        let without: String = full
            .lines()
            .filter(|line| !line.starts_with(field))
            .map(|line| format!("{line}\n"))
            .collect();
        rig.write_sheet(case, &without);
        let out = rig.run(&["preview", case]);
        assert!(!out.status.success(), "{field}");
        assert!(out.stdout.is_empty(), "nothing is exported when blocked");
        let err = text(&out.stderr);
        assert!(
            err.contains(criterion) && err.contains("(mandatory)"),
            "{err}"
        );
    }
    let without_harm = full.split("harm_types:").next().unwrap();
    rig.write_sheet(case, without_harm);
    assert!(text(&rig.run(&["preview", case]).stderr).contains("c11 Harm type"));

    rig.write_sheet(case, &full);
    fs::write(rig.export.join("submitter.yaml"), "organisation: TODO\n").unwrap();
    assert!(text(&rig.run(&["preview", case]).stderr).contains("c04"));
}

#[test]
fn a_blank_sheet_blocks_all_mandatory_judgements() {
    let rig = Rig::new();
    let case = "emotiv-insight-neural-data";
    rig.write_sheet(case, &format!("case: {case}\ntitle: null\n"));
    fs::remove_file(rig.export.join("submitter.yaml")).unwrap();
    let out = rig.run(&["check", case]);
    assert!(!out.status.success());
    let stdout = text(&out.stdout);
    for id in ["c01", "c02", "c03", "c04", "c10", "c11"] {
        assert!(stdout.contains(id), "{id}: {stdout}");
    }
    assert!(stdout.contains("0 of 1 ready"), "{stdout}");
}

#[test]
fn values_that_do_not_fit_are_refused() {
    let rig = Rig::new();
    let case = "emotiv-insight-neural-data";
    let full = sheet(case, "hazard");
    for (from, to, expect) in [
        ("value: hazard", "value: incident", "does not fit"),
        (
            "value: human_or_fundamental_rights",
            "value: privacy",
            "is not a value",
        ),
        (
            "value: human_or_fundamental_rights",
            "value: other",
            "needs `specify`",
        ),
        (
            "involved: involved",
            "involved: unclear",
            "not reported as an AI incident",
        ),
        (
            "title: SYNTHETIC title",
            "organisations: [SYNTHETIC person]",
            "may only name",
        ),
        ("title:", "titel:", "titel"),
        ("case: emotiv", "case: other-emotiv", "`case` must be"),
    ] {
        rig.write_sheet(case, &full.replacen(from, to, 1));
        let out = rig.run(&["preview", case]);
        assert!(!out.status.success(), "{to}");
        let err = text(&out.stderr);
        assert!(err.contains(expect), "{to}: {err}");
    }
}

#[test]
fn nothing_is_written_without_a_matching_approval_in_the_ledger() {
    let rig = Rig::new();
    let case = "emotiv-insight-neural-data";
    let ledger = rig.ledger();
    let before = fs::read(&ledger).unwrap();
    let approval = rig.path("approval.json");
    let out_file = rig.path("record.json");

    // A wrong digest and the `system` role write nothing at all.
    let out = rig.approve(case, "lawyer", &"0".repeat(64), &approval);
    assert!(!out.status.success());
    let digest = rig.digest(case);
    let out = rig.approve(case, "system", &digest, &approval);
    assert!(text(&out.stderr).contains("cannot approve"));
    assert_eq!(fs::read(&ledger).unwrap(), before);
    assert!(!Path::new(&approval).exists());

    assert!(rig
        .approve(case, "custodian", &digest, &approval)
        .status
        .success());

    // The approval is for one case only.
    let out = rig.write("worldcoin-iris-scan-17-year-old", &approval, &out_file);
    assert!(!out.status.success());

    // Changing the role in the file breaks the commitment.
    let forged = rig.path("forged.json");
    let original = fs::read_to_string(&approval).unwrap();
    fs::write(&forged, original.replace("custodian", "lawyer")).unwrap();
    let out = rig.write(case, &forged, &out_file);
    assert!(text(&out.stderr).contains("no entry that backs"));

    // An approval that is in another ledger does not count.
    let other = rig.path("other.ledger.jsonl");
    assert!(nancy(&["ledger", "init", &other]).status.success());
    let out = rig.run(&[
        "write",
        case,
        "--ledger",
        &other,
        "--approval",
        &approval,
        "--out",
        &out_file,
    ]);
    assert!(!out.status.success());

    // A changed record needs a new approval.
    rig.write_sheet(case, &sheet(case, "serious_hazard"));
    let out = rig.write(case, &approval, &out_file);
    assert!(text(&out.stderr).contains("changed since it was approved"));
    assert!(!Path::new(&out_file).exists());
}

#[test]
fn only_public_cases_can_be_exported_and_there_is_no_iso_export() {
    let rig = Rig::new();
    let out = rig.run(&["preview", "a-reporter-record"]);
    assert!(text(&out.stderr).contains("not a public case"));
    let out = rig.run(&["preview", CASES[0].0, "--format", "iso-25870"]);
    assert!(!out.status.success());
    assert!(out.stdout.is_empty());
    assert!(text(&out.stderr).contains("not published"));
}

#[test]
fn a_record_with_a_mandatory_criterion_removed_does_not_validate() {
    let rig = Rig::new();
    let preview = rig.run(&["preview", CASES[0].0]);
    let mut value: Value = serde_json::from_slice(&preview.stdout).unwrap();
    value["record"]["criteria"]
        .as_object_mut()
        .unwrap()
        .remove("c02");
    value["record"]["criteria"]["c99"] = serde_json::json!({ "value": "x" });
    let file = rig.path("broken.json");
    fs::write(&file, value.to_string()).unwrap();
    let out = rig.run(&["validate", &file]);
    assert!(!out.status.success());
    let err = text(&out.stderr);
    assert!(err.contains("c02: mandatory criterion is missing"), "{err}");
    assert!(err.contains("c99: not a criterion"), "{err}");
}

#[test]
fn the_shipped_sheets_and_mapping_load() {
    // Blocked or ready depends on what a person has filled in; neither may be a load error.
    let out = nancy(&["export", "check"]);
    let stdout = text(&out.stdout);
    for (case, _) in CASES {
        assert!(stdout.contains(case), "{stdout}\n{}", text(&out.stderr));
    }
    assert!(!stdout.contains("unknown field"), "{stdout}");
}
