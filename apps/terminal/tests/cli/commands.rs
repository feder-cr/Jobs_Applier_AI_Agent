//! What a script gets of each command.

use crate::computer::Computer;
use crate::site::{ADDRESS, CODE, Instead, KEY, PDF, field, job, message, refusal};
use serde_json::{Value, json};
use std::fs;

const APPROVE: &str = "/applications/app_1/review/approve";
const DOWN: [Instead; 4] = [const { Instead::Lost }; 4];

/// Requests that were not answered so far, as the next run finds them.
fn requests(computer: &Computer) -> i64 {
    let store = rusqlite::Connection::open(computer.file("data/jobs.db")).unwrap();
    store
        .query_row("select count(*) from requests", [], |row| row.get(0))
        .unwrap()
}

// Alone, and what is typed wrong.

#[test]
fn alone_it_says_what_it_can_do_and_where_the_website_is() {
    let computer = Computer::of_nobody();
    let ended = computer.run(&[]);
    ended.says(0, "aihawk review ID    read it, and send it or not");
    assert_eq!(ended.out, format!("{}\n", computer.site.page()));
    let resume = computer.path("Jane Doe.pdf");
    fs::write(&resume, PDF).unwrap();
    computer.run(&["Jane Doe.pdf"]).says(
        0,
        "To send this resume to your account, run: aihawk resume 'Jane Doe.pdf'\n",
    );
    assert!(computer.site.state().calls.is_empty() && computer.opened().is_empty());
}

#[test]
fn a_word_that_is_neither_a_command_nor_a_file_is_a_wrong_use() {
    let ended = Computer::of_nobody().run(&["aply"]);
    ended.says(2, "There is no command and no file called 'aply'.");
}

#[test]
fn what_is_typed_wrong_is_said_in_the_words_it_always_had() {
    let computer = Computer::new();
    for (words, usage, said) in [
        (&["apply"][..], "apply [OPTIONS] ID...", "Missing argument 'ID...'."),
        (&["job"], "job [OPTIONS] ID", "Missing argument 'ID'."),
        (
            &["job", "a", "b"],
            "job [OPTIONS] ID",
            "Got unexpected extra argument (b)",
        ),
        (
            &["jobs", "--foo"],
            "jobs [OPTIONS] [TITLE]...",
            "No such option '--foo'.",
        ),
        (
            &["buy", "300"],
            "buy [OPTIONS] [100|250|1000]",
            "Invalid value for '[100|250|1000]': '300' is not one of '100', '250', '1000'.",
        ),
        (
            &["jobs", "--days", "90"],
            "jobs [OPTIONS] [TITLE]...",
            "Invalid value for '--days': 90 is not in the range 1<=x<=30.",
        ),
        (
            &["jobs", "--limit", "x"],
            "jobs [OPTIONS] [TITLE]...",
            "Invalid value for '--limit': 'x' is not a valid integer range.",
        ),
        (
            &["link", "gemini"],
            "link [OPTIONS] [chatgpt|claude]",
            "Invalid value for '[chatgpt|claude]': 'gemini' is not one of 'chatgpt', 'claude'.",
        ),
    ] {
        let name = words[0];
        let told = format!("Usage: aihawk {usage}\nTry 'aihawk {name} --help' for help.\n\nError: {said}\n");
        computer.run(words).is(2, "", &told);
    }
    assert!(computer.site.state().calls.is_empty());
}

#[test]
fn the_help_names_every_command_and_each_has_its_own() {
    let computer = Computer::of_nobody();
    let listed = computer.run(&["--help"]);
    assert_eq!(listed.exit, 0);
    let short = "\n  account       Who is signed in, and how many applications are left.\n";
    assert!(listed.out.starts_with("Usage: aihawk [OPTIONS] [COMMAND] [ARGS]...\n") && listed.out.contains(short));
    for name in COMMANDS {
        assert!(listed.out.contains(&format!("\n  {name} ")), "{name}: {}", listed.out);
        let help = computer.run(&[name, "--help"]);
        assert!(
            help.exit == 0 && help.out.starts_with(&format!("Usage: aihawk {name} ")),
            "{help:?}"
        );
    }
    let version = format!("aihawk, version {}\n", env!("CARGO_PKG_VERSION"));
    computer.run(&["--version"]).is(0, &version, "");
}

#[test]
fn a_help_is_laid_out_as_people_know_it() {
    let help = "\
Usage: aihawk applications [OPTIONS] [ID]

  Your applications, the newest first, or one of them with its questions and
  answers.

Options:
  --status [sending|needs_review|needs_answers|sent|not_confirmed|failed]
                                  Only these.
  --limit INTEGER RANGE           How many at most.  [default: 50; 1<=x<=100]
  --cursor TEXT                   Go on from here: the nextCursor of the last
                                  answer.
  --json                          Print JSON, for a program to read.
  -h, --help                      Show this message and exit.
";
    Computer::of_nobody().run(&["applications", "-h"]).is(0, help, "");
}

const COMMANDS: [&str; 17] = [
    "account",
    "answer",
    "applications",
    "apply",
    "buy",
    "connect",
    "inbox",
    "job",
    "jobs",
    "link",
    "login",
    "logout",
    "mail",
    "profile",
    "resume",
    "review",
    "web",
];

// How a command ends.

#[test]
fn with_nobody_signed_in_every_command_that_needs_it_ends_with_3() {
    let computer = Computer::of_nobody();
    for words in [
        &["account"][..],
        &["jobs"],
        &["apply", "lst_0"],
        &["review", "app_1"],
        &["logout"],
        &["buy", "100"],
    ] {
        computer
            .run(words)
            .is(3, "", "You are not signed in. Run: aihawk login\n");
    }
    let error = json!({ "code": "signed_out", "message": "You are not signed in. Run: aihawk login" });
    assert_eq!(computer.run(&["account", "--json"]).error(), error);
    assert!(computer.site.state().calls.is_empty());
}

#[test]
fn a_key_that_is_no_longer_good_ends_with_3_and_says_what_to_do() {
    let computer = Computer::new();
    computer.site.state().key = "ahk_another".into();
    computer
        .run(&["account"])
        .is(3, "", "You are signed out. Sign in again. Run: aihawk login\n");
    let of_the_environment = computer.run_with(&["account"], &[("AIHAWK_KEY", "ahk_revoked")]);
    let words = "The key in AIHAWK_KEY is no longer good. Remove or replace it, and start AIHawk again.\n";
    of_the_environment.is(3, "", words);
}

#[test]
fn with_json_an_error_is_json_too_on_stderr() {
    let ended = Computer::new().run(&["job", "lst_nowhere", "--json"]);
    ended.is(
        1,
        "",
        "{\"code\": \"job_not_found\", \"message\": \"This job is no longer listed.\"}\n",
    );
}

#[test]
fn a_site_that_cannot_be_reached_or_answers_rubbish_ends_with_1_in_plain_words() {
    let computer = Computer::new();
    computer.site.instead("GET /account", DOWN);
    let words = "Cannot reach AIHawk. Check your internet connection and try again.\n";
    computer.run(&["account"]).is(1, "", words);
    let page = crate::wire::Said::text(200, "<html>Sign in to the hotel</html>");
    computer.site.instead("GET /account", [Instead::Says(page)]);
    let words = "AIHawk has a problem on its side. Try again in a few minutes.\n";
    computer.run(&["account"]).is(1, "", words);
}

#[test]
fn the_key_of_the_environment_wins_over_the_file_and_nobody_signs_out_of_it_here() {
    let computer = Computer::new();
    computer.write("account", "ahk_old");
    let run = |words: &[&str]| computer.run_with(words, &[("AIHAWK_KEY", KEY)]);
    assert_eq!(run(&["account", "--json"]).json()["email"], "jane@example.com");
    run(&["logout"]).says(1, "AIHAWK_KEY");
    run(&["login", "--email", "jane@example.com"]).says(1, "AIHAWK_KEY");
    assert_eq!(computer.read("account").unwrap(), "ahk_old");
    assert!(computer.site.called("DELETE", "/keys/current").is_empty());
}

#[test]
fn every_command_it_tells_a_person_to_run_is_the_one_they_have() {
    let computer = Computer::new();
    let run = |words: &[&str]| computer.run_with(words, &[("AIHAWK_COMMAND", "sh 'a b' aihawk")]);
    computer.site.add("lst_1", "needs_review");
    run(&["applications"]).says(
        0,
        "Run: sh 'a b' aihawk review ID, or for questions: sh 'a b' aihawk answer ID",
    );
    computer.site.state().left = 0;
    let message = run(&["apply", "lst_0", "--json"]).error()["message"].clone();
    assert_eq!(message, "You have no applications left. Run: sh 'a b' aihawk buy");
    run(&["apply"]).says(
        2,
        "Usage: sh 'a b' aihawk apply [OPTIONS] ID...\nTry 'sh 'a b' aihawk apply --help' for help.",
    );
}

#[test]
fn an_address_of_the_site_that_is_not_safe_and_settings_that_cannot_be_read_are_refused() {
    let computer = Computer::new();
    let ended = computer.run_with(&["account"], &[("AIHAWK_API", "http://aihawk.example.com/api/v1")]);
    ended.is(
        1,
        "",
        "aihawk: AIHAWK_API must be an https address, or an http one on this computer\n",
    );
    computer.write("aihawk.yaml", "- a list");
    computer
        .run(&["account"])
        .says(1, "aihawk.yaml must be a mapping of settings\n");
    assert!(computer.site.state().calls.is_empty());
}

// Signing in and out.

#[test]
fn a_coding_agent_signs_a_person_in_with_two_commands() {
    let computer = Computer::of_nobody();
    assert_eq!(computer.run(&["login"]).exit, 2);
    assert_eq!(computer.run(&["login", "--code", CODE]).exit, 2);
    assert!(computer.site.called("POST", "/sign-in/start").is_empty());
    let first = computer.run(&["login", "--email", "jane@example.com"]);
    first.says(0, "Now run: aihawk login --code CODE");
    first.says(0, "terms: https://example.com/terms");
    computer
        .run(&["login", "--code", "999999"])
        .says(1, "That code is not right. 4 tries left.");
    assert_eq!(computer.read("account"), None);
    computer
        .run(&["login", "--code", CODE])
        .says(0, "Signed in as jane@example.com.\n");
    assert_eq!(computer.read("account").unwrap(), KEY);
    #[cfg(unix)]
    {
        let mode =
            std::os::unix::fs::PermissionsExt::mode(&fs::metadata(computer.file("account")).unwrap().permissions());
        assert_eq!(mode & 0o777, 0o600);
    }
}

#[test]
fn logout_removes_the_key_here_and_there() {
    let computer = Computer::new();
    computer.write("key", "sk-invented");
    computer.run(&["logout"]).is(0, "", "Signed out.\n");
    assert_eq!(computer.read("account"), None);
    assert_eq!(computer.site.called("DELETE", "/keys/current").len(), 1);
    assert_eq!(computer.read("key").unwrap(), "sk-invented", "another program's");
}

#[test]
fn logout_that_nobody_heard_says_what_is_left_to_do() {
    let computer = Computer::new();
    computer.site.instead("DELETE /keys/current", DOWN);
    computer
        .run(&["logout"])
        .says(0, "also remove this computer on the website");
    assert_eq!(computer.read("account"), None);
    // One that was ended on the website is forgotten there already.
    let computer = Computer::new();
    computer.site.state().key = "ahk_another".into();
    computer.run(&["logout"]).is(0, "", "Signed out.\n");
    assert_eq!(computer.read("account"), None);
}

#[test]
fn someone_from_before_reads_once_what_changed_before_anything_goes_anywhere() {
    let computer = Computer::new();
    computer.write("cv.md", "Jane Doe");
    computer
        .site
        .instead("GET /account", [Instead::Says(refusal(404, "x", "No.", Value::Null))]);
    let (first, second) = (computer.run(&["account"]), computer.run(&["account"]));
    first.says(1, "AIHawk works differently now");
    first.says(1, "are now kept by AIHawk's service");
    assert!(second.exit == 0 && second.err.is_empty(), "{second:?}");
}

// Reading: for a person, and as JSON.

#[test]
fn account_says_who_and_how_much_is_left() {
    let computer = Computer::new();
    let shown = computer.run(&["account"]).out;
    for words in ["jane@example.com", "25 applications left: 25 free, 0 from packs", "yes"] {
        assert!(shown.contains(words), "{shown}");
    }
    let account = computer.site.state().account();
    assert_eq!(computer.run(&["account", "--json"]).json(), account);
}

#[test]
fn resume_shows_the_one_there_is_and_sends_another() {
    let computer = Computer::new();
    computer.run(&["resume"]).is(0, "Jane-Doe.pdf  1 KB\n", "");
    let resume = [PDF, b"Roe"].concat();
    fs::write(computer.path("Jane Roe.pdf"), &resume).unwrap();
    computer
        .run(&["resume", "Jane Roe.pdf"])
        .is(0, "", "Your resume is in your account: Jane Roe.pdf.\n");
    assert_eq!(computer.site.state().pdf, resume);
    assert_eq!(
        computer.run(&["resume", "Jane Roe.pdf", "--json"]).json()["resume"]["fileName"],
        "Jane Roe.pdf"
    );
    assert_eq!(computer.run(&["resume", "--json"]).json()["bytes"], resume.len());
    fs::write(computer.path("Jane.docx"), "PK").unwrap();
    computer.run(&["resume", "Jane.docx"]).says(1, "PDF");
    assert_eq!(computer.site.called("PUT", "/resume").len(), 2);
}

#[test]
fn profile_shows_each_line_with_the_name_set_takes() {
    let computer = Computer::new();
    let shown = computer.run(&["profile"]).out;
    for (name, value) in [
        ("firstName", "Jane"),
        ("postalCode", "60601"),
        ("titles", "Backend Engineer"),
        ("places", "Berlin"),
        ("resume", "Jane-Doe.pdf"),
        ("mail", ADDRESS),
    ] {
        let is_there = |line: &str| line.split_whitespace().next() == Some(name) && line.ends_with(value);
        assert!(shown.lines().any(is_there), "{name}: {shown}");
    }
    let given = [
        "city=Boston",
        "titles=Data Engineer, Analyst",
        "places=Austin, TX; Berlin",
        "remote=no",
    ];
    let words: Vec<&str> = given.iter().flat_map(|given| ["--set", given]).collect();
    let ended = computer.run(&[&["profile"], &words[..]].concat());
    assert!(
        ended.exit == 0 && ended.out.contains("Data Engineer, Analyst"),
        "{ended:?}"
    );
    let patch = json!({
        "details": { "city": "Boston" },
        "search": { "titles": ["Data Engineer", "Analyst"], "places": ["Austin, TX", "Berlin"], "remote": false },
    });
    assert_eq!(computer.site.called("PATCH", "/profile"), [patch]);
    let profile = computer.site.state().profile();
    assert_eq!(computer.run(&["profile", "--json"]).json(), profile);
}

#[test]
fn profile_refuses_a_name_or_a_value_it_does_not_know_and_changes_nothing() {
    let computer = Computer::new();
    assert_eq!(computer.run(&["profile", "--set", "town=Boston"]).exit, 2);
    assert_eq!(computer.run(&["profile", "--set", "Boston"]).exit, 2);
    let soon = computer.run(&["profile", "--set", "postedWithinDays=soon"]);
    soon.says(1, "postedWithinDays: Type a whole number of days, from 1 to 30.");
    assert!(computer.site.called("PATCH", "/profile").is_empty());
    let no_code = "This is not a postal code of that country.";
    computer
        .run(&["profile", "--set", "postalCode=60x"])
        .says(1, &format!("postalCode: {no_code}"));
    let error = computer.run(&["profile", "--set", "postalCode=60x", "--json"]).error();
    assert_eq!(error["fields"], json!({ "details.postalCode": no_code }));
}

#[test]
fn jobs_searches_as_told_and_prints_one_job_on_a_line() {
    let computer = Computer::new();
    computer.site.add("lst_1", "sent");
    let ended = computer.run(&[
        "jobs",
        "Backend Engineer",
        "SRE",
        "--where",
        "Berlin",
        "--where",
        "Munich, Germany",
        "--remote",
        "--days",
        "7",
        "--exclude",
        "Senior",
        "--limit",
        "2",
    ]);
    let query = computer.site.state().calls[0].query.clone();
    let mut asked: Vec<(String, String)> = url::form_urlencoded::parse(query.as_bytes()).into_owned().collect();
    asked.sort();
    let expected = [
        ("exclude", "Senior"),
        ("limit", "2"),
        ("place", "Berlin"),
        ("place", "Munich, Germany"),
        ("postedWithinDays", "7"),
        ("remote", "true"),
        ("title", "Backend Engineer"),
        ("title", "SRE"),
    ];
    assert_eq!(asked, expected.map(|(name, value)| (name.to_owned(), value.to_owned())));
    let lines = "lst_0\tBackend Engineer\tNorthwind Robotics\tBerlin, Germany\tDec 20\t\t\n\
                 lst_1\tPlatform Engineer\tHarbor Analytics\tBerlin, Germany\tDec 20\tsent\t\n";
    ended.is(0, lines, "More: the same command with --cursor 2\n");
    let page = computer.run(&["jobs", "--cursor", "2", "--json"]).json();
    assert_eq!(page["jobs"][0]["listingId"], "lst_2");
}

#[test]
fn jobs_says_when_nothing_is_found_and_which_place_is_unknown() {
    let computer = Computer::new();
    computer.site.state().jobs.clear();
    computer.site.state().unknown_places = json!(["Atlantis"]);
    let ended = computer.run(&["jobs", "--where", "Atlantis"]);
    ended.says(0, "does not know Atlantis");
    ended.says(0, "No jobs found for this.");
    assert_eq!(ended.out, "");
}

#[test]
fn job_prints_the_posting_whole() {
    let computer = Computer::new();
    let shown = computer.run(&["job", "lst_0"]).out;
    assert!(
        shown.starts_with("Backend Engineer\nNorthwind Robotics · Berlin, Germany · hybrid"),
        "{shown}"
    );
    assert!(
        shown.contains("https://jobs.example.com/0") && shown.contains("- Postgres"),
        "{shown}"
    );
    let job = computer.run(&["job", "lst_0", "--json"]).json();
    assert!(
        job["description"]
            .as_str()
            .unwrap()
            .starts_with("Northwind Robotics looks for")
    );
}

#[test]
fn how_well_a_job_fits_is_what_the_ai_says_or_else_what_the_rules_say() {
    let computer = Computer::new();
    let fit = json!({ "value": 4, "reason": "Close to your work.", "has": ["Python", "Go"], "lacks": ["Kafka"] });
    {
        let mut site = computer.site.state();
        site.jobs[0]["fit"] = fit.clone();
        site.jobs[1]["fit"] = fit;
        site.jobs[1]["score"] = json!({ "value": 2, "reason": "They want a manager." });
    }
    let shown = computer.run(&["jobs"]).out;
    let fits: Vec<_> = shown
        .lines()
        .take(3)
        .filter_map(|line| line.split('\t').next_back())
        .collect();
    assert_eq!(fits, ["4/5", "2/5", ""]);
    let by_rules = "\nFits 4 of 5, by plain rules: Close to your work.\nIn your resume: Python, Go\n\
                    Not in your resume: Kafka\n";
    let by_ai = "\nFits 2 of 5, says your AI: They want a manager.\n";
    for (id, words) in [("lst_0", by_rules), ("lst_1", by_ai)] {
        let shown = computer.run(&["job", id]).out;
        assert!(shown.contains(words), "{shown}");
    }
    assert!(!computer.run(&["job", "lst_2"]).out.contains("Fits"));
    assert_eq!(computer.run(&["job", "lst_0", "--json"]).json()["fit"]["value"], 4);
}

#[test]
fn applications_lists_them_and_shows_one() {
    let computer = Computer::new();
    computer.run(&["applications"]).says(0, "No applications yet.");
    computer.site.add("lst_0", "sent");
    computer.site.add("lst_1", "needs_review");
    let ended = computer.run(&["applications"]);
    ended.says(0, "1 wait");
    ended.says(0, "aihawk review ID");
    let lines: Vec<_> = ended
        .out
        .lines()
        .map(|line| line.split('\t').take(3).collect::<Vec<_>>())
        .collect();
    assert_eq!(
        lines,
        [
            ["app_2", "ready to review", "Harbor Analytics"],
            ["app_1", "sent", "Northwind Robotics"]
        ]
    );
    let sent = computer.run(&["applications", "--status", "sent", "--json"]).json();
    assert_eq!(sent["applications"].as_array().unwrap().len(), 1);
    assert_eq!(sent["applications"][0]["applicationId"], "app_1");
    assert!(
        computer
            .run(&["applications", "app_1"])
            .out
            .contains("Full name\nJane Doe")
    );
    let one = computer.run(&["applications", "app_1", "--json"]).json();
    assert_eq!(one["answers"], json!([{ "label": "Full name", "value": "Jane Doe" }]));
    computer
        .run(&["applications", "app_9"])
        .is(1, "", "There is no such application.\n");
}

#[test]
fn what_a_company_writes_cannot_move_the_cursor_of_the_terminal() {
    let computer = Computer::new();
    computer.site.state().jobs[0]["title"] = json!("Engineer\x1b[2J\r");
    computer.site.state().jobs[0]["company"] = json!("Acme\u{202e}");
    let shown = computer.run(&["jobs"]).out;
    assert!(shown.starts_with("lst_0\tEngineer[2J\tAcme\t"), "{shown}");
}

// Applying.

#[test]
fn apply_prepares_each_form_for_the_person_to_read() {
    let computer = Computer::new();
    let elsewhere = "https://jobs.example.com/elsewhere/7";
    let ended = computer.run(&["apply", "lst_0", "lst_1", "lst_0", elsewhere]);
    ended.says(0, "aihawk review APPLICATION_ID");
    ended.says(0, "22 applications left");
    assert_eq!(
        ended.out.lines().next(),
        Some("app_1  Northwind Robotics: Backend Engineer  on its way")
    );
    let asked = computer.site.called("POST", "/applications");
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0]["review"], true);
    let jobs = json!([{ "listingId": "lst_0" }, { "listingId": "lst_1" }, { "jobUrl": elsewhere }]);
    assert_eq!(asked[0]["jobs"], jobs);
    assert_eq!(requests(&computer), 0);
    let applied = computer.read("applied.csv").unwrap();
    assert!(
        applied.contains("Northwind Robotics") && applied.contains("Harbor Analytics"),
        "{applied}"
    );
}

#[test]
fn apply_with_json_says_what_came_of_each() {
    let computer = Computer::new();
    computer
        .site
        .state()
        .refused
        .insert("lst_1".into(), "job_closed".into());
    let given = computer.run(&["apply", "lst_0", "lst_1", "lst_gone", "--json"]).json();
    assert_eq!(given["applicationsLeft"]["total"], 24);
    let results = given["results"].as_array().unwrap();
    let came = |id: &str| results.iter().find(|result| result["listingId"] == id).unwrap();
    assert_eq!(came("lst_0")["application"]["status"], "sending");
    assert!(came("lst_1")["code"] == "job_closed" && came("lst_gone")["code"] == "job_not_found");
    assert_eq!(computer.run(&["apply", "lst_gone"]).exit, 1);
}

#[test]
fn without_a_terminal_applying_without_review_needs_yes_and_nothing_else_does() {
    let computer = Computer::new();
    let refused = computer.run(&["apply", "lst_0", "--no-review"]);
    refused.says(2, "Add --yes if that is what the person wants.");
    assert!(computer.site.state().calls.is_empty());
    let sent = computer.run(&["apply", "lst_0", "--no-review", "--yes"]);
    assert!(sent.exit == 0 && !sent.err.contains("aihawk review"), "{sent:?}");
    assert_eq!(computer.site.called("POST", "/applications")[0]["review"], false);
}

#[test]
fn a_form_that_cannot_be_reviewed_is_not_sent_and_the_line_says_how() {
    let computer = Computer::new();
    computer
        .site
        .state()
        .refused
        .insert("lst_0".into(), "not_reviewable".into());
    computer
        .run(&["apply", "lst_0"])
        .says(1, "To send it without review: aihawk apply lst_0 --no-review");
    assert!(computer.site.state().applications.is_empty());
}

#[test]
fn with_no_applications_left_it_ends_with_4_and_says_what_to_run() {
    let computer = Computer::new();
    computer.site.state().left = 0;
    computer
        .run(&["apply", "lst_0"])
        .is(4, "", "You have no applications left. Run: aihawk buy\n");
    let error = computer.run(&["apply", "lst_0", "--json"]);
    assert_eq!(
        (error.exit, &error.error()["code"]),
        (4, &json!("no_applications_left"))
    );
}

#[test]
fn it_ends_with_4_too_when_only_the_jobs_say_that_none_are_left() {
    let computer = Computer::new();
    let none_left = ("lst_1".into(), "no_applications_left".into());
    computer.site.state().refused.extend([none_left]);
    assert_eq!(computer.run(&["apply", "lst_0", "lst_1"]).exit, 0);
    assert_eq!(computer.run(&["apply", "lst_1", "--json"]).exit, 4);
}

#[test]
fn an_incomplete_profile_says_what_is_missing() {
    let computer = Computer::new();
    computer.site.state().resume = Value::Null;
    let error = json!({ "code": "profile_incomplete", "message": "Add your resume first.", "missing": ["resume"] });
    assert_eq!(computer.run(&["apply", "lst_0", "--json"]).error(), error);
}

#[test]
fn the_same_command_after_a_lost_answer_asks_again_and_starts_nothing_twice() {
    let computer = Computer::new();
    let lost = [Instead::DoneAndLost, Instead::Lost, Instead::Lost, Instead::Lost];
    computer.site.instead("POST /applications", lost);
    computer
        .run(&["apply", "lst_0"])
        .says(1, "Run the same command again: no job is applied to twice.");
    assert_eq!(requests(&computer), 1);
    assert_eq!(computer.run(&["apply", "lst_0"]).exit, 0);
    let asked = computer.site.called("POST", "/applications");
    assert!(asked.len() > 1 && asked.iter().all(|one| one["requestId"] == asked[0]["requestId"]));
    assert_eq!(computer.site.state().applications.len(), 1);
    assert_eq!(requests(&computer), 0);
}

#[test]
fn when_a_later_part_of_a_long_list_fails_every_job_still_has_its_result() {
    let ids: Vec<String> = (0..60).map(|number| format!("lst_{number}")).collect();
    let words: Vec<&str> = ["apply"]
        .into_iter()
        .chain(ids.iter().map(String::as_str))
        .chain(["--json"])
        .collect();
    let wait = refusal(429, "rate_limited", "Too many at once. Wait a minute.", Value::Null);
    let again = "Run the same command again: no job is applied to twice.";
    for (trouble, code, says) in [
        (Instead::Lost, "unreachable", again),
        (Instead::Says(wait), "rate_limited", "Wait a minute."),
    ] {
        let computer = Computer::new();
        computer.site.state().jobs = (0..60).map(job).collect();
        computer.site.state().left = 100;
        // The first part is answered.
        computer.site.state().after_the_first_part = vec![trouble; 4];
        let ended = computer.run(&words);
        let given = ended.json();
        assert!(!ended.err.contains(says), "{}", ended.err);
        assert_eq!(given["applicationsLeft"]["total"], 75);
        let results = given["results"].as_array().unwrap();
        assert!(results.iter().zip(&ids).all(|(result, id)| result["listingId"] == **id) && results.len() == 60);
        assert!(results[..25].iter().all(|result| result["ok"] == true));
        for result in &results[25..] {
            let names: Vec<_> = result.as_object().unwrap().keys().collect();
            assert_eq!(names, ["listingId", "jobUrl", "ok", "code", "message"]);
            assert!(result["ok"] == false && result["code"] == code, "{result}");
            assert!(result["message"].as_str().unwrap().contains(says), "{result}");
        }
    }
}

#[test]
fn what_was_started_is_said_also_when_the_account_cannot_be_read_after_it() {
    let computer = Computer::new();
    computer.site.instead("GET /account", vec![Instead::Lost; 20]);
    let ended = computer.run(&["apply", "lst_0"]);
    ended.says(0, "24 applications left");
    assert!(ended.out.starts_with("app_1  "), "{ended:?}");
    // Nothing was asked for, so nothing said how many are left.
    let gone = computer.run(&["apply", "lst_gone", "--json"]);
    let result = json!({
        "listingId": "lst_gone", "jobUrl": null, "ok": false, "code": "job_not_found",
        "message": "This job is no longer listed.",
    });
    let nothing: Value = serde_json::from_str(&gone.out).unwrap();
    assert_eq!(
        (gone.exit, nothing),
        (1, json!({ "results": [result], "applicationsLeft": null }))
    );
}

#[test]
fn a_job_an_earlier_version_sent_is_not_applied_to_again() {
    let computer = Computer::new();
    fs::create_dir_all(computer.file("data")).unwrap();
    let store = rusqlite::Connection::open(computer.file("data/jobs.db")).unwrap();
    store.execute_batch(include_str!("../stores/v6.sql")).unwrap();
    drop(store);
    let address = "https://acme.wd5.myworkdayjobs.com/Careers/job/Munich/Backend-Engineer_R-7?source=board";
    computer.site.state().jobs[0]["url"] = json!(address);
    let ended = computer.run(&["apply", "lst_0", address]);
    assert_eq!(
        ended
            .err
            .matches("An earlier version of AIHawk sent this one from this computer.")
            .count(),
        2
    );
    assert!(
        ended.exit == 1 && computer.site.called("POST", "/applications").is_empty(),
        "{ended:?}"
    );
    assert!(
        computer
            .run(&["jobs", "--limit", "1"])
            .out
            .ends_with("\tsent and confirmed\t\n")
    );
    let given = computer.run(&["apply", "lst_0", "lst_1", "--json"]).json();
    let results = &given["results"];
    assert!(
        results[0]["code"] == "already_applied" && results[1]["ok"] == true,
        "{given}"
    );
}

// The review.

#[test]
fn review_prints_the_form_with_the_ids_and_sends_nothing() {
    let computer = Computer::new();
    computer.site.add("lst_0", "needs_review");
    let shown = computer.run(&["review", "app_1"]).out;
    for words in [
        "Backend Engineer · Northwind Robotics",
        &format!("Goes with it: Jane Doe · {ADDRESS}"),
        "* When can you start?  start\n    needs an answer\n    One of: Right away, In one month, Later",
        "Your AI suggests: 85000",
        "Privacy notice  https://jobs.example.com/privacy",
        "Form rev_app_1_1, waits until Dec 30",
        "Nothing is submitted until you approve.",
    ] {
        assert!(shown.contains(words), "{words}: {shown}");
    }
    let review = computer.run(&["review", "app_1", "--json"]).json();
    assert_eq!(review["reviewId"], "rev_app_1_1");
    assert!(computer.site.state().calls.iter().all(|call| call.method == "GET"));
}

#[test]
fn send_needs_the_form_that_was_read_when_nobody_is_at_the_terminal() {
    let computer = Computer::new();
    computer.site.add("lst_0", "needs_review");
    assert_eq!(computer.run(&["review", "app_1", "--set", "start=Later"]).exit, 0);
    for words in [&["--send"][..], &["--reject"], &["--send", "--json"]] {
        computer
            .run(&[&["review", "app_1"], words].concat())
            .says(2, "Add --form REVIEW_ID");
    }
    let both = ["review", "app_1", "--send", "--reject", "--form", "rev_app_1_1"];
    assert_eq!(computer.run(&both).exit, 2);
    assert!(computer.site.called("POST", APPROVE).is_empty());
    assert_eq!(computer.site.state().status("app_1"), "needs_review");
    let sent = computer.run(&["review", "app_1", "--send", "--form", "rev_app_1_1"]);
    sent.is(0, "", "On its way to Northwind Robotics.\n");
    let form = json!({ "reviewId": "rev_app_1_1", "edits": [{ "fieldId": "start", "value": "later" }] });
    assert_eq!(computer.site.called("POST", APPROVE), [form]);
}

#[test]
fn a_form_that_changed_since_it_was_read_is_not_sent() {
    let computer = Computer::new();
    computer.site.add("lst_0", "needs_review");
    computer.run(&["review", "app_1", "--set", "start=Later"]);
    computer.site.state().change_form("app_1");
    let error = computer
        .run(&["review", "app_1", "--send", "--form", "rev_app_1_1", "--json"])
        .error();
    let words = "The company's form is another one now. Read it again: nothing was sent.";
    assert_eq!(
        error,
        json!({ "code": "form_changed", "message": words, "reviewId": "rev_app_1_1b" })
    );
    assert!(computer.site.called("POST", APPROVE).is_empty());
}

#[test]
fn a_form_with_a_field_unanswered_is_not_sent_and_names_it() {
    let computer = Computer::new();
    computer.site.add("lst_0", "needs_review");
    let send = ["review", "app_1", "--send", "--form", "rev_app_1_1"];
    computer
        .run(&send)
        .is(1, "", "Nothing was sent. These need an answer: When can you start?\n");
    assert!(computer.site.called("POST", APPROVE).is_empty());
    let problems = json!({ "problems": [{ "fieldId": "name", "message": "Too short." }] });
    let refused = refusal(422, "fix_answers", "Some answers need another look.", problems);
    computer
        .site
        .instead(&format!("POST {APPROVE}"), [Instead::Says(refused)]);
    let ended = computer.run(&[&send[..], &["--set", "start=Later"]].concat());
    ended.is(1, "", "Full name: Too short.\nSome answers need another look.\n");
}

#[test]
fn an_approval_that_nobody_answered_is_looked_at_and_never_sent_twice() {
    let computer = Computer::new();
    computer.site.add("lst_0", "needs_review");
    computer
        .site
        .instead(&format!("POST {APPROVE}"), [Instead::DoneAndLost]);
    let send = [
        "review",
        "app_1",
        "--set",
        "start=Later",
        "--send",
        "--form",
        "rev_app_1_1",
    ];
    computer.run(&send).is(0, "", "On its way to Northwind Robotics.\n");
    assert_eq!(computer.site.called("POST", APPROVE).len(), 1);
}

#[test]
fn an_approval_that_never_arrived_is_not_made_again_by_itself() {
    let computer = Computer::new();
    computer.site.add("lst_0", "needs_review");
    computer.site.instead(&format!("POST {APPROVE}"), [Instead::Lost]);
    let set = ["review", "app_1", "--set", "start=Later"];
    let ended = computer.run(&[&set[..], &["--send", "--form", "rev_app_1_1", "--json"]].concat());
    let message = "AIHawk got no answer, so it is not known yet whether this one went. It is not sent again by itself: look \
                   at it again in a minute.";
    assert_eq!(ended.error(), json!({ "code": "unknown_outcome", "message": message }));
    assert_eq!(computer.site.called("POST", APPROVE).len(), 1);
    // It was looked at three times before that was said.
    assert_eq!(computer.site.called("GET", "/applications/app_1").len(), 3);
}

#[test]
fn reject_drops_it_and_sends_nothing() {
    let computer = Computer::new();
    computer.site.add("lst_0", "needs_review");
    let given = computer
        .run(&["review", "app_1", "--reject", "--form", "rev_app_1_1", "--json"])
        .json();
    assert!(
        given["status"] == "failed" && given["failure"]["reason"] == "rejected",
        "{given}"
    );
    assert!(computer.site.called("POST", APPROVE).is_empty());
}

#[test]
fn set_takes_each_kind_of_field_by_its_id_or_its_label() {
    let computer = Computer::new();
    computer.site.add("lst_0", "needs_review");
    let given = [
        "start=In one month",
        "Full name=Jane = Roe",
        "tools=Go",
        "tools=rust",
        "relocate=yes",
        "salary=85000",
        "letter=",
    ];
    let words: Vec<&str> = given.iter().flat_map(|given| ["--set", given]).collect();
    let ended = computer.run(&[&["review", "app_1"], &words[..]].concat());
    assert!(
        ended.exit == 0 && ended.out.contains("    left out  (changed)"),
        "{ended:?}"
    );
    let mut state = computer.site.state();
    let edits = state.form("app_1")["edits"].as_array().unwrap().clone();
    let edit = |id: &str| &edits.iter().find(|edit| edit["fieldId"] == id).unwrap()["value"];
    assert_eq!(edits.len(), 6);
    assert!(
        *edit("start") == "in_one_month" && *edit("name") == "Jane = Roe" && *edit("tools") == json!(["go", "rust"])
    );
    assert!(*edit("relocate") == true && *edit("salary") == "85000" && edit("letter").is_null());
}

#[test]
fn set_refuses_what_does_not_fit_and_saves_nothing() {
    let computer = Computer::new();
    computer.site.add("lst_0", "needs_review");
    let another = field("other", "Full name", "text", Value::Null);
    computer.site.state().form("app_1")["fields"]
        .as_array_mut()
        .unwrap()
        .push(another);
    for (given, words) in [
        (
            "start=Yesterday",
            "'Yesterday' is not one of the choices. They are: Right away, In one month, Later",
        ),
        ("email=a@example.com", "Email cannot be changed here."),
        ("town=Boston", "No field is called 'town'."),
        (
            "Full name=Jane",
            "Several fields are called 'Full name'. Use the field's id.",
        ),
    ] {
        computer.run(&["review", "app_1", "--set", given]).says(1, words);
    }
    assert!(
        computer
            .site
            .called("PUT", "/applications/app_1/review/draft")
            .is_empty()
    );
}

#[test]
fn one_that_does_not_wait_says_so() {
    let computer = Computer::new();
    computer.site.add("lst_0", "sent");
    computer
        .run(&["review", "app_1"])
        .is(1, "", "This application is not waiting for you.\n");
    assert_eq!(computer.run(&["answer", "app_1"]).exit, 1);
}

#[test]
fn answer_shows_the_questions_and_sends_the_answers_only_when_all_are_there() {
    let computer = Computer::new();
    computer.site.add("lst_0", "needs_answers");
    let shown = computer.run(&["answer", "app_1"]);
    assert!(
        shown.exit == 0 && shown.out.contains("Do you hold a driving licence?  q1"),
        "{shown:?}"
    );
    let questions = computer.run(&["answer", "app_1", "--json"]).json();
    assert_eq!(questions["questions"][1]["questionId"], "q2");
    computer
        .run(&["answer", "app_1", "--set", "q1=yes"])
        .says(1, "These need an answer too: Notice period");
    let answers = "/applications/app_1/answers";
    assert!(computer.site.called("POST", answers).is_empty());
    let all = [
        "answer",
        "app_1",
        "--set",
        "q1=yes",
        "--set",
        "Notice period=Two months",
        "--json",
    ];
    assert_eq!(computer.run(&all).json()["status"], "sending");
    let given = json!([{ "questionId": "q1", "value": "yes" }, { "questionId": "q2", "value": "Two months" }]);
    assert_eq!(computer.site.called("POST", answers), [json!({ "answers": given })]);
}

// The mail and the packs.

#[test]
fn mail_prints_the_address_companies_write_to_which_the_first_application_makes() {
    let computer = Computer::new();
    computer.site.state().address = Value::Null;
    let words = "No mail yet. The address companies write to is made with your first application.\n";
    computer.run(&["mail"]).is(0, "", words);
    assert_eq!(computer.run(&["mail", "--json"]).json(), json!({ "address": null }));
    assert!(
        computer
            .run(&["profile"])
            .out
            .contains("made with your first application")
    );
    computer.run(&["apply", "lst_0"]);
    computer.run(&["mail"]).is(0, &format!("{ADDRESS}\n"), "");
    assert_eq!(computer.run(&["mail", "--json"]).json(), json!({ "address": ADDRESS }));
}

#[test]
fn inbox_lists_the_messages_and_prints_one() {
    let computer = Computer::new();
    computer.run(&["inbox"]).says(0, "No mail yet.");
    let code = message(2, json!({ "fromName": null, "subject": "Your code is 1234" }));
    computer.site.state().messages = vec![message(1, Value::Null), code];
    let shown = computer.run(&["inbox"]).out;
    let lines: Vec<Vec<&str>> = shown.lines().map(|line| line.split('\t').collect()).collect();
    assert!(lines[0][0] == "msg_1" && lines[0][2] == "Northwind Robotics", "{shown}");
    assert_eq!(lines[1][2..], ["jobs@northwind.example.com", "Your code is 1234"]);
    let one = computer.run(&["inbox", "msg_1"]).out;
    assert!(
        one.ends_with("Thank you for applying.\n\nWe read every application.\n"),
        "{one}"
    );
    assert!(computer.run(&["inbox", "msg_1", "--json"]).json()["text"].is_string());
    assert_eq!(
        computer.run(&["inbox", "--json"]).json()["messages"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
}

#[test]
fn buy_prints_the_payment_page_and_waits_for_it_only_when_told() {
    let computer = Computer::new();
    let packs = computer.run(&["buy"]).out;
    assert_eq!(packs.lines().nth(1), Some("250 applications for $15"));
    assert!(computer.site.state().purchases.is_empty());
    let ended = computer.run(&["buy", "250"]);
    ended.is(
        0,
        "https://pay.example.com/pur_1\n",
        "250 applications for $15. Pay here:\n",
    );
    let started = computer.run(&["buy", "100", "--json"]).json();
    assert_eq!(started["checkoutUrl"], "https://pay.example.com/pur_2");
    // The connection is lost for a moment, and the wait goes on.
    computer.site.instead("GET /purchases/pur_3", DOWN);
    let waited = computer.run(&["buy", "250", "--wait"]);
    waited.says(0, "Paid. 275 applications left.\n");
    assert_eq!(
        computer.run(&["buy", "100", "--wait", "--json"]).json()["status"],
        "paid"
    );
    assert!(computer.opened().is_empty());
}

#[test]
fn while_packs_are_not_on_sale_buying_says_so_and_opens_nothing() {
    let computer = Computer::new();
    computer.site.state().on_sale = false;
    for words in [&["buy"][..], &["buy", "250"], &["buy", "250", "--wait"]] {
        computer.run(words).is(1, "", "Packs are not on sale yet.\n");
    }
    let (all, one) = (
        computer.run(&["buy", "--json"]),
        computer.run(&["buy", "250", "--json"]),
    );
    assert_eq!(all.error(), one.error());
}

#[test]
fn a_dry_run_reads_everything_and_changes_nothing() {
    let computer = Computer::new();
    computer.site.add("lst_1", "needs_review");
    computer.site.add("lst_2", "needs_answers");
    let run = |words: &[&str]| computer.run_with(words, &[("AIHAWK_DRY_RUN", "1")]);
    assert!(run(&["jobs"]).exit == 0 && run(&["review", "app_1"]).exit == 0);
    for words in [
        &["apply", "lst_0"][..],
        &["apply", "lst_0", "--no-review", "--yes"],
        &[
            "review",
            "app_1",
            "--set",
            "start=Later",
            "--send",
            "--form",
            "rev_app_1_1",
        ],
        &["review", "app_1", "--reject", "--form", "rev_app_1_1"],
        &["answer", "app_2", "--set", "q1=yes", "--set", "q2=Now"],
        &["buy", "100"],
    ] {
        run(words).says(0, "This is a dry run: nothing was sent.");
    }
    assert!(
        computer
            .site
            .state()
            .calls
            .iter()
            .all(|call| !["POST", "DELETE"].contains(&call.method.as_str()))
    );
    assert_eq!(requests(&computer), 0);
}

// The ways in for a coding agent, and the website.

#[cfg(unix)]
#[test]
fn connect_shows_the_command_and_runs_it_and_no_key_is_in_it() {
    let computer = Computer::new();
    let ran = computer.path("ran");
    let run = |words: &[&str]| computer.run_with(words, &[("AIHAWK_API", "https://aihawk.app/api/v1")]);
    let line = "claude mcp add --transport http --scope user aihawk https://aihawk.app/mcp";
    assert!(include_str!("../../../../docs/connect.md").contains(line));
    let nobody = run(&["connect", "claude"]);
    assert_eq!(nobody.out, format!("{line}\n"));
    computer.install("claude", &format!("echo claude \"$@\" >> '{}'", ran.display()));
    assert_eq!(run(&["connect", "claude"]).out, format!("{line}\n"));
    assert_eq!(fs::read_to_string(&ran).unwrap(), format!("{line}\n"));
    let every = run(&["connect"]).out;
    assert!(
        every.contains(line) && every.contains("codex mcp add aihawk --url https://aihawk.app/mcp"),
        "{every}"
    );
    let link = every.lines().find(|line| line.starts_with("cursor://")).unwrap();
    let link = url::Url::parse(link).unwrap();
    let (_, config) = link.query_pairs().find(|(name, _)| name == "config").unwrap();
    let config = base64::Engine::decode(&base64::prelude::BASE64_STANDARD, config.as_bytes()).unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(&config).unwrap(),
        json!({ "url": "https://aihawk.app/mcp" })
    );
    assert!(!every.contains("Bearer"));
    assert_eq!(
        fs::read_to_string(&ran).unwrap().lines().count(),
        1,
        "shown and not run"
    );
    computer.install("claude", "exit 1");
    assert_eq!(run(&["connect", "claude"]).exit, 1);
    fs::write(computer.bin().join("claude"), "#!/nowhere\n").unwrap();
    let words = "AIHawk could not start Claude Code. Run the command above yourself.\n";
    let nothing_ran = run(&["connect", "claude"]);
    nothing_ran.says(1, words);
    assert_eq!(nothing_ran.out, format!("{line}\n"));
}

#[test]
fn web_prints_the_address() {
    let computer = Computer::of_nobody();
    computer.run(&["web"]).is(0, &format!("{}\n", computer.site.page()), "");
    assert!(computer.opened().is_empty());
}

#[cfg(unix)]
#[test]
fn whoever_reads_the_output_may_leave_before_its_end() {
    use std::process::Stdio;
    let computer = Computer::new();
    computer.site.state().jobs = (0..2000).map(job).collect();
    let mut program = computer.program(&["jobs", "--limit", "100"]);
    let mut program = program
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    drop(program.stdout.take());
    let ended = program.wait_with_output().unwrap();
    assert_eq!(
        (ended.status.code(), String::from_utf8(ended.stderr).unwrap().as_str()),
        (Some(1), "")
    );
}
