//! Applying: the person said yes to these jobs, once. Each is written down before it is sent, so that whatever fails on
//! the way, no job is applied to twice and none is forgotten.

use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use contract::{
    ApiError, Application, Applied, ApplyInput, ApplyRefusal, ApplyResult, Extra, File, Is, MissingPart, Profile,
    WhichJob,
};
use futures_util::{StreamExt, stream};
use store::limits::{Limit, count_times};
use store::seal::Purpose;
use store::{Tx, hold_person};
use uuid::Uuid;

use super::row::{Row, State, row};
use super::send::{name_of, send};
use super::to_its_end;
use super::words::{ALREADY_APPLIED, JOB_CLOSED, NO_ANSWER, NONE_LEFT, Refusal, refusal_of};
use crate::money::{give_back, hold_left, read_left, take};
use crate::people::{Person, read_profile};
use crate::service::{ApplicationBody, Candidate, CountryWorkAuthorization, Outcome};
use crate::{Error, Result, Server, jobs, mail, resumes};

const AT_ONCE: usize = 4;

/// One job of the call. Its key is the same however often it is asked for.
#[derive(Clone)]
struct Job {
    key: String,
    which: WhichJob,
}

/// The same once it was looked up, with the resume that was made for it, if there is one.
struct Found {
    job: Job,
    url: Option<String>,
    title: Option<String>,
    company: Option<String>,
    tailored: Option<File>,
}

/// What became of a job, by its key. One that was not begun may come with the application that stands in its way.
type Outcomes = HashMap<String, Result<Application, (Refusal, Option<Application>)>>;

/// What stands in the way of one more for the same job, whether that was sent by listing or by address. The parameters
/// are the person, the key of the job, its listing, the address it is named by, and the address the listing has.
macro_rules! stands {
    () => {
        "person_id = $1 AND blocks_job
           AND (job_key = $2 OR listing_id = $3 OR job_url = $4 OR job_key = 'url:' || $5)"
    };
}

const NOTHING_LEFT: Result<Application, (Refusal, Option<Application>)> = Err((NONE_LEFT, None));

impl From<WhichJob> for Job {
    fn from(which: WhichJob) -> Self {
        let key = match &which {
            WhichJob::Listing { listing_id } => format!("listing:{listing_id}"),
            WhichJob::Address { job_url } => format!("url:{}", job_url.as_str()),
        };
        Self { key, which }
    }
}

impl Job {
    fn listing(&self) -> Option<&str> {
        match &self.which {
            WhichJob::Listing { listing_id } => Some(listing_id.as_str()),
            WhichJob::Address { .. } => None,
        }
    }

    fn url(&self) -> Option<&str> {
        match &self.which {
            WhichJob::Listing { .. } => None,
            WhichJob::Address { job_url } => Some(job_url.as_str()),
        }
    }
}

pub async fn apply(server: &Server, person: &Person, input: ApplyInput) -> Result<ApplyResult> {
    let call = Call {
        server: server.clone(),
        person: person.clone(),
        request: input.request_id.into_string(),
        review: input.review.unwrap_or(true),
    };
    to_its_end(server, async move { call.apply(input.jobs).await }).await
}

fn incomplete(missing: Vec<MissingPart>) -> Error {
    let parts: Vec<_> = missing
        .iter()
        .map(|part| match part {
            MissingPart::Resume => "your resume",
            MissingPart::Details => "your details",
        })
        .collect();
    let words = format!("Before you apply, add {}.", parts.join(" and "));
    let refusal = ApiError::new(409, "profile_incomplete", words).with(Extra {
        missing,
        ..Extra::default()
    });
    refusal.into()
}

/// A person's one yes to some jobs.
struct Call {
    server: Server,
    person: Person,
    request: String,
    review: bool,
}

impl Call {
    async fn apply(&self, asked: Vec<WhichJob>) -> Result<ApplyResult> {
        let (db, person) = (&self.server.db, self.person.id);
        let asked: Vec<Job> = asked.into_iter().map(Job::from).collect();
        let mut seen = HashSet::new();
        let mut open: Vec<Job> = asked.iter().filter(|job| seen.insert(&job.key)).cloned().collect();
        let mut outcomes = self.go_on(&open).await?;
        open.retain(|job| !outcomes.contains_key(&job.key));
        if !open.is_empty() {
            let mut profile = read_profile(&self.server, &self.person).await?;
            if !profile.ready.missing.is_empty() {
                return Err(incomplete(profile.ready.missing));
            }
            if read_left(db, person).await?.total == 0 {
                outcomes.extend(open.into_iter().map(|job| (job.key, NOTHING_LEFT)));
            } else {
                // Refused ones too: each is a call on the limit that everyone's applications share, and none of them
                // costs a thing.
                let times = i32::try_from(open.len()).expect("a call has 25 jobs at most");
                count_times(db, Limit::JobsSent, person, times).await?;
                count_times(db, Limit::JobsSentToday, person, times).await?;
                profile.mail.address = Some(mail::address_for(&self.server, &self.person, &profile).await?);
                outcomes.extend(self.begin(&profile, open.clone()).await?);
                // Another call had these in its hands, was refused and cleared them away. Asked once more, they say why.
                open.retain(|job| !outcomes.contains_key(&job.key));
                if !open.is_empty() {
                    outcomes.extend(self.begin(&profile, open).await?);
                }
            }
        }
        let result = |job: &Job| {
            let (listing_id, job_url) = (job.listing().map(Into::into), job.url().map(Into::into));
            match outcomes.get(&job.key).cloned().unwrap_or(Err((NO_ANSWER, None))) {
                Ok(application) => Applied::Started {
                    ok: Is,
                    listing_id,
                    job_url,
                    application: Box::new(application),
                },
                Err((refusal, application)) => Applied::NotStarted {
                    ok: Is,
                    listing_id,
                    job_url,
                    code: refusal.code,
                    message: refusal.message.into(),
                    application: application.map(Box::new),
                },
            }
        };
        let results: Vec<_> = asked.iter().map(result).collect();
        let none_left =
            |result: &Applied| matches!(result, Applied::NotStarted { code, .. } if *code == NONE_LEFT.code);
        if results.iter().all(none_left) {
            return Err(ApiError::new(402, NONE_LEFT.code.as_str(), NONE_LEFT.message).into());
        }
        Ok(ApplyResult {
            results,
            applications_left: read_left(db, person).await?,
        })
    }

    /// The same call came before and its answer was lost: what it began goes on, and nothing begins twice.
    async fn go_on(&self, jobs: &[Job]) -> Result<Outcomes> {
        let keys: Vec<_> = jobs.iter().map(|job| job.key.as_str()).collect();
        let begun: Vec<(Uuid, String, State)> = sqlx::query_as(
            "SELECT id, job_key, state FROM applications
             WHERE person_id = $1 AND request_id = $2::uuid AND job_key = ANY($3)",
        )
        .bind(self.person.id)
        .bind(&self.request)
        .bind(keys)
        .fetch_all(&self.server.db)
        .await?;
        let ids: Vec<_> = begun.iter().map(|(id, ..)| *id).collect();
        let waiting = begun.into_iter().filter(|(.., state)| *state == State::Accepting);
        let refused = in_turn(waiting.map(async |(id, key, _)| {
            let refusal = send(&self.server, self.person.id, id, None).await?;
            Ok(refusal.map(|refusal| (key, Err((refusal, None)))))
        }));
        let refused = refused.await?;
        let mut outcomes = self.became_of(&ids).await?;
        outcomes.extend(refused.into_iter().flatten());
        Ok(outcomes)
    }

    /// What the rows this call sent say now. One that is gone was refused in another call, and says nothing here.
    async fn became_of(&self, ids: &[Uuid]) -> Result<Outcomes> {
        let rows: Vec<Row> = sqlx::query_as(concat!("SELECT ", row!(), " FROM applications WHERE id = ANY($1)"))
            .bind(ids)
            .fetch_all(&self.server.db)
            .await?;
        let outcome = |row: Row| {
            let key = row.job_key.clone();
            let came = match row.state {
                State::Refused => Err((refusal_of(row.refusal_code.as_deref()), None)),
                _ => Ok(row.application(&self.server.settings.secret)?),
            };
            Ok((key, came))
        };
        rows.into_iter().map(outcome).collect()
    }

    async fn begin(&self, profile: &Profile, jobs: Vec<Job>) -> Result<Outcomes> {
        let mut outcomes = Outcomes::new();
        for job in &jobs {
            if let Some(application) = self.standing(job, None).await? {
                outcomes.insert(job.key.clone(), Err((ALREADY_APPLIED, Some(application))));
            }
        }
        let free = jobs.iter().filter(|job| !outcomes.contains_key(&job.key)).cloned();
        let mut found = Vec::new();
        for (key, looked_up) in in_turn(free.map(async |job| Ok((job.key.clone(), self.look_up(job).await?)))).await? {
            match looked_up {
                Ok(job) => found.push(job),
                Err(refusal) => _ = outcomes.insert(key, Err((refusal, None))),
            }
        }
        let WrittenDown { ids, over } = self.write_down(profile, &found).await?;

        let every_job = OnceLock::new();
        let sent = in_turn(found.iter().map(async |Found { job, url, .. }| {
            let Some(id) = ids.get(&job.key) else {
                return Ok(None); // another call was faster, and has it now
            };
            let refusal = match every_job.get() {
                Some(refusal) => Some(*refusal),
                None => send(&self.server, self.person.id, *id, None).await?,
            };
            let Some(refusal) = refusal else { return Ok(None) };
            if refusal.every_job {
                every_job.get_or_init(|| refusal);
            }
            self.clear(*id).await?;
            let standing = match refusal.code {
                ApplyRefusal::AlreadyApplied => self.standing(job, url.as_deref()).await?,
                _ => None,
            };
            Ok(Some((job.key.clone(), Err((refusal, standing)))))
        }));
        outcomes.extend(sent.await?.into_iter().flatten());

        let written: Vec<_> = ids.values().copied().collect();
        outcomes.extend(self.became_of(&written).await?);
        // This same call may be running a second time and have the others in its hands. Both then say the same about them.
        let others: Vec<_> = jobs.into_iter().filter(|job| !ids.contains_key(&job.key)).collect();
        outcomes.extend(self.go_on(&others).await?);
        for Found { job, url, .. } in found {
            if outcomes.contains_key(&job.key) {
                continue;
            }
            if let Some(application) = self.standing(&job, url.as_deref()).await? {
                outcomes.insert(job.key, Err((ALREADY_APPLIED, Some(application))));
            } else if over.contains(&job.key) {
                outcomes.insert(job.key, NOTHING_LEFT);
            }
        }
        Ok(outcomes)
    }

    /// Whoever asked is told right here, so what was refused needs no line in their list. One that was not even sent,
    /// because the one before it was refused for all of them, is given back here. One that somebody else is sending at
    /// this moment stays.
    async fn clear(&self, id: Uuid) -> Result<()> {
        let mut tx = self.server.db.begin().await?;
        hold_person(&mut tx, self.person.id).await?;
        let not_sent = sqlx::query(
            "SELECT 1 FROM applications WHERE id = $1 AND (state = 'refused' OR state = 'accepting' AND reads = 0)
             FOR UPDATE",
        );
        if not_sent.bind(id).fetch_optional(&mut tx).await?.is_some() {
            give_back(&mut tx, id).await?;
            let gone = sqlx::query("DELETE FROM applications WHERE id = $1").bind(id);
            gone.execute(&mut tx).await?;
        }
        Ok(tx.commit().await?)
    }

    /// The application that stands in the way of this one. What this same call has begun for the job, running a second
    /// time, is not in its way.
    async fn standing(&self, job: &Job, url: Option<&str>) -> Result<Option<Application>> {
        let standing: Option<Row> = sqlx::query_as(concat!(
            "SELECT ",
            row!(),
            " FROM applications WHERE ",
            stands!(),
            " AND NOT (request_id = $6::uuid AND job_key = $2) LIMIT 1"
        ))
        .bind(self.person.id)
        .bind(&job.key)
        .bind(job.listing())
        .bind(job.url())
        .bind(url)
        .bind(&self.request)
        .fetch_optional(&self.server.db)
        .await?;
        let secret = &self.server.settings.secret;
        Ok(standing.map(|row| row.application(secret)).transpose()?)
    }

    async fn look_up(&self, job: Job) -> Result<Result<Found, Refusal>> {
        let WhichJob::Listing { listing_id } = &job.which else {
            return Ok(Ok(Found {
                url: job.url().map(Into::into),
                job,
                title: None,
                company: None,
                tailored: None,
            }));
        };
        let tailored = resumes::approved_resume_for(&self.server, &self.person, listing_id).await?;
        let error = match jobs::job_now(&self.server, self.person.id, listing_id).await {
            Ok(listing) => {
                let (title, company) = name_of(&listing);
                return Ok(Ok(Found {
                    job,
                    url: Some(listing.url),
                    title: Some(title),
                    company: Some(company),
                    tailored,
                }));
            }
            Err(error) => error,
        };
        // They may be able to apply all the same, also when too many jobs were read. The list then has no title to show.
        let may_be_there = match error {
            Error::Refused(_) => true,
            Error::Service(error) if error.status() == Some(404) => return Ok(Err(JOB_CLOSED)),
            Error::Service(error) => {
                error.status() == Some(429) || error.is_our_trouble() || error.outcome() == Outcome::Refused
            }
            Error::Broken(_) => return Err(error),
        };
        if !may_be_there {
            return Ok(Err(NO_ANSWER));
        }
        Ok(Ok(Found {
            job,
            url: None,
            title: None,
            company: None,
            tailored,
        }))
    }

    /// Takes an application for each row it writes, in the order the person gave, for as long as there are any left.
    async fn write_down(&self, profile: &Profile, jobs: &[Found]) -> Result<WrittenDown> {
        let (server, person) = (&self.server, self.person.id);
        let mut tx = server.db.begin().await?;
        // Held from here on, so that no deletion and no new upload drops the file these applications still need.
        let left = usize::try_from(hold_left(&mut tx, person).await?.total).unwrap_or(0);
        let usual: Option<(Option<Uuid>, bool)> =
            sqlx::query_as("SELECT resume_version_id, inbox_address IS NULL FROM profiles WHERE person_id = $1")
                .bind(person)
                .fetch_optional(&mut tx)
                .await?;
        let usual = match usual {
            // They erased everything since this began, and what it knows of them is from before.
            Some((_, true)) => return Err(mail::still_deleting()),
            Some((Some(usual), _)) => usual,
            _ => return Err(incomplete(vec![MissingPart::Resume])),
        };
        let mut candidate = Candidate::default();
        resumes::structured_for(server, &mut tx, &self.person, &mut candidate).await?;
        let candidate = filled_in(candidate, profile);
        let mut written = WrittenDown::default();
        for found in jobs {
            let key = &found.job.key;
            if written.ids.len() >= left {
                written.over.insert(key.clone());
                continue;
            }
            let resume = match &found.tailored {
                Some(file) => resumes::keep_resume(server, &mut tx, person, file).await?,
                None => usual,
            };
            if let Some(id) = self.write(&mut tx, found, resume, &candidate).await? {
                written.ids.insert(key.clone(), id);
            }
        }
        take(&mut tx, person, written.ids.len()).await?;
        tx.commit().await?;
        Ok(written)
    }

    /// None when someone began the same job in the meantime, or it is in the same call twice.
    async fn write(&self, tx: &mut Tx, found: &Found, resume: Uuid, candidate: &Candidate) -> Result<Option<Uuid>> {
        // Everything but the PDF, exactly as it will be sent.
        let body = ApplicationBody {
            job: found.job.which.clone(),
            review_before_submit: self.review,
            candidate: candidate.clone(),
        };
        let secret = &self.server.settings.secret;
        let written = sqlx::query_scalar(concat!(
            // Sent by this call. Should it break off, the row is due once no call can still be running.
            "INSERT INTO applications (person_id, job_key, listing_id, job_url, request_id, title, company, review,
               request, resume_version_id, resume_file_name, tailored, next_read_at)
             SELECT $1, $2, $3, $5, $6::uuid, $7, $8, $9, $10, $11,
               (SELECT file_name FROM resume_versions WHERE id = $11), $12, now() + interval '10 minutes'
             WHERE NOT EXISTS (SELECT 1 FROM applications WHERE ",
            stands!(),
            ") ON CONFLICT DO NOTHING RETURNING id",
        ))
        .bind(self.person.id)
        .bind(&found.job.key)
        .bind(found.job.listing())
        .bind(found.job.url())
        .bind(&found.url)
        .bind(&self.request)
        .bind(&found.title)
        .bind(&found.company)
        .bind(self.review)
        .bind(secret.seal_json(Purpose::Request, self.person.id, &body))
        .bind(resume)
        .bind(found.tailored.is_some());
        Ok(written.fetch_optional(tx).await?)
    }
}

#[derive(Default)]
struct WrittenDown {
    /// The ids of the rows by the keys of their jobs. A job someone began in the meantime has none.
    ids: HashMap<String, Uuid>,
    /// The jobs there was nothing left for.
    over: HashSet<String>,
}

/// What the person says of themselves, over what their resume says in fields.
pub(super) fn filled_in(resume: Candidate, profile: &Profile) -> Candidate {
    let given = |value: &Option<String>| value.clone().filter(|value| !value.is_empty());
    let details = profile.details.clone();
    let mut links = resume.links.unwrap_or_default();
    links.linkedin = given(&details.linkedin).or(links.linkedin);
    links.github = given(&details.github).or(links.github);
    links.website = given(&details.website).or(links.website);
    // The service wants the country they live in first.
    let mut may_work = details.work_authorizations;
    may_work.sort_by_key(|place| place.country != details.country);
    let may_work: Vec<_> = may_work
        .into_iter()
        .map(|place| CountryWorkAuthorization {
            country: place.country,
            authorized: place.authorized,
            needs_sponsorship: place.needs_sponsorship,
            ..Default::default()
        })
        .collect();
    Candidate {
        first_name: details.first_name,
        last_name: details.last_name,
        email: profile.mail.address.clone().unwrap_or_default(),
        phone: details.phone,
        postal_code: Some(details.postal_code).filter(|code| !code.is_empty()),
        street_address: given(&details.street),
        city: given(&details.city),
        state: given(&details.state),
        country: Some(details.country),
        links: (links != Default::default()).then_some(links),
        work_authorizations: (!may_work.is_empty()).then_some(may_work),
        ..resume
    }
}

/// Does a few of them at a time. What goes wrong with one is told once all are done.
async fn in_turn<Done>(work: impl IntoIterator<Item = impl Future<Output = Result<Done>>>) -> Result<Vec<Done>> {
    // Collected first, because the compiler cannot see that they are `Send` while they are still being made.
    let work: Vec<_> = work.into_iter().collect();
    let done: Vec<_> = stream::iter(work).buffered(AT_ONCE).collect().await;
    done.into_iter().collect()
}
