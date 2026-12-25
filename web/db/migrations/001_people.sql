-- "sealed" columns are encrypted for their owner by src/server/crypto.ts, so a copy of the database alone shows no key,
-- resume or answer.
CREATE TABLE people (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  email text NOT NULL, -- as they typed it last, in small letters
  mailbox text NOT NULL UNIQUE, -- the inbox behind it: j.doe+jobs@gmail.com and jdoe@gmail.com are one person
  spent integer NOT NULL DEFAULT 0 CHECK (spent >= 0), -- applications taken from what is free and what was bought
  terms_version text NOT NULL,
  terms_accepted_at timestamptz NOT NULL DEFAULT now(),
  delete_due_at timestamptz, -- while a deletion still has to be finished: when to ask for it again
  told_at timestamptz, -- when they last had an email that a company wrote
  created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX people_created ON people (created_at);
CREATE INDEX people_delete_due ON people (delete_due_at) WHERE delete_due_at IS NOT NULL;

-- A code that was emailed and not used yet.
CREATE TABLE sign_ins (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  email text NOT NULL,
  code bytea NOT NULL, -- a keyed hash
  tries integer NOT NULL DEFAULT 0,
  expires_at timestamptz NOT NULL
);
CREATE INDEX sign_ins_ended ON sign_ins (expires_at);

-- One per signed-in browser, terminal, agent or linked computer. Revoking a key deletes its row.
CREATE TABLE device_keys (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  person_id uuid NOT NULL REFERENCES people ON DELETE CASCADE,
  hash bytea NOT NULL UNIQUE,
  scope text NOT NULL CHECK (scope IN ('person', 'computer')),
  device text NOT NULL,
  created_at timestamptz NOT NULL DEFAULT now(),
  last_used_at timestamptz
);
CREATE INDEX device_keys_person ON device_keys (person_id, created_at DESC);

-- The exact PDFs, kept because sending an application again must send the same bytes.
CREATE TABLE resume_versions (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  person_id uuid NOT NULL REFERENCES people ON DELETE CASCADE,
  file_name text NOT NULL,
  bytes integer NOT NULL,
  sha256 bytea NOT NULL, -- of the PDF before it was sealed
  pdf bytea NOT NULL, -- sealed
  created_at timestamptz NOT NULL DEFAULT now(),
  UNIQUE (person_id, sha256)
);
-- Sealed bytes do not compress, so Postgres need not try.
ALTER TABLE resume_versions ALTER COLUMN pdf SET STORAGE EXTERNAL;

CREATE TABLE profiles (
  person_id uuid PRIMARY KEY REFERENCES people ON DELETE CASCADE,
  details bytea, -- sealed JSON
  search jsonb,
  resume_version_id uuid REFERENCES resume_versions ON DELETE SET NULL,
  inbox_address text, -- where companies write to, made with the first application
  updated_at timestamptz NOT NULL DEFAULT now()
);

-- Unlogged: counts of a minute or an hour are worth no write-ahead log, and may be lost in a crash.
CREATE UNLOGGED TABLE rate_limits (
  key text PRIMARY KEY,
  count integer NOT NULL,
  ends_at timestamptz NOT NULL
);
CREATE INDEX rate_limits_ended ON rate_limits (ends_at);
