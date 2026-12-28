//! The address of the list by itself. Beside the list something is always open, and a phone stays with the list.
use super::follow::Mine;
use super::list::path_of;
use crate::answer::Head;
use dioxus::prelude::*;
use ui::PaneBones;

/// Opens the first that waits, or the newest. Where the style sheet hides this place, as on a phone, it has no size, and
/// nothing opens until it has one.
#[component]
pub fn Applications() -> Element {
    let mine = use_context::<Mine>();
    let open = move |event: ResizeEvent| {
        let is_there = event.get_border_box_size().is_ok_and(|size| size.width > 0.0);
        let first = mine.list().first().map(path_of);
        if let Some(first) = first.filter(|_| is_there) {
            navigator().replace(first);
        }
    };
    rsx! {
        Head { title: "Applications" }
        div { class: "pane", onresize: open, PaneBones {} }
    }
}
