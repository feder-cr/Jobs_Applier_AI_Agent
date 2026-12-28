//! The files of the pages of words. They stand here because `dx` sends along only the files that the browser's part names,
//! and those pages are not in it.
use dioxus::prelude::*;

/// The picture that other sites show beside a link to this one.
#[used]
pub static PICTURE: Asset = asset!("/assets/opengraph.png");
/// What makes the application on "How it works" work without a program.
#[used]
pub static TRY: Asset = asset!("/assets/try.css");
