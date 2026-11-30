// SPDX-License-Identifier: MPL-2.0
// Copyright (c) 2026 Jonathan D.A. Jewell (hyperpolymath) <j.d.a.jewell@open.ac.uk>
//! `squabble verdict` as a binary: exit codes, output shape, fail-loud refusal.

use serde_json::Value;
use std::path::PathBuf;
use std::process::{Command, Output};

fn fixture(name: &str) -> Value {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/upstream/proven-cicd-w49/pr-verdict/fixtures")
        .join(format!("{name}.json"));
    serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
}

fn write(name: &str, v: &Value) -> PathBuf {
    let p = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    std::fs::write(&p, v.to_string()).unwrap();
    p
}

fn squabble(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_squabble"))
        .arg("verdict")
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn single_record_prints_one_object_with_provenance() {
    let p = write("one.json", &fixture("ci-broken-cured-on-base")["evidence"]);
    let o = squabble(&["--json", p.to_str().unwrap()]);
    assert_eq!(o.status.code(), Some(0));
    let v: Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(v["verdict"], "CI-BROKEN");
    assert_eq!(v["cause"], "CuredOnBase");
    assert_eq!(v["action"], "update-branch");
    assert_eq!(v["provenance"]["repo"], "o/r");
    assert_eq!(v["provenance"]["head_sha"], "a".repeat(40));
}

#[test]
fn array_input_prints_an_array_in_order() {
    let arr = Value::Array(vec![
        fixture("ready-clean")["evidence"].clone(),
        fixture("waiting-draft")["evidence"].clone(),
    ]);
    let p = write("many.json", &arr);
    let o = squabble(&["--json", p.to_str().unwrap()]);
    assert_eq!(o.status.code(), Some(0));
    let v: Value = serde_json::from_slice(&o.stdout).unwrap();
    let kinds: Vec<&str> = v
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["verdict"].as_str().unwrap())
        .collect();
    assert_eq!(kinds, ["READY", "WAITING-ON-OWNER"]);
}

#[test]
fn unsettled_is_reported_with_its_deadline_not_as_a_verdict_or_unknown() {
    let p = write(
        "unsettled.json",
        &fixture("unsettled-pending-within-deadline")["evidence"],
    );
    let o = squabble(&["--json", p.to_str().unwrap()]);
    assert_eq!(o.status.code(), Some(0));
    let v: Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(v["verdict"], "Unsettled");
    assert_eq!(v["deadline"], "2026-11-30T15:30:00Z");
}

#[test]
fn an_untrusted_record_exits_2_with_nothing_on_stdout() {
    // The fixture wrapper is not an evidence record: it must be refused loudly.
    let p = write("wrapper.json", &fixture("ready-clean"));
    let o = squabble(&["--json", p.to_str().unwrap()]);
    assert_eq!(o.status.code(), Some(2));
    assert!(
        o.stdout.is_empty(),
        "stdout must stay empty, got {:?}",
        String::from_utf8_lossy(&o.stdout)
    );
    assert!(String::from_utf8_lossy(&o.stderr).contains("not a pr-evidence/v1 record"));

    let mut ev = fixture("ready-clean")["evidence"].clone();
    ev["schema"] = "proven/pr-evidence/v2".into();
    let p = write("v2.json", &ev);
    let o = squabble(&[p.to_str().unwrap()]);
    assert_eq!(o.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&o.stderr).contains("refused"));
}

#[test]
fn usage_errors_exit_2() {
    assert_eq!(squabble(&[]).status.code(), Some(2));
    assert_eq!(squabble(&["--nope"]).status.code(), Some(2));
    assert_eq!(
        squabble(&["/nonexistent/evidence.json"]).status.code(),
        Some(2)
    );
}
