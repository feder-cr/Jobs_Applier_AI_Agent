//! How well the jobs fit, as the person's own AI judges it: the button that asks for it, how it goes, and the way to it for
//! those who have none connected.
use crate::pages::ai::work::Ai;
use contract::{AiTaskInput, AiTaskKind, ListingId};
use dioxus::prelude::*;
use rules::ai_work::score_tasks;
use rules::links::{SCORE_WORDS, hand_off};
use rules::words::plural;
use ui::{Button, ButtonLink, CopyButton, Dialog, Look, Mark, Size, State};

fn count(asked: &[AiTaskInput]) -> usize {
    asked
        .iter()
        .map(|one| match one {
            AiTaskInput::ScoreJobs { listing_ids } => listing_ids.len(),
            _ => 0,
        })
        .sum()
}

/// Over the list: by what the jobs were compared, and the way to have the person's own AI judge them too.
#[component]
pub fn Judged(
    /// They were compared with the resume in the account.
    is_compared: bool,
    /// Those that one press asks for.
    listings: Vec<ListingId>,
    ai: Option<Ai>,
    /// The scores are made and on their way here. Until they are, nobody pays for more.
    landing: bool,
    onask: EventHandler<()>,
) -> Element {
    let Some(ai) = ai else { return rsx! {} };
    let scoring = count(&ai.under_way());
    if scoring == 0 && !landing && listings.is_empty() {
        return rsx! {};
    }
    rsx! {
        div { class: "list-note judged",
            span { role: "status",
                if scoring > 0 {
                    State { mark: Mark::Work, "Your AI scores {plural(scoring as i64, \"job\")}" }
                } else if landing {
                    State { mark: Mark::Work, "Getting what your AI made" }
                } else if is_compared {
                    "Compared by plain rules"
                }
            }
            if scoring == 0 && !landing {
                Button {
                    look: Look::Bare,
                    size: Size::Small,
                    busy: ai.is_busy(AiTaskKind::ScoreJobs).then_some("Scoring"),
                    onclick: {
                        let listings = listings.clone();
                        move |_| if ai.plan().is_some() { ai.start(score_tasks(&listings)) } else { onask.call(()) }
                    },
                    "Score {listings.len()} with {ai.plan().unwrap_or(\"your AI\")}"
                }
            }
        }
    }
}

/// For someone whose AI cannot take work now: how it can, and how their Claude does the same in its own app.
#[component]
pub fn ScoreElsewhere(open: bool, stands: Option<String>, onclose: EventHandler<()>) -> Element {
    let claude = hand_off(SCORE_WORDS);
    rsx! {
        Dialog {
            id: "score",
            open,
            title: "Score with your AI",
            onclose,
            onsubmit: onclose,
            foot: rsx! {
                ButtonLink { to: "/ai", look: Look::Main, size: Size::Big, "data-start": "true", "Look at Your AI" }
                Button { look: Look::Bare, size: Size::Big, onclick: move |_| onclose.call(()), "Not now" }
            },
            p {
                "Your own AI reads your resume and these jobs, and says how well each one fits. "
                {stands}
            }
            div {
                h3 { "Claude can do it in its own app" }
                p {
                    "It reads your resume and the jobs through AIHawk there, and its scores show up here. For that, AIHawk \
                     has to be "
                    Link { class: "link", to: "/connect#claude", "connected to Claude" }
                    " once."
                }
                div { class: "btns",
                    if let Some(app) = claude.claude_desktop {
                        a { class: "btn", href: "{app}", "Open Claude" }
                    }
                    if let Some(code) = claude.claude_code {
                        a { class: "btn", href: "{code}", "Open Claude Code" }
                    }
                    CopyButton { words: claude.copy, name: "Copy the words" }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_jobs_of_one_press_are_counted_together() {
        let ids: Vec<_> = (0..12).map(|id| ListingId::new(format!("job{id}"))).collect();
        let mut asked: Vec<_> = score_tasks(&ids).collect();
        assert_eq!(asked.len(), 2);
        asked.push(AiTaskInput::TailorResume {
            listing_id: ListingId::new("another"),
        });
        assert_eq!(count(&asked), 12);
    }
}
