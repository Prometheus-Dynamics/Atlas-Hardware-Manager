//! Which way an image goes on a board, chosen from the board's state (`atlas flash --device <serial>`).
//!
//! - A board that runs a slot, answers on Orion, is the board named and of the image's board, and offers
//!   `system.slots`, takes the image's slot through `system.slots` (`atlas slots <board> install`, then its trial):
//!   its data partition, its Orion identity, its settings and its saved time stay.
//! - A board in its boot ROM, one that does not answer, one that answers as something other than a running board
//!   (the Lemnos flasher), one that says it offers no `system.slots`, and any board with `--fresh`, takes the whole-disk first
//!   flash. So does a running board whose product (`version.product`) is not the image's: a slot would keep one
//!   product's data under another's, so the image starts fresh, unless the caller gives `--keep-data`. A `.flash` image is the whole disk, its data partition included, so what the eMMC held is replaced, `/data`
//!   and the Orion identity with it (Raze #1 and #2, 2026-12-05). One line says so before the write; nothing asks.
//!
//! A board that is not the one named, or not of the image's board, is refused before anything is sent: neither way
//! is right for it. So is a running board that did not say what it offers, unless `--fresh`.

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
    /// `offers`, split on spaces. `None` when the board did not say: that is not offering nothing.
    pub offers: Option<Vec<String>>,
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
        let fact = |name: &str| node.fact(name).map(str::to_owned);
        Self {
            state: fact("state"),
            serial: fact("serial"),
            family: fact("family"),
            offers: node
                .fact("offers")
                .map(|offers| offers.split_whitespace().map(str::to_owned).collect())
                .filter(|offers: &Vec<String>| !offers.is_empty()),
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

/// Chooses the way from the board's state. `in_rom`: the board named is in its boot ROM on this computer. `seen`:
/// what it answered on Orion, or why it did not. `serial`: the board as named (the boot ROM's 8 hex digits or the
/// SoC's 16). `image_product`: the product the image's slot names; `keep_data`: the caller asked to install the slot
/// over the board's data even when the board runs another product.
///
/// # Errors
///
/// The board that answered is not the one named, not of the image's board, or runs and did not say what it offers:
/// nothing is sent.
pub fn choose(
    fresh: bool,
    in_rom: bool,
    seen: Result<&Seen, &str>,
    image_board: &str,
    serial: &str,
    image_product: Option<&str>,
    keep_data: bool,
) -> Result<Way, String> {
    if in_rom {
        return Ok(Way::WholeDisk {
            running: None,
            why: "the board is in its boot ROM".to_owned(),
        });
    }
    let seen = match seen {
        Ok(seen) => seen,
        Err(why) => {
            return Ok(Way::WholeDisk {
                running: None,
                why: format!("the board does not answer on Orion ({why})"),
            });
        }
    };
    let want = serial.to_ascii_lowercase();
    if let Some(have) = seen.serial.as_deref().map(str::to_ascii_lowercase)
        && !(have.ends_with(&want) || want.ends_with(&have))
    {
        return Err(format!(
            "the board that answers for {serial} says its serial is {have}: nothing was sent"
        ));
    }
    let state = seen.state.as_deref().unwrap_or("");
    if state != "running" {
        return Ok(Way::WholeDisk {
            running: None,
            why: format!(
                "the board answers as {}, not as a running board",
                if state.is_empty() {
                    "nothing named"
                } else {
                    state
                }
            ),
        });
    }
    if let Some(family) = seen.family.as_deref()
        && family != image_board
    {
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
    // The whole disk replaces the board's data, so it never follows from a fact the board did not give: the same board
    // that says nothing now (Lemnos's bridge has not published again since a restart; Raze #2, 2026-12-10) offers
    // slots a moment later.
    let Some(offers) = &seen.offers else {
        return Err(
            "the board runs but did not say what it offers, so whether it takes a slot is not known: nothing was sent. Run this again; to write the whole disk instead (it replaces /data and the Orion identity), give --fresh"
                .to_owned(),
        );
    };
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
    if !offers.iter().any(|offer| offer == SLOTS_OFFER) {
        return Ok(Way::WholeDisk {
            running: Some(seen.clone()),
            why: format!("the board does not offer {SLOTS_OFFER}"),
        });
    }
    Ok(Way::Slot {
        running: seen
            .slot
            .clone()
            .unwrap_or_else(|| "a slot it does not name".to_owned()),
    })
}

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
            offers: Some(vec!["system.reboot/1".into(), SLOTS_OFFER.into()]),
            slot: Some("helios-raze-2026.1.0-dev.1104-7733942c".into()),
            product: Some("helios-raze".into()),
            fingerprint: "sha256:9a9b2e7a79dabcb8ded06c9727d6aa04".into(),
        }
    }

    #[test]
    fn a_running_board_of_the_images_board_takes_the_slot() {
        let way = choose(
            false,
            false,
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
        let way = choose(
            false,
            false,
            Ok(&running()),
            "raze",
            "e5226d57",
            None,
            false,
        )
        .unwrap();
        std::assert_matches!(way, Way::Slot { .. }, "{way:?}");
    }

    #[test]
    fn fresh_writes_the_whole_disk_and_says_what_it_replaces() {
        let way = choose(
            true,
            false,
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
    fn a_board_in_its_boot_rom_or_silent_or_flashing_writes_the_whole_disk() {
        for way in [
            choose(
                false,
                true,
                Err("not asked"),
                "raze",
                "e5226d57",
                None,
                false,
            )
            .unwrap(),
            choose(
                false,
                false,
                Err("connection timed out"),
                "raze",
                "e5226d57",
                None,
                false,
            )
            .unwrap(),
            choose(
                false,
                false,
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

    #[test]
    fn a_board_without_slots_writes_the_whole_disk_after_its_restart() {
        let seen = Seen {
            offers: Some(vec!["system.reboot/1".into()]),
            ..running()
        };
        let way = choose(false, false, Ok(&seen), "raze", "e5226d57", None, false).unwrap();
        assert!(
            matches!(
                way,
                Way::WholeDisk {
                    running: Some(_),
                    ..
                }
            ),
            "{way:?}"
        );
    }

    #[test]
    fn a_running_board_that_does_not_say_what_it_offers_is_refused() {
        let seen = Seen {
            offers: None,
            ..running()
        };
        let choose = |fresh, product, keep_data| {
            choose(
                fresh,
                false,
                Ok(&seen),
                "raze",
                "a317bcbee5226d57",
                product,
                keep_data,
            )
        };
        for product in [None, Some("helios-raze"), Some("raze-bench")] {
            for keep_data in [false, true] {
                let why = choose(false, product, keep_data).unwrap_err();
                assert!(
                    why.contains("did not say what it offers") && why.contains("--fresh"),
                    "{why}"
                );
            }
        }
        // Asked for in so many words, the whole disk is written.
        let way = choose(true, None, false).unwrap();
        std::assert_matches!(
            way,
            Way::WholeDisk {
                running: Some(_),
                ..
            },
            "{way:?}"
        );
    }

    #[test]
    fn another_board_or_another_family_is_refused() {
        let other = Seen {
            serial: Some("0708c973b00a37bc".into()),
            ..running()
        };
        assert!(choose(false, false, Ok(&other), "raze", "e5226d57", None, false).is_err());
        assert!(
            choose(
                false,
                false,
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
                false,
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
            false,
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
            false,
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
            let way = choose(false, false, Ok(&seen), "raze", serial, image, false).unwrap();
            std::assert_matches!(way, Way::Slot { .. }, "{image:?} on {board:?}: {way:?}");
        }
        // --fresh still writes the whole disk, its own reason given.
        let way = choose(
            true,
            false,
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
