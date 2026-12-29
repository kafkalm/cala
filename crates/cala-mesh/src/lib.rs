//! Shared Mesh policy. Callers own credentials, network I/O and persistent storage.
pub mod directory;
pub mod pairing;
pub mod routing;

#[cfg(any(target_os = "ios", test))]
mod ios;
