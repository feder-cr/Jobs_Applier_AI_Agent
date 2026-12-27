-- One row per attempt to apply to one job, written and committed before the call it describes.
CREATE TABLE applications (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  person_id uuid NOT NULL REFERENCES people ON DELETE CASCADE,
  request_id uuid NOT NULL, -- the person's one yes
  job_key text NOT NULL, -- 'listing:<listingId>' or 'url:<jobUrl>'
  listing_id text,
  job_url text,
  title text, -- with company, copied when applying: what comes later has neither
  company text,
  review boolean NOT NULL,
  idempotency_key uuid NOT NULL UNIQUE DEFAULT gen_random_uuid(),
  request bytea NOT NULL, -- sealed JSON: the exact body without the PDF
  resume_version_id uuid REFERENCES resume_versions,
  state text NOT NULL DEFAULT 'accepting' CHECK (state IN ('accepting', 'accepted', 'refused')),
  refusal_code text,
  counted boolean NOT NULL DEFAULT true, -- whether it is in people.spent
  sent_id text UNIQUE, -- the name the API gave it
  status text, -- the API's word for it, without a CHECK: one it adds later counts as under way
  last_event_id text,
  last_event_at timestamptz,
  event bytea, -- sealed JSON: the last event without its short-lived links and the open form
  review_id text,
  review_expires_at timestamptz,
  question_count integer NOT NULL DEFAULT 0,
  blocks_job boolean NOT NULL DEFAULT true, -- false once refused, or failed so that a new attempt is safe
  submitted_at timestamptz,
  next_read_at timestamptz,
  reads integer NOT NULL DEFAULT 0,
  created_at timestamptz NOT NULL DEFAULT now(),
  updated_at timestamptz NOT NULL DEFAULT now(),
  UNIQUE (person_id, request_id, job_key),
  CHECK (state <> 'accepted' OR sent_id IS NOT NULL)
);
-- What makes it impossible to apply twice to one job for one person.
CREATE UNIQUE INDEX applications_one_live_attempt ON applications (person_id, job_key) WHERE blocks_job;
CREATE INDEX applications_list ON applications (person_id, created_at DESC, id DESC);
CREATE INDEX applications_due ON applications (next_read_at) WHERE next_read_at IS NOT NULL;

-- Edits the person made and has not sent, for the form named by review_id.
CREATE TABLE review_drafts (
  application_id uuid PRIMARY KEY REFERENCES applications ON DELETE CASCADE,
  review_id text NOT NULL,
  content bytea NOT NULL, -- sealed JSON: the edits, and the form they were made on
  updated_at timestamptz NOT NULL DEFAULT now()
);

-- Who approved or rejected exactly what.
CREATE TABLE review_decisions (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  application_id uuid NOT NULL REFERENCES applications ON DELETE CASCADE,
  review_id text NOT NULL,
  decision text NOT NULL CHECK (decision IN ('approve', 'reject')),
  content bytea NOT NULL, -- sealed JSON: the edits, and the form the person saw
  key_id uuid NOT NULL, -- no reference: the record outlives a revoked key
  outcome text NOT NULL DEFAULT 'sending' CHECK (outcome IN ('sending', 'made', 'unknown', 'refused')),
  code text,
  created_at timestamptz NOT NULL DEFAULT now(),
  settled_at timestamptz
);
-- Of two devices that decide at the same time, one wins.
CREATE UNIQUE INDEX review_decisions_one_live ON review_decisions (application_id, review_id) WHERE outcome <> 'refused';
