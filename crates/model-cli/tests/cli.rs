use fs2::FileExt;
use serde_json::{json, Value};
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
};
use tempfile::TempDir;

fn call(dir: &Path, args: &[&str], stdin: Option<&str>) -> (i32, Value) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_monolex-model"))
        .current_dir(dir)
        .args(args)
        .arg("--json")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    if let Some(text) = stdin {
        child
            .stdin
            .take()
            .unwrap()
            .write_all(text.as_bytes())
            .unwrap();
    } else {
        drop(child.stdin.take());
    }
    let result = child.wait_with_output().unwrap();
    let value = serde_json::from_slice(&result.stdout).unwrap_or_else(|error| {
        panic!(
            "invalid CLI JSON: {error}; stdout={} stderr={}",
            String::from_utf8_lossy(&result.stdout),
            String::from_utf8_lossy(&result.stderr)
        )
    });
    (result.status.code().unwrap_or(-1), value)
}

fn ok(dir: &Path, args: &[&str]) -> Value {
    let (code, value) = call(dir, args, None);
    assert_eq!(code, 0, "{value}");
    assert_eq!(value["outcome"], "ok");
    value["answer"].clone()
}

fn init() -> TempDir {
    let dir = TempDir::new().unwrap();
    ok(dir.path(), &["--state", "model.json", "state", "init"]);
    dir
}

#[test]
fn v3_public_commands_share_candidate_commit_and_keep_original_source() {
    let dir = TempDir::new().unwrap();
    let p = dir.path();
    ok(p, &["--state", "model.json", "demo"]);
    let before = ok(p, &["--state", "model.json", "state", "show"]);
    let ops = json!([{"op":"relation.move","from":{"kind":"workspace","id":"mac"},"to":{"kind":"workspace","id":"win"},"member":{"kind":"group","id":"api"}}]);
    fs::write(p.join("ops.json"), serde_json::to_vec(&ops).unwrap()).unwrap();
    let bytes = fs::read(p.join("model.json")).unwrap();
    let candidate = ok(
        p,
        &[
            "--state",
            "model.json",
            "preview",
            "--file",
            "ops.json",
            "--cols",
            "160",
            "--rows",
            "60",
        ],
    );
    assert_eq!(fs::read(p.join("model.json")).unwrap(), bytes);
    ok(
        p,
        &[
            "--state",
            "model.json",
            "relation",
            "move",
            "--from-kind",
            "workspace",
            "--from",
            "mac",
            "--to-kind",
            "workspace",
            "--to",
            "win",
            "--child-group",
            "api",
        ],
    );
    let after = ok(p, &["--state", "model.json", "state", "show"]);
    assert_eq!(candidate["state"], after);
    assert_eq!(
        candidate["frame"],
        ok(
            p,
            &[
                "--state",
                "model.json",
                "display",
                "--cols",
                "160",
                "--rows",
                "60"
            ]
        )
    );
    assert_eq!(after["tabs"], before["tabs"]);
    ok(
        p,
        &[
            "--state",
            "model.json",
            "view",
            "scope",
            "main",
            "--workspace",
            "win",
        ],
    );
    ok(
        p,
        &["--state", "model.json", "view", "basis", "main", "origin"],
    );
    let surface = ok(p, &["--state", "model.json", "surface"]);
    assert_eq!(surface["active_view"], "main");
    fs::write(p.join("metrics.json"), r#"{"default_work":{"workzone_rows":5,"minimum_workzone_rows":1,"preferred_body_cols":24,"preferred_body_rows":4}}"#).unwrap();
    let measured = ok(
        p,
        &[
            "--state",
            "model.json",
            "display",
            "--cols",
            "80",
            "--rows",
            "8",
            "--metrics",
            "metrics.json",
        ],
    );
    assert!(
        measured["placements"]["a"]["body"]["rows"]
            .as_u64()
            .unwrap()
            > 0
    );
}

#[test]
fn ordinary_edit_cannot_silently_overwrite_a_legacy_snapshot() {
    let dir = TempDir::new().unwrap();
    let original = include_bytes!("../../model-core/tests/fixtures/v1.json");
    fs::write(dir.path().join("original.json"), original).unwrap();
    let (code, refused) = call(
        dir.path(),
        &[
            "--state",
            "original.json",
            "tab",
            "rename",
            "work",
            "Changed",
        ],
        None,
    );
    assert_eq!(code, 1);
    assert_eq!(refused["error"]["code"], "migration_required");
    assert_eq!(
        fs::read(dir.path().join("original.json")).unwrap(),
        original
    );
    let imported = ok(
        dir.path(),
        &[
            "--state",
            "new.json",
            "state",
            "import",
            "--from",
            "original.json",
        ],
    );
    assert_eq!(imported["migration"]["from_schema"], 1);
    assert_eq!(imported["migration"]["to_schema"], 3);
    ok(
        dir.path(),
        &["--state", "new.json", "tab", "rename", "work", "Changed"],
    );
    assert_eq!(
        fs::read(dir.path().join("original.json")).unwrap(),
        original
    );
}

fn fixture(dir: &Path) {
    let (code, result) = call(
        dir,
        &["--state", "model.json", "batch", "--file", "-"],
        Some(include_str!("../../../examples/two-machines.json")),
    );
    assert_eq!(code, 0, "{result}");
    assert_eq!(result["answer"]["revision"], 1);
}

#[test]
fn public_cli_walkthrough_persists_across_processes_and_restores_snapshot() {
    let dir = init();
    fixture(dir.path());
    let before = ok(dir.path(), &["--state", "model.json", "state", "show"]);
    let view = ok(
        dir.path(),
        &["--state", "model.json", "view", "show", "main"],
    );
    assert!(view["tree"]
        .as_str()
        .unwrap()
        .contains("split Horizontal 600/400"));
    ok(
        dir.path(),
        &["--state", "model.json", "layout", "swap", "main", "a", "c"],
    );
    ok(
        dir.path(),
        &[
            "--state",
            "model.json",
            "layout",
            "detach",
            "main",
            "b",
            "--new-view",
            "side",
        ],
    );
    let after = ok(dir.path(), &["--state", "model.json", "state", "show"]);
    assert_eq!(before["tabs"], after["tabs"]);
    assert_eq!(before["groups"], after["groups"]);
    assert_eq!(after["surface"]["views"]["side"]["focus"], "b");
    ok(
        dir.path(),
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
        dir.path(),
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
        ok(dir.path(), &["--state", "restored.json", "state", "show"]),
        after
    );
}

#[test]
fn human_commands_share_the_json_core_and_expose_nested_group_selection() {
    let dir = init();
    ok(
        dir.path(),
        &["--state", "model.json", "project", "create", "p"],
    );
    ok(
        dir.path(),
        &[
            "--state",
            "model.json",
            "workspace",
            "register",
            "w",
            "--machine",
            "mac",
            "--owner",
            "private-c",
            "--topology",
            "t",
            "--native-id",
            "workspace-7",
        ],
    );
    ok(
        dir.path(),
        &[
            "--state",
            "model.json",
            "project",
            "link-workspace",
            "p",
            "w",
        ],
    );
    ok(
        dir.path(),
        &[
            "--state",
            "model.json",
            "tab",
            "register",
            "a",
            "--workspace",
            "w",
        ],
    );
    ok(
        dir.path(),
        &[
            "--state",
            "model.json",
            "tab",
            "bind",
            "a",
            "--kind",
            "pty",
            "--system",
            "herdr",
            "--native-id",
            "pane-7",
        ],
    );
    ok(
        dir.path(),
        &["--state", "model.json", "group", "create", "g"],
    );
    ok(
        dir.path(),
        &["--state", "model.json", "group", "create", "child"],
    );
    ok(
        dir.path(),
        &[
            "--state",
            "model.json",
            "group",
            "add",
            "child",
            "--tab",
            "a",
        ],
    );
    ok(
        dir.path(),
        &[
            "--state",
            "model.json",
            "group",
            "add",
            "g",
            "--child-group",
            "child",
        ],
    );
    ok(
        dir.path(),
        &[
            "--state",
            "model.json",
            "view",
            "create",
            "v",
            "--group",
            "g",
        ],
    );
    assert_eq!(
        ok(
            dir.path(),
            &["--state", "model.json", "group", "resolve", "g"]
        ),
        json!(["a"])
    );
    let data = ok(dir.path(), &["--state", "model.json", "tab", "show", "a"]);
    assert_eq!(data["tab"]["bindings"][0]["native_id"], "pane-7");
    assert_eq!(data["runtime_connection"], "none");
    ok(
        dir.path(),
        &[
            "--state",
            "model.json",
            "layout",
            "detach",
            "v",
            "a",
            "--new-view",
            "alone",
        ],
    );
    assert!(
        ok(dir.path(), &["--state", "model.json", "view", "show", "v"])["view"]["layout"].is_null()
    );
}

#[test]
fn invalid_batch_stale_revision_and_dry_run_preserve_file_bytes() {
    let dir = init();
    fixture(dir.path());
    let path = dir.path().join("model.json");
    let before = fs::read(&path).unwrap();
    let batch = r#"[{"op":"tab.rename","id":"a","title":"changed"},{"op":"group.add","group":"review","member":{"kind":"group","id":"development"}}]"#;
    let (code, result) = call(
        dir.path(),
        &["--state", "model.json", "batch", "--file", "-"],
        Some(batch),
    );
    assert_eq!(code, 1);
    assert_eq!(result["error"]["code"], "group_cycle");
    assert_eq!(fs::read(&path).unwrap(), before);
    let (code, result) = call(
        dir.path(),
        &[
            "--state",
            "model.json",
            "--expect-revision",
            "0",
            "tab",
            "rename",
            "a",
            "changed",
        ],
        None,
    );
    assert_eq!(code, 1);
    assert_eq!(result["error"]["code"], "revision_conflict");
    let preview = ok(
        dir.path(),
        &[
            "--state",
            "model.json",
            "--dry-run",
            "tab",
            "rename",
            "a",
            "changed",
        ],
    );
    assert_eq!(preview["preview_state"]["tabs"]["a"]["title"], "changed");
    assert_eq!(fs::read(&path).unwrap(), before);
}

#[test]
fn metadata_commands_need_no_store_and_missing_state_is_visible() {
    let dir = TempDir::new().unwrap();
    let schema = ok(dir.path(), &["schema", "command"]);
    assert!(schema.to_string().contains("group.move_member"));
    let commands = ok(dir.path(), &["commands"]);
    assert!(commands["cli"]["subcommands"]
        .as_array()
        .unwrap()
        .iter()
        .any(|x| x["name"] == "layout"));
    let (code, result) = call(dir.path(), &["project", "create", "p"], None);
    assert_eq!(code, 1);
    assert_eq!(result["error"]["code"], "state_required");
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[test]
fn a_conflicting_writer_and_existing_import_target_never_overwrite() {
    let dir = init();
    let path = dir.path().join("model.json");
    let before = fs::read(&path).unwrap();
    let lock = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(dir.path().join("model.json.model.lock"))
        .unwrap();
    FileExt::lock_exclusive(&lock).unwrap();
    let (code, result) = call(
        dir.path(),
        &["--state", "model.json", "project", "create", "p"],
        None,
    );
    assert_eq!(code, 1);
    assert_eq!(result["error"]["code"], "state_busy");
    FileExt::unlock(&lock).unwrap();
    fs::write(dir.path().join("snapshot.json"), &before).unwrap();
    for args in [
        vec!["--state", "model.json", "state", "init"],
        vec![
            "--state",
            "model.json",
            "state",
            "import",
            "--from",
            "snapshot.json",
        ],
    ] {
        let (code, result) = call(dir.path(), &args, None);
        assert_eq!(code, 1);
        assert_eq!(result["error"]["code"], "already_exists");
    }
    assert_eq!(fs::read(path).unwrap(), before);
}

#[test]
fn invalid_snapshot_is_not_published_and_usage_errors_are_json() {
    let dir = TempDir::new().unwrap();
    fs::write(dir.path().join("bad.json"), r#"{"schema_version":99,"revision":0,"projects":{},"workspaces":{},"tabs":{},"groups":{},"views":{}}"#).unwrap();
    let (code, result) = call(
        dir.path(),
        &[
            "--state", "new.json", "state", "import", "--from", "bad.json",
        ],
        None,
    );
    assert_eq!(code, 1);
    assert_eq!(result["error"]["code"], "unsupported_schema");
    assert!(!dir.path().join("new.json").exists());
    let (code, result) = call(dir.path(), &["view", "create", "v"], None);
    assert_eq!(code, 2);
    assert_eq!(result["error"]["code"], "usage");
}

#[cfg(unix)]
#[test]
fn state_symlink_is_not_followed() {
    let dir = init();
    let path = dir.path().join("model.json");
    let before = fs::read(&path).unwrap();
    std::os::unix::fs::symlink(&path, dir.path().join("linked.json")).unwrap();
    let (code, result) = call(
        dir.path(),
        &["--state", "linked.json", "project", "create", "p"],
        None,
    );
    assert_eq!(code, 1);
    assert_eq!(result["error"]["code"], "not_regular_file");
    assert_eq!(fs::read(path).unwrap(), before);
}
