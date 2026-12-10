//! A board's diagnostics capture, taken to the person's computer (HeliOS `docs/diagnostics.md`): the board captures
//! its state into one archive (`board.diagnostics.capture`), Atlas fetches it a piece at a time
//! (`board.diagnostics.fetch`), checks the whole against the hash the board gave and every file inside against the
//! archive's manifest, and only then asks where to save it. Each part's outcome is the manifest's: a part that timed out
//! or failed is shown so, beside the parts that were kept.
//!
//! The steps are said on topic `diagnostics:<board>` as they go ([`Said`]), so every place on the board page that
//! offers the capture shows the same one.

use std::collections::BTreeMap;
use std::io::Read as _;

use helios_addons::package::{hex, sha256};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::board::{connected, target};
use crate::call::{CallError, CallResult, args};
use crate::core::Core;

/// The topic a board's capture is said on.
#[must_use]
pub fn topic(board: &str) -> String {
    format!("diagnostics:{board}")
}

/// What the page is told, at each step: `phase` (capturing, fetching, checking, choosing, saved, not-saved, refused,
/// failed), the parts' outcomes once the manifest is read, the bytes fetched of the whole, where it was saved, and
/// why it stopped.
fn say(core: &Core, board: &str, phase: &str, more: Value) {
    let mut said = json!({ "phase": phase });
    if let (Some(said), Some(more)) = (said.as_object_mut(), more.as_object()) {
        said.extend(more.clone());
    }
    core.publish(&topic(board), said);
}

/// `board.diagnostics.capture {id}`: capture, fetch, check, then ask where to save. Answers what was said last.
///
/// # Errors
///
/// The board's refusal (its security switch, a capture already running), a fetch that failed, an archive that does
/// not match its hash or its manifest: each is also said on the topic, and nothing is saved.
pub async fn capture(core: &Core, arguments: Value) -> CallResult {
    #[derive(Deserialize)]
    struct OnBoard {
        id: String,
    }
    let OnBoard { id } = args("board.diagnostics.capture", arguments)?;
    core.log()
        .breadcrumb(&format!("board.diagnostics.capture on {id}"));
    match take(core, &id).await {
        Ok(said) => Ok(said),
        Err(Stop { phase, why, parts }) => {
            core.log()
                .ui_error("diagnostics", &format!("capture on {id}: {why}"));
            say(core, &id, phase, json!({ "error": why, "parts": parts }));
            Err(CallError(why))
        }
    }
}

/// Why a capture stopped, at which phase, with the parts known by then.
struct Stop {
    phase: &'static str,
    why: String,
    parts: Value,
}

impl Stop {
    fn failed(why: impl Into<String>) -> Self {
        Self {
            phase: "failed",
            why: why.into(),
            parts: Value::Null,
        }
    }
}

async fn take(core: &Core, id: &str) -> Result<Value, Stop> {
    let handle = target(core, id)
        .and_then(|target| connected(core, &target))
        .map_err(|e| Stop::failed(e.0))?;
    say(core, id, "capturing", json!({}));
    // The capture's own bound on the board (its slowest part's limit and the archive's write), derived by HeliOS.
    let made = crate::helios::call_waiting(
        &handle,
        id,
        "board.diagnostics.capture",
        &json!({ "id": id }),
        helios_diagnostics::CAPTURE_LIMIT,
    )
    .await
    .map_err(|why| Stop {
        phase: if why.contains("security switch") {
            "refused"
        } else {
            "failed"
        },
        why,
        parts: Value::Null,
    })?;
    let name = made["name"].as_str().unwrap_or_default().to_owned();
    let size = made["bytes"].as_u64().unwrap_or(0);
    let said_hash = made["sha256"].as_str().unwrap_or_default().to_owned();
    if name.is_empty() || said_hash.is_empty() {
        return Err(Stop::failed(format!(
            "the board's capture answer has no name or hash: {made}"
        )));
    }

    let mut whole: Vec<u8> = Vec::with_capacity(usize::try_from(size).unwrap_or(0));
    say(
        core,
        id,
        "fetching",
        json!({ "got": 0, "size": size, "parts": made["parts"] }),
    );
    while (whole.len() as u64) < size {
        let piece = crate::helios::call(
            &handle,
            id,
            "board.diagnostics.fetch",
            &json!({ "id": id, "name": name, "offset": whole.len() }),
        )
        .await
        .map_err(|why| Stop {
            phase: if why.contains("security switch") {
                "refused"
            } else {
                "failed"
            },
            why: format!("fetching {name} at byte {}: {why}", whole.len()),
            parts: made["parts"].clone(),
        })?;
        if piece["size"].as_u64() != Some(size) || piece["sha256"].as_str() != Some(&said_hash) {
            return Err(Stop {
                phase: "refused",
                why: format!(
                    "{name} changed on the board while it was fetched (now {} bytes, SHA-256 {}): nothing was saved",
                    piece["size"],
                    piece["sha256"].as_str().unwrap_or("?")
                ),
                parts: made["parts"].clone(),
            });
        }
        let data = {
            use base64::Engine as _;
            base64::engine::general_purpose::STANDARD
                .decode(piece["data_base64"].as_str().unwrap_or_default())
                .map_err(|e| Stop::failed(format!("a piece of {name} is not base64: {e}")))?
        };
        if data.is_empty() {
            return Err(Stop::failed(format!(
                "the board gave no bytes of {name} at {}",
                whole.len()
            )));
        }
        whole.extend_from_slice(&data);
        say(
            core,
            id,
            "fetching",
            json!({ "got": whole.len(), "size": size, "parts": made["parts"] }),
        );
    }

    say(
        core,
        id,
        "checking",
        json!({ "size": size, "parts": made["parts"] }),
    );
    let checked = check(&whole, size, &said_hash).map_err(|why| Stop {
        phase: "refused",
        why: format!("{why}: nothing was saved"),
        parts: made["parts"].clone(),
    })?;
    let parts = checked.manifest["parts"].clone();

    say(
        core,
        id,
        "choosing",
        json!({ "size": size, "parts": parts }),
    );
    let Some(picker) = core.boards().picker() else {
        return Err(Stop {
            phase: "failed",
            why: "this build has no file dialog to save the capture with".into(),
            parts,
        });
    };
    let suggested = format!("{}-{name}", crate::support::sanitize_name(id));
    let chosen = tokio::task::spawn_blocking(move || {
        picker.pick_save("Save the board's diagnostics capture", &suggested, &["tar"])
    })
    .await
    .map_err(|e| Stop::failed(format!("the file dialog failed: {e}")))?;
    let Some(path) = chosen else {
        let said = json!({ "size": size, "parts": parts, "files": checked.files });
        say(core, id, "not-saved", said.clone());
        return Ok(json!({ "phase": "not-saved" }));
    };
    tokio::fs::write(&path, &whole).await.map_err(|e| Stop {
        phase: "failed",
        why: format!("could not write {}: {e}", path.display()),
        parts: parts.clone(),
    })?;
    core.log().breadcrumb(&format!(
        "saved {id}'s capture {name} at {}",
        path.display()
    ));
    let said = json!({
        "size": size,
        "sha256": said_hash,
        "parts": parts,
        "files": checked.files,
        "path": path.display().to_string(),
    });
    say(core, id, "saved", said.clone());
    let mut answer = said;
    answer["phase"] = json!("saved");
    Ok(answer)
}

/// An archive that matched: its manifest, and how many files it holds.
#[derive(Debug)]
struct Checked {
    manifest: Value,
    files: usize,
}

/// The archive `whole` is the one the board described (`size` bytes, SHA-256 `said_hash`), and every file in it is
/// the one its manifest lists (path, size, SHA-256), with nothing unlisted and nothing missing; `SHA256SUMS` agrees.
fn check(whole: &[u8], size: u64, said_hash: &str) -> Result<Checked, String> {
    if whole.len() as u64 != size {
        return Err(format!(
            "the capture arrived as {} bytes, the board said {size}",
            whole.len()
        ));
    }
    let got = hex(&sha256(whole));
    if got != said_hash {
        return Err(format!(
            "the capture arrived changed: its SHA-256 is {got}, the board said {said_hash}"
        ));
    }
    let mut members: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let mut archive = tar::Archive::new(whole);
    for entry in archive
        .entries()
        .map_err(|e| format!("the capture is not a tar archive: {e}"))?
    {
        let mut entry = entry.map_err(|e| format!("the capture is not a tar archive: {e}"))?;
        let path = entry
            .path()
            .map_err(|e| format!("a name in the capture does not read: {e}"))?
            .to_string_lossy()
            .into_owned();
        let mut data = Vec::new();
        entry
            .read_to_end(&mut data)
            .map_err(|e| format!("{path} in the capture does not read: {e}"))?;
        members.insert(path, data);
    }
    let manifest_path = members
        .keys()
        .find(|p| p.ends_with("/manifest.json") && p.matches('/').count() == 1)
        .cloned()
        .ok_or("the capture has no manifest.json")?;
    let top = manifest_path.trim_end_matches("manifest.json").to_owned();
    let manifest: Value = serde_json::from_slice(&members[&manifest_path])
        .map_err(|e| format!("the capture's manifest does not read: {e}"))?;
    let listed = manifest["files"]
        .as_array()
        .ok_or("the capture's manifest lists no files")?;
    let sums_path = format!("{top}SHA256SUMS");
    for file in listed {
        let path = file["path"].as_str().unwrap_or_default();
        let data = members
            .get(path)
            .ok_or_else(|| format!("{path}, in the manifest, is not in the capture"))?;
        let hash = hex(&sha256(data));
        if file["bytes"].as_u64() != Some(data.len() as u64)
            || file["sha256"].as_str() != Some(hash.as_str())
        {
            return Err(format!(
                "{path} is not the file the manifest lists ({} bytes, SHA-256 {hash}; the manifest: {} bytes, {})",
                data.len(),
                file["bytes"],
                file["sha256"].as_str().unwrap_or("?")
            ));
        }
    }
    for path in members.keys() {
        let named = listed.iter().any(|f| f["path"].as_str() == Some(path));
        if !named && *path != manifest_path && *path != sums_path {
            return Err(format!("{path} is in the capture but not in its manifest"));
        }
    }
    let sums = members
        .get(&sums_path)
        .ok_or("the capture has no SHA256SUMS")?;
    for line in String::from_utf8_lossy(sums).lines() {
        let Some((hash, rel)) = line.split_once("  ") else {
            return Err(format!("SHA256SUMS has a line that does not read: {line}"));
        };
        let path = format!("{top}{rel}");
        let data = members
            .get(&path)
            .ok_or_else(|| format!("{path}, in SHA256SUMS, is not in the capture"))?;
        if hex(&sha256(data)) != hash {
            return Err(format!("{path} does not match its line in SHA256SUMS"));
        }
    }
    Ok(Checked {
        manifest,
        files: members.len(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn archive(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut out = tar::Builder::new(Vec::new());
        for (path, data) in files {
            let mut header = tar::Header::new_ustar();
            header.set_size(data.len() as u64);
            header.set_mode(0o644);
            header.set_cksum();
            out.append_data(&mut header, path, *data).unwrap();
        }
        out.into_inner().unwrap()
    }

    /// A capture as HeliOS writes one: the parts' files, the manifest listing them, SHA256SUMS over all.
    fn capture(journal_listed: &[u8], journal_in: &[u8], extra: Option<(&str, &[u8])>) -> Vec<u8> {
        let manifest = json!({
            "parts": [{ "name": "journal", "ok": true }, { "name": "styx", "ok": false, "error": "did not answer within 2500 ms" }],
            "files": [{ "path": "capture-1/journal.txt", "bytes": journal_listed.len(), "sha256": hex(&sha256(journal_listed)) }],
        });
        let manifest = serde_json::to_vec(&manifest).unwrap();
        let sums = format!(
            "{}  journal.txt\n{}  manifest.json\n",
            hex(&sha256(journal_in)),
            hex(&sha256(&manifest))
        );
        let mut files: Vec<(&str, &[u8])> = vec![
            ("capture-1/journal.txt", journal_in),
            ("capture-1/manifest.json", &manifest),
            ("capture-1/SHA256SUMS", sums.as_bytes()),
        ];
        files.extend(extra);
        archive(&files)
    }

    #[test]
    fn a_capture_is_kept_only_when_it_is_the_one_described_and_every_file_is_its_manifests() {
        let good = capture(b"journal\n", b"journal\n", None);
        let hash = hex(&sha256(&good));
        let checked = check(&good, good.len() as u64, &hash).unwrap();
        assert_eq!(
            checked.manifest["parts"][1]["ok"],
            json!(false),
            "the timed-out part is kept as said"
        );
        assert_eq!(checked.files, 3);

        let mut changed = good.clone();
        changed[600] ^= 1;
        assert!(
            check(&changed, good.len() as u64, &hash)
                .unwrap_err()
                .contains("arrived changed")
        );
        assert!(
            check(&good[..good.len() - 512], good.len() as u64, &hash)
                .unwrap_err()
                .contains("arrived as")
        );

        // An archive whose hash is right but whose file is not the manifest's.
        let swapped = capture(b"journal\n", b"JOURNAL\n", None);
        let why = check(&swapped, swapped.len() as u64, &hex(&sha256(&swapped))).unwrap_err();
        assert!(why.contains("is not the file the manifest lists"), "{why}");

        let extra = capture(
            b"journal\n",
            b"journal\n",
            Some(("capture-1/planted.txt", b"x")),
        );
        let why = check(&extra, extra.len() as u64, &hex(&sha256(&extra))).unwrap_err();
        assert!(why.contains("not in its manifest"), "{why}");
    }
}
