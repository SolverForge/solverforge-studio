//! The service endpoint: an owner-only Unix socket, or on Windows a named
//! pipe whose DACL grants only the current user and refuses remote clients.
//! Both ends check that the peer runs as the same user (PLAN §3).

#[cfg(unix)]
mod unix;
#[cfg(unix)]
pub use unix::{Listener, Stream, bind, connect, endpoint, exists, peer_is_owner, set_timeouts};

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::{Listener, Stream, bind, connect, endpoint, exists, peer_is_owner, set_timeouts};
