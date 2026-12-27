//! What the person's own AI is asked to do, and how it goes. The work goes on without them: one place follows it for
//! every page, and it is kept in the browser, so that a page opened later still knows of it.
//!
//! ```ignore
//! // Beside other loaders, start all of them before the first `?`, so that none waits for another.
//! let ai = use_ai_work()?;
//! // To show what came of it. `asked` says which jobs, or which application.
//! use_when_done(AiTaskKind::ScoreJobs, move |asked| jobs.restart());
//!
//! let label = match ai.plan() {
//!     Some(plan) => format!("Score 7 with {plan}"),
//!     None => "Score these".into(), // a link to "/ai"
//! };
//! rsx! {
//!     // Nothing is started while something of the same kind is under way, also for another job.
//!     Button { busy: ai.is_busy(AiTaskKind::ScoreJobs).then_some("Scoring"), onclick: move |_| ai.start(score_tasks(&ids)), "{label}" }
//!     if let Some(Going::Failed(words)) = ai.going(|asked| asked.kind() == AiTaskKind::ScoreJobs) {
//!         AiTrouble { words, no_resume: !has_resume }
//!     }
//! }
//! ```
use crate::address::once;
use crate::answer::sign_in_here;
use crate::data::Refusal;
use crate::data::ai::{AiNow, ai_now, ai_task, start_ai_task};
use contract::{
    AiPlan, AiProviderId, AiStatus, AiTask, AiTaskInput, AiTaskKind, AiTaskState, ApiError, PlanState, TaskId,
};
use dioxus::core::spawn_forever;
use dioxus::fullstack::Loading;
use dioxus::prelude::*;
use rules::ai_work::{done_words, is_offered, place_of, plan_name};
use rules::kept_work::{self, PLACE, changed_work, kept_work};
use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;
use std::time::Duration;
use ui::device::{Keeping, Moment};
use ui::{Device, say, use_device, use_listening};

/// How the person's AI stands, before anything is asked of it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stand {
    /// It could not be read. The page opens all the same, and a press hears from the server what is in the way.
    #[default]
    Unknown,
    /// No computer with a plan is linked.
    NoPlan,
    /// One is, and it is off, or AIHawk does not run there.
    Off(AiPlan),
    SignedOut(AiPlan),
    /// The plan has nothing left for now.
    Limit(AiPlan),
    /// It takes work, and this plan does it.
    Ready(AiPlan),
}

impl Stand {
    pub fn of(status: &AiStatus) -> Self {
        if let Some(active) = status.active {
            return Self::Ready(match active {
                AiProviderId::ChatgptPlan => AiPlan::Chatgpt,
                AiProviderId::ClaudePlan => AiPlan::Claude,
            });
        }
        let mut linked = status
            .computers
            .iter()
            .filter(|one| is_offered(one.plan, &status.offered))
            .peekable();
        let Some(last) = linked.peek().map(|one| one.plan) else {
            return Self::NoPlan;
        };
        // The one that is on is the one they sit at.
        match linked.find(|one| one.online) {
            None => Self::Off(last),
            Some(one) => match one.state {
                PlanState::SignedOut => Self::SignedOut(one.plan),
                PlanState::Limit => Self::Limit(one.plan),
                PlanState::Ready => Self::Ready(one.plan),
            },
        }
    }

    /// Why nothing can be asked of it now. None when it can.
    pub fn words(self) -> Option<String> {
        match self {
            Self::Unknown | Self::Ready(_) => None,
            Self::NoPlan => Some("Connect your AI first.".into()),
            Self::Off(_) => Some("Your computer is not connected now.".into()),
            Self::SignedOut(plan) => Some(format!(
                "Your computer is signed out of {}. Sign in there.",
                plan_name(plan)
            )),
            Self::Limit(plan) => Some(format!("Your {} plan is at its limit for now.", plan_name(plan))),
        }
    }
}

/// How one thing goes that was asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Going {
    Working,
    Done,
    /// In the server's own words.
    Failed(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Work {
    /// None until the server has taken it.
    id: Option<TaskId>,
    asked: AiTaskInput,
    going: Going,
}

impl Work {
    fn is_moving(&self) -> bool {
        self.going == Going::Working
    }
}

fn is_under_way(work: &[Work], kind: AiTaskKind) -> bool {
    work.iter().any(|one| one.is_moving() && one.asked.kind() == kind)
}

/// Puts one press in. False when something of its kind is under way already, and then nothing changes. What was over of
/// that kind goes.
fn put_in(work: &mut Vec<Work>, asked: &[AiTaskInput]) -> bool {
    let Some(kind) = asked.first().map(AiTaskInput::kind) else {
        return false;
    };
    if is_under_way(work, kind) {
        return false;
    }
    work.retain(|one| one.asked.kind() != kind);
    work.extend(asked.iter().map(|asked| Work {
        id: None,
        asked: asked.clone(),
        going: Going::Working,
    }));
    true
}

/// What the server said to a task that was asked for just now. After a refusal the rest of the press is not asked for.
fn begin(work: &mut Vec<Work>, asked: &AiTaskInput, answer: &Result<AiTask, ApiError>) {
    let Some(at) = work.iter().position(|one| one.id.is_none() && one.asked == *asked) else {
        return;
    };
    match answer {
        Ok(task) => {
            work[at].id = Some(task.task_id.clone());
            work[at].going = going(task);
        }
        Err(refusal) => {
            work[at].going = Going::Failed(refusal.message.clone());
            work.retain(|one| one.id.is_some() || !one.is_moving() || one.asked.kind() != asked.kind());
        }
    }
}

fn going(task: &AiTask) -> Going {
    match task.state {
        AiTaskState::Waiting | AiTaskState::Working => Going::Working,
        AiTaskState::Done => Going::Done,
        AiTaskState::Failed => {
            let words = "Your AI could not do this. Try again.";
            Going::Failed(task.message.clone().unwrap_or_else(|| words.into()))
        }
    }
}

/// How a task goes now. True when it is over. Without an answer the next look tells, and a task nobody knows is long over.
fn move_on(work: &mut Vec<Work>, id: &TaskId, answer: &Result<AiTask, ApiError>) -> bool {
    match answer {
        Ok(task) => {
            let now = going(task);
            let is_over = now != Going::Working;
            let mine = work.iter_mut().filter(|one| one.id.as_ref() == Some(id));
            mine.for_each(|one| one.going = now.clone());
            is_over
        }
        Err(refusal) if refusal.code == "task_not_found" => {
            work.retain(|one| one.id.as_ref() != Some(id));
            true
        }
        Err(_) => false,
    }
}

/// What the person hears of a task that is over, at the page they are on. What went wrong stands where it was asked for.
fn news(work: &[Work], id: &TaskId, here: &str) -> Option<String> {
    let one = work.iter().find(|one| one.id.as_ref() == Some(id))?;
    let kind = one.asked.kind();
    match &one.going {
        Going::Failed(words) => (place_of(&one.asked).as_deref() != Some(here)).then(|| words.clone()),
        // The other half of the same press.
        Going::Done if kind == AiTaskKind::ScoreJobs && is_under_way(work, kind) => None,
        Going::Done => Some(done_words(kind).into()),
        Going::Working => None,
    }
}

static NOW: GlobalSignal<Option<AiNow>> = Signal::global(|| None);
static WORK: GlobalSignal<Vec<Work>> = Signal::global(Vec::new);
static FOLLOWER: GlobalSignal<Follower> = Signal::global(Follower::default);

/// The one that asks how the work goes: a second after it began, and then less and less often. It rests while nobody can
/// see the page.
#[derive(Default)]
struct Follower {
    is_there: bool,
    is_hidden: bool,
    /// How long until the next look, and how long after that one, in seconds.
    rest: f32,
    pause: f32,
}

const LONGEST_PAUSE: f32 = 10.0;

impl Follower {
    fn wake(&mut self) {
        self.rest = 0.0;
        self.pause = 1.0;
    }

    /// A second went by. True when it is time to look.
    fn is_time(&mut self) -> bool {
        self.rest -= 1.0;
        if self.is_hidden || self.rest > 0.0 {
            return false;
        }
        self.pause = (self.pause * 1.3).min(LONGEST_PAUSE);
        self.rest = self.pause;
        true
    }
}

fn follow(device: &Rc<dyn Device>) {
    FOLLOWER.write().wake();
    if FOLLOWER.peek().is_there || !WORK.peek().iter().any(Work::is_moving) {
        return;
    }
    FOLLOWER.write().is_there = true;
    let device = device.clone();
    spawn_forever(async move {
        loop {
            dioxus_timers::sleep(Duration::from_secs(1)).await;
            if !WORK.peek().iter().any(Work::is_moving) {
                FOLLOWER.write().is_there = false;
                return;
            }
            if FOLLOWER.write().is_time() {
                look(&*device).await;
            }
        }
    });
}

async fn look(device: &dyn Device) {
    let begun = |one: &Work| one.id.clone().filter(|_| one.is_moving());
    let moving: Vec<TaskId> = WORK.peek().iter().filter_map(begun).collect();
    for id in moving {
        let answer = ai_task(id.clone()).await.map_err(ApiError::from);
        // Drawn again only when something is new.
        let mut work = WORK.peek().clone();
        let is_over = move_on(&mut work, &id, &answer);
        if work != *WORK.peek() {
            *WORK.write() = work;
        }
        if is_over {
            keep(device, |kept| kept.retain(|one| one.task_id != id));
            let here = once(&history().current_route());
            let path = here.split(['?', '#']).next().unwrap_or_default();
            if let Some(words) = news(&WORK.peek(), &id, path) {
                say(words);
            }
        }
    }
}

/// Changes what this browser keeps of it. Another tab may have added to that.
fn keep(device: &dyn Device, change: impl FnOnce(&mut Vec<kept_work::AiWork>)) {
    if let Some(AiNow { who, .. }) = &*NOW.peek() {
        let kept = device.kept(PLACE, Keeping::Always);
        let kept = changed_work(kept.as_deref(), who.as_str(), change);
        device.keep(PLACE, Some(&kept), Keeping::Always);
    }
}

/// Goes on with what was asked for before this page was opened, or in another tab.
fn join(device: &Rc<dyn Device>) {
    let Some(who) = NOW.peek().as_ref().map(|now| now.who.clone()) else {
        return;
    };
    let kept = kept_work(device.kept(PLACE, Keeping::Always).as_deref(), who.as_str());
    let new: Vec<Work> = kept
        .into_iter()
        .filter(|kept| !WORK.peek().iter().any(|one| one.id.as_ref() == Some(&kept.task_id)))
        .map(|kept| Work {
            id: Some(kept.task_id),
            asked: kept.asked,
            going: Going::Working,
        })
        .collect();
    if !new.is_empty() {
        WORK.write().extend(new);
    }
    follow(device);
}

/// Reads again how the person's AI stands.
pub async fn look_again() {
    if let Ok(now) = ai_now().await
        && NOW.peek().as_ref() != Some(&now)
    {
        *NOW.write() = Some(now);
    }
}

/// It goes on when the page it was pressed on is left.
fn start(asked: Vec<AiTaskInput>, device: Rc<dyn Device>) {
    let mut work = WORK.peek().clone();
    if !put_in(&mut work, &asked) {
        return;
    }
    *WORK.write() = work;
    spawn_forever(async move {
        for input in asked {
            let answer = start_ai_task(input.clone()).await.map_err(ApiError::from);
            begin(&mut WORK.write(), &input, &answer);
            match answer {
                Ok(AiTask {
                    task_id,
                    state,
                    message,
                    ..
                }) => {
                    let begun = kept_work::AiWork {
                        task_id,
                        state,
                        message,
                        asked: input,
                    };
                    keep(&*device, |kept| {
                        kept.retain(|one| one.task_id != begun.task_id);
                        kept.push(begun);
                    });
                    follow(&device);
                }
                Err(refusal) => {
                    match refusal.code.as_str() {
                        "signed_out" => device.open(&sign_in_here()),
                        // The page believed something else.
                        "no_ai" => look_again().await,
                        _ => {}
                    }
                    return;
                }
            }
        }
    });
}

/// What a page asks of the person's AI, and how it goes.
#[derive(Clone, Copy, PartialEq)]
pub struct Ai {
    pub stand: Stand,
    start: Callback<Vec<AiTaskInput>>,
}

impl Ai {
    /// The name of the plan that does the work, when one can take it now: "ChatGPT", for "Score 7 with ChatGPT".
    pub fn plan(self) -> Option<&'static str> {
        match self.stand {
            Stand::Ready(plan) => Some(plan_name(plan)),
            _ => None,
        }
    }

    /// Asks for all of one press, which is of one kind. Nothing happens while something of that kind is under way. What is
    /// refused at once stands in [`Ai::going`] too.
    pub fn start(self, asked: impl IntoIterator<Item = AiTaskInput>) {
        self.start.call(asked.into_iter().collect());
    }

    /// Whether something of this kind is under way, whatever it is about.
    pub fn is_busy(self, kind: AiTaskKind) -> bool {
        is_under_way(&WORK.read(), kind)
    }

    /// What is under way now, here or since before this page was opened.
    pub fn under_way(self) -> Vec<AiTaskInput> {
        let work = WORK.read();
        let moving = work.iter().filter(|one| one.is_moving());
        moving.map(|one| one.asked.clone()).collect()
    }

    /// How that goes which was asked for about something. Of several it is under way while one is, and failed when one did.
    /// None when nothing was asked for in this visit.
    pub fn going(self, is_it: impl Fn(&AiTaskInput) -> bool) -> Option<Going> {
        let work = WORK.read();
        let rank = |one: &&Work| match one.going {
            Going::Working => 2,
            Going::Failed(_) => 1,
            Going::Done => 0,
        };
        let most = work.iter().filter(|one| is_it(&one.asked)).max_by_key(rank);
        most.map(|one| one.going.clone())
    }
}

/// The person's AI, for a page that asks something of it. It is read with the page, and one that cannot be read does not
/// keep the page from opening.
pub fn use_ai_work() -> Result<Ai, Loading> {
    let device = use_device();
    let read = use_loader(|| async { Ok::<_, Refusal>(ai_now().await.ok()) });
    let pressed = device.clone();
    let start = use_callback(move |asked| start(asked, pressed.clone()));

    let joins = device.clone();
    let loaded = read.as_ref().ok().and_then(|read| read.read().clone());
    let first = loaded.clone();
    use_effect(use_reactive!(|loaded| {
        if let Some(now) = loaded {
            if NOW.peek().as_ref() != Some(&now) {
                *NOW.write() = Some(now);
            }
            join(&joins);
        }
    }));
    let sees = device.clone();
    let moment = use_callback(move |moment| {
        match moment {
            Moment::Hidden => FOLLOWER.write().is_hidden = true,
            Moment::Seen | Moment::Online => {
                FOLLOWER.write().is_hidden = false;
                join(&sees);
                // They may come from the terminal, where they just mended it.
                spawn(look_again());
            }
            Moment::Leaving => {}
        }
        true
    });
    use_listening(move |device| device.on_moment(moment));

    // Known from the page before this one, it is not waited for.
    let now = NOW.read().clone().or(first);
    let stand = match (now, read) {
        (Some(now), _) => Stand::of(&now.status),
        (None, Ok(_)) => Stand::Unknown,
        (None, Err(waits)) => return Err(waits),
    };
    Ok(Ai { stand, start })
}

/// Calls `then` once for each task of this kind that is done, to show what came of it. One that was done when the page was
/// opened is told as well.
pub fn use_when_done(kind: AiTaskKind, mut then: impl FnMut(AiTaskInput) + 'static) {
    let seen = use_hook(|| Rc::new(RefCell::new(HashSet::new())));
    use_effect(move || {
        let work = WORK.read().clone();
        let done = work
            .into_iter()
            .filter(|one| one.going == Going::Done && one.asked.kind() == kind);
        for one in done {
            if one.id.is_some_and(|id| seen.borrow_mut().insert(id)) {
                then(one.asked);
            }
        }
    });
}

/// Why the person's AI did not do it, or cannot do it now, with the way to where they mend it. Without a resume, that is
/// what is missing.
#[component]
pub fn AiTrouble(#[props(into)] words: String, #[props(default)] no_resume: bool) -> Element {
    let (to, name) = if no_resume {
        ("/profile", "Add your resume")
    } else {
        ("/ai", "Look at Your AI")
    };
    rsx! {
        div { role: "alert",
            p { class: "wrong",
                "{words} "
                Link { class: "link", to, "{name}" }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use contract::{Computer, Offered};
    use rules::ai_work::score_tasks;

    fn computer(plan: AiPlan, online: bool, state: PlanState) -> Computer {
        Computer {
            computer_id: plan.as_str().into(),
            name: "laptop".into(),
            online,
            last_seen_at: None,
            plan,
            state,
        }
    }

    fn stand(active: Option<AiProviderId>, computers: Vec<Computer>, claude: bool) -> Stand {
        Stand::of(&AiStatus {
            active,
            computers,
            offered: Offered { chatgpt: true, claude },
        })
    }

    #[test]
    fn it_says_what_is_in_the_way_of_the_computer_they_sit_at() {
        use AiPlan::{Chatgpt, Claude};
        use PlanState::{Limit, Ready, SignedOut};
        let works = vec![computer(Chatgpt, false, Ready), computer(Claude, true, Ready)];
        let now = stand(Some(AiProviderId::ClaudePlan), works, true);
        assert_eq!((now, now.words()), (Stand::Ready(Claude), None));

        assert_eq!(stand(None, vec![], true), Stand::NoPlan);
        // Linked, on a plan this site takes no work from.
        assert_eq!(stand(None, vec![computer(Claude, true, Ready)], false), Stand::NoPlan);
        let off = vec![computer(Claude, false, Limit), computer(Chatgpt, false, Ready)];
        assert_eq!(stand(None, off, true), Stand::Off(Claude));
        let one_on = vec![computer(Claude, false, Ready), computer(Chatgpt, true, SignedOut)];
        let now = stand(None, one_on, true);
        assert_eq!(now, Stand::SignedOut(Chatgpt));
        assert_eq!(
            now.words().as_deref(),
            Some("Your computer is signed out of ChatGPT. Sign in there.")
        );
        let full = stand(None, vec![computer(Claude, true, Limit)], true);
        assert_eq!(
            full.words().as_deref(),
            Some("Your Claude plan is at its limit for now.")
        );
    }

    fn scores(count: usize) -> Vec<AiTaskInput> {
        let ids: Vec<_> = (0..count).map(|at| format!("lst_{at}").into()).collect();
        score_tasks(&ids).collect()
    }

    fn tailor(listing: &str) -> AiTaskInput {
        AiTaskInput::TailorResume {
            listing_id: listing.into(),
        }
    }

    fn task(id: &str, state: AiTaskState, message: Option<&str>) -> Result<AiTask, ApiError> {
        Ok(AiTask {
            task_id: id.into(),
            kind: AiTaskKind::ScoreJobs,
            state,
            message: message.map(Into::into),
        })
    }

    fn all_begun(asked: &[AiTaskInput]) -> Vec<Work> {
        let mut work = Vec::new();
        assert!(put_in(&mut work, asked));
        for (at, one) in asked.iter().enumerate() {
            begin(&mut work, one, &task(&format!("tsk_{at}"), AiTaskState::Waiting, None));
        }
        work
    }

    #[test]
    fn a_second_press_starts_nothing_until_all_of_the_first_is_over() {
        let mut work = Vec::new();
        assert!(!put_in(&mut work, &[]), "of nothing");
        assert!(put_in(&mut work, &scores(20)));
        // Before the server has answered, and after.
        assert!(!put_in(&mut work, &scores(1)));
        for (at, one) in scores(20).iter().enumerate() {
            begin(&mut work, one, &task(&format!("tsk_{at}"), AiTaskState::Waiting, None));
        }
        assert!(!put_in(&mut work, &scores(1)));
        assert_eq!(work.len(), 2);
        assert!(put_in(&mut work, &[tailor("lst_1")]), "another kind goes beside it");
        assert!(!put_in(&mut work, &[tailor("lst_2")]));

        assert!(move_on(
            &mut work,
            &"tsk_0".into(),
            &task("tsk_0", AiTaskState::Done, None)
        ));
        assert!(!put_in(&mut work, &scores(1)), "half of it is under way");
        assert!(move_on(
            &mut work,
            &"tsk_1".into(),
            &task("tsk_1", AiTaskState::Failed, Some("No."))
        ));
        assert!(put_in(&mut work, &scores(1)));
        assert_eq!(work.len(), 2, "what was over is gone, and the resume is not");
    }

    #[test]
    fn what_is_refused_at_once_says_why_and_the_rest_is_not_asked_for() {
        let asked = scores(20);
        let mut work = Vec::new();
        put_in(&mut work, &asked);
        put_in(&mut work, &[tailor("lst_1")]);
        begin(&mut work, &asked[0], &task("tsk_0", AiTaskState::Waiting, None));
        begin(
            &mut work,
            &asked[1],
            &Err(ApiError::new(429, "too_many_tasks", "Later.")),
        );
        let goes: Vec<_> = work.iter().map(|one| one.going.clone()).collect();
        assert_eq!(goes, [Going::Working, Going::Failed("Later.".into()), Going::Working]);

        let mut work = Vec::new();
        put_in(&mut work, &asked);
        begin(
            &mut work,
            &asked[0],
            &Err(ApiError::new(409, "no_ai", "Connect your AI first.")),
        );
        assert_eq!(work.len(), 1);
        assert!(
            !is_under_way(&work, AiTaskKind::ScoreJobs),
            "nothing blocks the next press"
        );
    }

    #[test]
    fn a_look_that_brings_no_answer_changes_nothing_and_a_task_nobody_knows_is_over() {
        let mut work = all_begun(&scores(1));
        let before = work.clone();
        for refusal in [ApiError::new(0, "unreached", ""), ApiError::new(503, "unavailable", "")] {
            assert!(!move_on(&mut work, &"tsk_0".into(), &Err(refusal)));
        }
        assert!(!move_on(
            &mut work,
            &"tsk_0".into(),
            &task("tsk_0", AiTaskState::Working, None)
        ));
        assert_eq!(work, before);
        assert!(move_on(
            &mut work,
            &"tsk_0".into(),
            &Err(ApiError::new(404, "task_not_found", ""))
        ));
        assert!(work.is_empty());
    }

    #[test]
    fn the_end_is_told_once_and_what_failed_everywhere_but_where_it_stands() {
        let (first, second) = ("tsk_0".into(), "tsk_1".into());
        let mut work = all_begun(&scores(20));
        assert_eq!(news(&work, &first, "/inbox"), None);
        move_on(&mut work, &first, &task("tsk_0", AiTaskState::Done, None));
        assert_eq!(news(&work, &first, "/inbox"), None, "the other half is under way");
        move_on(&mut work, &second, &task("tsk_1", AiTaskState::Done, None));
        assert_eq!(
            news(&work, &second, "/jobs").as_deref(),
            Some("Your AI has scored the jobs.")
        );

        move_on(
            &mut work,
            &second,
            &task("tsk_1", AiTaskState::Failed, Some("At its limit.")),
        );
        assert_eq!(news(&work, &second, "/inbox").as_deref(), Some("At its limit."));
        assert_eq!(news(&work, &second, "/jobs"), None);
    }

    #[test]
    fn it_looks_less_and_less_often_and_not_while_nobody_sees_the_page() {
        let mut follower = Follower::default();
        follower.wake();
        let looks = |follower: &mut Follower, seconds: usize| (0..seconds).filter(|_| follower.is_time()).count();
        assert_eq!(looks(&mut follower, 1), 1, "a second after it began");
        assert!((8..20).contains(&looks(&mut follower, 60)));
        assert_eq!(looks(&mut follower, 100), 10);
        follower.is_hidden = true;
        assert_eq!(looks(&mut follower, 100), 0);
        follower.is_hidden = false;
        assert_eq!(looks(&mut follower, 1), 1, "at once when they are back");
    }
}
