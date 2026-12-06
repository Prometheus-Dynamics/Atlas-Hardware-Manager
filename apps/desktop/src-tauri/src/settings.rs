//! The app's settings: one small JSON file, read before the window opens.
//!
//! A file that is missing, unreadable or not a settings file is the defaults: the app always
//! opens. A field this build does not know is kept out; a field the file lacks is its default.
//! Saving is crash-safe (a temp file, then a rename).

use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};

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
            channel: "dev".into(),
            subscribed_channels: default_subscribed(),
            theme: "system".into(),
            update_feed: String::new(),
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
        std::fs::read(path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Self>(&bytes).ok())
            .map(Self::checked)
            .unwrap_or_default()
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
        std::fs::write(
            &temp,
            serde_json::to_vec_pretty(self).map_err(io::Error::other)?,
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
        assert_eq!(Settings::load(&path), Settings::default());
        std::fs::write(&path, b"{ not json").unwrap();
        assert_eq!(Settings::load(&path), Settings::default());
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
        assert_eq!(Settings::load(&path), settings);
        std::fs::write(&path, br#"{"security": true}"#).unwrap();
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
            custom_channels: Vec::new(),
            gateway_port: 80,
            gateway_lan: true,
        }
        .checked();
        assert_eq!(odd.keep_last, 3);
        assert_eq!(odd.theme, "system");
        assert_eq!(odd.channel, "dev");
        assert_eq!(odd.update_feed, "");
        assert!(odd.security);
        assert_eq!(odd.gateway_port, atlas_usb_gateway::DEFAULT_PORT);
        assert!(odd.gateway_lan);
    }
}
