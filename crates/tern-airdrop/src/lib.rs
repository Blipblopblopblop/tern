//! AirDrop receive core for Tern: everything above the link layer that a
//! receiver needs, independent of the radio (TN-PLN-001 M2).
//!
//! - [`messages`]: `/Discover`, `/Ask` bodies (binary plists)
//! - [`archive`]: safe extraction of the gzip+CPIO `/Upload` body
//!
//! Planned here: the HTTPS server and the `_airdrop._tcp` mDNS responder.

#![forbid(unsafe_code)]

pub mod archive;
pub mod messages;
