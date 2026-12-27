//! Applications, the forms that wait to be read, and the yes or no to each.
use super::Refusal;
use contract::{
    AnswersInput, ApiError, Application, ApplicationDetail, ApplicationId, ApplyInput, ApplyResult, Counts, Review,
    ReviewDraftInput, ReviewRejectInput,
};
use dioxus::prelude::*;
use serde::{Deserialize, Serialize};

#[cfg(feature = "server")]
use crate::server::{call, fit, invalid};
#[cfg(feature = "server")]
use contract::{ApplicationList, ApplicationStatus, PersonApi, Reply};

/// How many of a kind the list has before "Show all".
#[cfg(feature = "server")]
const FIRST: i64 = 12;
/// The most there can be on one page.
#[cfg(feature = "server")]
const MOST: i64 = 100;

/// The list of applications, in the order it is shown in.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Everything {
    pub counts: Counts,
    /// What closes first is on top.
    pub waiting: Vec<Application>,
    pub sending: Vec<Application>,
    /// With those that may have arrived.
    pub sent: Vec<Application>,
    pub failed: Vec<Application>,
}

/// The moment that a row shows.
fn shown_at(app: &Application) -> &str {
    app.sent_at.as_ref().unwrap_or(&app.updated_at).as_str()
}

impl Everything {
    pub fn new(
        counts: Counts,
        mut waiting: Vec<Application>,
        mut sending: Vec<Application>,
        mut sent: Vec<Application>,
        mut failed: Vec<Application>,
    ) -> Self {
        // One without an end comes after all that have one.
        waiting.sort_by(|a, b| {
            let end = |app: &Application| app.review_expires_at.as_ref().map_or("9", |at| at.as_str()).to_owned();
            end(a).cmp(&end(b))
        });
        for part in [&mut sending, &mut sent, &mut failed] {
            part.sort_by(|a, b| shown_at(b).cmp(shown_at(a)));
        }
        Self {
            counts,
            waiting,
            sending,
            sent,
            failed,
        }
    }

    pub fn all(&self) -> impl Iterator<Item = &Application> {
        [&self.waiting, &self.sending, &self.sent, &self.failed]
            .into_iter()
            .flatten()
    }

    pub fn find(&self, id: &str) -> Option<&Application> {
        self.all().find(|app| app.application_id.as_str() == id)
    }

    /// What opens beside the list by itself: the first that waits, or else the newest.
    pub fn first(&self) -> Option<&Application> {
        let rest = [&self.sending, &self.sent, &self.failed].into_iter().flatten();
        let newest = rest.max_by(|a, b| shown_at(a).cmp(shown_at(b)));
        self.waiting.first().or(newest)
    }

    pub fn is_empty(&self) -> bool {
        self.counts.waiting + self.counts.sending + self.counts.sent + self.counts.failed == 0
    }
}

/// Another person's id, or none at all, is no different from one that is gone.
#[cfg(feature = "server")]
fn known<T>(read: Reply<T>) -> Reply<Option<T>> {
    match read {
        Ok(read) => Ok(Some(read)),
        Err(refusal) if ["application_not_found", "not_found"].contains(&refusal.code.as_str()) => Ok(None),
        Err(refusal) => Err(refusal),
    }
}

/// An id out of an address. It is of no use here how it is written, only that it is not a book.
#[cfg(feature = "server")]
fn short(id: ApplicationId) -> Reply<ApplicationId> {
    let is_short = (1..=200).contains(&id.as_str().chars().count());
    is_short.then_some(id).ok_or_else(invalid)
}

#[cfg(feature = "server")]
async fn some(me: &dyn PersonApi, status: ApplicationStatus, limit: i64) -> Reply<(Counts, Vec<Application>)> {
    let list = ApplicationList {
        status: Some(status),
        limit: Some(limit),
        cursor: None,
    };
    let page = me.applications(list).await?;
    Ok((page.counts, page.applications))
}

#[get("/data/applications")]
pub async fn my_applications() -> Result<Everything, Refusal> {
    call(|session| async move {
        use ApplicationStatus::{Failed, NeedsAnswers, NeedsReview, NotConfirmed, Sending, Sent};
        let me = &*session.person().await?;
        let ((counts, mut waiting), (_, asked), (_, sending), (_, mut sent), (_, unsure), (_, failed)) = tokio::try_join!(
            some(me, NeedsReview, MOST),
            some(me, NeedsAnswers, MOST),
            some(me, Sending, MOST),
            some(me, Sent, FIRST),
            some(me, NotConfirmed, FIRST),
            some(me, Failed, FIRST),
        )?;
        waiting.extend(asked);
        sent.extend(unsure);
        Ok(Everything::new(counts, waiting, sending, sent, failed))
    })
    .await
}

/// All that were sent, or all that were not, a page at a time.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AllOfThem {
    pub count: i64,
    /// They are few, and the ones to look at. The count has them too.
    pub unsure: Vec<Application>,
    pub applications: Vec<Application>,
    pub older: Option<String>,
}

#[get("/data/applications/all?failed&cursor")]
pub async fn all_applications(failed: bool, cursor: Option<String>) -> Result<AllOfThem, Refusal> {
    call(move |session| async move {
        let me = &*session.person().await?;
        let is_first = cursor.is_none();
        let list = fit(ApplicationList {
            status: Some(if failed {
                ApplicationStatus::Failed
            } else {
                ApplicationStatus::Sent
            }),
            limit: Some(50),
            cursor,
        })?;
        let unsure = async {
            if failed || !is_first {
                return Ok(Vec::new());
            }
            Ok(some(me, ApplicationStatus::NotConfirmed, MOST).await?.1)
        };
        let (page, unsure) = tokio::try_join!(me.applications(list), unsure)?;
        Ok(AllOfThem {
            count: if failed { page.counts.failed } else { page.counts.sent },
            unsure,
            applications: page.applications,
            older: page.next_cursor,
        })
    })
    .await
}

/// None when there is no such application, or it is another person's.
#[get("/data/application?id")]
pub async fn application(id: ApplicationId) -> Result<Option<ApplicationDetail>, Refusal> {
    call(move |session| async move { known(session.person().await?.application(&short(id)?).await) }).await
}

/// What the page of one form is made of.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Form {
    /// None when it no longer waits to be read.
    pub review: Option<Review>,
    /// The resume that goes along is the one in the profile, which AIHawk can open.
    pub resume_opens: bool,
}

/// None when there is no such application, or it is another person's.
#[get("/data/application/form?id")]
pub async fn form(id: ApplicationId) -> Result<Option<Form>, Refusal> {
    call(move |session| async move {
        let (me, id) = (session.person().await?, short(id)?);
        let (review, profile) = tokio::join!(me.review(&id), me.profile());
        let review = match known(review) {
            Ok(Some(review)) => Some(review),
            Ok(None) => return Ok(None),
            Err(refusal) if refusal.code == "not_waiting" => None,
            Err(refusal) => return Err(refusal),
        };
        // Without the profile the form can be read and sent all the same.
        let mine = profile.ok().and_then(|profile| profile.resume);
        let resume_opens = review.as_ref().is_some_and(|review| {
            let along = &review.sent_with_it;
            !along.tailored && mine.is_some_and(|mine| mine.file_name == along.resume_file_name)
        });
        Ok(Some(Form { review, resume_opens }))
    })
    .await
}

/// Keeps what the person changed in a form. Nothing goes to the company.
#[post("/data/application/draft")]
pub async fn save_edits(id: ApplicationId, draft: ReviewDraftInput) -> Result<(), Refusal> {
    call(move |session| async move {
        let (id, draft) = (short(id)?, fit(draft)?);
        session.person().await?.save_review_draft(&id, draft).await
    })
    .await
}

/// The person's yes to exactly this form. Only the button under the form they read calls this.
///
/// What the server answered is inside of the answer. A refusal around it can be one that nobody here gave, when the
/// answer got lost on its way, and then the application may have gone.
#[post("/data/application/approve")]
pub async fn approve(id: ApplicationId, form: ReviewDraftInput) -> Result<Result<Application, ApiError>, Refusal> {
    call(move |session| async move {
        let (id, form) = (short(id)?, fit(form)?);
        Ok(session.person().await?.approve(&id, form).await)
    })
    .await
}

/// Their no. Nothing goes to the company, and the application is given back.
#[post("/data/application/reject")]
pub async fn reject(id: ApplicationId, form: ReviewRejectInput) -> Result<Application, Refusal> {
    call(move |session| async move {
        let (id, form) = (short(id)?, fit(form)?);
        session.person().await?.reject(&id, &form.review_id).await
    })
    .await
}

/// The answers to what a company asks beside its form. The application goes out with them.
#[post("/data/application/answers")]
pub async fn answer(id: ApplicationId, answers: AnswersInput) -> Result<Application, Refusal> {
    call(move |session| async move {
        let (id, answers) = (short(id)?, fit(answers)?);
        session.person().await?.answer(&id, answers).await
    })
    .await
}

/// The same job once more, after one that was not sent.
#[post("/data/applications/again")]
pub async fn apply_again(again: ApplyInput) -> Result<ApplyResult, Refusal> {
    call(move |session| async move { session.person().await?.apply(fit(again)?).await }).await
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use contract::ApplicationStatus;

    /// An application with nothing said of it but this.
    pub(crate) fn app(id: &str, status: ApplicationStatus, updated_at: &str) -> Application {
        Application {
            application_id: id.into(),
            status,
            listing_id: Some("job_1".into()),
            title: Some("Baker".into()),
            company: Some("Crust".into()),
            url: Some("https://crust.example/jobs/1".into()),
            created_at: contract::Time::new("2026-12-01T08:00:00.000Z"),
            updated_at: contract::Time::new(updated_at),
            sent_at: None,
            confirmed: None,
            failure: None,
            charged: None,
            question_count: 0,
            review: true,
            review_expires_at: None,
        }
    }

    pub(crate) fn everything(apps: Vec<Application>) -> Everything {
        use ApplicationStatus::{Failed, NeedsAnswers, NeedsReview, NotConfirmed, Sending, Sent};
        let these = |statuses: &[ApplicationStatus]| -> Vec<Application> {
            let of = apps.iter().filter(|app| statuses.contains(&app.status));
            of.cloned().collect()
        };
        let (waiting, sending) = (these(&[NeedsReview, NeedsAnswers]), these(&[Sending]));
        let (sent, failed) = (these(&[Sent, NotConfirmed]), these(&[Failed]));
        let count = |part: &Vec<Application>| i64::try_from(part.len()).expect("a few");
        let counts = Counts {
            waiting: count(&waiting),
            sending: count(&sending),
            sent: count(&sent),
            failed: count(&failed),
        };
        Everything::new(counts, waiting, sending, sent, failed)
    }

    fn ids(part: &[Application]) -> Vec<&str> {
        part.iter().map(|app| app.application_id.as_str()).collect()
    }

    #[test]
    fn what_closes_first_is_on_top_and_the_rest_is_newest_first() {
        use ApplicationStatus::{NeedsAnswers, NeedsReview, NotConfirmed, Sent};
        let until = |id, status, at: &str| Application {
            review_expires_at: Some(contract::Time::new(at)),
            ..app(id, status, "2026-12-20T08:00:00.000Z")
        };
        let sent = |id, updated, sent: &str| Application {
            sent_at: Some(contract::Time::new(sent)),
            ..app(id, Sent, updated)
        };
        let all = everything(vec![
            app("asks", NeedsAnswers, "2026-12-23T08:00:00.000Z"),
            until("later", NeedsReview, "2026-12-29T08:00:00.000Z"),
            until("soon", NeedsReview, "2026-12-25T08:00:00.000Z"),
            // Touched last, and sent first.
            sent("old", "2026-12-23T09:00:00.000Z", "2026-12-10T08:00:00.000Z"),
            sent("new", "2026-12-20T09:00:00.000Z", "2026-12-20T08:00:00.000Z"),
            app("unsure", NotConfirmed, "2026-12-15T08:00:00.000Z"),
        ]);
        assert_eq!(ids(&all.waiting), ["soon", "later", "asks"]);
        assert_eq!(ids(&all.sent), ["new", "unsure", "old"]);
        assert_eq!(all.first().map(|app| app.application_id.as_str()), Some("soon"));
    }

    #[test]
    fn beside_a_list_where_nothing_waits_the_newest_opens() {
        use ApplicationStatus::{Failed, Sending, Sent};
        let all = everything(vec![
            app("sent", Sent, "2026-12-21T08:00:00.000Z"),
            app("failed", Failed, "2026-12-22T08:00:00.000Z"),
            app("sending", Sending, "2026-12-20T08:00:00.000Z"),
        ]);
        assert_eq!(all.first().map(|app| app.application_id.as_str()), Some("failed"));
        assert!(!all.is_empty());
        assert!(everything(vec![]).is_empty() && everything(vec![]).first().is_none());
    }
}
