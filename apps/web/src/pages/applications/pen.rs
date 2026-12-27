//! What a person does with the lines of a form: answers them, takes a change back, and goes from one to the next.
use super::decide::next_open;
use super::sheet::{Reading, focus_on, seen};
use contract::{FieldId, ReviewField};
use dioxus::prelude::*;
use rules::review_form::{Edits, Value, edit};
use ui::{Hint, use_device};

/// The keys that [`Pen::walk`] knows.
pub const WALK: [Hint; 2] = [("n b", "next, previous question"), ("j k", "down, up")];

#[derive(Clone, Copy, PartialEq)]
pub struct Pen {
    pub fields: ReadSignal<Vec<ReviewField>>,
    pub edits: Signal<Edits>,
    pub reading: Signal<Reading>,
    /// What went wrong and is not the fault of one line.
    pub trouble: Signal<Option<String>>,
    /// The line the person was in last.
    pub here: Signal<Option<usize>>,
    /// What gets the focus once the page is drawn again.
    pub to_focus: Signal<Option<String>>,
}

pub fn use_pen(fields: ReadSignal<Vec<ReviewField>>, edits: impl FnOnce() -> Edits, reading: Reading) -> Pen {
    let device = use_device();
    let pen = Pen {
        fields,
        edits: use_signal(edits),
        reading: use_signal(|| reading),
        trouble: use_signal(|| None),
        here: use_signal(|| None),
        to_focus: use_signal(|| None),
    };
    let mut to_focus = pen.to_focus;
    use_effect(move || {
        if let Some(css) = to_focus() {
            device.focus(&css);
            to_focus.set(None);
        }
    });
    pen
}

impl Pen {
    /// The lines in the order they are seen in, each with its place in the form and whether it waits for the person.
    pub fn lines(self) -> Vec<(usize, bool)> {
        let (fields, reading, edits) = (self.fields.read(), self.reading.read(), self.edits.read());
        let order = seen(&fields, &reading.returned).into_iter();
        order.map(|at| (at, reading.waits(&fields[at], &edits))).collect()
    }

    /// How many lines wait for the person.
    pub fn waiting(self) -> usize {
        self.lines().iter().filter(|(_, waits)| *waits).count()
    }

    pub fn answer(mut self, id: &FieldId, value: Value) {
        if let Some(field) = self.fields.peek().iter().find(|field| field.field_id == *id) {
            edit(&mut self.edits.write(), field, value);
        }
        if self.reading.peek().problems.contains_key(id) {
            self.reading.write().problems.remove(id);
        }
        self.trouble.set(None);
    }

    pub fn undo(mut self, id: &FieldId) {
        self.edits.write().remove(id);
    }

    /// Says at their lines what is wrong, and leads to the first.
    pub fn point(mut self, problems: Vec<(FieldId, String)>) {
        let first = problems.first().map(|(id, _)| id.clone());
        {
            let mut reading = self.reading.write();
            reading.returned.extend(problems.iter().map(|(id, _)| id.clone()));
            reading.problems = problems.into_iter().collect();
        }
        if let Some(first) = first {
            self.focus_field(&first);
        }
    }

    pub fn focus_line(mut self, at: usize) {
        let css = self.fields.peek().get(at).map(|field| focus_on(at, field));
        self.to_focus.set(css);
    }

    pub fn focus_field(self, id: &FieldId) {
        let at = self.fields.peek().iter().position(|field| field.field_id == *id);
        if let Some(at) = at {
            self.focus_line(at);
        }
    }

    /// Where the person is among the lines as they are seen.
    fn at(self, lines: &[(usize, bool)]) -> Option<usize> {
        let here = (*self.here.peek())?;
        lines.iter().position(|(at, _)| *at == here)
    }

    pub fn to_question(self, step: isize) {
        let lines = self.lines();
        let open: Vec<_> = lines.iter().map(|(_, open)| *open).collect();
        if let Some(to) = next_open(&open, self.at(&lines), step) {
            self.focus_line(lines[to].0);
        }
    }

    fn to_line(self, step: isize) {
        let lines = self.lines();
        let to = self.at(&lines).map_or(0, |at| at.saturating_add_signed(step));
        if let Some((at, _)) = lines.get(to.min(lines.len().saturating_sub(1))) {
            self.focus_line(*at);
        }
    }

    /// Whether the key was one that goes through the lines.
    pub fn walk(self, key: &str) -> bool {
        match key {
            "n" => self.to_question(1),
            "b" => self.to_question(-1),
            "j" => self.to_line(1),
            "k" => self.to_line(-1),
            _ => return false,
        }
        true
    }
}
