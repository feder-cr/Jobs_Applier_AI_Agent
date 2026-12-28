//! Every page there is, with its address.
#![expect(
    unreachable_code,
    reason = "Dioxus writes what to do when `NotFound` does not take an address, and it takes all"
)]
use crate::address::{Query, Said};
use crate::frame::Frame;
use crate::pages::*;
use dioxus::prelude::*;

/// A page that is not in here is no page: what it says about itself, as who may open it, stands below.
#[derive(Routable, Clone, PartialEq, Debug)]
#[rustfmt::skip]
pub enum Route {
    #[layout(Whole)]
        #[route("/about")]
        About {},
        #[route("/terms")]
        Terms {},
        #[route("/privacy")]
        Privacy {},

        #[route("/sign-in?:next")]
        SignIn { next: Option<Said> },
        #[route("/oauth/authorize?:..query")]
        Consent { query: Query },
        #[route("/link?:..query")]
        LinkComputer { query: Query },

        #[layout(Frame)]
            #[route("/start?:step&:next")]
            Setup { step: Option<Said>, next: Option<Said> },
            // The site opens on this one: see `address::twice`.
            #[route("/jobs?:..query")]
            Jobs { query: Query },
            #[layout(Beside)]
                #[route("/applications")]
                Applications {},
                #[route("/applications/all?:status&:cursor")]
                AllApplications { status: Option<Said>, cursor: Option<Said> },
                #[route("/applications/:id")]
                Application { id: String },
                #[route("/applications/:id/review")]
                Review { id: String },
            #[end_layout]
            #[route("/inbox?:message&:cursor")]
            Inbox { message: Option<Said>, cursor: Option<Said> },
            #[route("/profile")]
            Profile {},
            #[route("/resume")]
            Resume {},
            #[route("/resume/for/:listing")]
            ResumeForJob { listing: String },
            #[route("/packs")]
            Packs {},
            #[route("/packs/done?:purchase&:status")]
            PackDone { purchase: Option<Said>, status: Option<Said> },
            #[route("/ai")]
            YourAi {},
            #[route("/connect")]
            Connect {},
            #[route("/account")]
            Account {},
            #[route("/you")]
            You {},
            #[route("/:..path")]
            NotFound { path: Vec<String> },
}

impl Route {
    /// Pages of words and links. They are whole without the program, so the browser is sent there without it, and to go
    /// there from the app is to load them.
    #[cfg(feature = "server")]
    pub fn is_still(&self) -> bool {
        matches!(self, Self::About {} | Self::Terms {} | Self::Privacy {})
    }

    /// Whether someone who is signed out sees this page too. From every other one they are sent to sign in.
    pub fn is_for_anyone(&self) -> bool {
        matches!(
            self,
            Self::About {}
                | Self::Jobs { .. }
                | Self::Terms {}
                | Self::Privacy {}
                | Self::SignIn { .. }
                | Self::PackDone { .. }
                | Self::Connect {}
                | Self::NotFound { .. }
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_address_of_today_has_its_page() {
        for address in [
            "/about",
            "/terms",
            "/privacy",
            "/sign-in",
            "/sign-in?next=/inbox",
            "/oauth/authorize?client_id=x&state=y",
            "/link?linked",
            "/link?code=BCDFGHJ",
            "/start",
            "/start?step=details",
            "/start?next=/jobs",
            "/start?step=details&next=/jobs",
            "/jobs",
            "/jobs?title=Nurse&place=Lyon",
            "/applications",
            "/applications/all?status=sent&cursor=x",
            "/applications/app_1",
            "/applications/app_1/review",
            "/inbox?message=msg_1",
            "/profile",
            "/resume",
            "/resume/for/job_1",
            "/packs",
            "/packs/done?purchase=pur_1&status=succeeded",
            "/ai",
            "/connect",
            "/account",
            "/you",
        ] {
            let route: Route = address.parse().expect("an address");
            assert!(!matches!(route, Route::NotFound { .. }), "{address}");
            let written = route.to_string();
            assert_eq!(written.parse::<Route>().ok(), Some(route), "{address} and {written}");
        }
        // The site itself is put right for the router before it sees it.
        for nowhere in ["/", "/nowhere", "/jobs/x/y", "/applications/a/b/c", "/Jobs"] {
            assert!(matches!(nowhere.parse(), Ok(Route::NotFound { .. })), "{nowhere}");
        }
    }

    #[test]
    fn a_page_with_something_of_a_person_on_it_is_not_for_anyone() {
        for address in [
            "/start",
            "/applications/app_1",
            "/oauth/authorize?x=1",
            "/link",
            "/account",
            "/you",
        ] {
            assert!(
                !address.parse::<Route>().expect("an address").is_for_anyone(),
                "{address}"
            );
        }
        for address in [
            "/jobs",
            "/jobs?title=Baker&job=lst_1",
            "/about",
            "/sign-in",
            "/connect",
            "/packs/done",
            "/nowhere",
        ] {
            assert!(
                address.parse::<Route>().expect("an address").is_for_anyone(),
                "{address}"
            );
        }
    }
}
