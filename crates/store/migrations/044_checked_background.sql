-- What an uploaded PDF says of work and education, once its owner has looked at it. It is kept like the fields of a resume
-- that was written here, and counts for as long as that PDF is the one in use.
ALTER TABLE built_resumes ADD COLUMN uploaded boolean NOT NULL DEFAULT false;
