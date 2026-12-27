use std::sync::Arc;

use contract::{AgentApi, Reply};

use crate::agents::oauth::issuer;
use crate::ai::{ResumeText, resume_text};
use crate::people::Person;
use crate::{Server, told};

/// What a tool is given to work with. It is the [`AgentApi`] and not the one of the person, so that no tool can send an
/// application, approve or answer one, or buy anything, whatever is added later.
pub struct Agent {
    pub api: AgentApi,
    server: Server,
    person: Person,
}

impl Agent {
    pub fn new(server: &Server, person: Person) -> Self {
        Self {
            api: AgentApi::new(Arc::new(server.api_for(person.clone()))),
            server: server.clone(),
            person,
        }
    }

    pub async fn resume_text(&self) -> Reply<ResumeText> {
        told("resume_text", resume_text(&self.server, &self.person).await)
    }

    /// The address of the site, without a path.
    pub fn site(&self) -> String {
        issuer(&self.server)
    }

    /// The address of a page of the site.
    pub fn page(&self, path: &str) -> String {
        self.site() + path
    }
}
