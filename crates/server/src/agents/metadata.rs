//! What an app reads to find out how to be let in: RFC 9728 for the MCP server, RFC 8414 for who lets it in.

use serde_json::{Value, json};
use url::Url;

use crate::Server;

/// The one thing an app can be let in for. What that covers is what the tools at `/mcp` do.
pub(super) const SCOPE: &str = "jobs:prepare";

/// Compared letter by letter by the apps, so it is the same here, in the metadata and in every answer.
pub(super) fn issuer(server: &Server) -> String {
    server.settings.site_url.origin().ascii_serialization()
}

pub(super) fn mcp_url(server: &Server) -> String {
    format!("{}/mcp", issuer(server))
}

pub(super) fn is_ours(server: &Server, resource: &str) -> bool {
    Url::parse(resource).is_ok_and(|resource| resource.as_str() == mcp_url(server))
}

pub(super) fn resource_metadata_url(server: &Server) -> String {
    format!("{}/.well-known/oauth-protected-resource/mcp", issuer(server))
}

/// What `/.well-known/oauth-protected-resource` says, and the same with `/mcp` behind it, where RFC 9728 puts it. Some
/// apps look only one level up.
pub fn protected_resource(server: &Server) -> Value {
    let site = issuer(server);
    json!({
        "resource": mcp_url(server),
        "authorization_servers": [&site],
        "scopes_supported": [SCOPE],
        "bearer_methods_supported": ["header"],
        "resource_name": "AIHawk",
        "resource_documentation": format!("{site}/connect"),
    })
}

/// What `/.well-known/oauth-authorization-server` says.
pub fn authorization_server(server: &Server) -> Value {
    let site = issuer(server);
    json!({
        "issuer": &site,
        "authorization_endpoint": format!("{site}/oauth/authorize"),
        "token_endpoint": format!("{site}/oauth/token"),
        "registration_endpoint": format!("{site}/oauth/register"),
        // Claude and ChatGPT ask for a refresh token only where they see offline_access.
        "scopes_supported": [SCOPE, "offline_access"],
        "response_types_supported": ["code"],
        "response_modes_supported": ["query"],
        "grant_types_supported": ["authorization_code", "refresh_token"],
        "token_endpoint_auth_methods_supported": ["none"],
        "code_challenge_methods_supported": ["S256"],
        "client_id_metadata_document_supported": true,
        "authorization_response_iss_parameter_supported": true,
        "service_documentation": format!("{site}/connect"),
    })
}
