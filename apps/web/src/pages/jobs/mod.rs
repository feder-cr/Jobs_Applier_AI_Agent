//! The jobs: what someone looks for, what was found, one of them open, and the way to an application.
mod asked;
mod filters;
mod follow;
mod known;
mod list;
mod more;
mod nothing;
mod open;
mod prepare;
mod scores;
mod words;
mod yes;

pub use yes::new_request;

use crate::address::Query;
use crate::answer::{GoOn, Head, sign_in_here};
use crate::data::{self, Refusal};
use crate::frame::Person;
use crate::load::come;
use crate::pages::ai::work::{AiTrouble, Going, use_ai_work, use_when_done};
use crate::pages::applications::use_said;
use crate::route::Route;
use crate::when::use_now;
use asked::{Asked, Found, at, job_in, search_in};
use contract::{AiTaskInput, AiTaskKind, ApiError, ApplyResult, Job, ListingId, MissingPart, Sort};
use dioxus::core::Task;
use dioxus::prelude::*;
use dioxus::router::router;
use filters::{Change, JobFilters};
use follow::use_follow;
use known::Learned;
use list::{List, Picks};
use more::{LookFurther, use_more};
use nothing::{NotSearched, Nothing};
use open::OpenJob;
use prepare::{Prepare, Question};
use rules::ai_work::to_score;
use rules::answer::patiently;
use rules::search::{Wanted, empty_search};
use rules::words::plural;
use scores::{Score, ScoreElsewhere};
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;
use ui::device::Moment;
use ui::{
    Back, Button, Hint, News, PaneBones, Size, Trouble, open_row, say, tell_hawk, use_act, use_device, use_keys,
    use_listening,
};
use words::{InUse, by_fit, jobs_words, unknown_words};

/// Two boxes ticked one after the other are one search.
const BETWEEN_CHANGES: Duration = Duration::from_millis(200);
/// Whoever goes through the list fast does not stop to read each job.
const STAYS: Duration = Duration::from_millis(120);

const HINTS: &[Hint] = &[
    ("J K", "The next job, and the one before"),
    ("P", "Pick it"),
    ("/", "Go to the titles"),
];

#[component]
pub fn Jobs(query: Query) -> Element {
    let mut turn = use_signal(|| 0);
    let asked = use_memo(use_reactive!(|query| Asked {
        search: search_in(&query.0),
        turn: turn(),
    }));
    let around = use_loader(data::jobs::around);
    let mut is_first = true;
    let found = use_loader(move || {
        let asked = asked();
        let pause = !std::mem::take(&mut is_first);
        async move {
            if pause {
                dioxus_timers::sleep(BETWEEN_CHANGES).await;
            }
            let answer = data::jobs::find(asked.search.clone(), None).await;
            Ok::<_, Refusal>(Found { asked, answer })
        }
    });
    // The job in the address that the page is opened with is there with its text, also for those without scripts.
    let named = use_hook(|| job_in(&query.0));
    let first_job = use_loader(move || {
        let named = named.clone();
        async move {
            Ok::<_, Refusal>(match named {
                Some(id) => Some((id.clone(), data::jobs::job(id).await)),
                None => None,
            })
        }
    });
    let ai = use_ai_work();
    let (mut around, found, first_job, ai) = (come(around)?, come(found)?, come(first_job)?, come(ai)?);

    use_said();
    let device = use_device();
    let now = use_now();
    let mut person = use_context::<Person>().0;
    let mut learned = use_signal(Learned::default);
    let picks = Picks {
        is_on: use_signal(|| false),
        jobs: use_signal(Vec::new),
    };
    let mut question = use_signal(|| None::<Question>);
    let mut filtering = use_signal(|| false);
    let mut asks_elsewhere = use_signal(|| false);
    let mut was_elsewhere = use_signal(|| false);
    let mut landing = use_signal(|| 0);
    let (reads, keeps) = (use_act(), use_act());

    let search = asked().search;
    let saved = around.map(|around| Wanted::saved(around.read().saved.clone()));
    let wanted = search.as_deref().and_then(Wanted::read).or_else(|| saved.clone());
    let wanted = wanted.unwrap_or_else(|| Wanted::saved(empty_search()));
    let in_use = InUse::of(&wanted).count;

    let answer = found.and_then(|found| found.read().to(&asked()));
    let is_looking = answer.is_none();
    let (page, refused) = match answer {
        Some(Ok(page)) => (Some(page), None),
        Some(Err(Refusal(refusal))) => (None, Some(refusal)),
        None => (None, None),
    };
    let more = use_more(asked, page.as_ref());

    let mut known = learned();
    if let Some((id, read)) = first_job.and_then(|first| first()) {
        known.read.entry(id).or_insert(read.map_err(ApiError::from));
    }
    let jobs = known.all(page.iter().flat_map(|page| &page.jobs).chain(&more.jobs));
    let unscored = to_score(&jobs);
    let title = jobs_words(jobs.len(), more.is_there);
    let has_found = !jobs.is_empty();
    let groups = match wanted.sort {
        Sort::Newest => vec![(None, jobs)],
        Sort::Relevance => by_fit(jobs),
    };
    let in_order: Vec<Job> = groups.iter().flat_map(|(_, jobs)| jobs).cloned().collect();

    // The one in the address, or else the first, which stands beside the list where there is room.
    let named = job_in(&query.0);
    let is_open = named.is_some();
    let open_id = named.or_else(|| Some(in_order.first()?.listing_id.clone()));
    let detail = open_id.as_ref().and_then(|id| known.read.get(id)).cloned();
    let open = open_id.as_ref().and_then(|id| {
        let listed = in_order.iter().find(|job| job.listing_id == *id).cloned();
        listed.or_else(|| Some(known.now(detail.as_ref()?.as_ref().ok()?.job.clone())))
    });

    use_follow(in_order.iter().chain(&open), learned);

    let hears = match (is_looking, has_found) {
        (true, _) => News::Looking,
        (_, true) => News::Found,
        _ => News::Nothing,
    };
    use_effect(use_reactive!(|hears| tell_hawk(hears)));

    // Each job is read once, when someone stays on it.
    let unread = open_id.clone().filter(|_| detail.is_none());
    let reading = use_hook(|| Rc::new(Cell::new(None::<Task>)));
    use_effect(use_reactive!(|unread| {
        if let Some(last) = reading.take() {
            last.cancel();
        }
        let Some(id) = unread else { return };
        reading.set(Some(spawn(async move {
            dioxus_timers::sleep(STAYS).await;
            let job = reads.run(async { data::jobs::job(id.clone()).await.map_err(ApiError::from) });
            let job = job.await;
            learned.write().read.insert(id, job);
        })));
    }));

    // Their AI is done with these jobs, so what is known of them is out of date.
    let read_again = use_callback(move |ids: Vec<ListingId>| {
        spawn(async move {
            landing += 1;
            for id in ids {
                let read = async || data::jobs::job(id.clone()).await.map_err(ApiError::from);
                let wait = async |ms: u32| dioxus_timers::sleep(Duration::from_millis(ms.into())).await;
                if let Ok(job) = patiently(read, wait).await {
                    learned.write().read.insert(id.clone(), Ok(job));
                }
            }
            landing -= 1;
        });
    });
    use_when_done(AiTaskKind::ScoreJobs, move |asked| {
        if let AiTaskInput::ScoreJobs { listing_ids } = asked {
            read_again.call(listing_ids);
        }
    });
    use_when_done(AiTaskKind::TailorResume, move |asked| {
        if let AiTaskInput::TailorResume { listing_id } = asked {
            read_again.call(vec![listing_id]);
        }
    });
    // Their Claude may have scored the jobs in its own app meanwhile.
    let comes_back = use_callback(move |moment| {
        if let (Moment::Seen, true, Some(mut found)) = (moment, was_elsewhere(), found) {
            found.restart();
        }
        true
    });
    use_listening(move |device| device.on_moment(comes_back));

    let without_address = saved.clone();
    let change: Change = use_callback(move |part: Box<dyn FnOnce(&mut Wanted)>| {
        // The search as it is in the address, which can be ahead of what is drawn.
        let Route::Jobs { query } = router().current() else {
            return;
        };
        let now = Wanted::read(&query.0).or_else(|| without_address.clone());
        let Some(mut next) = now else { return };
        let before = next.write();
        part(&mut next);
        if next.write() != before {
            navigator().replace(at(&Some(next.write()), None));
        }
    });
    let is_kept = saved.as_ref().is_none_or(|saved| saved.finds_the_same(&wanted));
    let kept = wanted.write();
    let keep = move |()| {
        let kept = kept.clone();
        spawn(async move {
            let kept = async { data::jobs::keep_search(kept).await.map_err(ApiError::from) };
            match keeps.run(kept).await {
                Ok(saved) => {
                    if let Some(around) = &mut around {
                        around.write().saved = saved;
                    }
                    say("Kept. The page opens with this search.");
                }
                Err(refusal) => say(refusal.message),
            }
        });
    };

    let came = move |came: ApplyResult| {
        learned.write().take_in(&came.results);
        let known = learned.peek();
        let mut jobs = picks.jobs;
        jobs.write().retain(|job| !known.is_applied(&job.listing_id));
        if jobs.peek().is_empty() {
            let mut is_on = picks.is_on;
            is_on.set(false);
        }
        let left = came.applications_left;
        person.write().left = u32::try_from(left.total).ok();
        if let Some(around) = &mut around
            && let Some(account) = &mut around.write().account
        {
            account.applications_left = left;
        }
        spawn(async move {
            // What waits for them now.
            if let Ok(Some(me)) = data::me().await {
                person.set(me);
            }
        });
    };

    let ids: Vec<ListingId> = in_order.iter().map(|job| job.listing_id.clone()).collect();
    let (of, now_open, on_phone) = (search.clone(), open.clone(), device.clone());
    use_keys(HINTS, move |key| {
        let here = now_open
            .as_ref()
            .and_then(|open| ids.iter().position(|id| *id == open.listing_id));
        let go = |to: Option<usize>| {
            if let Some(id) = to.and_then(|to| ids.get(to)) {
                open_row(at(&of, Some(id)));
            }
        };
        match key {
            "j" => go(here.map_or(Some(0), |here| here.checked_add(1))),
            "k" => go(here.and_then(|here| here.checked_sub(1))),
            "p" => {
                if let Some(job) = now_open.as_ref().filter(|job| job.application.is_none()) {
                    let is_picked = picks.has(&job.listing_id);
                    let mut is_on = picks.is_on;
                    is_on.set(true);
                    picks.pick(job, !is_picked);
                }
            }
            "/" => on_phone.focus("#filters input"),
            _ => return false,
        }
        true
    });

    if refused.as_ref().is_some_and(|refusal| refusal.code == "signed_out") {
        return rsx! { GoOn { to: sign_in_here() } };
    }
    let (missing, account) = around
        .map(|around| (around.read().missing.clone(), around.read().account.clone()))
        .unwrap_or_default();
    let packs_on_sale = account.as_ref().is_some_and(|account| account.packs_on_sale);
    let no_resume = missing.contains(&MissingPart::Resume);
    let count = (picks.jobs)().len();
    let ask = move |jobs: Vec<Job>| question.set((!jobs.is_empty()).then(|| Question::about(jobs)));
    let mut ask_picked = ask;
    let unknown = page.map(|page| page.unknown_places).unwrap_or_default();
    let stands = ai.and_then(|ai| ai.stand.words());
    let failed = ai.and_then(|ai| ai.going(|asked| asked.kind() == AiTaskKind::ScoreJobs));
    let is_none = refused.is_some() || !(is_looking || has_found || is_open);
    let says = match (is_looking, has_found, &refused) {
        (true, ..) => "Looking for jobs".to_owned(),
        (_, true, _) => title.clone(),
        (_, _, Some(_)) => "This search did not work".into(),
        _ => "No job has all of this".into(),
    };
    rsx! {
        Head { title: "Jobs" }
        main { class: if is_none { "two jobs none" } else { "two jobs" }, id: "page", "aria-busy": is_looking.then_some("true"),
            // One line that stays while the list comes and goes, or nobody would hear its words.
            p { class: "sr", role: "status", "{says}" }
            JobFilters {
                wanted: wanted.clone(),
                open: filtering(),
                onclose: move |()| filtering.set(false),
                onchange: change,
                show: if is_looking { "Show the jobs".to_owned() } else { format!("Show {title}") },
                onkeep: (!is_kept).then(|| EventHandler::new(keep)),
                keeping: keeps.is_busy(),
            }
            if let Some(refusal) = refused {
                NotSearched { words: refusal.message, filters: in_use, onfilters: move |()| filtering.set(true), onagain: move |()| turn += 1 }
            } else if is_none {
                Nothing {
                    search,
                    wanted,
                    unknown,
                    no_resume,
                    onchange: change,
                    onfilters: move |()| filtering.set(true),
                    more: more.is_there.then(|| rsx! { LookFurther { more: more.clone() } }),
                    picked: (count > 0).then(|| rsx! {
                        div { class: "btns",
                            Button { size: Size::Big, onclick: move |_| ask_picked((picks.jobs)()), "Prepare {plural(count as i64, \"application\")}" }
                        }
                    }),
                }
            } else {
                List {
                    title: if is_looking { "Looking for jobs".to_owned() } else { title },
                    search: search.clone(),
                    groups: (!is_looking).then_some(groups),
                    sort: wanted.sort,
                    onchange: change,
                    open: open_id.clone(),
                    now,
                    picks,
                    is_asking: question.read().is_some(),
                    onprepare: move |()| ask_picked((picks.jobs)()),
                    filters: in_use,
                    onfilters: move |()| filtering.set(true),
                    note: rsx! {
                        if let Some(words) = unknown_words(&unknown) {
                            p { class: "list-note", role: "alert", "{words}" }
                        }
                        if let Some(Going::Failed(words)) = failed {
                            div { class: "list-note", AiTrouble { words, no_resume } }
                        }
                    },
                    score: rsx! {
                        Score { listings: unscored, ai, landing: landing() > 0, onask: move |()| {
                            asks_elsewhere.set(true);
                            was_elsewhere.set(true);
                        } }
                    },
                    more,
                }
                if let Some(job) = open {
                    OpenJob {
                        job: job.clone(),
                        detail,
                        now,
                        is_open,
                        back: at(&search, None),
                        any_picked: count > 0,
                        ai,
                        no_resume,
                        onprepare: move |()| question.set(Some(Question::about(vec![job.clone()]))),
                        onagain: move |()| {
                            if let Some(id) = &open_id {
                                learned.write().read.remove(id);
                            }
                        },
                    }
                } else if let Some(Err(refusal)) = detail {
                    // In the address, and in no list: it is gone, or could not be read.
                    article { class: "pane is-open", "aria-label": "Job",
                        Back { to: at(&search, None), "Jobs" }
                        div { class: "pane-in", Trouble { words: refusal.message } }
                    }
                } else {
                    PaneBones {}
                }
            }
        }
        Prepare {
            question,
            missing,
            left: account.map(|account| account.applications_left),
            packs_on_sale,
            onleave: move |id: ListingId| {
                let mut jobs = picks.jobs;
                jobs.write().retain(|job| job.listing_id != id);
            },
            oncame: came,
        }
        ScoreElsewhere { open: asks_elsewhere(), stands, onclose: move |()| asks_elsewhere.set(false) }
    }
}
