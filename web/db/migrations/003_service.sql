ALTER TABLE applications
  ADD COLUMN resume_file_name text, -- with tailored: what went along, for the person who reads the form
  ADD COLUMN tailored boolean NOT NULL DEFAULT false,
  ADD COLUMN answers bytea; -- sealed JSON: the form as it was approved or sent, line by line, in words
CREATE INDEX applications_listing ON applications (person_id, listing_id);
CREATE INDEX applications_resume ON applications (resume_version_id) WHERE resume_version_id IS NOT NULL;

-- Mail comes oldest first and is read newest first. The text of a message is asked for when someone opens it.
CREATE TABLE inbox_messages (
  person_id uuid NOT NULL REFERENCES people ON DELETE CASCADE,
  message_id text NOT NULL,
  received_at timestamptz NOT NULL,
  content bytea NOT NULL, -- sealed JSON: the message as the list shows it
  untold boolean NOT NULL, -- whether the person still has to hear of it by email. Codes are used by us
  PRIMARY KEY (person_id, message_id)
);
CREATE INDEX inbox_messages_list ON inbox_messages (person_id, received_at DESC, message_id DESC);
CREATE INDEX inbox_messages_untold ON inbox_messages (person_id) WHERE untold;

-- One row: how far the mail of everyone has been read.
CREATE TABLE service_state (
  one boolean PRIMARY KEY DEFAULT true CHECK (one),
  mail_cursor text
);
INSERT INTO service_state DEFAULT VALUES;

-- Jobs and pages of them, for ten minutes, by a hash of what was asked. Nothing in here is about a person.
CREATE UNLOGGED TABLE catalog (
  key bytea PRIMARY KEY,
  answer jsonb NOT NULL,
  ends_at timestamptz NOT NULL
);
CREATE INDEX catalog_ended ON catalog (ends_at);
