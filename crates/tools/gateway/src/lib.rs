//! The gateway: an Orion provider that stands between a robot controller's USB and the PC.
//!
//! What it does, and nothing else (E2):
//! 1. publishes each board in USB boot or maskrom it can see as a resource, `usb-boot.<port>`, with its
//!    serial and its port path. The resource appears when the board is plugged in and is withdrawn when
//!    it goes ([`boards`]);
//! 2. takes a board image by file push into its own bounded cache, checked against its digest before it
//!    is kept ([`receive`], [`cache`]);
//! 3. serves `gateway.flash` as a detached action with a deadline. The flash runs on its own thread and goes
//!    on when the client leaves; its result is read on the next session with `attach_handle` ([`job`],
//!    [`service`]).
//!
//! Orion provides the resources, the file receiver and the detached runs. The file cache's bound and its
//! eviction are the gateway's own: Orion's file store only bounds one file's size and the transfers in
//! flight (`crates/node/file-store/src/lib.rs`, `MAX_TRANSFERS` and `FilesConfig::max_size`).

pub mod boards;
pub mod cache;
pub mod job;
pub mod receive;
pub mod service;

pub use boards::{Board, Changes};
pub use cache::{CacheError, ImageCache};
pub use job::{Flasher, JobOutcome};
pub use receive::Receiver;
pub use service::{Config, Gateway, ScanFn};
