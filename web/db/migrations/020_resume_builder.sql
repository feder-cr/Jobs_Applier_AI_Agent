-- The resume a person writes here. What it says is sealed; how it looks says nothing about them.
CREATE TABLE resume_drafts (
  person_id uuid PRIMARY KEY REFERENCES people ON DELETE CASCADE,
  document bytea NOT NULL, -- sealed JSON
  look jsonb NOT NULL,
  updated_at timestamptz NOT NULL DEFAULT now()
);

-- What the last PDF made from a draft says in fields. It counts for as long as that PDF is the one in use.
CREATE TABLE built_resumes (
  person_id uuid PRIMARY KEY REFERENCES people ON DELETE CASCADE,
  sha256 bytea NOT NULL, -- of the PDF, as in resume_versions
  document bytea NOT NULL -- sealed JSON
);

-- A version for one job. An AI proposes it, and only what the person approved is ever sent.
CREATE TABLE tailored_resumes (
  person_id uuid NOT NULL REFERENCES people ON DELETE CASCADE,
  listing_id text NOT NULL,
  job_title text,
  company text,
  state text NOT NULL CHECK (state IN ('proposed', 'approved')),
  content bytea NOT NULL, -- sealed JSON: the document, the resume it was made from and what is different
  look jsonb NOT NULL,
  pdf bytea, -- sealed: exactly what was approved
  created_at timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY (person_id, listing_id),
  CHECK ((state = 'approved') = (pdf IS NOT NULL))
);
ALTER TABLE tailored_resumes ALTER COLUMN pdf SET STORAGE EXTERNAL;
