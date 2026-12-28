-- What the resume in use says that jobs are compared with: titles, skills, years and place, and no name. It is read from
-- the resume again whenever it is not here, so a file that comes after this one may empty the table when the rules that
-- read it have become better.
CREATE TABLE resume_facts (
  person_id uuid PRIMARY KEY REFERENCES people ON DELETE CASCADE,
  resume_version_id uuid NOT NULL REFERENCES resume_versions ON DELETE CASCADE,
  content bytea NOT NULL -- sealed JSON
);
CREATE INDEX resume_facts_version ON resume_facts (resume_version_id);

-- How often visitors did something on a day. Nothing says who: no name, no network, no job.
CREATE TABLE daily_counts (
  day date NOT NULL DEFAULT (now() AT TIME ZONE 'UTC')::date,
  what text NOT NULL,
  count integer NOT NULL DEFAULT 1,
  PRIMARY KEY (day, what)
);
