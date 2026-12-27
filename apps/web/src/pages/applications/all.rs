//! All that were sent, or all that were not: one long list, a page at a time, under the month of each.
use super::list::{Rows, path_of_all};
use crate::address::Said;
use crate::answer::Head;
use crate::data::applications::all_applications;
use crate::when::use_now;
use contract::Application;
use dioxus::prelude::*;
use rules::words::number;
use ui::{Back, ButtonLink, Group, Place, Size};

/// The list as it comes, cut where the month changes. It is not strictly by the day each was sent, so a month can come
/// twice.
fn by_month(apps: Vec<Application>) -> Vec<(String, Vec<Application>)> {
    let mut months: Vec<(String, Vec<Application>)> = Vec::new();
    for app in apps {
        let at = app.sent_at.as_ref().unwrap_or(&app.updated_at).utc();
        let month = at.map_or_else(String::new, |at| at.format("%B %Y").to_string());
        match months.last_mut() {
            Some((last, apps)) if *last == month => apps.push(app),
            _ => months.push((month, vec![app])),
        }
    }
    months
}

fn title(failed: bool, count: i64) -> String {
    let what = if failed { "not sent, not charged" } else { "sent" };
    format!("{} {what}", number(count))
}

#[component]
pub fn AllApplications(status: Option<Said>, cursor: Option<Said>) -> Element {
    // There are two such lists. Any other address gets the one that its title counts.
    let failed = status.is_some_and(|status| status.0 == "failed");
    let cursor = cursor.map(|cursor| cursor.0);
    let all = use_loader(move || all_applications(failed, cursor.clone()))?;
    let now = use_now();
    let all = all();
    let title = title(failed, all.count);
    rsx! {
        Head { title: "All applications" }
        section { class: "pane is-open", "aria-labelledby": "all-title",
            Back { to: Place::Applications.path(), "Applications" }
            div { class: "pane-in",
                header { class: "pane-head",
                    div {
                        h2 { id: "all-title", tabindex: "-1", "{title}" }
                    }
                }
                if !all.unsure.is_empty() {
                    Group { name: "May have arrived", Rows { apps: all.unsure, now } }
                }
                for (at , (month , apps)) in by_month(all.applications).into_iter().enumerate() {
                    Group { key: "{at}", name: month, Rows { apps, now } }
                }
                if let Some(older) = all.older {
                    div { class: "btns",
                        ButtonLink { to: path_of_all(failed, Some(older)), size: Size::Big, "Older" }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::applications::tests::app;
    use contract::{ApplicationStatus, Time};

    #[test]
    fn a_long_list_is_cut_where_the_month_changes() {
        let sent = |id, sent: &str| Application {
            sent_at: Some(Time::new(sent)),
            ..app(id, ApplicationStatus::Sent, "2026-12-23T08:00:00.000Z")
        };
        let months = by_month(vec![
            sent("a", "2026-12-20T08:00:00.000Z"),
            sent("b", "2026-12-01T00:30:00.000Z"),
            sent("c", "2026-11-30T23:30:00.000Z"),
            sent("d", "2026-12-02T08:00:00.000Z"),
            // One that never was sent stands under the month it ended in.
            app("e", ApplicationStatus::Failed, "2026-12-01T08:00:00.000Z"),
        ]);
        let names: Vec<_> = months.iter().map(|(name, apps)| (name.as_str(), apps.len())).collect();
        assert_eq!(
            names,
            [("December 2026", 2), ("November 2026", 1), ("December 2026", 2)]
        );
    }

    #[test]
    fn the_title_counts_them() {
        assert_eq!(title(false, 1200), "1,200 sent");
        assert_eq!(title(true, 3), "3 not sent, not charged");
    }
}
