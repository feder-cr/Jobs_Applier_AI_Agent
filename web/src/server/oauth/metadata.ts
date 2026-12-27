// What an app reads to find out how to be let in: RFC 9728 for the MCP server, RFC 8414 for who lets it in.
import { env } from "../env";

/** The one thing an app can be let in for. What that covers is what the tools at /mcp do. */
export const SCOPE = "jobs:prepare";

/** Compared letter by letter by the apps, so it is the same here, in the metadata and in every answer. */
export const issuer = () => new URL(env().SITE_URL).origin;
export const mcpUrl = () => `${issuer()}/mcp`;
export const resourceMetadataUrl = () => `${issuer()}/.well-known/oauth-protected-resource/mcp`;

export const protectedResource = () => ({
  resource: mcpUrl(),
  authorization_servers: [issuer()],
  scopes_supported: [SCOPE],
  bearer_methods_supported: ["header"],
  resource_name: "AIHawk",
  resource_documentation: `${issuer()}/connect`,
});

export const authorizationServer = () => ({
  issuer: issuer(),
  authorization_endpoint: `${issuer()}/oauth/authorize`,
  token_endpoint: `${issuer()}/oauth/token`,
  registration_endpoint: `${issuer()}/oauth/register`,
  // Claude and ChatGPT ask for a refresh token only where they see offline_access.
  scopes_supported: [SCOPE, "offline_access"],
  response_types_supported: ["code"],
  response_modes_supported: ["query"],
  grant_types_supported: ["authorization_code", "refresh_token"],
  token_endpoint_auth_methods_supported: ["none"],
  code_challenge_methods_supported: ["S256"],
  client_id_metadata_document_supported: true,
  authorization_response_iss_parameter_supported: true,
  service_documentation: `${issuer()}/connect`,
});
