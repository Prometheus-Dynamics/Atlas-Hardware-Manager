//! Which way an image goes on a board, chosen from the board's state (`atlas flash --device <serial>`).
//!
//! - A board that runs a slot, answers on Orion, is the board named and of the image's board, and offers
//!   `system.slots`, takes the image's slot through `system.slots` (`atlas slots <board> install`, then its trial):
//!   its data partition, its Orion identity, its settings and its saved time stay.
//! - A board in USB boot (its boot ROM, or its storage gadget), one that answers as the Lemnos flasher, and any board
//!   with `--fresh`, takes the whole-disk first flash. So does a running board whose product (`version.product`) is
//!   known and not the image's: a slot would keep one product's data under another's, so the image starts fresh,
//!   unless the caller gives `--keep-data`. A `.flash` image is the whole disk, its data partition included, so what
//!   the eMMC held is replaced, `/data` and the Orion identity with it (Raze #1 and #2, 2026-12-05). One line says so
//!   before the write; nothing asks.
//!
//! **A missing fact never chooses the whole disk** (2026-12-10: `offers` was missing for a moment on a running Raze,
//! and the whole disk was chosen). Each fact the choice reads, and what its absence does (a fact that is empty is
//! missing). "Refused" sends nothing; `--fresh`, the person's own word for the whole disk, is what lifts it, except
//! where it says otherwise. One test per row.
//!
//! | fact | when it is missing |
//! |---|---|
//! | the boards in USB boot (the USB bus) | the command ends: the list failed |
//! | a USB device's serial | that device is not the board named |
//! | an answer on Orion | refused |
//! | `serial` | refused, with `--fresh` too: it may be another board |
//! | `state` | refused |
//! | `family` | refused, with `--fresh` too: the image may be another board's |
//! | `offers`, or `system.slots/1` in it | refused: Lemnos's bridge may not have published all of it yet |
//! | `version.product`, or the image's product | the slot, which keeps the board's data |
//! | `version.slot` | nothing: it is only named in the lines |

use orion::node::Node;

/// The capability a board takes a slot install by (Lemnos `system.slots/1`).
// board: Lemnos 6716ee04 contracts/system-slots/src/lib.rs:84 (`#[contract("system.slots", version = 1, ...)]`)
pub const SLOTS_OFFER: &str = "system.slots/1";

/// What a board said about itself, signed, as the choice reads it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seen {
    /// `state`: `running` for a board that runs a slot; the Lemnos flasher says `flasher`.
    pub state: Option<String>,
    pub serial: Option<String>,
    pub family: Option<String>,
    /// `offers`, split on spaces; empty when the board did not say.
    pub offers: Vec<String>,
    /// `version.slot`: the slot it runs.
    pub slot: Option<String>,
    /// `version.product`: the product it runs.
    pub product: Option<String>,
    /// Its node key's fingerprint.
    pub fingerprint: String,
}

impl Seen {
    /// The facts of a signed node identity.
    #[must_use]
    pub fn from_node(node: &Node) -> Self {
        // An empty fact is a missing one.
        let fact = |name: &str| {
            node.fact(name)
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_owned)
        };
        Self {
            state: fact("state"),
            serial: fact("serial"),
            family: fact("family"),
            offers: node
                .fact("offers")
                .map(|offers| offers.split_whitespace().map(str::to_owned).collect())
                .unwrap_or_default(),
            slot: fact("version.slot"),
            product: fact("version.product"),
            fingerprint: node.fingerprint.clone(),
        }
    }
}

/// The way chosen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Way {
    /// Install the image's slot on the running board, then boot it on trial.
    Slot { running: String },
    /// Write the whole disk, for `why`. `running` is the board as it answered when it runs: it is restarted into its
    /// boot ROM first, and its data and identity are named in the line before the write.
    WholeDisk { running: Option<Seen>, why: String },
}

/// Chooses the way from the board's state. `usb_boot`: how the board named is in USB boot on this computer ("is in its
/// boot ROM"), or `None`. `seen`: what it answered on Orion, or why it did not. `serial`: the board as named (the boot
/// ROM's 8 hex digits or the SoC's 16). `image_product`: the product the image's slot names; `keep_data`: the caller
/// asked to install the slot over the board's data even when the board runs another product.
///
/// # Errors
///
/// The board that answered is not the one named or not of the image's board, or a fact the whole disk would follow
/// from is missing (the module's table): nothing is sent.
pub fn choose(
    fresh: bool,
    usb_boot: Option<&str>,
    seen: Result<&Seen, &str>,
    image_board: &str,
    serial: &str,
    image_product: Option<&str>,
    keep_data: bool,
) -> Result<Way, String> {
    if let Some(words) = usb_boot {
        return Ok(Way::WholeDisk {
            running: None,
            why: format!("the board {words}"),
        });
    }
    let seen = match seen {
        Ok(seen) => seen,
        // With --fresh the write itself still needs the board in USB boot.
        Err(why) if fresh => {
            return Ok(Way::WholeDisk {
                running: None,
                why: format!("the board does not answer on Orion ({why}); --fresh"),
            });
        }
        Err(why) => {
            return Err(format!(
                "the board does not answer on Orion ({why}) and is not in USB boot, so what it holds is not known: nothing was sent. If it is starting, run this again; to write the whole disk, put it in USB boot (hold its boot button while plugging it in)"
            ));
        }
    };
    let Some(have) = seen.serial.as_deref().map(str::to_ascii_lowercase) else {
        return Err(format!(
            "the board that answers for {serial} did not say its serial, so it may be another board: nothing was sent. Run this again, or put the board in USB boot (hold its boot button while plugging it in)"
        ));
    };
    let want = serial.to_ascii_lowercase();
    if !(have.ends_with(&want) || want.ends_with(&have)) {
        return Err(format!(
            "the board that answers for {serial} says its serial is {have}: nothing was sent"
        ));
    }
    let state = seen.state.as_deref().unwrap_or("");
    if state == atlas_first_flash::FLASHER_STATE {
        return Ok(Way::WholeDisk {
            running: None,
            why: "the board answers as the flasher".to_owned(),
        });
    }
    let Some(family) = seen.family.as_deref() else {
        return Err(
            "the board did not say which board it is, so whether the image is for it is not known: nothing was sent. Run this again, or put the board in USB boot (hold its boot button while plugging it in)"
                .to_owned(),
        );
    };
    if family != image_board {
        return Err(format!(
            "the image is for {image_board}; the board is a {family}: nothing was sent"
        ));
    }
    if fresh {
        return Ok(Way::WholeDisk {
            running: Some(seen.clone()),
            why: "--fresh".to_owned(),
        });
    }
    if state != "running" {
        return Err(format!(
            "the board answers as {}, not as a running board: {UNKNOWN}",
            if state.is_empty() {
                "nothing named"
            } else {
                state
            }
        ));
    }
    if !seen.offers.iter().any(|offer| offer == SLOTS_OFFER) {
        return Err(if seen.offers.is_empty() {
            format!("the board runs but did not say what it offers: {UNKNOWN}")
        } else {
            format!("the board runs but does not offer {SLOTS_OFFER}: {UNKNOWN}")
        });
    }
    if let (Some(image), Some(running)) = (image_product, seen.product.as_deref())
        && image != running
        && !keep_data
    {
        return Ok(Way::WholeDisk {
            running: Some(seen.clone()),
            why: format!(
                "the image is {image} and the board runs {running}: a slot would keep {running}'s data (/data) under {image}, so {image} starts fresh (--keep-data installs the slot over the data instead)"
            ),
        });
    }
    Ok(Way::Slot {
        running: seen
            .slot
            .clone()
            .unwrap_or_else(|| "a slot it does not name".to_owned()),
    })
}

/// What a refusal over a missing fact says next.
const UNKNOWN: &str = "whether it takes a slot is not known, and nothing was sent. Run this again; to write the whole disk instead (it replaces /data and the Orion identity), give --fresh";

/// The one line said before a whole-disk write: what it replaces. `None` for a slot install, which replaces nothing.
#[must_use]
pub fn replaces_line(way: &Way) -> Option<String> {
    match way {
        Way::Slot { .. } => None,
        Way::WholeDisk {
            running: Some(seen),
            ..
        } => Some(format!(
            "whole disk: the board runs {}; its data partition (/data) and its Orion identity ({}) are replaced, its settings and saved time with them",
            seen.slot.as_deref().unwrap_or("a slot it does not name"),
            seen.fingerprint
        )),
        Way::WholeDisk { running: None, .. } => Some(
            "whole disk: the eMMC is written from its first byte; a data partition (/data) and an Orion identity on it are replaced"
                .to_owned(),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn running() -> Seen {
        Seen {
            state: Some("running".into()),
            serial: Some("a317bcbee5226d57".into()),
            family: Some("raze".into()),
            offers: vec!["system.reboot/1".into(), SLOTS_OFFER.into()],
            slot: Some("helios-raze-2026.1.0-dev.1104-7733942c".into()),
            product: Some("helios-raze".into()),
            fingerprint: "sha256:9a9b2e7a79dabcb8ded06c9727d6aa04".into(),
        }
    }

    #[test]
    fn a_running_board_of_the_images_board_takes_the_slot() {
        let way = choose(
            false,
            None,
            Ok(&running()),
            "raze",
            "a317bcbee5226d57",
            None,
            false,
        )
        .unwrap();
        assert_eq!(
            way,
            Way::Slot {
                running: "helios-raze-2026.1.0-dev.1104-7733942c".into()
            }
        );
        assert_eq!(replaces_line(&way), None);
        // The boot ROM's eight digits name the same board.
        let way = choose(false, None, Ok(&running()), "raze", "e5226d57", None, false).unwrap();
        std::assert_matches!(way, Way::Slot { .. }, "{way:?}");
    }

    #[test]
    fn fresh_writes_the_whole_disk_and_says_what_it_replaces() {
        let way = choose(
            true,
            None,
            Ok(&running()),
            "raze",
            "a317bcbee5226d57",
            None,
            false,
        )
        .unwrap();
        let Way::WholeDisk {
            running: Some(_),
            why,
        } = &way
        else {
            panic!("{way:?}");
        };
        assert_eq!(why, "--fresh");
        let line = replaces_line(&way).unwrap();
        assert!(
            line.contains("/data") && line.contains("Orion identity"),
            "{line}"
        );
        assert!(line.contains("sha256:9a9b2e7a"), "{line}");
        assert!(
            line.contains("helios-raze-2026.1.0-dev.1104-7733942c"),
            "{line}"
        );
    }

    #[test]
    fn a_board_in_usb_boot_or_flashing_writes_the_whole_disk() {
        for way in [
            choose(
                false,
                Some("is in its boot ROM"),
                Err("not asked"),
                "raze",
                "e5226d57",
                None,
                false,
            )
            .unwrap(),
            choose(
                false,
                Some("runs its storage gadget"),
                Ok(&running()),
                "raze",
                "e5226d57",
                None,
                false,
            )
            .unwrap(),
            choose(
                false,
                None,
                Ok(&Seen {
                    state: Some("flasher".into()),
                    ..running()
                }),
                "raze",
                "e5226d57",
                None,
                false,
            )
            .unwrap(),
        ] {
            assert!(
                matches!(way, Way::WholeDisk { running: None, .. }),
                "{way:?}"
            );
            assert!(replaces_line(&way).unwrap().contains("/data"));
        }
    }

    /// The choice for a running Raze with one fact changed, for every product and --keep-data: the same each time.
    fn without(fresh: bool, change: impl FnOnce(&mut Seen)) -> Result<Way, String> {
        let mut seen = running();
        change(&mut seen);
        let choose = |product, keep_data| {
            choose(
                fresh,
                None,
                Ok(&seen),
                "raze",
                "a317bcbee5226d57",
                product,
                keep_data,
            )
        };
        let way = choose(None, false);
        for product in [None, Some("helios-raze"), Some("raze-bench")] {
            for keep_data in [false, true] {
                assert_eq!(choose(product, keep_data).is_err(), way.is_err());
            }
        }
        way
    }

    fn refused(way: &Result<Way, String>, words: &str) {
        let why = way.as_ref().unwrap_err();
        assert!(
            why.contains(words) && why.contains("nothing was sent"),
            "{why}"
        );
    }

    fn whole_disk(way: &Result<Way, String>) {
        std::assert_matches!(way, Ok(Way::WholeDisk { .. }), "{way:?}");
    }

    // One test per fact of the module's table: its absence never chooses the whole disk.

    #[test]
    fn no_answer_is_refused_unless_fresh() {
        let choose = |fresh| {
            choose(
                fresh,
                None,
                Err("connection timed out"),
                "raze",
                "e5226d57",
                None,
                false,
            )
        };
        refused(
            &choose(false),
            "does not answer on Orion (connection timed out)",
        );
        whole_disk(&choose(true));
    }

    #[test]
    fn no_serial_is_refused_even_when_fresh() {
        for fresh in [false, true] {
            refused(
                &without(fresh, |seen| seen.serial = None),
                "did not say its serial",
            );
            // A flasher too: it may be another board's.
            let flasher = |seen: &mut Seen| {
                seen.serial = None;
                seen.state = Some("flasher".into());
            };
            refused(&without(fresh, flasher), "did not say its serial");
        }
    }

    #[test]
    fn no_state_or_an_unknown_one_is_refused_unless_fresh() {
        for state in [None, Some("starting".to_owned())] {
            refused(
                &without(false, |seen| seen.state.clone_from(&state)),
                "not as a running board",
            );
            whole_disk(&without(true, |seen| seen.state.clone_from(&state)));
        }
    }

    #[test]
    fn no_family_is_refused_even_when_fresh() {
        for fresh in [false, true] {
            refused(
                &without(fresh, |seen| seen.family = None),
                "did not say which board it is",
            );
        }
    }

    #[test]
    fn no_offers_or_none_of_slots_is_refused_unless_fresh() {
        refused(
            &without(false, |seen| seen.offers.clear()),
            "did not say what it offers",
        );
        refused(
            &without(false, |seen| seen.offers = vec!["system.reboot/1".into()]),
            "does not offer system.slots/1",
        );
        whole_disk(&without(true, |seen| seen.offers.clear()));
    }

    #[test]
    fn no_product_or_slot_name_takes_the_slot() {
        for image in [None, Some("raze-bench")] {
            let seen = Seen {
                product: None,
                slot: None,
                ..running()
            };
            let way = choose(false, None, Ok(&seen), "raze", "e5226d57", image, false).unwrap();
            std::assert_matches!(way, Way::Slot { .. }, "{image:?}: {way:?}");
        }
    }

    #[test]
    fn an_empty_fact_is_a_missing_one() {
        // What a board publishes is text facts (type 4); an empty or blank one says nothing.
        let node = Node {
            name: "board".into(),
            cluster: String::new(),
            public_key: [7; 32],
            fingerprint: "sha256:test".into(),
            revision: 0,
            time_ms: 0,
            facts: ["state", "serial", "family", "offers", "version.product"]
                .map(|name| orion::node::Fact {
                    name: name.into(),
                    ty: 4,
                    value: b" ".to_vec(),
                })
                .into(),
        };
        let seen = Seen::from_node(&node);
        assert_eq!(
            (seen.state, seen.serial, seen.family, seen.product),
            (None, None, None, None)
        );
        assert_eq!(seen.offers, Vec::<String>::new());
    }

    #[test]
    fn another_board_or_another_family_is_refused() {
        let other = Seen {
            serial: Some("0708c973b00a37bc".into()),
            ..running()
        };
        assert!(choose(false, None, Ok(&other), "raze", "e5226d57", None, false).is_err());
        assert!(
            choose(
                false,
                None,
                Ok(&running()),
                "zero-3e",
                "e5226d57",
                None,
                false
            )
            .is_err()
        );
        // --fresh does not lift either.
        assert!(
            choose(
                true,
                None,
                Ok(&running()),
                "zero-3e",
                "e5226d57",
                None,
                false
            )
            .is_err()
        );
    }

    #[test]
    fn an_image_of_another_product_starts_fresh_unless_the_data_is_kept() {
        let serial = "a317bcbee5226d57";
        // The board runs helios-raze; the image is another product of the same board.
        let way = choose(
            false,
            None,
            Ok(&running()),
            "raze",
            serial,
            Some("raze-bench"),
            false,
        )
        .unwrap();
        let Way::WholeDisk {
            running: Some(_),
            why,
        } = &way
        else {
            panic!("{way:?}");
        };
        assert!(
            why.contains("the image is raze-bench and the board runs helios-raze")
                && why.contains("starts fresh")
                && why.contains("--keep-data"),
            "{why}"
        );
        assert!(replaces_line(&way).unwrap().contains("/data"));
        // Asked to keep the data: the slot goes on over it.
        let way = choose(
            false,
            None,
            Ok(&running()),
            "raze",
            serial,
            Some("raze-bench"),
            true,
        )
        .unwrap();
        std::assert_matches!(way, Way::Slot { .. }, "{way:?}");
        // The same product, or an image or board that names none: the slot, as before.
        for (image, board) in [
            (Some("helios-raze"), Some("helios-raze")),
            (None, Some("helios-raze")),
            (Some("raze-bench"), None),
        ] {
            let seen = Seen {
                product: board.map(str::to_owned),
                ..running()
            };
            let way = choose(false, None, Ok(&seen), "raze", serial, image, false).unwrap();
            std::assert_matches!(way, Way::Slot { .. }, "{image:?} on {board:?}: {way:?}");
        }
        // --fresh still writes the whole disk, its own reason given.
        let way = choose(
            true,
            None,
            Ok(&running()),
            "raze",
            serial,
            Some("raze-bench"),
            true,
        )
        .unwrap();
        std::assert_matches!(way, Way::WholeDisk { ref why, .. } if why == "--fresh", "{way:?}");
    }
}
