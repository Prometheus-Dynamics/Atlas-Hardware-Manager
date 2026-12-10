//! `atlas flash --image` with a board named that is not attached, run as the real `atlas` binary. The refusal comes
//! before any byte is sent: exit 3, the boards seen, nothing on stdout. The name is one no board carries, so the
//! result is the same on any computer. The pick with none or several boards is covered by tests/ls.rs.
#![cfg(target_os = "linux")]

use std::process::Command;

const NO_SUCH_BOARD: &str = "zz-no-such-board-0000";

fn image() -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("atlas-flash-pick-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let image = dir.join("image.img");
    std::fs::write(&image, b"not an image: the pick refuses before it is read").expect("the file");
    image
}

#[test]
fn a_device_that_is_not_attached_is_refused_with_exit_3_before_anything_is_sent() {
    let image = image();
    let out = Command::new(env!("CARGO_BIN_EXE_atlas"))
        .arg("flash")
        .arg("--image")
        .arg(&image)
        .args(["--device", NO_SUCH_BOARD])
        .env_remove("ATLAS_LEMNOS_FLASHER_DIR")
        .output()
        .expect("atlas runs");
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    assert_eq!(out.status.code(), Some(3), "{stderr}");
    assert!(
        stderr.contains(&format!("no board {NO_SUCH_BOARD}")),
        "{stderr}"
    );
    assert!(stderr.contains("Boards seen"), "{stderr}");
    assert!(
        out.stdout.is_empty(),
        "nothing was printed as if flashing: {:?}",
        out.stdout
    );
}

#[test]
fn json_refusal_is_one_document_with_ok_false_and_the_same_exit_status() {
    let image = image();
    let out = Command::new(env!("CARGO_BIN_EXE_atlas"))
        .arg("flash")
        .arg("--image")
        .arg(&image)
        .args(["--device", NO_SUCH_BOARD, "--json"])
        .output()
        .expect("atlas runs");
    assert_eq!(out.status.code(), Some(3));
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let document: serde_json::Value = serde_json::from_str(text.trim()).expect("one JSON line");
    assert_eq!(document["ok"], false, "{text}");
    assert!(
        document["error"]
            .as_str()
            .unwrap_or_default()
            .contains(NO_SUCH_BOARD),
        "{text}"
    );
}

/// `atlas flash --fresh` with no Lemnos flasher never falls back to the storage gadget: it is refused before any board is
/// looked for, saying where the flasher belongs. With one named, it is past that.
#[test]
fn fresh_with_no_lemnos_flasher_is_refused_and_never_goes_through_the_storage_gadget() {
    let dir = tempfile::tempdir().expect("a scratch directory");
    let image = dir.path().join("image.img");
    std::fs::write(&image, b"not an image").expect("the file");
    // A copy of the program: the built one may have the flashers beside it.
    let atlas = dir.path().join("atlas");
    std::fs::copy(env!("CARGO_BIN_EXE_atlas"), &atlas).expect("the program");
    let flash = |named: &[&str]| {
        let out = Command::new(&atlas)
            .args([
                "flash",
                "--fresh",
                "--device",
                "0123456789abcdef",
                "--image",
            ])
            .arg(&image)
            .args(named)
            .env_remove("ATLAS_LEMNOS_FLASHER_DIR")
            .env("XDG_DATA_HOME", dir.path())
            .env("HOME", dir.path())
            .output()
            .expect("atlas runs");
        assert_eq!(out.status.code(), Some(1));
        String::from_utf8_lossy(&out.stderr).into_owned()
    };
    let none = flash(&[]);
    for words in [
        "no Lemnos flasher",
        "nothing was sent",
        "--lemnos-flasher",
        "--storage-gadget",
    ] {
        assert!(none.contains(words), "{words}: {none}");
    }
    let named = dir.path().join("mine");
    std::fs::create_dir(&named).expect("the folder");
    for name in ["boot.img", "config.txt"] {
        std::fs::write(named.join(name), b"x").expect("the file");
    }
    let found = flash(&["--lemnos-flasher", named.to_str().expect("a path in UTF-8")]);
    assert!(!found.contains("no Lemnos flasher"), "{found}");
}
