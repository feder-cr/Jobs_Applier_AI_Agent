//! What a person at a terminal is asked, and what their answers and their Ctrl+C do.

use crate::computer::Computer;
use crate::computer::terminal::{CTRL_C, Terminal};
use crate::running::wait_until;
use crate::site::{ADDRESS, CODE, KEY};
use serde_json::json;

const APPROVE: &str = "/applications/app_1/review/approve";

#[test]
fn a_person_signs_in_with_the_code_from_their_email() {
    let computer = Computer::of_nobody();
    let code = "The code";
    let answers = [
        ("Your email", "jane@example.com"),
        (code, "999999"),
        ("4 tries left.", CODE),
    ];
    let ended = computer.answered(&["login"], &answers);
    assert!(ended.exit == 0 && ended.out.is_empty(), "{ended:?}");
    // What happens with what is theirs is said before the code is asked for.
    let said = &ended.err;
    let kept = said
        .find("Your resume, your details and your applications are kept by AIHawk")
        .unwrap();
    assert!(kept < said.find(code).unwrap(), "{said}");
    for words in [
        "so are your first 25 applications. After that, 100 applications for $6.",
        "https://example.com/terms",
        "https://example.com/privacy",
        "That code is not right. 4 tries left.",
    ] {
        assert!(said.contains(words), "{words}: {said}");
    }
    assert!(said.ends_with("Signed in as jane@example.com.\n"), "{said}");
    assert_eq!(computer.read("account").unwrap(), KEY);
}

#[test]
fn a_person_is_shown_the_list_before_it_goes_without_review() {
    let computer = Computer::new();
    let words = ["apply", "lst_0", "lst_1", "--no-review"];
    let question = "Send 2 applications in your name, without reading the forms first?";
    let no = computer.answered(&words, &[(question, "n")]);
    let list = format!("Northwind Robotics: Backend Engineer\nHarbor Analytics: Platform Engineer\n{question}");
    assert!(
        no.err.contains(&list) && no.err.ends_with("Nothing was sent.\n"),
        "{no:?}"
    );
    assert!(computer.site.called("POST", "/applications").is_empty());
    assert_eq!(computer.answered(&words, &[(question, "y")]).exit, 0);
    assert_eq!(computer.site.called("POST", "/applications").len(), 1);
}

#[test]
fn a_person_reads_the_form_and_says_yes_to_it() {
    let computer = Computer::new();
    computer.site.add("lst_0", "needs_review");
    let question = "Send this application to Northwind Robotics?";
    let no = computer.answered(
        &["review", "app_1", "--set", "start=Later", "--send"],
        &[(question, "n")],
    );
    assert!(no.out.contains("Later  (changed)"), "{no:?}");
    assert!(computer.site.called("POST", APPROVE).is_empty());
    assert_eq!(
        computer
            .answered(&["review", "app_1", "--send"], &[(question, "y")])
            .exit,
        0
    );
    assert_eq!(computer.site.called("POST", APPROVE).len(), 1);
}

#[test]
fn a_person_is_asked_the_questions_one_by_one() {
    let computer = Computer::new();
    computer.site.add("lst_0", "needs_answers");
    let answers = [
        ("driving licence?", "maybe"),
        ("'maybe' is not one of the choices", "no"),
        ("Notice period", "Two months"),
    ];
    let ended = computer.answered(&["answer", "app_1"], &answers);
    assert!(ended.exit == 0 && ended.err.contains("goes on"), "{ended:?}");
    let given = json!([{ "questionId": "q1", "value": "no" }, { "questionId": "q2", "value": "Two months" }]);
    assert_eq!(
        computer.site.called("POST", "/applications/app_1/answers"),
        [json!({ "answers": given })]
    );
}

#[test]
fn one_ctrl_c_at_a_question_ends_the_command_and_nothing_goes() {
    let apply = ["apply", "lst_0", "--no-review"];
    for (computer, words, question) in [
        (Computer::new(), &apply[..], "Send 1 application in your name"),
        (Computer::of_nobody(), &["login"], "Your email"),
    ] {
        let mut terminal = computer.at_a_terminal(words);
        terminal.sees(question);
        terminal.types(CTRL_C);
        let ended = terminal.ends();
        assert!(ended.exit == 1 && ended.err.ends_with(": ^CAborted!\n"), "{ended:?}");
        assert!(computer.site.state().calls.iter().all(|call| call.method == "GET"));
    }
}

#[test]
fn one_ctrl_c_while_it_waits_ends_it_on_a_line_of_its_own() {
    let computer = Computer::new();
    computer.site.state().looks = 1000;
    let mut terminal = computer.at_a_terminal(&["buy", "100", "--wait"]);
    terminal.sees("https://pay.example.com/pur_1\n");
    wait_until("the browser is open", || {
        computer.opened() == ["https://pay.example.com/pur_1"]
    });
    terminal.types(CTRL_C);
    let ended = terminal.ends();
    assert!(ended.exit == 1 && ended.err.ends_with("^C\nAborted!\n"), "{ended:?}");
}

#[test]
fn an_address_is_opened_for_a_person_and_not_over_ssh() {
    let computer = Computer::new();
    assert_eq!(computer.at_a_terminal(&["web"]).ends().exit, 0);
    wait_until("the browser is open", || computer.opened() == [computer.site.page()]);
    let mut over_ssh = computer.program(&["web"]);
    over_ssh.env("SSH_CONNECTION", "192.0.2.1 1 192.0.2.2 22");
    assert_eq!(Terminal::open(&over_ssh, 100, false).ends().exit, 0);
    std::thread::sleep(std::time::Duration::from_millis(200));
    assert_eq!(computer.opened().len(), 1);
}

#[test]
fn a_terminal_has_heads_and_colors_and_no_line_wider_than_itself() {
    let computer = Computer::new();
    let title = "Senior Backend Engineer for the platform that everybody at the company uses";
    computer.site.state().jobs[0]["title"] = json!(title);
    let shown = computer.at_a_terminal(&["jobs"]).ends().err;
    assert!(shown.starts_with("\x1b[2mID "), "{shown}");
    let mut plain = computer.program(&["jobs"]);
    plain.env("NO_COLOR", "1");
    let shown = Terminal::open(&plain, 70, false).ends().err;
    assert!(
        !shown.contains('\x1b') && !shown.contains(title) && shown.contains("lst_0  Senior"),
        "{shown}"
    );
    assert!(shown.lines().all(|line| line.chars().count() <= 70), "{shown}");
    // To a file it goes whole.
    assert!(computer.answered(&["jobs"], &[]).out.contains(title));
    assert!(computer.at_a_terminal(&["mail"]).ends().err.contains(ADDRESS));
}
