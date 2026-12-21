use serde_json::{json, Value};
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
};
use tempfile::TempDir;

fn call(dir: &Path, args: &[&str], input: Option<&str>) -> (i32, Value) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_monolex-model"))
        .current_dir(dir)
        .args(args)
        .arg("--json")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    if let Some(s) = input {
        child.stdin.take().unwrap().write_all(s.as_bytes()).unwrap();
    } else {
        drop(child.stdin.take());
    }
    let out = child.wait_with_output().unwrap();
    (
        out.status.code().unwrap_or(-1),
        serde_json::from_slice(&out.stdout).unwrap(),
    )
}
fn ok(dir: &Path, args: &[&str]) -> Value {
    let (code, value) = call(dir, args, None);
    assert_eq!(code, 0, "{value}");
    value["answer"].clone()
}

#[test]
fn demo_tag_rules_active_display_and_snapshot_use_the_same_core() {
    let d = TempDir::new().unwrap();
    let p = d.path();
    ok(p, &["--state", "model.json", "demo"]);
    let initial = ok(
        p,
        &[
            "--state",
            "model.json",
            "display",
            "--cols",
            "160",
            "--rows",
            "60",
        ],
    );
    assert_eq!(initial["placements"].as_object().unwrap().len(), 4);
    ok(
        p,
        &[
            "--state",
            "model.json",
            "tag",
            "create",
            "new-tag",
            "--name",
            "출시",
        ],
    );
    ok(
        p,
        &[
            "--state",
            "model.json",
            "tag",
            "attach",
            "new-tag",
            "--kind",
            "group",
            "--subject",
            "api",
        ],
    );
    fs::write(
        p.join("rules.json"),
        json!({"filters":[{"scope":null,"tags":["new-tag"],"branch":true}],"grouping":[]})
            .to_string(),
    )
    .unwrap();
    ok(
        p,
        &[
            "--state",
            "model.json",
            "view",
            "rules",
            "main",
            "--file",
            "rules.json",
        ],
    );
    let filtered = ok(
        p,
        &[
            "--state",
            "model.json",
            "display",
            "--cols",
            "160",
            "--rows",
            "60",
        ],
    );
    assert_eq!(
        filtered["placements"]
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect::<Vec<_>>(),
        vec!["a", "b"]
    );
    ok(
        p,
        &[
            "--state",
            "model.json",
            "state",
            "export",
            "--out",
            "snapshot.json",
        ],
    );
    ok(
        p,
        &[
            "--state",
            "restored.json",
            "state",
            "import",
            "--from",
            "snapshot.json",
        ],
    );
    assert_eq!(
        filtered,
        ok(
            p,
            &[
                "--state",
                "restored.json",
                "display",
                "--cols",
                "160",
                "--rows",
                "60"
            ]
        )
    );
    ok(p, &["--state", "model.json", "view", "activate", "project"]);
    assert_eq!(
        ok(p, &["--state", "model.json", "display"])["active_view"],
        "project"
    );
    ok(p, &["--state", "model.json", "view", "deactivate"]);
    assert!(ok(p, &["--state", "model.json", "display"])["placements"]
        .as_object()
        .unwrap()
        .is_empty());
}

#[test]
fn viewport_queries_and_invalid_duplicates_cannot_write_the_store() {
    let d = TempDir::new().unwrap();
    let p = d.path();
    ok(p, &["--state", "model.json", "demo"]);
    let before = fs::read(p.join("model.json")).unwrap();
    for (cols, rows) in [("40", "18"), ("160", "60"), ("0", "0")] {
        ok(
            p,
            &[
                "--state",
                "model.json",
                "display",
                "--cols",
                cols,
                "--rows",
                rows,
            ],
        );
    }
    assert_eq!(fs::read(p.join("model.json")).unwrap(), before);
    let bad = json!({"op":"layout.set","view":"main","layout":{"kind":"split","axis":"horizontal","ratio_millis":500,"first":{"kind":"tab","tab":"a"},"second":{"kind":"tab","tab":"a"}}});
    let (code, result) = call(
        p,
        &["--state", "model.json", "apply", "--file", "-"],
        Some(&bad.to_string()),
    );
    assert_eq!(code, 1);
    assert_eq!(result["error"]["code"], "duplicate_placement");
    assert_eq!(fs::read(p.join("model.json")).unwrap(), before);
    assert_eq!(call(p, &["--state", "model.json", "demo"], None).0, 1);
}

#[test]
fn explicit_v1_import_upgrades_without_touching_the_original_snapshot() {
    let d = TempDir::new().unwrap();
    let p = d.path();
    let original = r#"{"schema_version":1,"revision":0,"projects":{},"workspaces":{},"tabs":{},"groups":{},"views":{}}"#;
    fs::write(p.join("v1.json"), original).unwrap();
    ok(
        p,
        &["--state", "v2.json", "state", "import", "--from", "v1.json"],
    );
    let state = ok(p, &["--state", "v2.json", "state", "show"]);
    assert_eq!(state["schema_version"], 3);
    assert!(state["surface"]["active_view"].is_null());
    assert_eq!(fs::read_to_string(p.join("v1.json")).unwrap(), original);
}
