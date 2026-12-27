-- Apps such as Claude and ChatGPT that a person let in through /oauth/authorize. Each has a line of its own among the
-- person's devices, and signing it out there ends everything below. The key of that line is nobody's: an app comes with
-- a token from here, which opens the tools at /mcp and nothing else.
ALTER TABLE device_keys DROP CONSTRAINT device_keys_scope_check;
ALTER TABLE device_keys ADD CONSTRAINT device_keys_scope_check CHECK (scope IN ('person', 'computer', 'agent'));

CREATE TABLE oauth_codes (
  hash bytea PRIMARY KEY,
  person_id uuid NOT NULL REFERENCES people ON DELETE CASCADE,
  client_id text NOT NULL,
  client_name text NOT NULL,
  redirect_uri text NOT NULL,
  code_challenge text NOT NULL,
  expires_at timestamptz NOT NULL
);

CREATE TABLE oauth_tokens (
  hash bytea PRIMARY KEY,
  key_id uuid NOT NULL REFERENCES device_keys ON DELETE CASCADE,
  kind text NOT NULL CHECK (kind IN ('access', 'refresh')),
  client_id text NOT NULL,
  -- A refresh token is kept a while after its one use, because a second use says that someone else has it too.
  used_at timestamptz,
  expires_at timestamptz NOT NULL
);
CREATE INDEX oauth_tokens_key ON oauth_tokens (key_id);
