//! `atlas-gateway`: the gateway on a robot controller, on its own Orion node.
//!
//! `atlas-gateway --socket <orion socket> --cache <dir> [--cache-max <bytes>]`
//!
//! The flash itself is the one seam left unwired: no loader is linked into this build, so a flash
//! answers with that reason rather than writing anything. Everything else (the resources, the image
//! cache, the detached flash action and its result) works against the node.

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use atlas_gateway::{Config, Flasher, Gateway};
use atlas_usb::UsbBus;

/// Refuses every flash, with the reason: this build carries no family loader.
struct NoLoader;

impl Flasher for NoLoader {
    fn flash(
        &self,
        _port: &str,
        _image: &std::path::Path,
        _progress: &mut dyn FnMut(u8, &str) -> bool,
    ) -> Result<(), String> {
        Err("no family loader is linked into this build of the gateway".into())
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("atlas-gateway: {why}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let mut socket = None;
    let mut cache = None;
    let mut cache_max: u64 = 8 << 30;
    let mut args = std::env::args().skip(1);
    while let Some(flag) = args.next() {
        let value = args.next().ok_or_else(|| format!("{flag} needs a value"))?;
        match flag.as_str() {
            "--socket" => socket = Some(PathBuf::from(value)),
            "--cache" => cache = Some(PathBuf::from(value)),
            "--cache-max" => {
                cache_max = value
                    .parse()
                    .map_err(|_| format!("--cache-max {value}: not a number"))?;
            }
            other => return Err(format!("unknown flag {other}")),
        }
    }
    let socket = socket.ok_or("--socket is required")?;
    let cache = cache.ok_or("--cache is required")?;

    let orion = orion::Orion::connect(&orion::Address::Local(socket), "atlas-gateway")
        .map_err(|error| format!("cannot reach the Orion node: {error}"))?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| error.to_string())?;
    let bus = atlas_usb::NusbBus::new();
    let scan = Box::new(move || runtime.block_on(bus.devices()).unwrap_or_default());
    let config = Config {
        cache_dir: cache,
        cache_max,
        catalog: atlas_catalog::embedded().clone(),
    };
    let mut gateway = Gateway::start(orion, config, scan, Arc::new(NoLoader))?;
    loop {
        gateway.turn(Duration::from_millis(200))?;
    }
}
