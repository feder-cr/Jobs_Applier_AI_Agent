//! The parts every screen is made of, and the hawk. They look as the design says and know nothing of jobs, of a server or
//! of a browser: what they show comes in as props, what is pressed goes out as events, and what differs between a browser,
//! a phone and a computer goes through [`Device`].
//!
//! [`Root`] stands around the whole app, once.
mod act;
mod among;
mod autosave;
mod company;
mod dark;
pub mod device;
mod field;
mod filter;
mod hawk;
mod keys;
mod link;
mod list;
mod over;
mod page;
mod press;
mod root;
mod say;
mod shell;
mod signs;
mod style;
#[cfg(all(any(test, feature = "testing"), not(target_arch = "wasm32")))]
pub mod testing;

pub use act::{Act, use_act};
pub use among::Among;
pub use autosave::{Autosave, Saved, all_saved, use_autosave};
pub use company::{CompanyLogo, Square, initials};
pub use dark::{DARK_ROOT, Dark, KeepDark, ground, use_dark};
pub use device::{Device, Hand, use_device, use_device_provider, use_listening};
pub use field::{Choice, Drop, Field, Lines, Opt, Select, Switch, Tags, TextArea};
pub use filter::{Filter, Filters};
pub use hawk::{Does, Flight, Hawk, News, Perch, tell_hawk, use_flight};
pub use keys::{Hint, use_keys};
pub use list::{Fact, Go, Group, PaneBones, PaneHead, Pick, PickBar, Row, RowBones, open_row};
pub use over::{Dialog, Menu, Pop};
pub use page::{Alone, Empty, One, Progress, Step, Thing};
pub use press::{Button, ButtonLink, CopyButton, Look, Size};
pub use root::Root;
pub use say::{Trouble, say};
pub use shell::{Back, DarkSwitch, OpenShell, Place, Shell};
pub use signs::{Brand, Count, Cross, Dot, Fit, FitMark, Icon, Logo, Mark, Sign, State, Tick};
pub use style::WordsStyle;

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
