use super::*;
use crate::site::{ADDRESS, Site, field};
use serde_json::{Value, json};

fn fields(fields: Value) -> Sheet {
    Sheet {
        company: String::new(),
        fields: serde_json::from_value(fields).unwrap(),
        edits: Vec::new(),
    }
}

fn sheet() -> Sheet {
    let site = Site::new();
    site.add("lst_0", "needs_review");
    let form = site.state().form("app_1")["fields"].clone();
    fields(form)
}

impl Sheet {
    fn give(&mut self, name: &str, given: &[&str]) {
        let at = self.find(name).unwrap();
        let value = parse(&self.fields[at], given).unwrap();
        self.set(at, value);
    }

    fn open(&self) -> Vec<&str> {
        self.open_fields().map(|field| field.field_id.as_str()).collect()
    }

    fn says(&self, name: &str) -> String {
        self.words(&self.fields[self.find(name).unwrap()]).into_owned()
    }
}

#[test]
fn the_form_says_every_field_in_words() {
    let sheet = sheet();
    for (name, words) in [
        ("name", "Jane Doe"),
        ("email", ADDRESS),
        ("resume", "Jane-Doe.pdf"),
        ("letter", "Letter.pdf"),
        ("start", ""),
        ("salary", ""),
        ("tools", "Python"),
        ("relocate", "No"),
        ("why", "I like robots.\nAnd warehouses."),
        ("terms", "Yes"),
    ] {
        assert_eq!(sheet.says(name), words, "{name}");
    }
}

#[test]
fn a_value_the_site_puts_in_words_is_said_in_them_until_it_is_changed() {
    let place = json!({ "value": "place:123", "shown": "Berlin, Germany" });
    let mut sheet = fields(json!([field("where", "Where?", "typeahead", place)]));
    assert_eq!(sheet.says("where"), "Berlin, Germany");
    sheet.give("where", &["Munich"]);
    assert_eq!(sheet.says("where"), "Munich");
}

#[test]
fn what_needs_the_person_is_what_the_form_could_not_answer_and_a_required_field_they_emptied() {
    let mut sheet = sheet();
    assert_eq!(sheet.open(), ["start"]);
    sheet.give("start", &["later"]);
    assert!(sheet.open().is_empty());
    sheet.give("name", &[""]);
    sheet.give("salary", &[""]);
    assert_eq!(sheet.open(), ["name"]);
}

#[test]
fn an_answer_changed_back_is_no_change() {
    let mut sheet = sheet();
    sheet.give("name", &["Jane Q. Doe"]);
    assert_eq!(
        json!(sheet.edits),
        json!([{ "fieldId": "name", "value": "Jane Q. Doe" }])
    );
    sheet.give("name", &["Jane Doe"]);
    assert_eq!(sheet.edits, []);
}

#[test]
fn a_file_may_be_left_out() {
    let mut sheet = sheet();
    sheet.leave_out(sheet.find("letter").unwrap());
    assert_eq!(sheet.says("letter"), "left out");
    assert_eq!(json!(sheet.edits), json!([{ "fieldId": "letter", "value": null }]));
}

#[test]
fn an_answer_typed_is_what_the_field_takes() {
    let sheet = sheet();
    for (name, given, value) in [
        ("name", &["  Jane "][..], json!("Jane")),
        ("start", &["In one month"], json!("in_one_month")),
        ("start", &["in_one_month"], json!("in_one_month")),
        ("tools", &["go", "Rust"], json!(["go", "rust"])),
        ("tools", &[""], json!([])),
        ("relocate", &["yes"], json!(true)),
        ("relocate", &["No"], json!(false)),
        ("salary", &[""], Value::Null),
        ("salary", &["90000"], json!("90000")),
    ] {
        let read = parse(&sheet.fields[sheet.find(name).unwrap()], given).unwrap();
        assert_eq!(json!(read), value, "{name} {given:?}");
    }
}

#[test]
fn a_number_stays_a_number() {
    let sheet = fields(json!([field("years", "Years", "text", json!({ "value": 5 }))]));
    let years = &sheet.fields[0];
    assert_eq!(json!(parse(years, &["7"]).unwrap()), json!(7));
    assert_eq!(json!(parse(years, &["7.5"]).unwrap()), json!(7.5));
    assert!(
        parse(years, &["seven"])
            .unwrap_err()
            .to_string()
            .contains("Give a number")
    );
}

#[test]
fn what_is_not_one_of_the_choices_is_refused_with_the_choices() {
    let sheet = sheet();
    let start = &sheet.fields[sheet.find("start").unwrap()];
    let words = "When can you start? 'Tomorrow' is not one of the choices. They are: Right away, In one month, Later";
    assert_eq!(parse(start, &["Tomorrow"]).unwrap_err().to_string(), words);
    assert!(
        parse(start, &["Later", "Right away"])
            .unwrap_err()
            .to_string()
            .contains("Give one answer")
    );
}

#[test]
fn a_field_is_found_by_its_id_or_by_its_words_and_never_guessed() {
    let mut sheet = sheet();
    let at = sheet.find("when can you start?").unwrap();
    assert_eq!(sheet.fields[at].field_id.as_str(), "start");
    let words = "No field is called 'Shoe size'. Use the field's id.";
    assert_eq!(sheet.find("Shoe size").unwrap_err().to_string(), words);
    let second = field("name2", "Full name", "text", Value::Null);
    sheet.fields.push(serde_json::from_value(second).unwrap());
    let words = "Several fields are called 'Full name'. Use the field's id.";
    assert_eq!(sheet.find("Full name").unwrap_err().to_string(), words);
}

#[test]
fn the_questions_of_a_form_that_is_not_reviewed_are_answered_with_texts() {
    let site = Site::new();
    site.add("lst_0", "needs_answers");
    let item: ApplicationDetail = contract::read(site.state().applications[0].clone()).unwrap();
    let mut sheet = Sheet::from(&item);
    assert_eq!(sheet.open(), ["q1", "q2"]);
    // The site takes a text for a yes or no here, and not a true or false.
    sheet.give("q1", &["Yes"]);
    sheet.give("q2", &["One month"]);
    let answers = json!([{ "questionId": "q1", "value": "yes" }, { "questionId": "q2", "value": "One month" }]);
    assert_eq!(json!(sheet.as_answers()), json!({ "answers": answers }));
}
