//! Where the Lemnos flasher's boot set is on this computer. A whole-disk write goes through the flasher, which says
//! which kind of board it is for and checks the image against it; nothing else that can write a board's disk checks
//! that. So with none found, the write is refused and the words say where one comes from.

use std::path::{Path, PathBuf};

/// The folder's name wherever Atlas looks for it.
pub const FLASHER_FOLDER: &str = "lemnos-flasher";
/// The environment variable that names the folder, for the command line and the app.
pub const FLASHER_DIR_VAR: &str = "ATLAS_LEMNOS_FLASHER_DIR";
/// Where a package would install it.
const INSTALLED: &str = "/usr/lib/atlas-hardware-manager/usbboot";
/// The files a boot set has whichever way it is packed: without both, a folder is not one.
const FILES: [&str; 2] = ["boot.img", "config.txt"];

/// The folders to look in, in order: beside the image or its folder (the image's build puts it there), the user's
/// Atlas data folder, then the installed one.
#[must_use]
pub fn flasher_places(image: Option<&Path>) -> Vec<PathBuf> {
    let set = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty());
    let data = set("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| set("HOME").map(|home| Path::new(&home).join(".local/share")));
    let beside = image.and_then(Path::parent);
    [
        beside.map(Path::to_path_buf),
        beside.and_then(Path::parent).map(Path::to_path_buf),
        data.map(|data| data.join("atlas")),
        Some(INSTALLED.into()),
    ]
    .into_iter()
    .flatten()
    .map(|folder| folder.join(FLASHER_FOLDER))
    .collect()
}

/// The flasher's boot set: the folder `named`, else the first of `places` that holds one. A named folder is the only
/// one looked in.
///
/// # Errors
///
/// None holds one; the words say what it is for and where to get it.
pub fn find_flasher(named: Option<&Path>, places: &[PathBuf]) -> Result<PathBuf, String> {
    let is_one = |folder: &Path| FILES.iter().all(|name| folder.join(name).is_file());
    if let Some(folder) = named {
        return if is_one(folder) {
            Ok(folder.to_path_buf())
        } else {
            Err(format!(
                "{} is not a Lemnos flasher: it needs {}",
                folder.display(),
                FILES.join(" and ")
            ))
        };
    }
    places
        .iter()
        .find(|folder| is_one(folder))
        .cloned()
        .ok_or_else(|| {
            let looked: Vec<String> = places.iter().map(|p| p.display().to_string()).collect();
            format!(
                "no Lemnos flasher on this computer, so nothing was sent. The whole disk is written through it, \
                 because it checks that the image is for this board. The image's build makes it, as the folder \
                 {FLASHER_FOLDER}: copy that to one of {}, or name it in {FLASHER_DIR_VAR}",
                looked.join(", ")
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn boot_set(folder: &Path) {
        std::fs::create_dir_all(folder).unwrap();
        for name in FILES {
            std::fs::write(folder.join(name), b"x").unwrap();
        }
    }

    #[test]
    fn the_first_place_that_holds_a_flasher_is_taken_and_none_says_where_to_get_one() {
        let dir = tempfile::tempdir().unwrap();
        let places = [dir.path().join("a"), dir.path().join("b")];
        let why = find_flasher(None, &places).unwrap_err();
        assert!(why.contains("nothing was sent"), "{why}");
        for place in &places {
            assert!(why.contains(&place.display().to_string()), "{why}");
        }
        // A folder with only part of a boot set is not one.
        std::fs::create_dir_all(&places[0]).unwrap();
        std::fs::write(places[0].join("boot.img"), b"x").unwrap();
        boot_set(&places[1]);
        assert_eq!(find_flasher(None, &places), Ok(places[1].clone()));
    }

    #[test]
    fn a_named_folder_is_the_only_one_looked_in() {
        let dir = tempfile::tempdir().unwrap();
        let places = [dir.path().join("found")];
        boot_set(&places[0]);
        let named = dir.path().join("named");
        let why = find_flasher(Some(&named), &places).unwrap_err();
        assert!(why.contains(&named.display().to_string()), "{why}");
        boot_set(&named);
        assert_eq!(find_flasher(Some(&named), &places), Ok(named));
    }

    #[test]
    fn the_flasher_beside_the_image_comes_first() {
        let places = flasher_places(Some(Path::new("/images/board/os.img.xz")));
        assert_eq!(places[0], Path::new("/images/board").join(FLASHER_FOLDER));
        assert_eq!(places[1], Path::new("/images").join(FLASHER_FOLDER));
        assert_eq!(flasher_places(None).len() + 2, places.len());
    }
}
