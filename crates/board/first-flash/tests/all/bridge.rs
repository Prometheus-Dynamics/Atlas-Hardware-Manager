//! The first-flash write against a board that answers as Lemnos's bridge does (next da86d0b3).

use std::io::Read;
use std::sync::Mutex;

use async_trait::async_trait;
use atlas_files::PushSource;
use atlas_first_flash::{
    BridgeFlash, Bytes, CallError, FLASH_STATES, FlasherBoard, INDICATOR_SET, INDICATOR_STATES,
    VERIFY,
};
use atlas_flash_flow::{FirstFlash, ImagePlan, Say, StepError, Stream, WritePhase, WriteProgress};

const RAW: u64 = 8_388_608;

#[derive(Debug, Clone, PartialEq, Eq)]
enum Seen {
    Push {
        destination: String,
        bytes: Vec<u8>,
    },
    Call {
        name: String,
        words: Vec<String>,
        job: bool,
    },
}

struct Board {
    seen: Mutex<Vec<Seen>>,
    committed: String,
    verify: Result<Vec<u8>, CallError>,
    reboot: Result<Vec<u8>, CallError>,
    /// What `indicator.states` answers: the states the ring lists, or `None` for a board with no ring.
    ring: Option<String>,
    /// Override error returned for `indicator.states`.
    ring_states_error: Option<CallError>,
    /// Override error returned for `indicator.set`.
    ring_set_error: Option<CallError>,
    /// Whether the image's stream push fails, after `after` bytes.
    stream_fails_after: Option<u64>,
}

/// The states the pinned Lemnos `indicator/1` lists: the six it had before the flash states.
const OLD_RING: &str = "idle,receiving,writing,verifying,done,failed";

/// The final `indicator/1` names Lemnos lists, in its order.
const FINAL_RING: &str = "idle,receiving,writing,verifying,done,failed,waiting,connected,backing_up,erasing,link_lost,write_failed,verify_mismatch,image_refused";

/// Every state the flash shows, as the final board lists them.
fn full_ring() -> String {
    FINAL_RING.to_owned()
}

/// The calls that are not the ring's, in order: what the write itself did.
fn without_ring(seen: &[Seen]) -> Vec<Seen> {
    seen.iter()
        .filter(|seen| !matches!(seen, Seen::Call { name, .. } if name.starts_with("indicator.")))
        .cloned()
        .collect()
}

/// The ring's `set` calls as (state, per-mille or 65535), in order.
fn ring_sets(seen: &[Seen]) -> Vec<(String, u16)> {
    seen.iter()
        .filter_map(|seen| match seen {
            Seen::Call { name, words, .. } if name == INDICATOR_SET => {
                Some((words[0].clone(), words[1].parse().unwrap()))
            }
            _ => None,
        })
        .collect()
}

impl Board {
    fn answering(committed: &str) -> Self {
        Self {
            seen: Mutex::new(Vec::new()),
            committed: committed.to_owned(),
            verify: Ok(format!("raw_bytes={RAW}").into_bytes()),
            reboot: Ok(Vec::new()),
            ring: Some(OLD_RING.to_owned()),
            ring_states_error: None,
            ring_set_error: None,
            stream_fails_after: None,
        }
    }

    fn seen(&self) -> Vec<Seen> {
        self.seen.lock().unwrap().clone()
    }
}

#[async_trait]
impl FlasherBoard for Board {
    async fn push(
        &self,
        destination: &str,
        mut source: Box<dyn PushSource>,
        progress: &Bytes<'_>,
        _say: &Say<'_>,
    ) -> Result<String, StepError> {
        let mut bytes = Vec::new();
        source.read_to_end(&mut bytes).unwrap();
        let size = bytes.len() as u64;
        if let Some(after) = self
            .stream_fails_after
            .filter(|_| !destination.ends_with(".json"))
        {
            progress(after, size);
            return Err(StepError::Again("the session ended".into()));
        }
        progress(size / 2, size);
        progress(size, size);
        let manifest = destination.ends_with(".json");
        self.seen.lock().unwrap().push(Seen::Push {
            destination: destination.to_owned(),
            bytes,
        });
        Ok(if manifest {
            String::new()
        } else {
            self.committed.clone()
        })
    }

    async fn call(
        &self,
        name: &str,
        words: &[&str],
        job: bool,
        progress: &Bytes<'_>,
    ) -> Result<Vec<u8>, CallError> {
        self.seen.lock().unwrap().push(Seen::Call {
            name: name.to_owned(),
            words: words.iter().map(|w| (*w).to_owned()).collect(),
            job,
        });
        if name == INDICATOR_STATES {
            if let Some(err) = &self.ring_states_error {
                return Err(err.clone());
            }
            return match &self.ring {
                Some(listed) => Ok(listed.clone().into_bytes()),
                None => Err(CallError::Refused("NOT_SUPPORTED".into())),
            };
        }
        if name == INDICATOR_SET {
            if let Some(err) = &self.ring_set_error {
                return Err(err.clone());
            }
            return Ok(Vec::new());
        }
        if name == VERIFY {
            progress(RAW, RAW);
            self.verify.clone()
        } else {
            self.reboot.clone()
        }
    }
}

fn image(dir: &tempfile::TempDir) -> ImagePlan {
    let file = dir.path().join("image.img.xz");
    std::fs::write(&file, b"the xz file as sent").unwrap();
    ImagePlan {
        file: file.display().to_string(),
        board: "reference".into(),
        slot: "reference-2026.1.0-dev.1".into(),
        raw_size: RAW,
        sha256: "5e".repeat(32),
        stream: Stream::Xz,
        signature: None,
    }
}

async fn write(
    board: &BridgeFlash<Board>,
    image: &ImagePlan,
) -> (
    Result<atlas_flash_flow::WriteReport, StepError>,
    Vec<WriteProgress>,
) {
    let progress = Mutex::new(Vec::new());
    let report = board
        .write(image, &|p| progress.lock().unwrap().push(p), &|_| {})
        .await;
    (report, progress.into_inner().unwrap())
}

#[tokio::test]
async fn the_manifest_then_the_image_then_verify_and_the_answer_is_the_board_s_fields() {
    let dir = tempfile::tempdir().unwrap();
    let image = image(&dir);
    let flash = BridgeFlash::new(Board::answering("raw_bytes=8388608 outcome=1"));
    let (report, progress) = write(&flash, &image).await;
    let report = report.expect("the write is done");
    assert_eq!(report.written, RAW);
    assert_eq!(report.verified, RAW);
    assert_eq!(report.signature, "not checked: unsigned");

    let seen = without_ring(&flash.board().seen());
    let Seen::Push { destination, bytes } = &seen[0] else {
        panic!("{seen:?}")
    };
    assert_eq!(destination, "lemnos/flash/image.img.xz.json");
    let manifest: serde_json::Value = serde_json::from_slice(bytes).unwrap();
    assert_eq!(manifest["board"], "reference");
    assert_eq!(manifest["image"]["size"], RAW);
    assert_eq!(
        seen[1],
        Seen::Push {
            destination: "lemnos/flash/image.img.xz".into(),
            bytes: b"the xz file as sent".to_vec()
        }
    );
    assert_eq!(
        seen[2],
        Seen::Call {
            name: "system.flash.verify".into(),
            words: vec![],
            job: true
        }
    );
    assert_eq!(seen.len(), 3);

    let phases: Vec<WritePhase> = progress.iter().map(|p| p.phase).collect();
    assert_eq!(
        phases,
        [
            WritePhase::Writing,
            WritePhase::Writing,
            WritePhase::Verifying
        ]
    );
    assert_eq!(progress[1].done, progress[1].total);
}

#[tokio::test]
async fn an_answer_without_the_fields_is_refused_not_read_from_prose() {
    let dir = tempfile::tempdir().unwrap();
    let flash = BridgeFlash::new(Board::answering(
        "8388608 bytes written; signature verified",
    ));
    let (report, _) = write(&flash, &image(&dir)).await;
    std::assert_matches!(report, Err(StepError::Refused(_)), "{report:?}");
    assert_eq!(
        without_ring(&flash.board().seen()).len(),
        2,
        "no verify after an answer Atlas cannot read"
    );
}

#[tokio::test]
async fn a_count_that_is_not_the_image_s_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let short = BridgeFlash::new(Board::answering("raw_bytes=4096 outcome=0"));
    std::assert_matches!(
        write(&short, &image(&dir)).await.0,
        Err(StepError::Refused(_))
    );

    let mut board = Board::answering("raw_bytes=8388608 outcome=0");
    board.verify = Ok(b"raw_bytes=4096".to_vec());
    let misread = BridgeFlash::new(board);
    std::assert_matches!(
        write(&misread, &image(&dir)).await.0,
        Err(StepError::Refused(_))
    );
}

#[tokio::test]
async fn a_verify_whose_answer_is_lost_is_tried_again() {
    let dir = tempfile::tempdir().unwrap();
    let mut board = Board::answering("raw_bytes=8388608 outcome=0");
    board.verify = Err(CallError::Lost("the session ended".into()));
    let flash = BridgeFlash::new(board);
    std::assert_matches!(
        write(&flash, &image(&dir)).await.0,
        Err(StepError::Again(_))
    );
}

#[tokio::test]
async fn a_restart_that_takes_the_session_is_the_restart() {
    for (answer, ok) in [
        (Ok(Vec::new()), true),
        (Err(CallError::Lost("the session ended".into())), true),
        (
            Err(CallError::Ended(
                "the program that runs it went away".into(),
            )),
            true,
        ),
        (Err(CallError::NotSent("not connected".into())), false),
        (Err(CallError::Refused("NOT_SUPPORTED".into())), false),
    ] {
        let mut board = Board::answering("");
        board.reboot = answer.clone();
        let flash = BridgeFlash::new(board);
        let result = flash.reboot(&|_| {}).await;
        assert_eq!(result.is_ok(), ok, "{answer:?} -> {result:?}");
        assert_eq!(
            flash.board().seen(),
            [Seen::Call {
                name: "system.reboot.reboot".into(),
                words: vec![],
                job: false
            }]
        );
    }
}

#[tokio::test]
async fn the_ring_shows_each_state_in_order_when_the_board_lists_them_all() {
    let dir = tempfile::tempdir().unwrap();
    let mut board = Board::answering("raw_bytes=8388608 outcome=0");
    board.ring = Some(full_ring());
    let flash = BridgeFlash::new(board);
    let (report, _) = write(&flash, &image(&dir)).await;
    report.expect("the write is done");

    let seen = flash.board().seen();
    assert_eq!(
        seen.first(),
        Some(&Seen::Call {
            name: INDICATOR_STATES.into(),
            words: vec![],
            job: false
        }),
        "the states are asked once, first"
    );
    assert_eq!(
        seen.iter()
            .filter(|seen| matches!(seen, Seen::Call { name, .. } if name == INDICATOR_STATES))
            .count(),
        1
    );
    let sets = ring_sets(&seen);
    assert_eq!(sets.first(), Some(&("connected".to_owned(), 0xFFFF)));
    assert!(
        sets.iter()
            .all(|(state, _)| state != "failed" && state != "idle" && state != "receiving"),
        "the board's own states are not Atlas's to send"
    );
    assert_eq!(sets.last(), Some(&("done".to_owned(), 0xFFFF)));
    assert!(
        sets.iter()
            .all(|(state, _)| FLASH_STATES.contains(&state.as_str())),
        "every state is a flash state: {sets:?}"
    );
    assert!(sets.iter().all(|(state, _)| state != "link_lost"));
    let writing: Vec<u16> = sets
        .iter()
        .filter(|(state, _)| state == "writing")
        .map(|(_, p)| *p)
        .collect();
    assert!(writing.last().is_some_and(|p| *p == 1000), "{sets:?}");
    assert!(writing.windows(2).all(|w| w[0] <= w[1]), "{writing:?}");
    assert!(sets.iter().any(|(state, _)| state == "verifying"));
}

#[tokio::test]
async fn the_ring_is_off_when_the_board_lacks_the_flash_states() {
    let dir = tempfile::tempdir().unwrap();
    let flash = BridgeFlash::new(Board::answering("raw_bytes=8388608 outcome=0"));
    let (report, _) = write(&flash, &image(&dir)).await;
    report.expect("the write still runs");
    let seen = flash.board().seen();
    assert!(ring_sets(&seen).is_empty());
    assert_eq!(
        seen.iter()
            .filter(
                |seen| matches!(seen, Seen::Call { name, .. } if name.starts_with("indicator."))
            )
            .count(),
        1,
        "only the states are asked of a six-state board"
    );
}

#[tokio::test]
async fn an_image_the_write_refuses_before_sending_shows_image_refused_with_no_progress() {
    let dir = tempfile::tempdir().unwrap();
    let mut board = Board::answering("raw_bytes=8388608 outcome=0");
    board.ring = Some(full_ring());
    let flash = BridgeFlash::new(board);
    let mut bad = image(&dir);
    bad.sha256 = "not-a-digest".into();
    let (report, _) = write(&flash, &bad).await;
    std::assert_matches!(report, Err(StepError::Refused(_)), "{report:?}");
    let seen = flash.board().seen();
    assert!(without_ring(&seen).is_empty(), "nothing was sent");
    let sets = ring_sets(&seen);
    assert_eq!(sets.last(), Some(&("image_refused".to_owned(), 0xFFFF)));
    assert!(sets.iter().all(|(state, _)| state != "link_lost"));
}

#[tokio::test]
async fn a_board_with_no_ring_runs_the_write_without_it() {
    let dir = tempfile::tempdir().unwrap();
    let mut board = Board::answering("raw_bytes=8388608 outcome=0");
    board.ring = None;
    let flash = BridgeFlash::new(board);
    let (report, _) = write(&flash, &image(&dir)).await;
    report.expect("the write still runs");
    assert!(ring_sets(&flash.board().seen()).is_empty());
}

#[tokio::test]
async fn a_read_back_that_does_not_match_shows_verify_mismatch_on_the_ring() {
    let dir = tempfile::tempdir().unwrap();
    let mut board = Board::answering("raw_bytes=8388608 outcome=0");
    board.ring = Some(full_ring());
    board.verify = Ok(b"raw_bytes=4096".to_vec());
    let flash = BridgeFlash::new(board);
    let (report, _) = write(&flash, &image(&dir)).await;
    let Err(error) = report else {
        panic!("a short read-back is not a write")
    };
    std::assert_matches!(error, StepError::Refused(_));
    let sets = ring_sets(&flash.board().seen());
    assert_eq!(sets.last(), Some(&("verify_mismatch".to_owned(), 0xFFFF)));
}

#[tokio::test]
async fn a_stream_that_breaks_names_its_phase_and_the_bytes_taken() {
    let dir = tempfile::tempdir().unwrap();
    let mut board = Board::answering("raw_bytes=8388608 outcome=0");
    board.ring = Some(full_ring());
    board.stream_fails_after = Some(6);
    let flash = BridgeFlash::new(board);
    let (report, _) = write(&flash, &image(&dir)).await;
    let Err(StepError::Again(words)) = report else {
        panic!("a broken stream is tried again")
    };
    assert!(
        words.starts_with("streaming the image (after 6 of 19 bytes): "),
        "{words}"
    );
    let sets = ring_sets(&flash.board().seen());
    // write_failed carries the last per mille reached (6 of 19), never "no progress".
    assert_eq!(sets.last(), Some(&("write_failed".to_owned(), 315)));
}

#[tokio::test]
async fn a_ring_owned_by_system_flash_on_open_is_left_to_the_board() {
    let dir = tempfile::tempdir().unwrap();
    let mut board = Board::answering("raw_bytes=8388608 outcome=0");
    board.ring_states_error = Some(CallError::Refused(
        "NOT_PERMITTED: only flash may drive it".into(),
    ));
    let flash = BridgeFlash::new(board);
    let said = Mutex::new(Vec::new());
    let report = flash
        .write(&image(&dir), &|_| {}, &|line| {
            said.lock().unwrap().push(line);
        })
        .await;
    report.expect("the write runs cleanly while system-flash owns the ring");
    assert!(ring_sets(&flash.board().seen()).is_empty());
    let lines = said.lock().unwrap();
    assert!(
        lines.iter().any(|l| l.contains("driven by the board")),
        "expected board-owned ring message, got {lines:?}"
    );
}

#[tokio::test]
async fn a_ring_refusing_set_as_owned_stops_further_updates() {
    let dir = tempfile::tempdir().unwrap();
    let mut board = Board::answering("raw_bytes=8388608 outcome=0");
    board.ring = Some(full_ring());
    board.ring_set_error = Some(CallError::Refused(
        "NOT_PERMITTED: only flash may drive it".into(),
    ));
    let flash = BridgeFlash::new(board);
    let said = Mutex::new(Vec::new());
    let report = flash
        .write(&image(&dir), &|_| {}, &|line| {
            said.lock().unwrap().push(line);
        })
        .await;
    report.expect("the write runs cleanly after indicator.set is refused");
    assert_eq!(
        ring_sets(&flash.board().seen()).len(),
        1,
        "only the first indicator.set is tried before yielding to the board"
    );
    let lines = said.lock().unwrap();
    assert!(
        lines.iter().any(|l| l.contains("driven by the board")),
        "expected board-owned ring message, got {lines:?}"
    );
}
