//! How often one person, or one visitor who has not signed in, may ask. Windows are fixed: the first request opens one,
//! and the count starts again when it ends.
use std::fmt::Display;
use std::net::Ipv6Addr;

use contract::{ApiError, Extra, Visitor};

use crate::db::Db;

const MINUTE: i32 = 60;
const HOUR: i32 = 60 * MINUTE;
const DAY: i32 = 24 * HOUR;

/// What is counted, each for itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Limit {
    /// Every request of a person, over all of their devices.
    Person,
    /// What was not kept from someone else's asking: the service has 60 searches and 240 jobs a minute, for everyone
    /// together. Of the searches, visitors have 25 and the lists that everyone begins with 15.
    Search,
    Job,
    /// What costs is how many jobs the service gives, so those are counted too. Nobody gets here by hand.
    JobsFoundToday,
    /// Jobs, however they are spread over calls. The service has 120 requests a minute for what everyone sends.
    JobsSent,
    JobsSentToday,
    /// Drawing a resume or reading one, which keeps the server busy.
    Resume,
    /// A file nobody has read yet can be made to take seconds.
    Upload,
    SignInStart,
    SignInStartNearby,
    SignInVerify,
    /// For one mailbox and one network, so that a stranger who asks for codes leaves some for its owner.
    Code,
    CodeToMailbox,
    CodeToAnyone,
    NewPerson,
    NewPersonNearby,
    NewPersonOfDomain,
    /// By everyone together: reading mail shares its limit with applying.
    InboxOpened,
    Checkout,
    /// While a page and a terminal wait for the same payment.
    PaymentRead,
    LinkStart,
    /// Five tries, each one looked up and then approved.
    LinkCode,
    /// Every request of one network without an account.
    Visitor,
    /// Again only what was not kept from someone else's asking.
    VisitorSearch,
    VisitorSearchToday,
    VisitorJobsFoundToday,
    VisitorJob,
    VisitorJobToday,
    VisitorResume,
    VisitorResumeToday,
    /// All visitors together, so that however many come, those with an account still find their jobs.
    VisitorsSearch,
    VisitorsJobsFoundToday,
    VisitorsJob,
    VisitorsJobToday,
    /// The list that everyone in a country begins with: for each country, one makes it at a time.
    OpeningList,
    /// The one that the schedule keeps ready, once there is one.
    OpeningListAgain,
    /// What such lists cost. It is their own, so that they can be made however much visitors search.
    OpeningSearch,
    OpeningJobsFoundToday,
    /// Jobs read to compare them with a resume, for one person or network. A page can do without, so these end long
    /// before nobody can open a job any more.
    JobCompared,
    JobComparedToday,
    /// By all visitors, and by everyone with an account.
    JobComparedByAll,
    JobComparedByAllToday,
    /// A resume from before jobs were compared with it is read again for that. One that cannot be is not tried all day.
    FactsRead,
    /// What the pages say happened, to be counted.
    Noted,
}

struct Rule {
    /// Both versions of the site count under this name.
    name: &'static str,
    most: i32,
    seconds: i32,
    code: &'static str,
    /// What there was too much of.
    words: &'static str,
    /// What to do besides waiting.
    or: &'static str,
}

impl Limit {
    const fn rule(self) -> Rule {
        const fn rule(name: &'static str, most: i32, seconds: i32, words: &'static str) -> Rule {
            Rule {
                name,
                most,
                seconds,
                code: "rate_limited",
                words,
                or: "",
            }
        }
        /// With an account it would have gone on.
        const fn visitor(rule: Rule) -> Rule {
            Rule {
                or: ", or sign in to go on now",
                ..rule
            }
        }
        const ANY: &str = "Too many requests.";
        const CODES: &str = "Too many codes were sent to this email.";
        const PEOPLE: &str = "Too many people signed up from here.";
        const SEARCHED: &str = "You searched a lot in a short time.";
        const OPENED: &str = "You opened many jobs in a short time.";
        const LOOKING: &str = "Many people are looking for jobs right now.";
        const LOOKED: &str = "Many people looked for jobs here today.";
        const FOUND: &str = "You looked through very many jobs today.";
        const fn coded(code: &'static str, rule: Rule) -> Rule {
            Rule { code, ..rule }
        }
        match self {
            Self::Person => rule("person", 300, MINUTE, ANY),
            Self::Search => rule("search", 30, MINUTE, SEARCHED),
            Self::Job => rule("job", 40, MINUTE, OPENED),
            Self::JobsFoundToday => rule("jobs_found_today", 5000, DAY, FOUND),
            Self::JobsSent => rule("jobs_sent", 50, MINUTE, "You applied to many jobs in a short time."),
            Self::JobsSentToday => rule("jobs_sent_today", 200, DAY, "You applied to many jobs today."),
            Self::Resume => rule("resume", 60, MINUTE, ANY),
            Self::Upload => rule("upload", 10, MINUTE, ANY),
            Self::SignInStart => rule("sign_in_start", 20, HOUR, ANY),
            Self::SignInStartNearby => rule("sign_in_start_nearby", 60, HOUR, ANY),
            Self::SignInVerify => rule("sign_in_verify", 60, HOUR, ANY),
            Self::Code => coded("too_many_codes", rule("code", 5, HOUR, CODES)),
            Self::CodeToMailbox => coded("too_many_codes", rule("code_to_mailbox", 10, HOUR, CODES)),
            Self::CodeToAnyone => rule(
                "code_to_anyone",
                1000,
                HOUR,
                "Too many people are signing in right now.",
            ),
            Self::NewPerson => coded("sign_up_limit", rule("new_person", 10, DAY, PEOPLE)),
            Self::NewPersonNearby => coded("sign_up_limit", rule("new_person_nearby", 30, DAY, PEOPLE)),
            Self::NewPersonOfDomain => coded(
                "sign_up_limit",
                rule(
                    "new_person_of_domain",
                    20,
                    DAY,
                    "Too many people signed up with an email like yours.",
                ),
            ),
            Self::InboxOpened => rule("inbox_opened", 30, MINUTE, ANY),
            Self::Checkout => rule("checkout", 20, HOUR, "You opened the checkout many times."),
            Self::PaymentRead => rule("payment_read", 1, 3, ANY),
            Self::LinkStart => rule("link_start", 20, HOUR, ANY),
            Self::LinkCode => rule("link_code", 10, 10 * MINUTE, ANY),
            Self::Visitor => visitor(rule("visitor", 300, MINUTE, ANY)),
            Self::VisitorSearch => visitor(rule("visitor_search", 20, MINUTE, SEARCHED)),
            Self::VisitorSearchToday => visitor(rule(
                "visitor_search_today",
                200,
                DAY,
                "You searched a lot today without an account.",
            )),
            Self::VisitorJobsFoundToday => visitor(rule("visitor_jobs_found_today", 1500, DAY, FOUND)),
            Self::VisitorJob => visitor(rule("visitor_job", 30, MINUTE, OPENED)),
            Self::VisitorJobToday => visitor(rule(
                "visitor_job_today",
                300,
                DAY,
                "You opened many jobs today without an account.",
            )),
            Self::VisitorResume => visitor(rule(
                "visitor_resume",
                5,
                MINUTE,
                "You added several resumes in a short time.",
            )),
            Self::VisitorResumeToday => visitor(rule(
                "visitor_resume_today",
                20,
                DAY,
                "Many resumes were added from your network today.",
            )),
            Self::VisitorsSearch => visitor(rule("visitors_search", 25, MINUTE, LOOKING)),
            Self::VisitorsJobsFoundToday => visitor(rule("visitors_jobs_found_today", 90_000, DAY, LOOKED)),
            Self::VisitorsJob => visitor(rule("visitors_job", 90, MINUTE, LOOKING)),
            Self::VisitorsJobToday => visitor(rule("visitors_job_today", 20_000, DAY, LOOKED)),
            Self::OpeningList => rule("opening_list", 1, MINUTE, ANY),
            Self::OpeningListAgain => rule("opening_list_again", 1, DAY, ANY),
            Self::OpeningSearch => rule("opening_search", 15, MINUTE, LOOKING),
            Self::OpeningJobsFoundToday => rule("opening_jobs_found_today", 5000, DAY, LOOKED),
            Self::JobCompared => rule("job_compared", 40, MINUTE, ANY),
            Self::JobComparedToday => rule("job_compared_today", 400, DAY, ANY),
            Self::JobComparedByAll => rule("job_compared_by_all", 60, MINUTE, ANY),
            Self::JobComparedByAllToday => rule("job_compared_by_all_today", 15_000, DAY, ANY),
            Self::FactsRead => rule("facts_read", 1, MINUTE, ANY),
            Self::Noted => rule("noted", 30, HOUR, ANY),
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum CountError {
    #[error(transparent)]
    Over(ApiError),
    #[error(transparent)]
    Database(#[from] sqlx::Error),
}

/// Counts one request by `who`, a person's id or a visitor's address, and refuses it when it is one too many.
pub async fn count_against(db: &Db, limit: Limit, who: impl Display) -> Result<(), CountError> {
    count_times(db, limit, who, 1).await
}

pub async fn count_times(db: &Db, limit: Limit, who: impl Display, times: i32) -> Result<(), CountError> {
    let seconds = count(db, limit, who, times).await?;
    if seconds == 0 {
        return Ok(());
    }
    let Rule { code, words, or, .. } = limit.rule();
    let message = format!("{words} Try again in {}{or}.", in_words(seconds));
    let extra = Extra {
        retry_after_seconds: Some(seconds.into()),
        ..Extra::default()
    };
    Err(CountError::Over(ApiError::new(429, code, message).with(extra)))
}

/// Counts one, and says how many seconds to wait when it was one too many: 0 when it was not.
pub async fn wait_for(db: &Db, limit: Limit, who: impl Display) -> Result<u32, sqlx::Error> {
    count(db, limit, who, 1).await
}

/// Counts as many as are wanted, and says how many of them there is room for: for what is done as far as it goes.
pub async fn room_for(db: &Db, limit: Limit, who: impl Display, wanted: usize) -> Result<usize, sqlx::Error> {
    let times = i32::try_from(wanted).unwrap_or(i32::MAX);
    if times == 0 {
        return Ok(0);
    }
    let (counted, _) = counted(db, limit, who, times).await?;
    let over = usize::try_from(counted - limit.rule().most).unwrap_or(0);
    Ok(wanted.saturating_sub(over))
}

async fn count(db: &Db, limit: Limit, who: impl Display, times: i32) -> Result<u32, sqlx::Error> {
    let (counted, left) = counted(db, limit, who, times).await?;
    Ok(if counted > limit.rule().most {
        u32::try_from(left).unwrap_or(0).max(1)
    } else {
        0
    })
}

/// How many there are now, and how many seconds until the count starts again.
async fn counted(db: &Db, limit: Limit, who: impl Display, times: i32) -> Result<(i32, i32), sqlx::Error> {
    let Rule { name, seconds, .. } = limit.rule();
    sqlx::query_as(
        "INSERT INTO rate_limits AS now_open (key, count, ends_at) VALUES ($1, $3, now() + make_interval(secs => $2))
         ON CONFLICT (key) DO UPDATE SET
           count = CASE WHEN now_open.ends_at > now() THEN now_open.count + $3 ELSE $3 END,
           ends_at = CASE WHEN now_open.ends_at > now() THEN now_open.ends_at ELSE excluded.ends_at END
         RETURNING count, ceil(extract(epoch FROM ends_at - now()))::int",
    )
    .bind(format!("{name}:{who}"))
    .bind(f64::from(seconds))
    .bind(times)
    .fetch_one(db)
    .await
}

/// For what was counted and then did not happen.
pub async fn uncount(db: &Db, limit: Limit, who: impl Display) -> Result<(), sqlx::Error> {
    uncount_times(db, limit, who, 1).await
}

/// Never below nothing: the count can have started again meanwhile.
pub async fn uncount_times(db: &Db, limit: Limit, who: impl Display, times: i32) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE rate_limits SET count = greatest(count - $2, 0) WHERE key = $1")
        .bind(format!("{}:{who}", limit.rule().name))
        .bind(times)
        .execute(db)
        .await
        .map(drop)
}

fn in_words(seconds: u32) -> String {
    match seconds {
        1 => "1 second".into(),
        ..91 => format!("{seconds} seconds"),
        91..=5400 => format!("{} minutes", seconds.div_ceil(60)),
        _ => format!("{} hours", seconds.div_ceil(3600)),
    }
}

/// The visitor a request comes from, by the one header a client cannot write itself: Vercel, where this site runs, sets
/// it on every request. Behind any other server, that server has to set it and drop the one it was sent, or each visitor
/// can name their own address. Without it all visitors count as one.
pub fn visitor_of(headers: &http::HeaderMap) -> Visitor {
    let first = headers
        .get("x-vercel-forwarded-for")
        .and_then(|value| value.to_str().ok()?.split(',').next())
        .map(str::trim)
        .filter(|address| !address.is_empty())
        .unwrap_or("unknown");
    let country = headers.get("x-vercel-ip-country").and_then(|value| value.to_str().ok());
    let is_code = |code: &&str| code.len() == 2 && code.bytes().all(|one| one.is_ascii_uppercase());
    Visitor {
        ip: network_of(first),
        country: country.filter(is_code).map(str::to_owned),
    }
}

/// Someone who rents one server gets a /48 of IPv6 as easily: 65,536 visitors. An IPv4 address is its own.
pub fn nearby(visitor: &Visitor) -> String {
    match visitor.ip.splitn(4, ':').collect::<Vec<_>>()[..] {
        [a, b, c, _] => format!("{a}:{b}:{c}::/48"),
        _ => visitor.ip.clone(),
    }
}

/// One home or office holds a whole /64 of IPv6 addresses, so those count as one visitor.
fn network_of(address: &str) -> String {
    match (address.parse::<Ipv6Addr>(), address.rsplit_once(':')) {
        (Ok(_), Some((_, v4))) if v4.contains('.') => v4.to_owned(), // an IPv4 address written as IPv6
        (Ok(v6), _) => {
            let [a, b, c, d, ..] = v6.segments();
            format!("{a:x}:{b:x}:{c:x}:{d:x}::/64")
        }
        _ => address.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TestDatabase;

    async fn code_of(asked: impl Future<Output = Result<(), CountError>>) -> String {
        match asked.await {
            Ok(()) => "in".into(),
            Err(CountError::Over(refusal)) => refusal.code,
            Err(CountError::Database(error)) => panic!("{error}"),
        }
    }

    #[tokio::test]
    async fn exactly_as_many_as_allowed_pass_also_when_they_come_at_once() {
        let home = TestDatabase::new().await;
        let asked = futures_util::future::join_all(
            (0..24).map(|_| code_of(count_against(&home.db, Limit::SignInStart, "203.0.113.1"))),
        );
        assert_eq!(asked.await.iter().filter(|code| *code == "in").count(), 20);
    }

    #[tokio::test]
    async fn each_person_and_each_limit_has_a_count_of_its_own() {
        let home = TestDatabase::new().await;
        count_times(&home.db, Limit::Upload, "jane", 10).await.unwrap();
        assert_eq!(
            code_of(count_against(&home.db, Limit::Upload, "jane")).await,
            "rate_limited"
        );
        assert_eq!(code_of(count_against(&home.db, Limit::Upload, "john")).await, "in");
        assert_eq!(code_of(count_against(&home.db, Limit::Resume, "jane")).await, "in");
    }

    #[tokio::test]
    async fn several_at_once_count_as_many_and_what_did_not_happen_can_be_taken_off_again() {
        let home = TestDatabase::new().await;
        count_times(&home.db, Limit::JobsSent, "jane", 49).await.unwrap();
        assert_eq!(
            code_of(count_times(&home.db, Limit::JobsSent, "jane", 2)).await,
            "rate_limited"
        );
        uncount(&home.db, Limit::JobsSent, "jane").await.unwrap();
        uncount(&home.db, Limit::JobsSent, "jane").await.unwrap();
        assert_eq!(code_of(count_against(&home.db, Limit::JobsSent, "jane")).await, "in");
        // A new minute began before the last of them were taken off.
        uncount_times(&home.db, Limit::JobsSent, "jane", 90).await.unwrap();
        assert_eq!(
            code_of(count_times(&home.db, Limit::JobsSent, "jane", 51)).await,
            "rate_limited"
        );
    }

    #[tokio::test]
    async fn the_refusal_says_how_long_to_wait_and_the_count_starts_again_after_that() {
        let home = TestDatabase::new().await;
        count_times(&home.db, Limit::Code, "jane", 5).await.unwrap();
        let Err(CountError::Over(refusal)) = count_against(&home.db, Limit::Code, "jane").await else {
            panic!()
        };
        assert_eq!((refusal.status, refusal.code.as_str()), (429, "too_many_codes"));
        assert_eq!(
            refusal.message,
            "Too many codes were sent to this email. Try again in 60 minutes."
        );
        assert_eq!(refusal.extra.retry_after_seconds, Some(3600));
        sqlx::query("UPDATE rate_limits SET ends_at = now()")
            .execute(&home.db)
            .await
            .unwrap();
        assert_eq!(wait_for(&home.db, Limit::Code, "jane").await.unwrap(), 0);
        let count: i32 = sqlx::query_scalar("SELECT count FROM rate_limits")
            .fetch_one(&home.db)
            .await
            .unwrap();
        assert_eq!(count, 1);
    }

    #[tokio::test]
    async fn what_is_done_as_far_as_it_goes_hears_how_far_that_is() {
        let home = TestDatabase::new().await;
        let room = async |wanted| room_for(&home.db, Limit::JobCompared, "jane", wanted).await.unwrap();
        assert_eq!(
            [room(0).await, room(30).await, room(30).await, room(1).await],
            [0, 30, 10, 0]
        );
        // Of those who come at once each has its share, and all of them together no more than there is.
        let at_once = (0..20).map(|_| room_for(&home.db, Limit::JobCompared, "john", 7));
        let rooms = futures_util::future::join_all(at_once).await;
        assert_eq!(rooms.into_iter().map(Result::unwrap).sum::<usize>(), 40);
    }

    #[tokio::test]
    async fn whoever_has_no_account_hears_that_one_would_help() {
        let home = TestDatabase::new().await;
        count_times(&home.db, Limit::VisitorSearch, "203.0.113.1", 20)
            .await
            .unwrap();
        let Err(CountError::Over(refusal)) = count_against(&home.db, Limit::VisitorSearch, "203.0.113.1").await else {
            panic!("that was one too many")
        };
        assert_eq!((refusal.status, refusal.code.as_str()), (429, "rate_limited"));
        let words = "You searched a lot in a short time. Try again in 60 seconds, or sign in to go on now.";
        assert_eq!(refusal.message, words);
    }

    #[test]
    fn a_wait_is_said_in_the_words_of_people() {
        let said = [1, 2, 90, 91, 5400, 5401, 86_400].map(in_words);
        assert_eq!(
            said,
            [
                "1 second",
                "2 seconds",
                "90 seconds",
                "2 minutes",
                "90 minutes",
                "2 hours",
                "24 hours"
            ]
        );
    }

    fn from(headers: &[(&'static str, &'static str)]) -> String {
        let headers = headers.iter().map(|&(name, value)| {
            (
                http::HeaderName::from_static(name),
                http::HeaderValue::from_static(value),
            )
        });
        visitor_of(&headers.collect()).ip
    }

    #[test]
    fn a_visitor_is_known_by_the_platforms_header_alone() {
        assert_eq!(
            from(&[
                ("x-vercel-forwarded-for", "203.0.113.9, 10.0.0.1"),
                ("x-forwarded-for", "198.51.100.1")
            ]),
            "203.0.113.9"
        );
        assert_eq!(
            from(&[("x-forwarded-for", "198.51.100.1"), ("x-real-ip", "198.51.100.1")]),
            "unknown"
        );
        assert_eq!(from(&[("x-vercel-forwarded-for", "::ffff:203.0.113.9")]), "203.0.113.9");
    }

    #[test]
    fn one_ipv6_network_is_one_visitor() {
        for (address, network) in [
            ("2001:db8:0:7:aaaa::1", "2001:db8:0:7::/64"),
            ("2001:0DB8::7:1:2:3:4", "2001:db8:0:7::/64"),
            ("2001:db8::1", "2001:db8:0:0::/64"),
            ("::1", "0:0:0:0::/64"),
        ] {
            assert_eq!(from(&[("x-vercel-forwarded-for", address)]), network);
        }
        assert_eq!(
            nearby(&Visitor {
                ip: "2001:db8:0:7::/64".into(),
                country: None,
            }),
            "2001:db8:0::/48"
        );
        assert_eq!(
            nearby(&Visitor {
                ip: "203.0.113.9".into(),
                country: None,
            }),
            "203.0.113.9"
        );
    }
}
