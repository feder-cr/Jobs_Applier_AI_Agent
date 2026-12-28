//! AIHawk's website: its addresses, its pages, and the server behind them, in one program. Built with `server` it is that
//! program, and built with `web` it is what runs in the browser and takes over the page the server drew.
mod address;
mod answer;
mod app;
mod data;
mod frame;
mod load;
mod pages;
mod route;
#[cfg(feature = "server")]
mod server;
mod split;
mod when;

#[cfg(feature = "server")]
fn main() -> std::process::ExitCode {
    server::main()
}

#[cfg(all(feature = "web", not(feature = "server")))]
fn main() {
    app::take_over();
}

#[cfg(not(any(feature = "web", feature = "server")))]
fn main() {}
