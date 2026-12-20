use crate::common::binary;
use serde_json::{Value, json};
use std::io::Write;
use std::process::Stdio;

#[test]
fn verify_saved_bytes_and_distinct_copies() {
    let dir = tempfile::tempdir().unwrap();
    let run = |args: &[&str]| -> Value {
        let out = binary()
            .current_dir(dir.path())
            .arg("verify-file")
            .args(args)
            .output()
            .unwrap();
        serde_json::from_slice(&out.stdout).unwrap()
    };
    let path = dir.path().join("saved");
    assert_eq!(
        run(&["saved", "--nonempty", "--timeout-ms", "0"])["status"],
        "missing"
    );
    std::fs::write(&path, "").unwrap();
    assert_eq!(
        run(&["saved", "--nonempty", "--timeout-ms", "60"])["status"],
        "empty"
    );
    std::fs::write(&path, "Тест\r\n").unwrap();
    assert_eq!(
        run(&["saved", "--text", "Тест", "--timeout-ms", "0"])["status"],
        "different"
    );
    assert_eq!(
        run(&["saved", "--text", "Тест", "--allow-final-newline"]),
        json!({"matched":true,"bytes":10,"status":"verified"})
    );
    std::fs::write(dir.path().join("other"), "Тест\r\n").unwrap();
    assert_eq!(run(&["saved", "--same-as", "other"])["matched"], true);
    std::fs::hard_link(&path, dir.path().join("alias")).unwrap();
    assert_eq!(run(&["saved", "--same-as", "alias"])["error"], "same_file");
    std::os::unix::fs::symlink(&path, dir.path().join("link")).unwrap();
    for file in ["link", "."] {
        assert_eq!(run(&[file, "--nonempty"])["error"], "unsafe_file");
    }
    for args in [
        vec!["saved"],
        vec!["saved", "--nonempty", "--text", ""],
        vec!["saved", "--nonempty", "--allow-final-newline"],
        vec!["saved", "--nonempty", "--timeout-ms", "4001"],
    ] {
        assert_eq!(run(&args)["error"], "invalid_file_check");
    }
    std::fs::File::create(path)
        .unwrap()
        .set_len(17 * 1024 * 1024)
        .unwrap();
    assert_eq!(run(&["saved", "--text", ""])["error"], "file_too_large");
}

#[test]
fn batch_file_checks_require_authorization() {
    let file = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(file.path(), "private").unwrap();
    let check = json!({"cmd":"verify-file","path":file.path(),"nonempty":true});
    for control in [false, true] {
        let mut cmd = binary();
        cmd.arg("batch");
        if control {
            cmd.arg("--control");
        }
        let mut child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        writeln!(child.stdin.take().unwrap(), "{check}").unwrap();
        let reply: Value =
            serde_json::from_slice(&child.wait_with_output().unwrap().stdout).unwrap();
        if control {
            assert_eq!(reply["matched"], true, "{reply}");
        } else {
            assert_eq!(reply["error"], "read_only");
        }
    }
}
