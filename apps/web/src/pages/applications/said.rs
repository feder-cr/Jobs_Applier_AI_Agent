//! Which forms the person sent from this tab. An application on its way does not say whether its form is still being
//! filled in or is being sent already. Only the yes tells them apart, so it is remembered until the tab is closed, also
//! over a reload.
use contract::{ApplicationId, ApplicationStatus};
use dioxus::prelude::*;
use std::collections::BTreeSet;
use ui::device::Keeping;
use ui::use_device;

const PLACE: &str = "aihawk-said-yes";

static SAID: GlobalSignal<BTreeSet<String>> = Signal::global(BTreeSet::new);

/// For the pages that say where applications stand.
pub fn use_said() {
    let device = use_device();
    let mut is_back = use_signal(|| false);
    use_effect(move || {
        let said = SAID.read().clone();
        if !*is_back.peek() {
            is_back.set(true);
            let kept = read(device.kept(PLACE, Keeping::Visit).as_deref());
            if !kept.is_subset(&said) {
                SAID.write().extend(kept);
                return;
            }
        }
        let all = write(&said);
        device.keep(PLACE, (!said.is_empty()).then_some(all.as_str()), Keeping::Visit);
    });
}

/// Whether the person said yes to it from this tab, whatever came of that.
pub fn is_said(id: &str) -> bool {
    SAID.read().contains(id)
}

/// Whether one that is on its way was read and sent by the person, as far as this tab knows.
pub fn is_going(id: &ApplicationId, status: ApplicationStatus) -> bool {
    status == ApplicationStatus::Sending && is_said(id.as_str())
}

/// The yes was given, or it was taken back because it did not arrive.
pub fn set_said(id: &ApplicationId, is_yes: bool) {
    if SAID.peek().contains(id.as_str()) == is_yes {
        return;
    }
    let mut said = SAID.write();
    if is_yes {
        said.insert(id.to_string());
    } else {
        said.remove(id.as_str());
    }
}

fn write(said: &BTreeSet<String>) -> String {
    let all: Vec<_> = said.iter().map(String::as_str).collect();
    all.join(" ")
}

fn read(kept: Option<&str>) -> BTreeSet<String> {
    kept.unwrap_or_default().split_whitespace().map(str::to_owned).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_kept_is_read_again() {
        let said = BTreeSet::from(["app_1".to_owned(), "app_2".to_owned()]);
        assert_eq!(read(Some(&write(&said))), said);
        assert!(read(None).is_empty() && read(Some("")).is_empty());
    }
}
