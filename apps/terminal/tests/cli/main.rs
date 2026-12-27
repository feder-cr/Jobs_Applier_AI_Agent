//! The program `aihawk` itself: what each command prints and to where, how each ends, and that nothing is sent, bought or
//! answered without the person's yes.

#[cfg(target_os = "linux")]
mod asked;
mod commands;
mod computer;
mod site;
#[path = "../../../../crates/client/tests/wire/mod.rs"]
mod wire;
