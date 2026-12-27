//! The parts every screen is made of, and the hawk. They look as the design says and know nothing of jobs, of a server or
//! of a browser: what they show comes in as props, what is pressed goes out as events, and what differs between a browser,
//! a phone and a computer goes through [`Device`].
//!
//! [`Root`] stands around the whole app, once.
mod act;
mod company;
mod dark;
pub mod device;
mod field;
mod hawk;
mod keys;
mod over;
mod press;
mod root;
mod say;
mod signs;
mod style;

pub use act::{Act, use_act};
pub use company::{CompanyLogo, Square, initials};
pub use dark::{DARK_COOKIE, DARK_ROOT, Dark, KeepDark, ground, is_dark, use_dark};
pub use device::{Device, Hand, use_device, use_device_provider, use_listening};
pub use field::{Choice, Drop, Field, Opt, Select, Switch, Tags, TextArea};
pub use hawk::{Does, Flight, Hawk, News, Perch, tell_hawk, use_flight};
pub use keys::{Hint, use_keys};
pub use over::{Dialog, Menu, Pop};
pub use press::{Button, ButtonLink, CopyButton, Look, Size};
pub use root::Root;
pub use say::{Trouble, say};
pub use signs::{Brand, Count, Cross, Dot, Fit, FitMark, Icon, Logo, Mark, Sign, State, Tick};
pub use style::StartStyle;

/// Class names in one line, without the empty ones.
pub(crate) fn cx<const N: usize>(names: [&str; N]) -> String {
    let mut line = String::new();
    for name in names.into_iter().filter(|name| !name.is_empty()) {
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(name);
    }
    line
}
