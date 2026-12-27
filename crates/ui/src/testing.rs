//! A page without a browser, for tests. What an app draws becomes a small tree here, and is read, pressed and written in
//! as a person does it: by the names things have. So a test also fails when a button loses its name.
//!
//! `at` is such a name (`"Take out Berlin"`), a class with its dot (`".pane"`), or a tag (`"<img>"`). Time costs nothing in a test with
//! `#[tokio::test(start_paused = true)]`.
use crate::device::{Device, Download, Hand, Keeping, Later, Listening, Moment, Picture};
use dioxus::core::{BorrowedAttributeValue, ElementId, Event, WriteMutations};
use dioxus::html::input_data::{MouseButton, MouseButtonSet};
use dioxus::html::{
    Code, FileData, HasAnimationData, HasImageData, Location, Modifiers, PlatformEventData, SerializedAnimationData,
    SerializedCancelData, SerializedFocusData, SerializedFormData, SerializedHtmlEventConverter, SerializedImageData,
    SerializedKeyboardData, SerializedMouseData, geometry::Coordinates, set_event_converter,
};
use dioxus::prelude::*;
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

/// The device of the page. It keeps what was asked of it.
#[derive(Default)]
pub struct Hands {
    pub kept: RefCell<HashMap<String, String>>,
    pub copied: RefCell<Option<String>>,
    pub opened: RefCell<Option<String>>,
    /// What [`Device::focus`] was asked to find last.
    pub focused: RefCell<String>,
    pub dark: Cell<bool>,
    /// Whether the page was told what was typed before it was there.
    pub caught_up: Cell<bool>,
    /// What every picture turns out to be.
    pub picture: Cell<Option<Picture>>,
    dialog: Cell<bool>,
    moments: Heard<Moment>,
    keys: Heard<String>,
}

/// Who listens, until they no longer do.
struct Heard<T: 'static>(Rc<RefCell<Vec<Callback<T, bool>>>>);

impl<T> Default for Heard<T> {
    fn default() -> Self {
        Self(Rc::default())
    }
}

struct Until<F: FnMut()>(F);

impl<F: FnMut()> Drop for Until<F> {
    fn drop(&mut self) {
        self.0();
    }
}

impl<T> Heard<T> {
    fn listen(&self, hear: Callback<T, bool>) -> Listening {
        self.0.borrow_mut().push(hear);
        let all = self.0.clone();
        Listening::new(Until(move || all.borrow_mut().retain(|one| *one != hear)))
    }

    fn all(&self) -> Vec<Callback<T, bool>> {
        self.0.borrow().clone()
    }
}

impl Device for Hands {
    fn keep(&self, name: &str, value: Option<&str>, _: Keeping) {
        let mut kept = self.kept.borrow_mut();
        match value {
            Some(value) => kept.insert(name.into(), value.into()),
            None => kept.remove(name),
        };
    }
    fn kept(&self, name: &str, _: Keeping) -> Option<String> {
        self.kept.borrow().get(name).cloned()
    }
    fn forget_visit(&self) {
        self.kept.borrow_mut().clear();
    }
    fn copy(&self, words: String) -> Later<bool> {
        self.copied.replace(Some(words));
        Box::pin(async { true })
    }
    fn choose_file(&self, _: &str) -> Later<Option<FileData>> {
        Box::pin(async { None })
    }
    fn save_file(&self, _: Download) {}
    fn open(&self, address: &str) {
        self.opened.replace(Some(address.into()));
    }
    fn is_calm(&self) -> bool {
        true
    }
    fn hand(&self) -> Hand {
        Hand::Keys
    }
    fn on_moment(&self, hear: Callback<Moment, bool>) -> Listening {
        self.moments.listen(hear)
    }
    fn on_key(&self, hear: Callback<String, bool>) -> Listening {
        self.keys.listen(hear)
    }
    fn paint(&self, dark: bool) {
        self.dark.set(dark);
    }
    fn show_dialog(&self, _: &str, open: bool) {
        self.dialog.set(open);
    }
    fn opens(&self, _: &ToggleData) -> bool {
        false
    }
    fn place_menu(&self, _: &str) {}
    fn close_menu(&self, _: &str) {}
    fn catch_up(&self) {
        self.caught_up.set(true);
    }
    fn focus(&self, css: &str) {
        self.focused.replace(css.into());
    }
    fn keep_focus(&self) -> Listening {
        Listening::new(())
    }
    fn look_at(&self, _: &MountedData) -> Option<Picture> {
        self.picture.get()
    }
}

#[derive(Clone, Default)]
struct Node {
    /// Empty for a text.
    tag: String,
    text: String,
    attributes: HashMap<String, String>,
    parent: Option<usize>,
    children: Vec<usize>,
    id: Option<ElementId>,
}

/// What stands on the page. Dioxus writes it as it writes a page in a browser: with a stack of the nodes at hand.
#[derive(Default)]
struct Tree {
    nodes: Vec<Node>,
    stack: Vec<usize>,
    ids: HashMap<ElementId, usize>,
    /// Hear about it once all is written.
    mounted: Vec<usize>,
}

impl Tree {
    fn new() -> Self {
        let mut tree = Self::default();
        tree.add(Node::default());
        tree.ids.insert(ElementId::from_raw(0), 0);
        tree.stack.clear();
        tree
    }

    fn add(&mut self, node: Node) -> usize {
        self.nodes.push(node);
        self.stack.push(self.nodes.len() - 1);
        self.nodes.len() - 1
    }

    fn top(&self) -> usize {
        *self.stack.last().expect("Dioxus has a node at hand")
    }

    fn top_node(&mut self) -> &mut Node {
        let top = self.top();
        &mut self.nodes[top]
    }

    fn last(&mut self, m: usize) -> Vec<usize> {
        self.stack.split_off(self.stack.len() - m)
    }

    fn copy(&mut self, of: usize) -> usize {
        let children = self.nodes[of].children.clone();
        let copies: Vec<usize> = children.into_iter().map(|child| self.copy(child)).collect();
        let node = Node {
            id: None,
            parent: None,
            children: copies.clone(),
            ..self.nodes[of].clone()
        };
        self.nodes.push(node);
        let copy = self.nodes.len() - 1;
        for child in copies {
            self.nodes[child].parent = Some(copy);
        }
        copy
    }

    fn take_out(&mut self, node: usize) -> Option<(usize, usize)> {
        let parent = self.nodes[node].parent.take()?;
        let at = self.nodes[parent].children.iter().position(|child| *child == node)?;
        self.nodes[parent].children.remove(at);
        Some((parent, at))
    }

    fn put(&mut self, parent: usize, at: usize, new: Vec<usize>) {
        for (step, node) in new.into_iter().enumerate() {
            self.nodes[node].parent = Some(parent);
            self.nodes[parent].children.insert(at + step, node);
        }
    }

    fn put_beside(&mut self, m: usize, after: usize) {
        let new = self.last(m);
        for node in &new {
            self.take_out(*node);
        }
        let anchor = self.top();
        let parent = self.nodes[anchor]
            .parent
            .expect("what one puts something beside is on the page");
        let at = self.nodes[parent].children.iter().position(|child| *child == anchor);
        self.put(parent, at.expect("a child is in its parent") + after, new);
    }

    /// The node and all in it, as one reads them.
    fn all(&self, from: usize) -> Vec<usize> {
        let inside = self.nodes[from].children.iter().flat_map(|child| self.all(*child));
        std::iter::once(from).chain(inside).collect()
    }

    fn text(&self, from: usize) -> String {
        self.all(from)
            .into_iter()
            .map(|node| self.nodes[node].text.as_str())
            .collect()
    }

    fn with(&self, name: &str, value: &str) -> Option<usize> {
        self.all(0)
            .into_iter()
            .find(|node| self.nodes[*node].attributes.get(name).is_some_and(|has| has == value))
    }

    /// As a screen reader says it.
    fn name(&self, node: usize) -> String {
        let attributes = &self.nodes[node].attributes;
        let label = || {
            let of = attributes.get("id").and_then(|id| self.with("for", id));
            let around = std::iter::successors(Some(node), |node| self.nodes[*node].parent);
            of.or(around.into_iter().find(|node| self.nodes[*node].tag == "label"))
        };
        let is_control = ["input", "textarea", "select"].contains(&self.nodes[node].tag.as_str());
        match attributes.get("aria-label") {
            Some(name) => name.clone(),
            None if is_control => label().map(|label| self.text(label)).unwrap_or_default(),
            None => self.text(node),
        }
        .trim()
        .to_owned()
    }

    fn find(&self, at: &str) -> Option<usize> {
        const CONTROLS: [&str; 6] = ["button", "a", "input", "textarea", "select", "summary"];
        self.all(0).into_iter().find(|node| {
            let it = &self.nodes[*node];
            if let Some(class) = at.strip_prefix('.') {
                let classes = it.attributes.get("class");
                classes.is_some_and(|all| all.split(' ').any(|one| one == class))
            } else if let Some(tag) = at.strip_prefix('<') {
                tag.trim_end_matches('>') == it.tag
            } else {
                CONTROLS.contains(&it.tag.as_str()) && self.name(*node) == at
            }
        })
    }
}

impl WriteMutations for Tree {
    fn push_id(&mut self, id: ElementId) {
        self.stack.push(self.ids[&id]);
    }
    fn child(&mut self, index: usize) {
        let child = self.top_node().children[index];
        self.pop();
        self.stack.push(child);
    }
    fn pop(&mut self) {
        self.stack.pop();
    }
    fn create_element(&mut self, tag: &str, _: Option<&str>) {
        self.add(Node {
            tag: tag.into(),
            ..Node::default()
        });
    }
    fn create_text(&mut self, value: &str) {
        self.add(Node {
            text: value.into(),
            ..Node::default()
        });
    }
    fn clone(&mut self) {
        let of = self.top();
        self.pop();
        let copy = self.copy(of);
        self.stack.push(copy);
    }
    fn append_children(&mut self, m: usize) {
        let new = self.last(m);
        for node in &new {
            self.take_out(*node);
        }
        let parent = self.top();
        self.put(parent, self.nodes[parent].children.len(), new);
    }
    fn replace_with(&mut self, m: usize) {
        self.put_beside(m, 1);
        self.remove();
    }
    fn insert_after(&mut self, m: usize) {
        self.put_beside(m, 1);
    }
    fn insert_before(&mut self, m: usize) {
        self.put_beside(m, 0);
    }
    fn set_attribute(&mut self, name: &str, _: Option<&str>, value: BorrowedAttributeValue<'_>) {
        let value = match value {
            BorrowedAttributeValue::Text(text) => text.to_owned(),
            BorrowedAttributeValue::Float(number) => number.to_string(),
            BorrowedAttributeValue::Int(number) => number.to_string(),
            BorrowedAttributeValue::Bool(true) => "true".to_owned(),
            _ => {
                self.top_node().attributes.remove(name);
                return;
            }
        };
        self.top_node().attributes.insert(name.into(), value);
    }
    fn set_text(&mut self, value: &str) {
        self.top_node().text = value.into();
    }
    fn add_event_listener(&mut self, name: &str) {
        if name == "mounted" {
            self.mounted.push(self.top());
        }
    }
    fn remove_event_listener(&mut self, _: &str) {}
    fn remove(&mut self) {
        let node = self.top();
        self.take_out(node);
        self.pop();
    }
    fn set_id(&mut self, id: ElementId) {
        let node = self.top();
        self.nodes[node].id = Some(id);
        self.ids.insert(id, node);
    }
}

pub struct Page {
    dom: VirtualDom,
    tree: Tree,
    pub hands: Rc<Hands>,
}

impl Page {
    /// `app` as it is once everything that starts with it has started.
    pub async fn open(app: fn() -> Element) -> Self {
        Self::open_with(app, ()).await
    }

    /// The same with something that the app finds with `use_context`: what answers it in this test.
    pub async fn open_with(app: fn() -> Element, context: impl Clone + 'static) -> Self {
        set_event_converter(Box::new(SerializedHtmlEventConverter));
        let hands = Rc::<Hands>::default();
        let mut dom = VirtualDom::new(app)
            .with_root_context(hands.clone() as Rc<dyn Device>)
            .with_root_context(context);
        let mut tree = Tree::new();
        dom.rebuild(&mut tree);
        let mut page = Self { dom, tree, hands };
        page.wait(0).await;
        page
    }

    /// Lets time pass, in thousandths of a second.
    pub async fn wait(&mut self, ms: u64) {
        let all = async {
            loop {
                self.mount();
                self.dom.wait_for_work().await;
                self.dom.render_immediate(&mut self.tree);
            }
        };
        _ = tokio::time::timeout(Duration::from_millis(ms + 1), all).await;
    }

    fn mount(&mut self) {
        for node in std::mem::take(&mut self.tree.mounted) {
            let Some(id) = self.tree.nodes[node].id else { continue };
            let data = Rc::new(PlatformEventData::new(Box::new(()))) as Rc<dyn Any>;
            self.dom.runtime().handle_event("mounted", Event::new(data, false), id);
        }
    }

    fn at(&self, at: &str) -> usize {
        let found = self.tree.find(at);
        found.unwrap_or_else(|| panic!("nothing is called {at:?} here: {}", self.says()))
    }

    /// Lets something happen at a place, and all that follows from it at once. It goes up from there, as in a browser.
    /// False: the app took it over, and the browser would do nothing more.
    async fn happens(&mut self, node: usize, name: &str, data: impl Any) -> bool {
        let up = std::iter::successors(Some(node), |node| self.tree.nodes[*node].parent);
        // Dioxus knows only the places where something can happen, or change.
        let event = Event::new(Rc::new(PlatformEventData::new(Box::new(data))) as Rc<dyn Any>, true);
        if let Some(id) = up.into_iter().find_map(|node| self.tree.nodes[node].id) {
            self.dom.runtime().handle_event(name, event.clone(), id);
        }
        self.wait(0).await;
        event.default_action_enabled()
    }

    async fn mouse(&mut self, event: &str, node: usize) -> bool {
        let button = MouseButton::Primary;
        let data = SerializedMouseData::new(
            Some(button),
            MouseButtonSet::empty(),
            Coordinates::new(
                Default::default(),
                Default::default(),
                Default::default(),
                Default::default(),
            ),
            Modifiers::empty(),
        );
        self.happens(node, event, data).await
    }

    /// A press, and what the browser makes of it: a box is ticked, a form is sent. What is off does nothing.
    pub async fn press(&mut self, at: &str) {
        let node = self.at(at);
        if self.tree.nodes[node].attributes.contains_key("disabled") {
            return;
        }
        self.mouse("mousedown", node).await;
        let goes_on = self.mouse("click", node).await;
        let it = &self.tree.nodes[node];
        match it.attributes.get("type").map(String::as_str) {
            Some("checkbox" | "radio") => {
                let is_on = !it.attributes.contains_key("checked");
                let data = SerializedFormData::new(is_on.to_string(), vec![]);
                self.happens(node, "change", data).await;
            }
            Some("submit") if goes_on => {
                self.happens(node, "submit", SerializedFormData::new(String::new(), vec![]))
                    .await;
            }
            _ => {}
        }
    }

    /// A press that ends somewhere else than it began: in what holds both.
    pub async fn drag(&mut self, from: &str, around: &str) {
        let (from, around) = (self.at(from), self.at(around));
        self.mouse("mousedown", from).await;
        self.mouse("click", around).await;
    }

    /// Writes this into a field, in the place of what is there.
    pub async fn write(&mut self, at: &str, text: &str) {
        let node = self.at(at);
        self.tree.nodes[node].attributes.insert("value".into(), text.into());
        self.happens(node, "input", SerializedFormData::new(text.into(), vec![]))
            .await;
    }

    /// A key, at a place that hears it.
    pub async fn key_at(&mut self, at: &str, key: NamedKey) {
        let data = SerializedKeyboardData::new(
            Key::Named(key),
            Code::Unidentified,
            Location::Standard,
            false,
            Modifiers::empty(),
            false,
        );
        self.happens(self.at(at), "keydown", data).await;
    }

    /// The focus goes elsewhere.
    pub async fn leave(&mut self, at: &str) {
        self.happens(self.at(at), "blur", SerializedFocusData::default()).await;
    }

    /// Escape in a dialog.
    pub async fn cancel(&mut self, at: &str) {
        self.happens(self.at(at), "cancel", SerializedCancelData {}).await;
    }

    /// A movement that plays once is over.
    pub async fn animated(&mut self, at: &str) {
        self.happens(
            self.at(at),
            "animationend",
            SerializedAnimationData::from(&Nothing.into()),
        )
        .await;
    }

    /// A picture is here.
    pub async fn loaded(&mut self, at: &str) {
        self.happens(self.at(at), "load", SerializedImageData::from(&Nothing.into()))
            .await;
    }

    /// A single key for the whole page. True: it was one of the page's.
    pub async fn key(&mut self, key: &str) -> bool {
        // They rest while a dialog is open.
        let all = if self.hands.dialog.get() {
            vec![]
        } else {
            self.hands.keys.all()
        };
        let is_ours = all.into_iter().any(|hear| hear.call(key.into()));
        self.wait(0).await;
        is_ours
    }

    /// False: the browser would ask first.
    pub async fn moment(&mut self, moment: Moment) -> bool {
        let mut is_fine = true;
        for hear in self.hands.moments.all() {
            is_fine &= hear.call(moment);
        }
        self.wait(0).await;
        is_fine
    }

    pub fn has(&self, at: &str) -> bool {
        self.tree.find(at).is_some()
    }

    pub fn attribute(&self, at: &str, name: &str) -> Option<&str> {
        self.tree.nodes[self.at(at)].attributes.get(name).map(String::as_str)
    }

    /// All words on the page.
    pub fn says(&self) -> String {
        self.tree.text(0)
    }

    pub fn says_at(&self, at: &str) -> String {
        self.tree.text(self.at(at))
    }

    /// Reads or changes what the app keeps for all of its pages.
    pub fn inside<T>(&self, work: impl FnOnce() -> T) -> T {
        self.dom.in_scope(ScopeId::ROOT, work)
    }
}

/// An event that says nothing but that it happened.
struct Nothing;

impl HasAnimationData for Nothing {
    fn animation_name(&self) -> String {
        String::new()
    }
    fn pseudo_element(&self) -> String {
        String::new()
    }
    fn elapsed_time(&self) -> f32 {
        0.0
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl HasImageData for Nothing {
    fn load_error(&self) -> bool {
        false
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}
