//! `atlas-next usb-boot`: USB boots a board with the boot files of a product's OS image, through the
//! SystemCore agent's boot-only job. The eMMC is never written: the job has no write path.
//!
//! The one input is the OS image (`--image`, the `.img.xz` a first flash writes). Its slot (the
//! signed manifest and the boot list the image keeps) and its boot partition are both read from it;
//! no other build output is asked for.
//!
//! Before anything is sent the tool checks, and refuses on any failure, naming each reason:
//!
//! 1. the image's one slot is signed, its signature verifies with the given public key, and its
//!    manifest is read;
//! 2. the image's boot partition (the FAT that `lemnos-ctl boot-partition` made) holds a bay set whose
//!    committed record (read with Lemnos's own readers) names the bundle's slot; the bundle lists
//!    exactly that record's members (the five roles, then its firmware overlays), and each is in
//!    the bay with the record's and the bundle's SHA-256 (of the stored bytes, the record's length);
//! 3. the partition's `config.txt` (or a file it includes) loads the ramoops overlay
//!    (`dtoverlay=ramoops-pi5`, parameters allowed), and the overlay is where the firmware reads
//!    it (the root's `overlays/`, or the slot's bay with its `overlays/README`): without them
//!    link 1 cannot be judged, because its proof is the board's pstore;
//! 4. in the tree form, every file of the partition's tree can be named to the agent.
//!
//! Two forms. The tree form serves the partition's own file tree by name, bay files at their stored
//! length. The BAY-EXACT form (`--bay-exact`) serves the partition image byte for byte as
//! `boot.img` with an outer `config.txt` of `boot_ramdisk=1`, so the second stage's own FAT reader
//! walks the image as built, padding included. Both add `bootcode5.bin` (the Pi's second stage,
//! from the flasher files). `--control padded --base <A's partition>` (BAY-EXACT only) serves option R's
//! control C: A's image with only its slot's bay padded back as the Nov 20 layout padded it, refused
//! on any second difference. The job's events
//! are followed to `boot-end`.
//!
//! `--serve-dir <dir>` (BAY-EXACT only) serves from this PC instead of an agent: it writes the checked
//! set into a new directory (boot.img, the outer config.txt, the flasher folder's whole second stage
//! under `2712/` and `bootcode5.bin` again at the top, where rpiboot checks for it; never an EEPROM
//! file) with `SHA256SUMS`, and prints the `rpiboot -v -d`
//! command, whose log names the stage it loaded and each file the Pi asked for.

mod fat;
mod http;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::io::Write;
use std::path::PathBuf;
use std::time::Duration;

use atlas_bundle::inspect_bundle;
use atlas_release::PublicKey;
use lemnos_slot_store::bays;
use sha2::{Digest, Sha256};
use tokio::sync::mpsc;

use crate::Env;
use crate::args::UsbBootOptions;

/// The line that makes the board's kernel write its pstore (crash log) to ramoops.
pub const RAMOOPS_LINE: &str = "dtoverlay=ramoops-pi5";
/// The overlay file `RAMOOPS_LINE` loads.
pub const RAMOOPS_OVERLAY: &str = "overlays/ramoops-pi5.dtbo";
/// The Pi's second-stage bootloader the boot ROM sends first.
pub const SECOND_STAGE: &str = "bootcode5.bin";
/// The default folder of `bootcode5.bin`: the Pi flasher files of the pinned device recipes,
/// resolved relative to the current working directory (never embedding a builder's checkout path).
pub const DEFAULT_BOOTFILES: &str = "helios/devices/families/bcm2712/flasher";

fn default_bootfiles() -> PathBuf {
    if let Ok(mut dir) = std::env::current_dir() {
        loop {
            let candidate = dir.join(DEFAULT_BOOTFILES);
            if candidate.is_dir() {
                return candidate;
            }
            if !dir.pop() {
                break;
            }
        }
    }
    PathBuf::from(DEFAULT_BOOTFILES)
}
/// The bay sets of the boot partition: the default, the previous and the one being installed.
const BAY_SETS: usize = 3;
const POLL: Duration = Duration::from_millis(500);

/// One file the job serves: its path, its bytes, their SHA-256 and what it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Served {
    pub path: String,
    pub bytes: Vec<u8>,
    pub sha256: String,
    pub role: String,
}

/// The checked plan: what would be sent, and which slot it is.
#[derive(Debug, PartialEq, Eq)]
pub struct Plan {
    pub slot: String,
    pub board: String,
    pub bay: String,
    pub form: Form,
    pub files: Vec<Served>,
    /// How the boot partition was found, when not by its label: an image built before its Lemnos
    /// labelled the boot partition. Said in one line with the plan.
    pub boot_found: Option<String>,
}

/// How the boot partition is served.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Form {
    /// The partition's file tree by name, bay files at their stored length.
    Tree,
    /// The partition image byte for byte as `boot.img`, with an outer `boot_ramdisk=1` config.txt.
    BayExact,
    /// As `BayExact`, the padded control: A's image with only the bay padding put back.
    Padded,
}

/// A control run, served beside the real test to read its result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Control {
    /// Option R's control C: the Nov 20 fault and nothing else. The partition is `base` (run A's,
    /// whose bay members are stored at their exact lengths) with only the slot's bay members padded
    /// back to fixed sizes, each with one pad byte (zeros, or spaces for cmdline.txt) as the Nov 20
    /// layout padded them; the image is the same size. Any second difference is refused.
    Padded { base: PathBuf },
}

/// The BAY-EXACT form's file names: the image, loaded by the second stage as a FAT ramdisk.
pub const BAY_EXACT_IMAGE: &str = "boot.img";
/// The BAY-EXACT form's outer config.txt.
pub const BAY_EXACT_CONFIG: &str = "boot_ramdisk=1\n";

/// The label of the boot partition's FAT, which is how the image says which partition it is: the
/// board's `boot_label`, or Lemnos's default when the board file names none.
const BOOT_LABEL: &str = lemnos_slot_store::fatimage::DEFAULT_LABEL;
/// The largest boot partition read (it is held in memory).
const MAX_BOOT_PARTITION: u64 = 1 << 30;

/// A scratch directory for reading the image, removed when dropped.
struct Scratch(PathBuf);

impl Scratch {
    fn make() -> Result<Self, String> {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "atlas-next-usb-boot-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&path)
            .map_err(|error| format!("the scratch directory {}: {error}", path.display()))?;
        Ok(Self(path))
    }

    fn path(&self) -> &std::path::Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The one slot the image holds.
fn one_slot(image: &std::path::Path, scratch: &std::path::Path) -> Result<String, String> {
    let probe = atlas_image::probe_board(image, scratch)
        .map_err(|error| format!("the image {}: {error}: nothing was sent", image.display()))?;
    match probe.slots.as_slice() {
        [slot] => Ok(slot.clone()),
        [] => Err(format!(
            "the image {} holds no slot: nothing was sent",
            image.display()
        )),
        several => Err(format!(
            "the image {} holds {} slots ({}), and a USB boot is of one: nothing was sent",
            image.display(),
            several.len(),
            several.join(", ")
        )),
    }
}

/// The GPT name of the boot partition, the lookup for an image built before its Lemnos labelled the
/// boot FAT. An MBR names no partition, so a pre-label MBR image is still refused.
const BOOT_GPT_NAME: &str = "boot";

/// The image's boot partition, byte for byte, found by its label; on an image without the label,
/// by the old lookup (its GPT name), with the one line that says so.
fn boot_partition_of(
    image: &std::path::Path,
    scratch: &std::path::Path,
) -> Result<(Vec<u8>, Option<String>), String> {
    let refused = |error: atlas_image::ImageError| {
        format!(
            "the boot partition of the image {}: {error}: nothing was sent",
            image.display()
        )
    };
    match atlas_image::partition_bytes_labelled(image, scratch, BOOT_LABEL, MAX_BOOT_PARTITION) {
        Ok(bytes) => Ok((bytes, None)),
        Err(labelled) if labelled.to_string().contains("the image has no ") => {
            // Lemnos labels the boot FAT from 214c0ca7 on (BOOT-FAT-LABEL); the way-back images
            // on the bench predate it, and are still read the old way.
            atlas_image::partition_bytes_named(image, scratch, BOOT_GPT_NAME, MAX_BOOT_PARTITION)
                .map(|bytes| {
                    (
                        bytes,
                        Some(format!(
                            "no boot label: found boot by its GPT name {BOOT_GPT_NAME:?}; an image built at Lemnos 214c0ca7 or later has one"
                        )),
                    )
                })
                .map_err(|named| {
                    format!(
                        "the boot partition of the image {}: {labelled}; nor by the old lookup: {named}: nothing was sent",
                        image.display()
                    )
                })
        }
        Err(error) => Err(refused(error)),
    }
}

/// Checks everything before anything is sent. `Err` carries every refusal, each in plain words.
///
/// # Errors
///
/// The list of refusals, when any check fails.
pub fn make_plan(opts: &UsbBootOptions) -> Result<Plan, Vec<String>> {
    let key_text = std::fs::read_to_string(&opts.pubkey)
        .map_err(|error| vec![format!("the public key {}: {error}", opts.pubkey.display())])?;
    let key = PublicKey::parse(&key_text)
        .map_err(|error| vec![format!("the public key {}: {error}", opts.pubkey.display())])?;
    let scratch = Scratch::make().map_err(|error| vec![error])?;
    let slot = one_slot(&opts.image, scratch.path()).map_err(|error| vec![error])?;
    // The slot as a board would take it, rebuilt from what the image keeps: nothing is signed here.
    let mut bundle = Vec::new();
    atlas_bundle::bundle_from_image(&opts.image, scratch.path(), &slot, &mut bundle).map_err(
        |error| {
            vec![format!(
                "the slot {slot} of the image {}: {error}: nothing was sent",
                opts.image.display()
            )]
        },
    )?;
    let inspected = inspect_bundle(std::io::Cursor::new(bundle), &[key]).map_err(|error| {
        vec![format!(
            "the image's slot is refused: {error}: nothing was sent"
        )]
    })?;
    let manifest = inspected.manifest;
    let (image, boot_found) =
        boot_partition_of(&opts.image, scratch.path()).map_err(|error| vec![error])?;
    let tree = fat::read_tree(image.clone())
        .map_err(|error| vec![format!("{error}: nothing was sent")])?;

    let mut refusals = Vec::new();
    // The slot's bay members (path under the set, stored length), for the padded control.
    let mut bay_members: Vec<(String, u64)> = Vec::new();
    for group in fat::collisions(&tree) {
        refusals.push(format!(
            "{} collide ignoring case on the boot partition (the firmware's requests would match both): nothing was sent",
            group.join(" and ")
        ));
    }

    // The bay set that holds the slot, and its record.
    let bay = (0..BAY_SETS).find_map(|set| {
        let (_, record) = fat::find(&tree, &format!("slots/bay{set}/bayinfo.rec"))?;
        let info = fat::parse_bayinfo(record)?;
        (info.slot.as_deref() == Some(manifest.id.as_str())).then_some((set, info))
    });
    // The bay's members, by name: the partition's own firmware-overlays.txt (Lemnos layout v6),
    // which the record's lengths and hash prefixes follow in written order.
    let layout = match fat::layout(&tree) {
        Ok(layout) => Some(layout),
        Err(problem) => {
            refusals.push(format!("{problem}: nothing was sent"));
            None
        }
    };
    // What each served file's bytes are: the tree's bytes, except a bay file, which is served at
    // its stored length (the bytes the manifest hashes), never padded to the bay's size.
    let mut served_bytes: BTreeMap<String, Vec<u8>> = tree.clone();
    let mut bay_set = 0;
    match (bay, layout) {
        (None, _) => refusals.push(format!(
            "no bay set of the boot partition holds slot {:?} (a committed bayinfo.rec names it): nothing was sent",
            manifest.id
        )),
        (Some(_), None) => {}
        (Some((set, info)), Some(layout)) => {
            bay_set = set;
            // The bundle lists the payloads (the five roles, then each firmware overlay and file);
            // the set holds them as written (the device tree under each of the board's names, then
            // the form's generated file).
            let bundle_names = layout.paths();
            let listed: BTreeSet<&str> = manifest.boot.files.keys().map(String::as_str).collect();
            let wanted: BTreeSet<&str> = bundle_names.iter().map(String::as_str).collect();
            if listed != wanted {
                refusals.push(format!(
                    "the slot's boot files are {listed:?}, but the boot partition's firmware-overlays.txt makes {wanted:?}: nothing was sent"
                ));
            }
            let names = layout.names();
            if names.len() != info.members.len() {
                refusals.push(format!(
                    "bay{set}'s record holds {} files and the boot partition's firmware-overlays.txt makes {}: nothing was sent",
                    info.members.len(),
                    names.len()
                ));
            } else {
                let mut full: Vec<(String, u64, [u8; 32])> = Vec::new();
                for ((path, source), (len, prefix)) in
                    names.iter().zip(layout.sources()).zip(&info.members)
                {
                    let wanted = format!("slots/bay{set}/{path}");
                    let Some((real, bytes)) = fat::find(&tree, &wanted) else {
                        refusals.push(format!(
                            "{path} is missing from bay{set} of the boot partition: nothing was sent"
                        ));
                        continue;
                    };
                    let Some(stored_bytes) = usize::try_from(*len).ok().and_then(|n| bytes.get(..n))
                    else {
                        refusals.push(format!(
                            "{path} in bay{set} is shorter than its record's {len} bytes: nothing was sent"
                        ));
                        continue;
                    };
                    let digest: [u8; 32] = Sha256::digest(stored_bytes).into();
                    if digest[..8] != prefix[..] {
                        refusals.push(format!(
                            "{path} in bay{set}: the file does not match the boot partition's own record: nothing was sent"
                        ));
                    }
                    full.push((path.clone(), *len, digest));
                    bay_members.push((path.clone(), *len));
                    if let Some(bundle_sha) =
                        source.and_then(|i| manifest.boot.files.get(&bundle_names[i]))
                    {
                        let actual = sha256_hex(stored_bytes);
                        if &actual != bundle_sha {
                            refusals.push(format!(
                                "{path}: the slot's manifest says SHA-256 {bundle_sha}, the boot partition holds SHA-256 {actual}: refused, nothing was sent"
                            ));
                        }
                    }
                    served_bytes.insert(real.to_string(), stored_bytes.to_vec());
                }
                if full.len() == names.len() && bays::list_digest(&full) != info.digest {
                    refusals.push(format!(
                        "bay{set}'s record digest differs from its files' list: nothing was sent"
                    ));
                }
            }
        }
    }

    refusals.extend(ramoops_refusals(&tree, bay_set));

    // The agent takes one to four segments, each a valid name. Only the tree form names the
    // partition's own paths to it; the BAY-EXACT form sends three fixed names.
    if !opts.bay_exact {
        let unservable: Vec<&String> = tree.keys().filter(|path| !servable(path)).collect();
        if !unservable.is_empty() {
            refusals.push(format!(
                "the agent's boot-only API cannot take these paths (one to four valid name segments): {}: nothing was sent",
                unservable.iter().map(|p| p.as_str()).collect::<Vec<_>>().join(", ")
            ));
        }
    }

    let bootfiles = opts.bootfiles.clone().unwrap_or_else(default_bootfiles);
    let second_stage_path = bootfiles.join(SECOND_STAGE);
    let second_stage = match std::fs::read(&second_stage_path) {
        Ok(bytes) => Some(bytes),
        Err(error) => {
            refusals.push(format!(
                "the second stage {}: {error}: nothing was sent",
                second_stage_path.display()
            ));
            None
        }
    };
    if fat::find(&tree, SECOND_STAGE).is_some() {
        refusals.push(format!(
            "the boot partition already holds {SECOND_STAGE} (ignoring case): nothing was sent"
        ));
    }

    if opts.serve_dir.is_some() && !opts.bay_exact {
        refusals.push(
            "--serve-dir needs --bay-exact (rpiboot serves boot.img with boot_ramdisk=1): nothing was written".into(),
        );
    }
    // From this PC, rpiboot loads the Pi's whole second stage from <dir>/2712/: every file of the
    // flasher folder. The EEPROM updater and EEPROM images are never among them (no EEPROM write).
    let mut stage_files: Vec<(String, Vec<u8>)> = Vec::new();
    if opts.serve_dir.is_some() {
        match stage_folder(&bootfiles) {
            Ok(files) => stage_files = files,
            Err(problem) => refusals.push(problem),
        }
    }

    let form = match &opts.control {
        None => {
            if !refusals.is_empty() {
                return Err(refusals);
            }
            if opts.bay_exact {
                Form::BayExact
            } else {
                Form::Tree
            }
        }
        Some(Control::Padded { base }) => {
            if !opts.bay_exact {
                return Err(vec![
                    "--control padded needs --bay-exact (the control serves the partition image as it is): nothing was sent".into(),
                ]);
            }
            // The control must pass every check A passes (padding is past each member's stored
            // length, so the record and the bundle still agree), and differ from A only by padding.
            let mut problems = refusals.clone();
            problems.extend(padded_differences(
                base,
                &image,
                &tree,
                bay_set,
                &bay_members,
            ));
            if !problems.is_empty() {
                let mut out = vec![
                    "--control padded: the partition must be the base's with only its slot's bay padded back, and it is not: nothing was sent".to_string(),
                ];
                out.extend(problems);
                return Err(out);
            }
            Form::Padded
        }
    };

    let mut files: Vec<Served> = if form == Form::Tree {
        served_bytes
            .into_iter()
            .map(|(path, bytes)| {
                let role = if path
                    .to_ascii_lowercase()
                    .starts_with(&format!("slots/bay{bay_set}/"))
                {
                    format!("slot {} bay{bay_set} (boot partition)", manifest.id)
                } else {
                    "boot partition tree".to_string()
                };
                Served {
                    sha256: sha256_hex(&bytes),
                    path,
                    bytes,
                    role,
                }
            })
            .collect()
    } else {
        // BAY-EXACT: the partition image byte for byte as `boot.img`, which the second stage loads
        // as a FAT ramdisk (`boot_ramdisk=1`, the flasher's proven form), so the firmware's own FAT
        // reader walks the real image, padding and all. The outer config.txt holds only that line.
        let outer = BAY_EXACT_CONFIG.as_bytes().to_vec();
        vec![
            Served {
                path: BAY_EXACT_IMAGE.to_string(),
                sha256: sha256_hex(&image),
                bytes: image,
                role: format!(
                    "the boot partition image as built, {}",
                    if form == Form::Padded {
                        "CONTROL C: the base image with only its slot's bay padded back"
                    } else {
                        "loaded as a ramdisk"
                    }
                ),
            },
            Served {
                path: "config.txt".to_string(),
                sha256: sha256_hex(&outer),
                bytes: outer,
                role: "outer config: boot_ramdisk=1".to_string(),
            },
        ]
    };
    if opts.serve_dir.is_some() {
        // rpiboot (f905f2f5, 2025-10-22) looks for bootcode*.bin at the top of `-d` before it opens any device, and
        // refused the 2712/-only set ("No 'bootcode' files found", logs/flasher/r2-rpiboot1.log, 2026-11-29). It then
        // loads a BCM2712's stage from 2712/ (r2-rpiboot2.log), so the top copy is the same bytes.
        if let Some((_, bytes)) = stage_files.iter().find(|(name, _)| name == SECOND_STAGE) {
            files.push(Served {
                path: SECOND_STAGE.to_string(),
                sha256: sha256_hex(bytes),
                bytes: bytes.clone(),
                role: "second stage, the top copy rpiboot checks for".to_string(),
            });
        }
        for (name, bytes) in stage_files {
            files.push(Served {
                path: format!("{STAGE_DIR}/{name}"),
                sha256: sha256_hex(&bytes),
                bytes,
                role: format!("second stage, from {}", bootfiles.display()),
            });
        }
    } else if let Some(bytes) = second_stage {
        files.push(Served {
            path: SECOND_STAGE.to_string(),
            sha256: sha256_hex(&bytes),
            bytes,
            role: format!("second stage, from {}", bootfiles.display()),
        });
    }
    Ok(Plan {
        slot: manifest.id,
        board: manifest.board,
        bay: format!("bay{bay_set}"),
        form,
        files,
        boot_found,
    })
}

/// How the padded control `image` (with its `tree`) differs from the base partition at `base`,
/// beyond the one allowed difference. Empty when it is exactly the base with only the slot's bay
/// members (`bay_set`, `members` with their stored lengths) padded: each padded member is the base's
/// bytes (stored at exactly its length in the base) followed by one repeated pad byte, zero or space,
/// and at least one member is padded. The image must be the base image's size, so A and C load the
/// same number of bytes.
fn padded_differences(
    base: &std::path::Path,
    image: &[u8],
    tree: &fat::Tree,
    bay_set: usize,
    members: &[(String, u64)],
) -> Vec<String> {
    let base_image =
        match Scratch::make().and_then(|scratch| boot_partition_of(base, scratch.path())) {
            Ok((bytes, _)) => bytes,
            Err(error) => return vec![format!("the base image: {error}")],
        };
    if base_image.len() != image.len() {
        return vec![format!(
            "the control image is {} bytes and the base's {}: A and C must load the same size",
            image.len(),
            base_image.len()
        )];
    }
    let base_tree = match fat::read_tree(base_image) {
        Ok(tree) => tree,
        Err(error) => return vec![format!("the base partition: {error}")],
    };
    let lower = |t: &fat::Tree| -> BTreeMap<String, Vec<u8>> {
        t.iter()
            .map(|(k, v)| (k.to_ascii_lowercase(), v.clone()))
            .collect()
    };
    let (ours, theirs) = (lower(tree), lower(&base_tree));
    let mut found = Vec::new();
    let names: BTreeSet<&String> = ours.keys().chain(theirs.keys()).collect();
    let mut padded = 0;
    for name in names {
        let member = members
            .iter()
            .find(|(path, _)| name == &format!("slots/bay{bay_set}/{}", path.to_ascii_lowercase()));
        match (ours.get(name), theirs.get(name), member) {
            (Some(c), Some(a), _) if c == a => {}
            (Some(c), Some(a), Some((path, len))) => {
                let stored = usize::try_from(*len).unwrap_or(usize::MAX);
                if a.len() != stored {
                    found.push(format!(
                        "{path} in the base's bay{bay_set} is {} bytes, not its stored {len}: the base must be the exact layout",
                        a.len()
                    ));
                } else if c.len() <= a.len() || !c.starts_with(a) {
                    found.push(format!(
                        "{path} in bay{bay_set} differs from the base's beyond padding"
                    ));
                } else {
                    let pad = &c[a.len()..];
                    if !(pad.iter().all(|&b| b == 0) || pad.iter().all(|&b| b == b' ')) {
                        found.push(format!(
                            "{path} in bay{bay_set} is padded with bytes other than one repeated zero or space"
                        ));
                    } else {
                        padded += 1;
                    }
                }
            }
            (Some(_), Some(_), None) => found.push(format!("{name} differs from the base's")),
            (Some(_), None, _) => found.push(format!("{name} is not in the base")),
            (None, Some(_), _) => found.push(format!("{name} is missing from the control")),
            (None, None, _) => {}
        }
    }
    if found.is_empty() && padded == 0 {
        found.push(format!(
            "no member of bay{bay_set} is padded: the control is the base itself"
        ));
    }
    found
}

/// The folder rpiboot reads a BCM2712's second stage from, under its `-d` directory.
pub const STAGE_DIR: &str = "2712";

/// Every regular file of the flasher folder, by name, sorted. Refuses the EEPROM updater and EEPROM
/// images (`recovery.bin`, `pieeprom*`, `*.upd`, `*.sig`): serving `recovery.bin` would write the
/// board's EEPROM.
fn stage_folder(folder: &std::path::Path) -> Result<Vec<(String, Vec<u8>)>, String> {
    let entries = std::fs::read_dir(folder).map_err(|error| {
        format!(
            "the second stage folder {}: {error}: nothing was written",
            folder.display()
        )
    })?;
    let mut files = Vec::new();
    for entry in entries {
        let entry =
            entry.map_err(|error| format!("{}: {error}: nothing was written", folder.display()))?;
        if !entry.file_type().map_err(|e| e.to_string())?.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        let lower = name.to_ascii_lowercase();
        if lower == "recovery.bin"
            || lower.starts_with("pieeprom")
            || lower.ends_with(".upd")
            || lower.ends_with(".sig")
        {
            return Err(format!(
                "the second stage folder {} holds {name}, an EEPROM file: it is never served (no EEPROM write): nothing was written",
                folder.display()
            ));
        }
        let bytes = std::fs::read(entry.path())
            .map_err(|error| format!("{name}: {error}: nothing was written"))?;
        files.push((name, bytes));
    }
    files.sort();
    if !files.iter().any(|(name, _)| name == SECOND_STAGE) {
        return Err(format!(
            "the second stage folder {} has no {SECOND_STAGE}: nothing was written",
            folder.display()
        ));
    }
    Ok(files)
}

/// Writes the planned files into `dir`, which must not exist yet, plus `SHA256SUMS`, and prints the
/// rpiboot command that serves them. Nothing is sent anywhere.
fn write_serve_dir<W: Write>(plan: &Plan, dir: &std::path::Path, port: &str, out: &mut W) -> i32 {
    if let Err(error) = std::fs::create_dir(dir) {
        let _ = writeln!(
            out,
            "usb-boot REFUSED: {}: {error} (the serve directory must be new): nothing was written",
            dir.display()
        );
        return 1;
    }
    let mut sums = String::new();
    for file in &plan.files {
        let path = dir.join(&file.path);
        let written = path
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&path, &file.bytes));
        if let Err(error) = written {
            let _ = writeln!(out, "usb-boot FAILED: writing {}: {error}", path.display());
            return 1;
        }
        let _ = writeln!(sums, "{}  {}", file.sha256, file.path);
    }
    if let Err(error) = std::fs::write(dir.join("SHA256SUMS"), sums) {
        let _ = writeln!(out, "usb-boot FAILED: writing SHA256SUMS: {error}");
        return 1;
    }
    let _ = writeln!(
        out,
        "wrote {} files and SHA256SUMS to {}",
        plan.files.len(),
        dir.display()
    );
    let _ = writeln!(
        out,
        "serve from this PC with: rpiboot -v -d {} -p {port}",
        dir.display()
    );
    let _ = writeln!(
        out,
        "  rpiboot logs the stage it loads (\"Loading: {}/{STAGE_DIR}/{SECOND_STAGE}\") and each file the Pi asks for (\"File read: <name>\")",
        dir.display()
    );
    0
}

/// Re-hashes every served file's exact bytes against the hash it was planned with. A changed
/// byte between the check and the upload is a refusal, so what is served is what was verified.
///
/// # Errors
///
/// One line per file whose bytes no longer hash to its planned SHA-256.
pub fn verify_served(files: &[Served]) -> Result<(), Vec<String>> {
    let bad: Vec<String> = files
        .iter()
        .filter(|file| sha256_hex(&file.bytes) != file.sha256)
        .map(|file| {
            format!(
                "{} changed after it was verified (planned SHA-256 {}): nothing was sent",
                file.path, file.sha256
            )
        })
        .collect();
    if bad.is_empty() { Ok(()) } else { Err(bad) }
}

/// The ramoops refusals: `config.txt`, or a file it includes, must load the ramoops overlay
/// (`dtoverlay=ramoops-pi5`, with or without parameters), and the overlay must be where the firmware
/// looks for it: `overlays/` at the root, or the slot's bay `slots/bay<N>/overlays/` when that holds
/// `overlays/README` (os_prefix applies to overlays only then; Lemnos's generated config.txt and
/// `bays::firmware_path`). Nothing is added to fix them.
fn ramoops_refusals(tree: &fat::Tree, bay_set: usize) -> Vec<String> {
    let mut found = false;
    let mut seen = BTreeSet::new();
    visit_config(tree, "config.txt", &mut found, &mut seen, 0);
    let mut refusals = Vec::new();
    if !found {
        refusals.push(format!(
            "config.txt (or a file it includes) has no {RAMOOPS_LINE:?} line: link 1 can't be judged without the board's pstore: nothing was sent"
        ));
    }
    let in_bay = fat::find(tree, &format!("slots/bay{bay_set}/{RAMOOPS_OVERLAY}")).is_some()
        && fat::find(tree, &format!("slots/bay{bay_set}/overlays/README")).is_some();
    if fat::find(tree, RAMOOPS_OVERLAY).is_none() && !in_bay {
        refusals.push(format!(
            "{RAMOOPS_OVERLAY} is in neither the boot partition's root nor bay{bay_set} (with its overlays/README): link 1 can't be judged without the board's pstore: nothing was sent"
        ));
    }
    refusals
}

/// Whether a config line loads the ramoops overlay: the bare line or one with parameters.
fn loads_ramoops(line: &str) -> bool {
    line == RAMOOPS_LINE
        || line
            .strip_prefix(RAMOOPS_LINE)
            .is_some_and(|rest| rest.starts_with(','))
}

fn visit_config(
    tree: &fat::Tree,
    name: &str,
    found: &mut bool,
    seen: &mut BTreeSet<String>,
    depth: usize,
) {
    if depth > 8 || !seen.insert(name.to_ascii_lowercase()) {
        return;
    }
    let Some((_, bytes)) = fat::find(tree, name) else {
        return;
    };
    for line in String::from_utf8_lossy(bytes).lines() {
        let line = line.trim();
        if loads_ramoops(line) {
            *found = true;
        }
        if let Some(include) = line.strip_prefix("include ") {
            visit_config(
                tree,
                &include.trim().to_ascii_lowercase(),
                found,
                seen,
                depth + 1,
            );
        }
    }
}

/// The deepest path the agent's boot-only API takes (`BOOT_ONLY_MAX_DEPTH` in the agent).
pub const MAX_DEPTH: usize = 4;

/// Whether the agent's boot-only API takes this path: one to four segments, each a valid name
/// (letters, digits, `.`, `-`, `_`, `+`; no leading dot; at most 200 bytes). A slot's bay file
/// is `slots/<bay>/<name>`, which is taken as the partition holds it.
#[must_use]
pub fn servable(path: &str) -> bool {
    fn name_ok(name: &str) -> bool {
        !name.is_empty()
            && name.len() <= 200
            && !name.starts_with('.')
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '+'))
    }
    let segments: Vec<&str> = path.split('/').collect();
    (1..=MAX_DEPTH).contains(&segments.len()) && segments.iter().all(|s| name_ok(s))
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(64);
    for byte in Sha256::digest(bytes) {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

/// The plan as text, for the coordinator to read before any board contact.
pub fn write_plan<W: Write>(plan: &Plan, opts: &UsbBootOptions, out: &mut W) {
    let _ = writeln!(out, "usb-boot plan");
    if let Some(found) = &plan.boot_found {
        let _ = writeln!(out, "  {found}");
    }
    match (&opts.agent, &opts.serve_dir) {
        (Some(agent), _) => {
            let _ = writeln!(out, "  agent      {agent}");
        }
        (None, Some(dir)) => {
            let _ = writeln!(
                out,
                "  server     this PC: rpiboot -v -d {} -p {}",
                dir.display(),
                opts.port
            );
        }
        (None, None) => {}
    }
    let _ = writeln!(out, "  port       {}", opts.port);
    let _ = writeln!(
        out,
        "  slot       {} (board {}, bay {})",
        plan.slot, plan.board, plan.bay
    );
    let form = match plan.form {
        Form::Tree => "tree: the partition's files by name, bay files at their stored length",
        Form::BayExact => "BAY-EXACT: the partition image as boot.img, boot_ramdisk=1",
        Form::Padded => {
            "CONTROL C, padded (BAY-EXACT): the base image with only its slot's bay padded back"
        }
    };
    let _ = writeln!(out, "  form       {form}");
    let _ = writeln!(
        out,
        "  files      {} (eMMC is never written)",
        plan.files.len()
    );
    let _ = writeln!(
        out,
        "  path        bytes  sha256                                                             role"
    );
    for file in &plan.files {
        let _ = writeln!(
            out,
            "  {:<11} {:>6}  {}  {}",
            file.path,
            file.bytes.len(),
            file.sha256,
            file.role
        );
    }
    let _ = writeln!(
        out,
        "  ramoops    ok: {RAMOOPS_LINE} loaded and the overlay present"
    );
}

/// The exit status of a job's last event: `done` and `disconnected` are success.
#[must_use]
pub fn exit_for_outcome(outcome: &str) -> i32 {
    match outcome {
        "done" | "disconnected" => 0,
        _ => 1,
    }
}

enum Msg {
    Line(String),
    Job(String),
    Exit(i32),
}

/// Runs `usb-boot`: checks, prints the plan, and (unless `--dry-run`) sends it and follows the
/// job. Returns the exit status.
pub async fn run<W: Write>(opts: &UsbBootOptions, env: &Env, out: &mut W) -> i32 {
    let plan = match make_plan(opts) {
        Ok(plan) => plan,
        Err(refusals) => {
            let _ = writeln!(out, "usb-boot REFUSED: nothing was sent to the agent");
            for refusal in &refusals {
                let _ = writeln!(out, "  - {refusal}");
            }
            return 1;
        }
    };
    write_plan(&plan, opts, out);
    if let Err(problems) = verify_served(&plan.files) {
        let _ = writeln!(out, "usb-boot REFUSED: nothing was sent to the agent");
        for problem in &problems {
            let _ = writeln!(out, "  - {problem}");
        }
        return 1;
    }
    if opts.dry_run {
        let _ = writeln!(out, "dry run: nothing was sent");
        return 0;
    }
    if let Some(dir) = &opts.serve_dir {
        return write_serve_dir(&plan, dir, &opts.port, out);
    }
    let Some(agent) = opts.agent.clone() else {
        let _ = writeln!(out, "usb-boot: no --agent and no --serve-dir");
        return 2;
    };
    let (tx, mut rx) = mpsc::unbounded_channel();
    let port = opts.port.clone();
    let timeout_s = opts.timeout_s;
    let files: Vec<(String, Vec<u8>, String)> = plan
        .files
        .into_iter()
        .map(|file| (file.path, file.bytes, file.sha256))
        .collect();
    let job_agent = agent.clone();
    tokio::task::spawn_blocking(move || {
        let sender = tx.clone();
        let code = drive(&job_agent, &port, timeout_s, &files, &tx);
        let _ = sender.send(Msg::Exit(code));
    });
    let mut job: Option<String> = None;
    loop {
        tokio::select! {
            message = rx.recv() => match message {
                Some(Msg::Line(text)) => {
                    let _ = writeln!(out, "{text}");
                }
                Some(Msg::Job(id)) => {
                    let _ = writeln!(out, "job {id}");
                    job = Some(id);
                }
                Some(Msg::Exit(code)) => return code,
                None => return 1,
            },
            () = notified(env) => {
                let _ = writeln!(out, "usb-boot: Ctrl-C, cancelling the job");
                if let Some(id) = &job {
                    let agent = agent.clone();
                    let path = format!("/v1/jobs/{id}");
                    let _ = tokio::task::spawn_blocking(move || {
                        http::request(&agent, "DELETE", &path, &[], &[])
                    })
                    .await;
                }
                return 130;
            }
        }
    }
}

async fn notified(env: &Env) {
    match &env.stop {
        Some(stop) => stop.notified().await,
        None => std::future::pending::<()>().await,
    }
}

/// The blocking part: upload, start the job, follow its events. Sends each line for printing and
/// returns the exit status.
fn drive(
    agent: &str,
    port: &str,
    timeout_s: Option<u64>,
    files: &[(String, Vec<u8>, String)],
    tx: &mpsc::UnboundedSender<Msg>,
) -> i32 {
    let say = |text: String| {
        let _ = tx.send(Msg::Line(text));
    };
    let fail = |text: String| {
        let _ = tx.send(Msg::Line(format!("usb-boot FAILED: {text}")));
        1
    };
    match http::request(agent, "GET", "/v1/agent", &[], &[]) {
        Ok(reply) if reply.status == 200 => {
            say(format!("agent: {}", String::from_utf8_lossy(&reply.body)))
        }
        Ok(reply) => return fail(format!("GET /v1/agent answered {}", reply.status)),
        Err(error) => return fail(error),
    }
    for (path, bytes, sha) in files {
        let target = format!("/v1/boot-only/files/{path}");
        match http::request(agent, "PUT", &target, &[("x-sha256", sha)], bytes) {
            Ok(reply) if (200..300).contains(&reply.status) => {
                say(format!("uploaded {path} ({} bytes)", bytes.len()));
            }
            Ok(reply) => {
                return fail(format!(
                    "PUT {path} answered {}: {}",
                    reply.status,
                    String::from_utf8_lossy(&reply.body)
                ));
            }
            Err(error) => return fail(error),
        }
    }
    let mut request = serde_json::json!({
        "port": port,
        "files": files.iter().map(|(p, _, s)| (p.clone(), s.clone())).collect::<BTreeMap<_, _>>(),
    });
    if let Some(seconds) = timeout_s {
        request["timeout_s"] = serde_json::json!(seconds);
    }
    let body = request.to_string();
    let id = match http::request(
        agent,
        "POST",
        "/v1/boot-only",
        &[("Content-Type", "application/json")],
        body.as_bytes(),
    ) {
        Ok(reply) if (200..300).contains(&reply.status) => {
            match serde_json::from_slice::<serde_json::Value>(&reply.body)
                .ok()
                .and_then(|value| value["id"].as_str().map(str::to_string))
            {
                Some(id) => id,
                None => return fail("the job has no id".into()),
            }
        }
        Ok(reply) => {
            return fail(format!(
                "POST /v1/boot-only answered {}: {}",
                reply.status,
                String::from_utf8_lossy(&reply.body)
            ));
        }
        Err(error) => return fail(error),
    };
    let _ = tx.send(Msg::Job(id.clone()));
    let mut next = 0usize;
    loop {
        let target = format!("/v1/jobs/{id}?from={next}");
        let value = match http::request(agent, "GET", &target, &[], &[]) {
            Ok(reply) if reply.status == 200 => {
                match serde_json::from_slice::<serde_json::Value>(&reply.body) {
                    Ok(value) => value,
                    Err(error) => return fail(format!("the job's events: {error}")),
                }
            }
            Ok(reply) => return fail(format!("GET job answered {}", reply.status)),
            Err(error) => return fail(error),
        };
        for event in value["events"].as_array().cloned().unwrap_or_default() {
            say(format_event(&event));
            if event["event"] == "boot-end" {
                let outcome = event["outcome"].as_str().unwrap_or("error");
                return exit_for_outcome(outcome);
            }
        }
        next = value["next"].as_u64().map_or(next, |n| n as usize);
        if value["finished"].as_bool() == Some(true) {
            return fail("the job ended without a boot-end".into());
        }
        std::thread::sleep(POLL);
    }
}

/// One job event as a line of text.
#[must_use]
pub fn format_event(event: &serde_json::Value) -> String {
    match event["event"].as_str() {
        Some("usb-step") => {
            let step = &event["step"];
            match step["kind"].as_str() {
                Some("waiting") => "usb-step waiting for a board in USB boot".into(),
                Some("second-stage") => format!(
                    "usb-step second stage sent to {} ({} bytes)",
                    step["chip"].as_str().unwrap_or("?"),
                    step["bytes"]
                ),
                Some("metadata") => format!(
                    "usb-step board says {}={}",
                    step["name"].as_str().unwrap_or("?"),
                    step["value"].as_str().unwrap_or("?")
                ),
                Some("not-served") => format!(
                    "usb-step not served: {}",
                    step["reason"].as_str().unwrap_or("?")
                ),
                _ => format!("usb-step {}", step),
            }
        }
        Some("boot-file") => format!(
            "boot-file {} served={} bytes={} sha256={}",
            event["name"].as_str().unwrap_or("?"),
            event["served"],
            event["bytes"],
            event["sha256"].as_str().unwrap_or("-")
        ),
        Some("boot-end") => match event["message"].as_str() {
            Some(message) => format!(
                "boot-end {}: {message}",
                event["outcome"].as_str().unwrap_or("?")
            ),
            None => format!("boot-end {}", event["outcome"].as_str().unwrap_or("?")),
        },
        _ => format!("event {event}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exit_status_follows_the_outcome() {
        assert_eq!(exit_for_outcome("done"), 0);
        assert_eq!(exit_for_outcome("disconnected"), 0);
        assert_eq!(exit_for_outcome("timeout"), 1);
        assert_eq!(exit_for_outcome("cancelled"), 1);
        assert_eq!(exit_for_outcome("error"), 1);
    }

    #[test]
    fn paths_of_one_to_four_valid_segments_are_servable() {
        assert!(servable("config.txt"));
        assert!(servable("overlays/ramoops-pi5.dtbo"));
        assert!(servable("slots/bay0/kernel8.img"));
        assert!(servable("slots/bay0/overlays/lemnos-board.dtbo"));
        assert!(!servable("a/b/c/d/e"));
        assert!(!servable(".hidden"));
        assert!(!servable("slots/../x"));
        assert!(!servable("slots//x"));
        assert!(!servable("slots/bay 0/x"));
    }

    #[test]
    fn ramoops_is_looked_for_through_includes() {
        let mut tree = fat::Tree::new();
        tree.insert("config.txt".into(), b"include default.txt\n".to_vec());
        tree.insert(
            "default.txt".into(),
            format!("{RAMOOPS_LINE}\n").into_bytes(),
        );
        tree.insert(RAMOOPS_OVERLAY.into(), vec![1]);
        assert!(ramoops_refusals(&tree, 0).is_empty());
        tree.remove(RAMOOPS_OVERLAY);
        tree.insert("default.txt".into(), b"# nothing\n".to_vec());
        assert_eq!(ramoops_refusals(&tree, 0).len(), 2);
    }

    #[test]
    fn ramoops_with_parameters_and_in_the_bay_is_found() {
        // Lemnos 7d91d645's generated config.txt and bay layout.
        let mut tree = fat::Tree::new();
        tree.insert(
            "config.txt".into(),
            b"dtoverlay=ramoops-pi5,total-size=0x40000,record-size=0x10000\nos_prefix=slots/bay0/\n".to_vec(),
        );
        tree.insert(format!("slots/bay0/{RAMOOPS_OVERLAY}"), vec![1]);
        tree.insert("slots/bay0/overlays/README".into(), vec![2]);
        assert!(ramoops_refusals(&tree, 0).is_empty());
        // Another bay's overlay is not the slot's.
        assert_eq!(ramoops_refusals(&tree, 1).len(), 1);
        // Without the README the firmware reads the root's overlays, which has none.
        tree.remove("slots/bay0/overlays/README");
        assert_eq!(ramoops_refusals(&tree, 0).len(), 1);
        // A different overlay that only starts with the name is not ramoops.
        assert!(!loads_ramoops("dtoverlay=ramoops-pi5x"));
        assert!(loads_ramoops("dtoverlay=ramoops-pi5"));
    }

    #[test]
    fn a_byte_changed_between_verify_and_serve_is_refused() {
        let bytes = b"kernel bytes".to_vec();
        let file = Served {
            path: "slots/bay0/kernel8.img".into(),
            sha256: sha256_hex(&bytes),
            bytes: bytes.clone(),
            role: "test".into(),
        };
        assert!(verify_served(std::slice::from_ref(&file)).is_ok());
        let mut changed = file.clone();
        changed.bytes[0] ^= 1;
        let problems = verify_served(&[changed]).expect_err("refused");
        assert_eq!(problems.len(), 1);
        assert!(problems[0].contains("slots/bay0/kernel8.img changed after it was verified"));
    }

    #[test]
    fn names_that_collide_ignoring_case_are_found() {
        let mut tree = fat::Tree::new();
        tree.insert("Kernel8.img".into(), vec![1]);
        tree.insert("kernel8.img".into(), vec![2]);
        tree.insert("config.txt".into(), vec![3]);
        let groups = fat::collisions(&tree);
        assert_eq!(
            groups,
            vec![vec!["Kernel8.img".to_string(), "kernel8.img".to_string()]]
        );
        let mut mixed = fat::Tree::new();
        mixed.insert("Kernel8.img".into(), vec![1]);
        assert!(fat::collisions(&mixed).is_empty());
        assert_eq!(
            fat::find(&mixed, "kernel8.IMG").map(|(name, _)| name),
            Some("Kernel8.img")
        );
    }
}
