//! A browser. This is the only file that knows there is one.
use super::{Device, Download, Hand, Keeping, Later, Listening, Moment, Picture};
use dioxus::html::{FileData, MountedData, ToggleData};
use dioxus::prelude::Callback;
use dioxus::web::{WebEventExt, WebFileData};
use gloo_events::{EventListener, EventListenerOptions};
use std::cell::RefCell;
use std::time::Duration;
use wasm_bindgen::{JsCast, JsValue, closure::Closure};
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{
    Document, Element, Event, FocusOptions, HtmlAnchorElement, HtmlCanvasElement, HtmlDialogElement, HtmlElement,
    HtmlImageElement, HtmlInputElement, HtmlTextAreaElement, KeyboardEvent, MutationObserver, Storage, Window,
};

pub struct Browser;

fn window() -> Window {
    web_sys::window().expect("this runs in a window, not in a worker")
}

fn page() -> Document {
    window().document().expect("a window has a page")
}

fn find<T: JsCast>(css: &str) -> Option<T> {
    page().query_selector(css).ok()??.dyn_into().ok()
}

fn all(css: &str) -> impl Iterator<Item = Element> {
    let found = page().query_selector_all(css).ok();
    let node = move |at| found.as_ref()?.get(at);
    (0..).map_while(node).filter_map(|node| node.dyn_into().ok())
}

fn by_id<T: JsCast>(id: &str) -> Option<T> {
    page().get_element_by_id(id)?.dyn_into().ok()
}

fn make<T: JsCast>(tag: &str) -> Option<T> {
    page().create_element(tag).ok()?.dyn_into().ok()
}

fn matches(media: &str) -> bool {
    window()
        .match_media(media)
        .ok()
        .flatten()
        .is_some_and(|list| list.matches())
}

/// Not there in a browser that was told to keep nothing.
fn storage(how_long: Keeping) -> Option<Storage> {
    match how_long {
        Keeping::Visit => window().session_storage(),
        Keeping::Always => window().local_storage(),
    }
    .ok()?
}

/// A title takes the focus only when it is given to it. `follow`: the page goes where the focus is.
fn give_focus(to: &HtmlElement, follow: bool) {
    if to.tab_index() < 0 {
        to.set_tab_index(-1);
    }
    let how = FocusOptions::new();
    how.set_prevent_scroll(!follow);
    _ = to.focus_with_options(&how);
}

const WRITES: &str = "textarea, select, input:not([type=checkbox], [type=radio]), [contenteditable]";
const ASKS: &str = "dialog[open], [popover]:popover-open";
const TYPED: &str = "textarea, input:not([type=checkbox], [type=radio], [type=file])";
/// Ticked, unticked or chosen by hand, on a page as the server drew it.
const TICKED: &str = "input:checked:not([checked]), input[type=checkbox][checked]:not(:checked), \
                      select:has(option:checked:not([selected]))";

/// The name of a key that means something now.
fn named(event: &KeyboardEvent) -> Option<String> {
    if event.default_prevented() || event.alt_key() || event.is_composing() || find::<Element>(ASKS).is_some() {
        return None;
    }
    let key = event.key();
    // With the caps lock on, J is still j.
    let key = if key.len() == 1 { key.to_lowercase() } else { key };
    if event.ctrl_key() || event.meta_key() {
        return Some(format!("mod+{key}"));
    }
    let at = event.target().and_then(|at| at.dyn_into::<Element>().ok());
    let writes = at.is_some_and(|at| at.matches(WRITES).unwrap_or(false));
    (!writes).then_some(key)
}

/// Watches until it is dropped.
struct Watching(MutationObserver, #[allow(dead_code)] Closure<dyn FnMut()>);

impl Drop for Watching {
    fn drop(&mut self) {
        self.0.disconnect();
    }
}

impl Device for Browser {
    fn keep(&self, name: &str, value: Option<&str>, how_long: Keeping) {
        let Some(storage) = storage(how_long) else { return };
        // A full or a closed storage keeps nothing, and what is kept here can always be done without.
        _ = match value {
            Some(value) => storage.set_item(name, value),
            None => storage.remove_item(name),
        };
    }

    fn kept(&self, name: &str, how_long: Keeping) -> Option<String> {
        storage(how_long)?.get_item(name).ok()?
    }

    fn forget_visit(&self) {
        _ = storage(Keeping::Visit).map(|storage| storage.clear());
    }

    fn copy(&self, words: String) -> Later<bool> {
        let written = window().navigator().clipboard().write_text(&words);
        Box::pin(async move { JsFuture::from(written).await.is_ok() })
    }

    fn choose_file(&self, kinds: &str) -> Later<Option<FileData>> {
        let input = make::<HtmlInputElement>("input");
        if let Some(input) = &input {
            input.set_type("file");
            input.set_accept(kinds);
        }
        Box::pin(async move {
            let input = input?;
            let answered = js_sys::Promise::new(&mut |answer, _| {
                for event in ["change", "cancel"] {
                    _ = input.add_event_listener_with_callback(event, &answer);
                }
            });
            input.click();
            JsFuture::from(answered).await.ok()?;
            let file = input.files()?.get(0)?;
            Some(FileData::new(WebFileData::new(file, web_sys::FileReader::new().ok()?)))
        })
    }

    fn save_file(&self, file: Download) {
        let parts = js_sys::Array::of1(&js_sys::Uint8Array::from(file.bytes.as_slice()));
        let kind = web_sys::BlobPropertyBag::new();
        kind.set_type(&file.kind);
        let blob = web_sys::Blob::new_with_u8_array_sequence_and_options(&parts, &kind);
        let address = blob.and_then(|blob| web_sys::Url::create_object_url_with_blob(&blob));
        let (Ok(address), Some(link)) = (address, make::<HtmlAnchorElement>("a")) else {
            return;
        };
        link.set_href(&address);
        link.set_download(&file.name);
        link.click();
        spawn_local(async move {
            // By then the browser has read it.
            dioxus_timers::sleep(Duration::from_secs(60)).await;
            _ = web_sys::Url::revoke_object_url(&address);
        });
    }

    fn open(&self, address: &str) {
        _ = window().location().assign(address);
    }

    fn is_calm(&self) -> bool {
        matches("(prefers-reduced-motion: reduce)")
    }

    fn hand(&self) -> Hand {
        if matches("(pointer: coarse)") {
            Hand::Fingers
        } else {
            Hand::Keys
        }
    }

    fn on_moment(&self, hear: Callback<Moment, bool>) -> Listening {
        let may_ask = EventListenerOptions::enable_prevent_default();
        Listening::new([
            EventListener::new(&page(), "visibilitychange", move |_| {
                hear.call(if page().hidden() { Moment::Hidden } else { Moment::Seen });
            }),
            EventListener::new(&window(), "online", move |_| _ = hear.call(Moment::Online)),
            EventListener::new_with_options(&window(), "beforeunload", may_ask, move |event| {
                if !hear.call(Moment::Leaving) {
                    event.prevent_default();
                }
            }),
        ])
    }

    fn on_key(&self, hear: Callback<String, bool>) -> Listening {
        let ours = EventListenerOptions::enable_prevent_default();
        Listening::new(EventListener::new_with_options(
            &window(),
            "keydown",
            ours,
            move |event| {
                let name = event.dyn_ref().and_then(named);
                if name.is_some_and(|name| hear.call(name)) {
                    event.prevent_default();
                }
            },
        ))
    }

    fn paint(&self, dark: bool) {
        let Some(root) = page().document_element() else { return };
        _ = if dark {
            root.set_attribute("data-theme", "dark")
        } else {
            root.remove_attribute("data-theme")
        };
        if let Some(bar) = find::<Element>("meta[name=theme-color]") {
            _ = bar.set_attribute("content", crate::dark::ground(dark));
        }
    }

    fn show_dialog(&self, id: &str, open: bool) {
        let Some(dialog) = by_id::<HtmlDialogElement>(id).filter(|dialog| dialog.open() != open) else {
            return;
        };
        if !open {
            return dialog.close();
        }
        _ = dialog.show_modal();
        // First the control that is marked for it, and else the title, so that what this is about is read out first.
        if let Ok(Some(first)) = dialog
            .query_selector("[data-start]")
            .map(|at| at.or(dialog.query_selector("h2").ok()?))
        {
            _ = first.dyn_ref().map(|first| give_focus(first, true));
        }
    }

    fn opens(&self, event: &ToggleData) -> bool {
        let event = event
            .try_as_web_event()
            .and_then(|event| event.dyn_into::<web_sys::ToggleEvent>().ok());
        event.is_some_and(|event| event.new_state() == "open")
    }

    fn place_menu(&self, id: &str) {
        // In a sheet, and where the style sheet has placed it, there is nothing to do.
        if web_sys::css::supports_with_value("position-area", "bottom").unwrap_or(false) {
            return;
        }
        let (menu, button) = (
            by_id::<HtmlElement>(id),
            find::<Element>(&format!("[popovertarget=\"{id}\"]")),
        );
        let (Some(menu), Some(button)) = (menu, button) else {
            return;
        };
        let (from, size) = (button.get_bounding_client_rect(), menu.get_bounding_client_rect());
        let inner = |side: Result<JsValue, JsValue>| side.ok().and_then(|side| side.as_f64()).unwrap_or_default();
        let (wide, high) = (inner(window().inner_width()), inner(window().inner_height()));
        let left = from.left().min(wide - size.width() - 8.0).max(8.0);
        let fits = from.bottom() + size.height() + 8.0 <= high;
        let top = if fits {
            from.bottom()
        } else {
            (from.top() - size.height() - 12.0).max(0.0)
        };
        _ = menu.style().set_property("left", &format!("{left}px"));
        _ = menu.style().set_property("top", &format!("{top}px"));
    }

    fn close_menu(&self, id: &str) {
        _ = by_id::<HtmlElement>(id).map(|menu| menu.hide_popover());
    }

    fn catch_up(&self) {
        let typed = all(TYPED).filter(|at| match (at.dyn_ref(), at.dyn_ref()) {
            (Some(line), _) => HtmlInputElement::value(line) != line.default_value(),
            (_, Some(lines)) => Ok(HtmlTextAreaElement::value(lines)) != lines.default_value(),
            _ => false,
        });
        let is_chosen = |at: &Element| {
            at.dyn_ref()
                .is_some_and(|file| !HtmlInputElement::value(file).is_empty())
        };
        let files = all("input[type=file]").filter(is_chosen);
        let changed: Vec<_> = typed.chain(all(TICKED)).chain(files).collect();
        let up = web_sys::EventInit::new();
        up.set_bubbles(true);
        for (at, name) in changed.iter().flat_map(|at| [(at, "input"), (at, "change")]) {
            _ = Event::new_with_event_init_dict(name, &up).and_then(|event| at.dispatch_event(&event));
        }
    }

    fn focus(&self, css: &str) {
        _ = find(css).map(|at| give_focus(&at, true));
    }

    fn marked(&self) -> Option<(usize, usize)> {
        let at = page().active_element()?;
        let (from, to) = match (at.dyn_ref(), at.dyn_ref()) {
            (Some(lines), _) => (
                HtmlTextAreaElement::selection_start(lines),
                HtmlTextAreaElement::selection_end(lines),
            ),
            (_, Some(line)) => (
                HtmlInputElement::selection_start(line),
                HtmlInputElement::selection_end(line),
            ),
            _ => return None,
        };
        Some((from.ok()?? as usize, to.ok()?? as usize))
    }

    fn how_far_down(&self) -> f64 {
        window().scroll_y().unwrap_or_default()
    }

    fn go_down_to(&self, top: f64) {
        window().scroll_to_with_x_and_y(0.0, top);
    }

    fn keep_focus(&self) -> Listening {
        /// What had the focus last, and the part of the page it was in.
        type Had = Option<(Element, Option<Element>)>;
        let had = std::rc::Rc::new(RefCell::new(Had::None));
        let last = had.clone();
        let came = EventListener::new(&page(), "focusin", move |event| {
            let at = event.target().and_then(|at| at.dyn_into::<Element>().ok());
            *last.borrow_mut() = at.map(|at| (at.clone(), at.closest("dialog, section, article, form").ok().flatten()));
        });
        let changed = Closure::<dyn FnMut()>::new(move || {
            let lost = page()
                .active_element()
                .is_none_or(|at| at.has_type::<web_sys::HtmlBodyElement>());
            if !lost || had.borrow().as_ref().is_none_or(|(at, _)| at.is_connected()) {
                return;
            }
            let part = had.take().and_then(|(_, part)| part).filter(|part| part.is_connected());
            let title = part.and_then(|part| part.query_selector("h1, h2, h3").ok()?);
            _ = title
                .or_else(|| find("main h1, main h2"))
                .and_then(|title| title.dyn_into().ok())
                .map(|title| give_focus(&title, false));
        });
        let Ok(watch) = MutationObserver::new(changed.as_ref().unchecked_ref()) else {
            return Listening::new(came);
        };
        let all = web_sys::MutationObserverInit::new();
        all.set_child_list(true);
        all.set_subtree(true);
        if let Some(body) = page().body() {
            _ = watch.observe_with_options(&body, &all);
        }
        Listening::new((came, Watching(watch, changed)))
    }

    /// A square that is filled to its edges is an app's icon, with a ground of its own. The corners do not tell: icons are
    /// often round there.
    fn look_at(&self, picture: &MountedData) -> Option<Picture> {
        const SIDE: i32 = 16;
        const EDGES: [(i32, i32); 8] = [(4, 0), (11, 0), (0, 4), (0, 11), (15, 4), (15, 11), (4, 15), (11, 15)];
        let picture = picture.try_as_web_event()?.dyn_into::<HtmlImageElement>().ok()?;
        let (wide, high) = (f64::from(picture.natural_width()), f64::from(picture.natural_height()));
        if !picture.complete() || wide == 0.0 {
            return None;
        }
        if (wide / high - 1.0).abs() > 0.1 {
            return Some(Picture::Mark);
        }
        let seen = || {
            let ground = make::<HtmlCanvasElement>("canvas")?;
            ground.set_width(SIDE as u32);
            ground.set_height(SIDE as u32);
            let pen = ground
                .get_context("2d")
                .ok()??
                .dyn_into::<web_sys::CanvasRenderingContext2d>()
                .ok()?;
            let side = f64::from(SIDE);
            pen.draw_image_with_html_image_element_and_dw_and_dh(&picture, 0.0, 0.0, side, side)
                .ok()?;
            Some(pen.get_image_data(0.0, 0.0, side, side).ok()?.data())
        };
        let is_filled = |dots: &[u8]| EDGES.iter().all(|(x, y)| dots[((y * SIDE + x) * 4 + 3) as usize] > 200);
        Some(if seen().is_some_and(|dots| is_filled(&dots)) {
            Picture::Whole
        } else {
            Picture::Mark
        })
    }
}
