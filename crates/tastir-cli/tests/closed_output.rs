//! The reader of the output may leave before the end (`tastir check … | head`): the command ends
//! with the exit code of its verdict, and without a panic. It used to exit 101.

use std::io::Read;
use std::process::{Command, Stdio};

const SCENE: &str = "../../examples/research/drift.scene.json";
const CONTRACT: &str = "../../examples/research/template.contract.json";

/// Run `tastir` with its standard output closed at once: its exit code and its standard error.
fn unread(args: &[&str]) -> (Option<i32>, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_tastir"))
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("tastir runs");
    drop(child.stdout.take());
    let mut stderr = String::new();
    let mut pipe = child.stderr.take().expect("piped");
    pipe.read_to_string(&mut stderr).expect("read");
    (child.wait().expect("ended").code(), stderr)
}

#[test]
fn a_closed_output_is_not_a_panic_and_the_verdict_stands() {
    // A scene of over 64 KB: more than a pipe holds, so the write meets the closed end for sure.
    let fragment = "../../conformance/corpus/fragments/arabic-wrap.json";
    let intent = "../../examples/intent/ui-bilingual.intent.json";
    let profile = "../../examples/profiles/ui.profile.json";
    for (args, code) in [
        (vec!["measure", "--fragment", fragment], 0),
        (vec!["check", SCENE, CONTRACT], 1),
        (vec!["check", SCENE, CONTRACT, "--format", "sarif"], 1),
        (vec!["plan", intent, "--profile", profile], 1),
        (vec!["verify", SCENE, SCENE], 0),
        (vec!["validate", SCENE, CONTRACT], 0),
        (vec!["schema", "--check", "../../schemas"], 0),
        (vec!["--version"], 0),
    ] {
        let (got, stderr) = unread(&args);
        assert!(!stderr.contains("panicked"), "{args:?}: {stderr}");
        assert_eq!(got, Some(code), "{args:?}: {stderr}");
    }
}

/// Standard error closed too (`2>&1 | head`): the notes go nowhere, and the verdict stands.
#[test]
fn a_closed_error_output_is_not_a_panic_either() {
    for (args, code) in [
        (vec!["check", SCENE, CONTRACT], 1),
        (vec!["check", "absent.json", CONTRACT], 2),
    ] {
        let mut child = Command::new(env!("CARGO_BIN_EXE_tastir"))
            .args(&args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("tastir runs");
        drop((child.stdout.take(), child.stderr.take()));
        assert_eq!(child.wait().expect("ended").code(), Some(code), "{args:?}");
    }
}
