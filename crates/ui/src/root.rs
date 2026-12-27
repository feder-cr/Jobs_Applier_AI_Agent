//! What stands around the whole app, once.
use crate::act::SignedOut;
use crate::dark::{KeepDark, use_dark_provider};
use crate::device::use_listening;
use crate::hawk::InFlight;
use crate::keys::KeyList;
use crate::say::Said;
use crate::style::Head;
use dioxus::prelude::*;

/// Around the router of an app: the style sheet and the faces, light or dark, what is said at the foot of the page, the
/// list of keys, the hawk on the wing, and a focus that never gets lost.
#[component]
pub fn Root(
    /// Whether this person wants dark, from [`is_dark`](crate::is_dark). The same on the server and in the browser.
    #[props(default)]
    dark: bool,
    keep_dark: KeepDark,
    /// Goes to sign in, and comes back here after it.
    signed_out: Callback<()>,
    nonce: Option<String>,
    children: Element,
) -> Element {
    use_context_provider(|| SignedOut(signed_out));
    use_dark_provider(dark, keep_dark);
    use_listening(|device| device.keep_focus());
    rsx! {
        Head { nonce, dark }
        {children}
        Said {}
        KeyList {}
        InFlight {}
    }
}
