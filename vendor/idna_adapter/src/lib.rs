//! `idna_adapter` 1.2.2 for the server and apps, and the stub of 1.0.0 in a browser. The stub has no letter tables, which are
//! 39 KB there: a browser takes addresses apart by itself, and this program only calls its own server.
#![no_std]

#[cfg(target_arch = "wasm32")]
#[path = "stub.rs"]
mod chosen;
#[cfg(not(target_arch = "wasm32"))]
#[path = "full.rs"]
mod chosen;
pub use chosen::*;
