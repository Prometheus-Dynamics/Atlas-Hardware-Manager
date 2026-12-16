//! The Lemnos flasher Atlas carries. A whole-disk write goes through it: it says which kind of board it is for and
//! checks the image against it, and nothing else that can write a board's disk checks that. So the programs come with
//! it (the folder `flashers`, one folder for each product family), and its files are pinned: their SHA-256 sums are
//! built into the program ([`PINS`]), and a file that differs is not used.

use std::io::Read;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

/// The folder the programs find the flashers in.
pub const FLASHERS: &str = "flashers";
/// The environment variable that names another flasher's folder, for the command line and the app.
pub const FLASHER_DIR_VAR: &str = "ATLAS_LEMNOS_FLASHER_DIR";
/// Each carried file's SHA-256 and path, as `sha256sum` writes them: `<sum>  <family>/<file>`.
const PINS: &str = include_str!("../../../../flashers/SHA256SUMS");
/// The files a boot set has whichever way it is packed: without both, a folder is not one.
const FILES: [&str; 2] = ["boot.img", "config.txt"];

/// The folders the carried flashers may be in: beside the program (a build, a Windows installer, or the command
/// line's archive), `resources/` beside the program, `../Resources` (a macOS `.app` bundle), then
/// `../lib/atlas-hardware-manager` (a Linux `.deb`/`.rpm`/`.AppImage`).
#[must_use]
pub fn flasher_places() -> Vec<PathBuf> {
    let Ok(program) = std::env::current_exe() else {
        return Vec::new();
    };
    places_of(&program)
}

fn places_of(program: &Path) -> Vec<PathBuf> {
    let Some(bin) = program.parent() else {
        return Vec::new();
    };
    [
        Some(bin.to_path_buf()),
        Some(bin.join("resources")),
        bin.parent().map(|root| root.join("Resources")),
        bin.parent()
            .map(|root| root.join("lib/atlas-hardware-manager")),
    ]
    .into_iter()
    .flatten()
    .map(|folder| folder.join(FLASHERS))
    .collect()
}

/// The flasher's boot set: the folder `named`, else the one Atlas carries, in the first of `places` that holds it. A
/// named folder is the only one looked in, and is taken as it is; the carried one is checked against its pins.
///
/// # Errors
///
/// There is none, or a file of the carried one is not the one pinned.
pub fn find_flasher(named: Option<&Path>, places: &[PathBuf]) -> Result<PathBuf, String> {
    if let Some(folder) = named {
        return if FILES.iter().all(|name| folder.join(name).is_file()) {
            Ok(folder.to_path_buf())
        } else {
            Err(format!(
                "{} is not a Lemnos flasher: it needs {}",
                folder.display(),
                FILES.join(" and ")
            ))
        };
    }
    carried(PINS, places)
}

/// The carried flasher of the one family there is.
fn carried(pins: &str, places: &[PathBuf]) -> Result<PathBuf, String> {
    let pinned = read_pins(pins);
    let family = pinned.first().map_or("", |pin| pin.family);
    let Some(folder) = places
        .iter()
        .map(|place| place.join(family))
        .find(|folder| folder.is_dir())
    else {
        let looked: Vec<String> = places.iter().map(|p| p.display().to_string()).collect();
        return Err(format!(
            "no Lemnos flasher came with this Atlas, so nothing was sent. The whole disk is written through it, \
             because it checks that the image is for this board. It belongs in {}; or name one in {FLASHER_DIR_VAR}",
            looked.join(" or ")
        ));
    };
    for pin in pinned.iter().filter(|pin| pin.family == family) {
        let path = folder.join(pin.file);
        let sum = sha256(&path).map_err(|error| {
            format!(
                "the Lemnos flasher's {} cannot be read ({error}), so nothing was sent",
                path.display()
            )
        })?;
        if sum != pin.sha256 {
            return Err(format!(
                "the Lemnos flasher's {} is not the one this Atlas came with, so nothing was sent. Install Atlas again",
                path.display()
            ));
        }
    }
    Ok(folder)
}

struct Pin<'a> {
    sha256: &'a str,
    family: &'a str,
    file: &'a str,
}

fn read_pins(pins: &str) -> Vec<Pin<'_>> {
    pins.lines()
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| {
            let (sha256, path) = line.split_once("  ")?;
            let (family, file) = path.split_once('/')?;
            Some(Pin {
                sha256,
                family,
                file,
            })
        })
        .collect()
}

fn sha256(path: &Path) -> std::io::Result<String> {
    let mut file = std::fs::File::open(path)?;
    let mut hash = Sha256::new();
    let mut piece = vec![0; 1 << 16];
    loop {
        let n = file.read(&mut piece)?;
        if n == 0 {
            break;
        }
        hash.update(&piece[..n]);
    }
    Ok(hash
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The flashers in the repository are the ones pinned: no file missing, changed or left out of the pins.
    #[test]
    fn the_carried_flasher_is_the_pinned_one() {
        let carried_in = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../flashers");
        let folder = find_flasher(None, std::slice::from_ref(&carried_in)).expect("the flasher");
        assert!(FILES.iter().all(|name| folder.join(name).is_file()));

        let pinned = read_pins(PINS);
        let mut left_out = Vec::new();
        let mut folders = vec![carried_in.clone()];
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(&folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    folders.push(path);
                } else {
                    let name = path.strip_prefix(&carried_in).unwrap().to_path_buf();
                    if name != Path::new("SHA256SUMS")
                        && !pinned
                            .iter()
                            .any(|pin| Path::new(pin.family).join(pin.file) == name)
                    {
                        left_out.push(name);
                    }
                }
            }
        }
        assert_eq!(left_out, Vec::<PathBuf>::new(), "files with no pin");
    }

    #[test]
    fn a_carried_file_that_is_not_the_pinned_one_is_refused_and_none_says_where_it_belongs() {
        let dir = tempfile::tempdir().unwrap();
        let places = [dir.path().join("a"), dir.path().join("b")];
        let why = carried("", &places).unwrap_err();
        assert!(why.contains("nothing was sent"), "{why}");

        let folder = places[1].join("board");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("boot.img"), b"x").unwrap();
        // sha256 of "x".
        let right = "# pins\n2d711642b726b04401627ca9fbac32f5c8530fb1903cc4db02258717921a4881  board/boot.img\n";
        assert_eq!(carried(right, &places), Ok(folder.clone()));
        std::fs::write(folder.join("boot.img"), b"y").unwrap();
        let why = carried(right, &places).unwrap_err();
        assert!(
            why.contains("boot.img") && why.contains("nothing was sent"),
            "{why}"
        );
        std::fs::remove_file(folder.join("boot.img")).unwrap();
        let why = carried(right, &places).unwrap_err();
        assert!(
            why.contains("boot.img") && why.contains("nothing was sent"),
            "{why}"
        );
    }

    #[test]
    fn a_named_folder_is_the_only_one_looked_in() {
        let dir = tempfile::tempdir().unwrap();
        let named = dir.path().join("named");
        let why = find_flasher(Some(&named), &[]).unwrap_err();
        assert!(why.contains(&named.display().to_string()), "{why}");
        std::fs::create_dir_all(&named).unwrap();
        for name in FILES {
            std::fs::write(named.join(name), b"x").unwrap();
        }
        assert_eq!(find_flasher(Some(&named), &[]), Ok(named));
    }

    #[test]
    fn the_flashers_are_beside_the_program_or_in_the_package_it_came_in() {
        assert_eq!(
            places_of(Path::new("/usr/bin/atlas")),
            [
                PathBuf::from("/usr/bin/flashers"),
                PathBuf::from("/usr/bin/resources/flashers"),
                PathBuf::from("/usr/Resources/flashers"),
                PathBuf::from("/usr/lib/atlas-hardware-manager/flashers"),
            ]
        );
        let mac_places = places_of(Path::new(
            "/Applications/Atlas Hardware Manager.app/Contents/MacOS/atlas-app",
        ));
        assert!(
            mac_places.contains(&PathBuf::from(
                "/Applications/Atlas Hardware Manager.app/Contents/Resources/flashers"
            )),
            "macOS .app Resources dir missing: {mac_places:?}"
        );
        let win_places = places_of(Path::new(
            "C:/Program Files/Atlas Hardware Manager/atlas-app.exe",
        ));
        assert!(
            win_places.contains(&PathBuf::from(
                "C:/Program Files/Atlas Hardware Manager/flashers"
            )),
            "Windows install dir missing: {win_places:?}"
        );
        assert!(
            win_places.contains(&PathBuf::from(
                "C:/Program Files/Atlas Hardware Manager/resources/flashers"
            )),
            "Windows nested resources dir missing: {win_places:?}"
        );
    }
}
