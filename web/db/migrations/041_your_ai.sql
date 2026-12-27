-- What a person's own AI worked out for them, and how it is reached. None of the resume or the forms it read is here.

CREATE TABLE job_scores (
  person_id uuid NOT NULL REFERENCES people ON DELETE CASCADE,
  listing_id text NOT NULL,
  content bytea NOT NULL, -- sealed JSON, because the reason speaks of the resume
  scored_at timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY (person_id, listing_id)
);
CREATE INDEX job_scores_newest ON job_scores (person_id, scored_at DESC);

CREATE TABLE answer_drafts (
  application_id uuid NOT NULL REFERENCES applications ON DELETE CASCADE,
  field_id text NOT NULL,
  content bytea NOT NULL, -- sealed JSON
  PRIMARY KEY (application_id, field_id)
);

CREATE TABLE ai_keys (
  person_id uuid NOT NULL REFERENCES people ON DELETE CASCADE,
  provider text NOT NULL CHECK (provider IN ('openrouter', 'orcarouter', 'anthropic', 'openai')),
  key bytea NOT NULL, -- sealed
  last_four text NOT NULL,
  problem text, -- what went wrong the last time it was used, in words
  added_at timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY (person_id, provider)
);

CREATE TABLE ai_tasks (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  person_id uuid NOT NULL REFERENCES people ON DELETE CASCADE,
  input jsonb NOT NULL, -- which jobs, or which application
  provider text NOT NULL,
  state text NOT NULL DEFAULT 'waiting' CHECK (state IN ('waiting', 'working', 'done', 'failed')),
  message text,
  tries integer NOT NULL DEFAULT 0,
  -- When it may be taken. Whoever takes it moves this ahead, so a task whose server went away is taken again.
  due_at timestamptz NOT NULL DEFAULT now(),
  computer_id uuid REFERENCES device_keys ON DELETE SET NULL,
  created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX ai_tasks_person ON ai_tasks (person_id, created_at);
CREATE INDEX ai_tasks_due ON ai_tasks (due_at) WHERE state IN ('waiting', 'working');

-- A computer with a key of the scope `computer`, once it has said hello.
CREATE TABLE ai_computers (
  key_id uuid PRIMARY KEY REFERENCES device_keys ON DELETE CASCADE,
  chatgpt text NOT NULL CHECK (chatgpt IN ('ready', 'signed_out', 'limit')),
  tasks_version integer NOT NULL,
  seen_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE link_codes (
  secret bytea PRIMARY KEY, -- the hash of what the computer asks with
  code text NOT NULL UNIQUE, -- what the person types
  device text NOT NULL,
  place text,
  person_id uuid REFERENCES people ON DELETE CASCADE, -- once they said yes
  created_at timestamptz NOT NULL DEFAULT now()
);
