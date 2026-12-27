//! AI apps that a person lets in, over OAuth and MCP.
#![expect(unused_variables, reason = "what is `todo!()` is still to be written")]

use crate::people::Person;
use crate::{Result, Server};

/// The person who let this app in, or None when the token is unknown, over or signed out.
pub async fn find_agent(server: &Server, token: &str) -> Result<Option<Person>> {
    todo!()
}

/// For the schedule: what is over leaves nothing behind, and an app that cannot come back leaves the list of devices.
pub async fn sweep_agents(server: &Server) -> Result<()> {
    todo!()
}
