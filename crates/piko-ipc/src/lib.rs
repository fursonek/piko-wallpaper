//! IPC between the daemon and its clients (UI, CLI).
//!
//! Transport: a local socket (named pipe on Windows, Unix domain socket elsewhere) named
//! [`piko_core::paths::IPC_SOCKET_NAME`]. Framing: newline-delimited JSON. A client sends one
//! [`Request`] per line and reads exactly one [`Response`] line back. A connection may be
//! reused for any number of requests.

mod protocol;
mod transport;

pub use protocol::*;
pub use transport::{Client, serve};
