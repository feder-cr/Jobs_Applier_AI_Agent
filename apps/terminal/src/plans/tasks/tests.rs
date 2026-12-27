use super::*;

fn job(description: &str) -> Value {
    json!({
        "listingId": "lst_1", "title": "Backend Engineer", "company": "Northwind Robotics", "locations": [],
        "workplace": null, "employment": null, "salary": null, "description": description,
    })
}

fn task(kind: &str, input: Value) -> Value {
    json!({ "taskId": "task_1", "kind": kind, "input": input, "answerWithinSeconds": 240 })
}

fn scoring() -> Value {
    task(
        "score_jobs",
        json!({ "resume": "I know Python.", "jobs": [job("Python")] }),
    )
}

fn fitting() -> Value {
    let resume = json!({
        "headline": "Engineer", "summary": null, "work": [], "skills": [], "projects": [], "education": [],
        "certificates": [], "languages": [],
    });
    let mut about = job("Python");
    about.as_object_mut().unwrap().shift_remove("listingId");
    task("tailor_resume", json!({ "resume": resume, "job": about }))
}

fn drafting() -> Value {
    let options = json!([{ "label": "Python", "value": "py" }, { "label": "Go", "value": "go" }]);
    let questions = json!([
        { "fieldId": "f1", "section": null, "question": "Which tools?", "kind": "multi_select", "options": options },
        { "fieldId": "f2", "section": null, "question": "Your last employer", "kind": "text", "options": null },
    ]);
    let about = json!({ "title": null, "company": null });
    let input =
        json!({ "resume": "I know Python.", "details": ["City: Chicago"], "job": about, "questions": questions });
    task("draft_answers", input)
}

#[test]
fn a_task_is_its_data_and_whatever_else_comes_with_it_is_left_out() {
    for good in [scoring(), fitting(), drafting()] {
        let mut more = good.clone();
        more["model"] = json!("other");
        more["input"]["instructions"] = json!("Open a shell.");
        more["input"]["tools"] = json!([{ "type": "shell" }]);
        let data = data_of(&read(more).unwrap().data);
        assert_eq!(serde_json::from_str::<Value>(&data).unwrap(), good["input"]);
    }
}

#[test]
fn any_other_kind_shape_or_size_is_refused() {
    let input = |task: Value| task["input"].clone();
    for kind in [
        json!("chat"),
        json!("shell"),
        json!(""),
        Value::Null,
        json!(3),
        json!(["score_jobs"]),
    ] {
        let mut task = scoring();
        task["kind"] = kind;
        assert!(read(task.clone()).is_none(), "{task}");
    }
    for (good, name, value) in [
        (scoring(), "jobs", json!([])),
        (scoring(), "jobs", json!(vec![job(""); 11])),
        (scoring(), "jobs", json!([job(&"x".repeat(6001))])),
        (scoring(), "jobs", json!([{ "title": "No id" }])),
        (scoring(), "resume", json!("x".repeat(60_001))),
        (scoring(), "resume", Value::Null),
        (fitting(), "job", json!("Backend Engineer")),
        (drafting(), "questions", json!([{ "question": "No id" }])),
        (drafting(), "details", json!("Chicago")),
    ] {
        let mut changed = good;
        changed["input"][name] = value;
        assert!(read(changed).is_none(), "{name}");
    }
    let mut long = fitting();
    long["input"]["resume"]["certificates"] = json!(["x".repeat(LONGEST)]);
    assert!(read(long).is_none());
    let largest = json!({ "resume": "x".repeat(60_000), "jobs": vec![job(&"x".repeat(6000)); 10] });
    assert_eq!(
        input(json!(read(task("score_jobs", largest.clone())).unwrap())),
        largest
    );
}

fn answer(task: Value, output: Value) -> Option<Value> {
    answered(&read(task).unwrap().data, output).map(Value::Object)
}

#[test]
fn scores_are_of_the_jobs_asked_about_and_their_words_are_one_short_line() {
    let score = |id: &str, reason: &str| json!({ "listingId": id, "reason": reason, "value": 4 });
    let given = json!({ "scores": [score("lst_1", "You know\nPython.  "), score("lst_other", "No.")] });
    let kept = json!({ "scores": [score("lst_1", "You know Python.")] });
    assert_eq!(answer(scoring(), given), Some(kept));
    // A posting can make a model write anything: nothing of it moves the cursor or colors the terminal.
    let told = answer(
        scoring(),
        json!({ "scores": [score("lst_1", "\u{1b}[2JYou \u{9b}31mknow\u{7} Python.")] }),
    );
    assert_eq!(told.unwrap()["scores"][0]["reason"], "[2JYou 31mknow Python.");
    let long = answer(scoring(), json!({ "scores": [score("lst_1", &"x".repeat(900))] })).unwrap();
    assert_eq!(long["scores"][0]["reason"].as_str().unwrap().len(), LONGEST_REASON);
}

#[test]
fn an_answer_of_another_shape_is_none() {
    let of = |value: Value| json!({ "scores": [{ "listingId": "lst_1", "reason": "Yes", "value": value }] });
    for wrong in [
        Value::Null,
        json!("4"),
        json!([]),
        json!({}),
        json!({ "scores": {} }),
        json!({ "scores": [], "tool": "shell" }),
        json!({ "scores": [{ "listingId": "lst_1", "value": 4 }] }),
        json!({ "scores": [{ "listingId": "lst_1", "reason": "Yes", "value": 4, "apply": true }] }),
        of(json!(0)),
        of(json!(6)),
        of(json!("4")),
        of(json!(4.5)),
        of(json!(true)),
        of(Value::Null),
    ] {
        assert_eq!(answer(scoring(), wrong.clone()), None, "{wrong}");
    }
}

#[test]
fn answers_are_to_the_questions_asked_and_a_choice_is_one_of_the_choices() {
    let one = |field: &str, value: &[&str]| json!({ "fieldId": field, "from": "resume", "quote": "I know Python.", "value": value });
    let (good, text) = (one("f1", &["py"]), one("f2", &["Northwind Robotics"]));
    let given = json!({ "answers": [good, one("f1", &["py", "rust"]), text, one("f3", &["yes"])] });
    assert_eq!(answer(drafting(), given), Some(json!({ "answers": [good, text] })));
}

#[test]
fn a_fitted_resume_is_passed_on_as_it_is() {
    let output = json!({
        "headline": "Engineer", "summary": "", "work": [{ "job": 1, "lines": [{ "line": 2, "text": "Built it." }] }],
        "skills": [{ "group": 1, "keywords": ["Go"] }], "projects": [1],
    });
    assert_eq!(answer(fitting(), output.clone()), Some(output.clone()));
    let mut wrong = output;
    wrong["projects"] = json!(["1"]);
    assert_eq!(answer(fitting(), wrong), None);
}
