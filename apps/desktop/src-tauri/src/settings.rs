//! The app's settings: one small JSON file, read before the window opens.
//!
//! A file that is missing, unreadable or not a settings file is the defaults: the app always
//! opens. A field this build does not know is kept out; a field the file lacks is its default.
//! Saving is crash-safe (a temp file, then a rename).
//!
//! The file carries its format (`format`). Another build of Atlas can share these files (the
//! installed release and a dev build both use `~/.local/share/atlas`), so a file is never read as
//! if this build wrote it when it did not (see [`Loaded`]): one with no format was written by a
//! build from before formats, and is carried over with its old file kept beside it; one from a
//! newer format, or not a settings file at all, is set aside and the defaults are used. Each says
//! so once, in words the app shows.

use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// The settings format this build reads and writes.
pub const FORMAT: u64 = 1;

/// What loading the settings found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Loaded {
    /// No file yet: the defaults.
    Fresh,
    /// A file this build's format wrote.
    Current,
    /// A file with no format, written by a build from before formats (an older Atlas): its values
    /// were carried over and saved in this format; the old file is kept at `kept`.
    Carried { kept: Option<PathBuf> },
    /// A file this build cannot read as its own (a newer format, or not settings at all): it was
    /// moved to `aside` and the defaults are used.
    SetAside { why: String, aside: Option<PathBuf> },
}

impl Loaded {
    /// What the app tells the person, once; `None` when there is nothing to say.
    #[must_use]
    pub fn notice(&self) -> Option<String> {
        match self {
            Self::Fresh | Self::Current => None,
            Self::Carried { kept } => Some(format!(
                "Settings had no format mark: an Atlas from before settings formats saved them (an earlier build \
                 of this one, or an older release). They were carried over; anything that build did not have is at \
                 its default. The old file is kept{}.",
                kept.as_ref()
                    .map_or_else(String::new, |path| format!(" at {}", path.display()))
            )),
            Self::SetAside { why, aside } => Some(format!(
                "Settings could not be used ({why}), so the defaults are in use. The file was moved{}.",
                aside
                    .as_ref()
                    .map_or_else(String::new, |path| format!(" to {}", path.display()))
            )),
        }
    }
}

/// `path` with `.suffix` after its name, made unique with a number if one is there already.
fn beside(path: &Path, suffix: &str) -> PathBuf {
    let name = path.file_name().map_or_else(
        || "settings.json".into(),
        |name| name.to_string_lossy().into_owned(),
    );
    let mut candidate = path.with_file_name(format!("{name}.{suffix}"));
    let mut n = 2;
    while candidate.exists() {
        candidate = path.with_file_name(format!("{name}.{suffix}-{n}"));
        n += 1;
    }
    candidate
}

/// The smallest and largest keep-last-N the app offers.
pub const KEEP_RANGE: std::ops::RangeInclusive<u32> = 1..=9;

fn default_true() -> bool {
    true
}

fn default_gateway_port() -> u16 {
    atlas_usb_gateway::DEFAULT_PORT
}

fn is_default_gateway_port(port: &u16) -> bool {
    *port == atlas_usb_gateway::DEFAULT_PORT
}

fn is_false(v: &bool) -> bool {
    !*v
}

fn default_subscribed() -> Vec<String> {
    vec!["dev".into(), "beta".into(), "stable".into()]
}

fn is_default_subscribed(v: &[String]) -> bool {
    v.len() == 3 && v[0] == "dev" && v[1] == "beta" && v[2] == "stable"
}

/// A user-defined release channel & feed URL alongside the built-in `dev`/`beta`/`stable` channels.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomChannel {
    pub name: String,
    pub url: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

/// Everything the Settings page changes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Keep last N slots by default. A board can set its own number.
    pub keep_last: u32,
    /// The one security switch: boards check signatures. Off by default (FRC setups expect it).
    pub security: bool,
    /// The release channel the app updates itself from.
    pub channel: String,
    /// Official Prometheus Dynamics built-in release tracks subscribed to (`dev`, `beta`, `stable`).
    #[serde(
        default = "default_subscribed",
        skip_serializing_if = "is_default_subscribed"
    )]
    pub subscribed_channels: Vec<String>,
    /// `system`, `light` or `dark`.
    pub theme: String,
    /// The address of the signed release feed Atlas updates itself from. Empty: the one the
    /// build was given, or none. There is no control for it on the Settings page; it is set in
    /// this file.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub update_feed: String,
    /// Optional GitHub `owner/repo` override for self-update checks (default:
    /// `Prometheus-Dynamics/Atlas-Hardware-Manager`).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub update_repo: String,
    /// Additional user-configured release channels and their signed feed URLs.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub custom_channels: Vec<CustomChannel>,
    /// Stable port for the built-in Orion/USB gateway (default `9210`).
    #[serde(
        default = "default_gateway_port",
        skip_serializing_if = "is_default_gateway_port"
    )]
    pub gateway_port: u16,
    /// Opt-in LAN sharing (`0.0.0.0:<port>`) for the built-in Orion/USB gateway (default `false`: loopback only).
    #[serde(default, skip_serializing_if = "is_false")]
    pub gateway_lan: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            keep_last: 3,
            security: false,
            channel: "beta".into(),
            subscribed_channels: default_subscribed(),
            theme: "system".into(),
            update_feed: String::new(),
            update_repo: String::new(),
            custom_channels: Vec::new(),
            gateway_port: atlas_usb_gateway::DEFAULT_PORT,
            gateway_lan: false,
        }
    }
}

impl Settings {
    /// The settings in `path`, or the defaults when it cannot be used.
    #[must_use]
    pub fn load(path: &Path) -> Self {
        Self::load_from(path).0
    }

    /// The settings in `path` and what loading found (see [`Loaded`]). A file with no format is
    /// saved again in this one, its old file kept; a file this build cannot read as its own is
    /// moved aside. Loading never fails.
    #[must_use]
    pub fn load_from(path: &Path) -> (Self, Loaded) {
        let bytes = match std::fs::read(path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return (Self::default(), Loaded::Fresh);
            }
            Err(error) => {
                return (
                    Self::default(),
                    Loaded::SetAside {
                        why: format!("cannot read it: {error}"),
                        aside: None,
                    },
                );
            }
        };
        let set_aside = |why: String, suffix: &str| {
            let aside = beside(path, suffix);
            let moved = std::fs::rename(path, &aside).ok().map(|()| aside);
            (Self::default(), Loaded::SetAside { why, aside: moved })
        };
        let value = match serde_json::from_slice::<serde_json::Value>(&bytes) {
            Ok(value @ serde_json::Value::Object(_)) => value,
            Ok(_) => return set_aside("it is not a settings file".into(), "unreadable"),
            Err(error) => return set_aside(format!("it is not JSON: {error}"), "unreadable"),
        };
        let format = value.get("format").and_then(serde_json::Value::as_u64);
        if let Some(newer) = format.filter(|format| *format > FORMAT) {
            return set_aside(
                format!(
                    "a newer Atlas saved it, in settings format {newer}; this build reads {FORMAT}"
                ),
                &format!("format-{newer}"),
            );
        }
        let settings = match serde_json::from_value::<Self>(value) {
            Ok(settings) => settings.checked(),
            Err(error) => {
                return set_aside(format!("a value is the wrong kind: {error}"), "unreadable");
            }
        };
        if format == Some(FORMAT) {
            return (settings, Loaded::Current);
        }
        // Written before formats: keep the old file, then save the values carried over in this format, so this is
        // said once.
        let old = beside(path, "before-format");
        let kept = std::fs::copy(path, &old).ok().map(|_| old);
        let _ = settings.save(path);
        (settings, Loaded::Carried { kept })
    }

    /// Values outside what the app offers go back to their defaults.
    #[must_use]
    pub fn checked(mut self) -> Self {
        let defaults = Self::default();
        if !KEEP_RANGE.contains(&self.keep_last) {
            self.keep_last = defaults.keep_last;
        }
        if !["system", "light", "dark"].contains(&self.theme.as_str()) {
            self.theme = defaults.theme;
        }
        self.custom_channels.retain_mut(|ch| {
            ch.name = ch.name.trim().to_owned();
            ch.url = ch.url.trim().to_owned();
            !ch.name.is_empty() && (ch.url.starts_with("https://") || ch.url.starts_with("http://"))
        });
        self.subscribed_channels
            .retain(|c| ["dev", "beta", "stable"].contains(&c.as_str()));
        if self.subscribed_channels.is_empty() {
            self.subscribed_channels = vec!["stable".into()];
        }
        let known_custom = self
            .custom_channels
            .iter()
            .any(|ch| ch.enabled && ch.name == self.channel);
        if !["dev", "beta", "stable"].contains(&self.channel.as_str()) && !known_custom {
            self.channel = defaults.channel;
        }
        if !(self.update_feed.starts_with("https://") || self.update_feed.starts_with("http://")) {
            self.update_feed = defaults.update_feed;
        }
        let repo = self.update_repo.trim().to_owned();
        if !repo.is_empty() {
            let valid = repo.split_once('/').is_some_and(|(owner, name)| {
                !owner.is_empty()
                    && !name.is_empty()
                    && !name.contains('/')
                    && owner
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
                    && name
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
            });
            self.update_repo = if valid { repo } else { defaults.update_repo };
        } else {
            self.update_repo.clear();
        }
        if !atlas_usb_gateway::PORT_RANGE.contains(&self.gateway_port) {
            self.gateway_port = defaults.gateway_port;
        }
        self
    }

    /// Writes the settings to `path`.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let temp = path.with_extension("json.tmp");
        let mut value = serde_json::to_value(self).map_err(io::Error::other)?;
        if let serde_json::Value::Object(fields) = &mut value {
            fields.insert("format".into(), FORMAT.into());
        }
        std::fs::write(
            &temp,
            serde_json::to_vec_pretty(&value).map_err(io::Error::other)?,
        )?;
        std::fs::rename(&temp, path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn security_is_off_and_three_slots_are_kept_by_default() {
        let settings = Settings::default();
        assert!(!settings.security);
        assert_eq!(settings.keep_last, 3);
    }

    #[test]
    fn a_missing_or_broken_file_is_the_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        assert_eq!(
            Settings::load_from(&path),
            (Settings::default(), Loaded::Fresh)
        );
        std::fs::write(&path, b"{ not json").unwrap();
        let (settings, loaded) = Settings::load_from(&path);
        assert_eq!(settings, Settings::default());
        let Loaded::SetAside {
            aside: Some(aside), ..
        } = &loaded
        else {
            panic!("{loaded:?}");
        };
        // Moved aside, not overwritten by the next save.
        assert_eq!(std::fs::read(aside).unwrap(), b"{ not json");
        assert!(!path.exists());
        assert!(loaded.notice().unwrap().contains("could not be used"));
    }

    /// The installed release and a dev build share this file (2026-12-09). A file with no format was written by an
    /// older build: it is carried over once, its old file kept, and said so; the next load is this build's own.
    #[test]
    fn a_file_an_older_atlas_wrote_is_carried_over_once_and_kept() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let older = br#"{"keep_last": 5, "security": true, "channel": "beta", "theme": "dark"}"#;
        std::fs::write(&path, older).unwrap();
        let (settings, loaded) = Settings::load_from(&path);
        assert_eq!(settings.keep_last, 5);
        assert!(settings.security);
        let Loaded::Carried { kept: Some(kept) } = &loaded else {
            panic!("{loaded:?}");
        };
        assert_eq!(std::fs::read(kept).unwrap(), older);
        assert!(loaded.notice().unwrap().contains("before settings formats"));
        assert_eq!(Settings::load_from(&path), (settings, Loaded::Current));
    }

    /// A newer format is never read as if this build wrote it: it is moved aside, whole, and the defaults are used.
    #[test]
    fn a_file_a_newer_atlas_wrote_is_set_aside_not_read() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let newer = br#"{"format": 9, "keep_last": 7, "security": true}"#;
        std::fs::write(&path, newer).unwrap();
        let (settings, loaded) = Settings::load_from(&path);
        assert_eq!(settings, Settings::default());
        let Loaded::SetAside {
            aside: Some(aside),
            why,
        } = &loaded
        else {
            panic!("{loaded:?}");
        };
        assert!(why.contains("settings format 9"), "{why}");
        assert!(aside.to_string_lossy().ends_with("settings.json.format-9"));
        assert_eq!(std::fs::read(aside).unwrap(), newer);
        // The defaults saved now do not overwrite it.
        Settings::default().save(&path).unwrap();
        assert_eq!(std::fs::read(aside).unwrap(), newer);
    }

    #[test]
    fn saved_settings_load_back_and_a_missing_field_is_its_default() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("deep/settings.json");
        let settings = Settings {
            security: true,
            keep_last: 5,
            ..Settings::default()
        };
        settings.save(&path).unwrap();
        assert_eq!(Settings::load_from(&path), (settings, Loaded::Current));
        std::fs::write(&path, br#"{"format": 1, "security": true}"#).unwrap();
        let partial = Settings::load(&path);
        assert!(partial.security);
        assert_eq!(partial.keep_last, 3);
    }

    #[test]
    fn a_value_the_app_does_not_offer_goes_back_to_its_default() {
        let odd = Settings {
            keep_last: 0,
            theme: "sepia".into(),
            channel: "nightly".into(),
            subscribed_channels: vec!["bogus".into()],
            security: true,
            update_feed: "ftp://example.invalid/feed".into(),
            update_repo: "not a valid repo/slug/extra".into(),
            custom_channels: Vec::new(),
            gateway_port: 80,
            gateway_lan: true,
        }
        .checked();
        assert_eq!(odd.keep_last, 3);
        assert_eq!(odd.theme, "system");
        assert_eq!(odd.channel, "beta");
        assert_eq!(odd.update_feed, "");
        assert_eq!(odd.update_repo, "");
        assert!(odd.security);
        assert_eq!(odd.gateway_port, atlas_usb_gateway::DEFAULT_PORT);
        assert!(odd.gateway_lan);
    }
}
