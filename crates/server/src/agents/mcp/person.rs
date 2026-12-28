use contract::{
    ListingId, MessageDetail, MessageId, MessagePage, MissingPart, PageInput, Profile, Reply, ResumeChange,
    ResumeDocument,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::agent::Agent;
use super::tools::{Effect, ThisJob, Tool, paged};
use crate::agents::first;

const LONGEST_MESSAGE: usize = 20_000;

#[derive(Deserialize, JsonSchema)]
pub struct GetProfile {}

#[derive(Serialize, JsonSchema)]
pub struct ProfileThere {
    #[serde(flatten)]
    profile: Profile,
    /// Where the person changes or approves it.
    page: String,
}

impl Tool for GetProfile {
    const NAME: &str = "get_profile";
    const TITLE: &str = "Read the profile";
    const DESCRIPTION: &str = "Reads the person's details, what they look for, where employers write to them, and what \
        is still missing before they can apply. They change their details on the website.";
    const EFFECT: Effect = Effect::Read;
    type Gives = ProfileThere;

    async fn run(self, agent: &Agent) -> Reply<(String, ProfileThere)> {
        let profile = agent.api.profile().await?;
        let page = agent.page("/profile");
        let missing: Vec<_> = profile.ready.missing.iter().copied().map(MissingPart::as_str).collect();
        let says = if missing.is_empty() && profile.ready.to_check {
            format!(
                "They can apply. Many forms also ask for work and education, and those go along once the person has checked them at {page}."
            )
        } else if missing.is_empty() {
            "Everything an application needs is there.".into()
        } else {
            let missing = missing.join(", ");
            format!("Before they can apply, the person adds this at {page}: {missing}.")
        };
        Ok((says, ProfileThere { profile, page }))
    }
}

#[derive(Deserialize, JsonSchema)]
pub struct GetResumeText {}

#[derive(Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ResumeRead {
    file_name: String,
    text: String,
    document: ResumeDocument,
}

impl Tool for GetResumeText {
    const NAME: &str = "get_resume_text";
    const TITLE: &str = "Read the resume";
    const DESCRIPTION: &str = "Reads the resume that goes with applications: its text, and the same in fields as \
        document, which is what propose_tailored_resume starts from.";
    const EFFECT: Effect = Effect::Read;
    type Gives = ResumeRead;

    async fn run(self, agent: &Agent) -> Reply<(String, ResumeRead)> {
        let resume = agent.resume_text().await?;
        let document = agent.api.resume().await?;
        let says = if resume.text.is_empty() {
            "This resume is a picture and has no text.".into()
        } else {
            format!("The resume is {}.", resume.file_name)
        };
        let read = ResumeRead {
            file_name: resume.file_name,
            text: resume.text,
            document,
        };
        Ok((says, read))
    }
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ProposeTailoredResume {
    listing_id: ThisJob,
    document: ResumeDocument,
}

#[derive(Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ResumeProposed {
    listing_id: ThisJob,
    changes: Vec<ResumeChange>,
    /// Where the person changes or approves it.
    page: String,
}

impl Tool for ProposeTailoredResume {
    const NAME: &str = "propose_tailored_resume";
    const TITLE: &str = "Propose a resume for one job";
    const DESCRIPTION: &str = "Keeps a version of the resume for one job as a proposal, which the person reads and \
        approves on the website. Start from document in get_resume_text and send all of it back, changed: reorder, \
        shorten and reword what is there. Every employer, title, date, degree, skill and number has to be in the \
        resume already, or the proposal is refused and says where.";
    const EFFECT: Effect = Effect::Add;
    type Gives = ResumeProposed;

    async fn run(self, agent: &Agent) -> Reply<(String, ResumeProposed)> {
        let listing: &ListingId = &self.listing_id.0;
        let changes = agent.api.propose_resume(listing, self.document).await?.changes;
        let says = "Kept as a proposal. It goes with the application once the person approves it.";
        let proposed = ResumeProposed {
            listing_id: self.listing_id,
            changes,
            page: agent.page("/jobs"),
        };
        Ok((says.into(), proposed))
    }
}

#[derive(Deserialize, JsonSchema)]
#[serde(transparent)]
#[schemars(transform = paged)]
pub struct ListMessages(PageInput);

impl Tool for ListMessages {
    const NAME: &str = "list_messages";
    const TITLE: &str = "List messages";
    const DESCRIPTION: &str = "Lists what employers wrote to the person's AIHawk inbox, newest first.";
    const EFFECT: Effect = Effect::Read;
    const FROM_COMPANIES: bool = true;
    type Gives = MessagePage;

    async fn run(self, agent: &Agent) -> Reply<(String, MessagePage)> {
        let page = agent.api.messages(self.0).await?;
        let says = match page.messages.len() {
            0 => "There are no messages.".into(),
            1 => "1 message.".into(),
            n => format!("{n} messages."),
        };
        Ok((says, page))
    }
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ReadMessage {
    /// The messageId from list_messages.
    #[schemars(length(min = 1, max = 400))]
    message_id: MessageId,
}

impl Tool for ReadMessage {
    const NAME: &str = "read_message";
    const TITLE: &str = "Read a message";
    const DESCRIPTION: &str = "Reads one message of the AIHawk inbox.";
    const EFFECT: Effect = Effect::Read;
    const FROM_COMPANIES: bool = true;
    type Gives = MessageDetail;

    async fn run(self, agent: &Agent) -> Reply<(String, MessageDetail)> {
        let mut read = agent.api.message(&self.message_id).await?;
        read.text = first(&read.text, LONGEST_MESSAGE).to_owned();
        let from = read.message.from_name.as_ref().unwrap_or(&read.message.from);
        Ok((format!("From {from}."), read))
    }
}
