//! AirDrop receive core for Tern: everything above the link layer that a
//! receiver needs, independent of the radio (TN-PLN-001 M2).
//!
//! - [`messages`]: `/Discover`, `/Ask` bodies (binary plists)
//! - [`archive`]: safe extraction of the gzip+CPIO `/Upload` body
//! - [`mdns`]: the `_airdrop._tcp` responder, matching iOS receivers
//! - [`server`]: the HTTPS receiver (`/Discover`, `/Ask`, `/Upload`)

#![forbid(unsafe_code)]

pub mod archive;
pub mod mdns;
pub mod messages;
pub mod server;
