#![forbid(unsafe_code)]

mod download;
mod error;
mod installation;
mod release;
mod replace;
mod source;
mod start;

pub use download::receive;
pub use ed25519_dalek::{Signature, SigningKey, VerifyingKey};
pub use error::UpdateError;
pub use installation::{Installation, Restarted};
pub use release::{MAX_DESCRIPTION_BYTES, Release, ReleaseFile, sign, this_system};
pub use replace::{Replaced, former_of, new_beside, replace};
pub use semver::Version;
pub use source::{DESCRIPTION_NAME, Offer, SIGNATURE_NAME, Source};
pub use start::{Started, confirm_start, has_update_failed, start_watched, start_when_free};
