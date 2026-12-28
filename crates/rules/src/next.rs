//! Where someone goes after signing in.

use crate::links::encoded;
use crate::search::Wanted;
use url::{Url, quirks};

/// Where people go who were on their way to nothing else.
pub const HOME: &str = "/jobs";
const LONGEST: usize = 4000;

/// The path of this site that an address asks for. None for any other site, whatever the link says.
pub fn safe_next(next: &str) -> Option<String> {
    if !next.starts_with('/') || next.encode_utf16().count() > LONGEST {
        return None;
    }
    // The parser decides, because it reads as the browser will: "/\evil.example" is "//evil.example" to both.
    let here = Url::parse("https://here.invalid").expect("this is an address");
    let url = here.join(next).ok()?;
    let path = quirks::pathname(&url);
    let is_ours = url.origin() == here.origin() && !path.starts_with("//") && !path.starts_with("/sign-in");
    // As a page reads its own address: a "?" or "#" with nothing after it is not there.
    is_ours.then(|| [path, quirks::search(&url), quirks::hash(&url)].concat())
}

/// The jobs without a search and without a job, which is where everyone begins. A link can have more on it that says neither,
/// such as "?utm_source=mail".
fn is_home(next: &str) -> bool {
    let query = next.split_once('?').map(|(_, query)| query).unwrap_or_default();
    path_of(next) == HOME && Wanted::read(query).is_none() && !query.split('&').any(|part| part.starts_with("job="))
}

pub fn sign_in_path(next: Option<&str>) -> String {
    match next.and_then(safe_next).filter(|next| !is_home(next)) {
        Some(next) => format!("/sign-in?next={}", encoded(&next)),
        None => "/sign-in".into(),
    }
}

/// In the address of a job: whoever comes there has pressed "Prepare application", and is asked about it at once.
pub const PREPARE: &str = "prepare=1";

fn path_of(address: &str) -> &str {
    address.split(['?', '#']).next().unwrap_or_default()
}

/// Whether someone is on their way to an application. The question of it needs what every application needs.
pub fn asks_to_prepare(next: &str) -> bool {
    let query = next.split_once('?').map(|(_, query)| query).unwrap_or_default();
    path_of(next) == HOME && query.split('&').any(|part| part == PREPARE)
}

/// Setting up, and then on to where they were going.
pub fn setup_path(next: &str) -> String {
    if next == HOME {
        "/start".into()
    } else {
        format!("/start?next={}", encoded(next))
    }
}

/// Who is new sets things up on the way to the jobs, and so does whoever goes to an application while something for it is
/// `missing`. Any other page they were on their way to comes first: connecting an app, for one, goes on there.
pub fn after_sign_in(next: &str, created: bool, missing: bool) -> String {
    let is_first = (created && path_of(next) == HOME) || asks_to_prepare(next);
    if is_first && (missing || next == HOME) {
        setup_path(next)
    } else {
        next.into()
    }
}

/// What someone is told who has to sign in first, on the way from an app or a program that waits for them.
pub fn why_sign_in(next: &str) -> Option<&'static str> {
    let is_link = next
        .strip_prefix("/link")
        .is_some_and(|rest| !rest.starts_with(|one: char| one.is_ascii_alphanumeric() || one == '_'));
    if next.starts_with("/oauth/authorize?") {
        Some("An app wants to use AIHawk for you. Sign in, then you decide.")
    } else {
        is_link.then_some("Sign in, then you link your computer.")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_of_this_site_is_kept_with_its_query_and_its_place_on_the_page() {
        for path in [
            "/applications",
            "/jobs?title=Baker&place=Lyon",
            "/oauth/authorize?client_id=a%2Fb#x",
            "/",
        ] {
            assert_eq!(safe_next(path).as_deref(), Some(path));
        }
        assert_eq!(safe_next("/jobs?#").as_deref(), Some("/jobs"));
    }

    #[test]
    fn no_address_leads_to_another_site_after_signing_in() {
        let long = format!("/{}", "a".repeat(4000));
        let others = [
            "https://evil.example",
            "//evil.example",
            "/\\evil.example",
            "/\\/evil.example",
            "/\t/evil.example",
            "/\n/evil.example",
            "/.//evil.example",
            "/x/..//evil.example",
            "javascript:alert(1)",
            "evil.example",
            " //evil.example",
            "",
            &long,
        ];
        for other in others {
            assert_eq!(safe_next(other), None, "{other}");
        }
        assert!(safe_next(&long[..4000]).is_some());
        assert!(safe_next(&format!("/jobs?title={}", "日本".repeat(1900))).is_some());
    }

    #[test]
    fn signing_in_never_leads_back_to_signing_in() {
        assert_eq!(safe_next("/sign-in?next=/sign-in"), None);
    }

    #[test]
    fn the_way_to_sign_in_remembers_where_the_person_was_unless_they_get_there_anyway() {
        let path = sign_in_path(Some("/applications/app_1/review?x=1&y=2"));
        assert_eq!(path, "/sign-in?next=%2Fapplications%2Fapp_1%2Freview%3Fx%3D1%26y%3D2");
        for next in [
            Some("/jobs"),
            Some("/jobs?utm_source=mail&ref=list"),
            None,
            Some("//evil.example"),
        ] {
            assert_eq!(sign_in_path(next), "/sign-in");
        }
        for next in [
            "/jobs?title=Baker&utm_source=mail",
            "/jobs?job=lst_1",
            "/about?utm_source=mail",
        ] {
            assert_eq!(sign_in_path(Some(next)), format!("/sign-in?next={}", encoded(next)));
        }
    }

    #[test]
    fn someone_new_sets_things_up_first_unless_they_came_to_connect_an_app() {
        assert_eq!(after_sign_in("/jobs", true, true), "/start");
        let search = "/jobs?title=R%26D&job=lst_1";
        assert_eq!(
            after_sign_in(search, true, true),
            "/start?next=%2Fjobs%3Ftitle%3DR%2526D%26job%3Dlst_1"
        );
        let app = "/oauth/authorize?client_id=x";
        assert_eq!(after_sign_in(app, true, true), app);
        for next in ["/jobs", search, app] {
            assert_eq!(after_sign_in(next, false, true), next, "they have been here before");
        }
    }

    #[test]
    fn whoever_goes_to_an_application_gives_what_is_missing_for_it_and_nothing_else() {
        let job = "/jobs?title=Baker&job=lst_1&prepare=1";
        for created in [true, false] {
            assert_eq!(after_sign_in(job, created, true), setup_path(job));
            assert_eq!(after_sign_in(job, created, false), job);
        }
        assert!(asks_to_prepare(job));
        for other in [
            "/jobs",
            "/jobs?job=lst_1",
            "/jobs?title=prepare%3D1",
            "/inbox?prepare=1",
            "/jobs?prepare=12",
        ] {
            assert!(!asks_to_prepare(other), "{other}");
        }
    }

    #[test]
    fn someone_an_app_or_a_program_sent_here_reads_why_they_have_to_sign_in_first() {
        assert!(why_sign_in("/oauth/authorize?client_id=x").unwrap().contains("An app"));
        assert!(why_sign_in("/link?code=BCDF-GHJK").unwrap().contains("your computer"));
        assert!(
            ["/jobs", "/links", "/"]
                .into_iter()
                .all(|next| why_sign_in(next).is_none())
        );
    }
}
