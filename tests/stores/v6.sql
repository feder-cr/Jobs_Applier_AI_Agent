-- A store as AIHawk wrote it before it moved to the API (version 6), dumped with sqlite3. Invented people and companies.
BEGIN TRANSACTION;
CREATE TABLE accounts (
    host TEXT PRIMARY KEY,
    email TEXT NOT NULL,
    made_at TEXT NOT NULL
);
INSERT INTO "accounts" VALUES('acme.wd5.myworkdayjobs.com','ada@example.com','2026-11-30T08:00:00+00:00');
CREATE TABLE answers (
    name TEXT PRIMARY KEY,
    value TEXT NOT NULL,
    source TEXT NOT NULL,
    updated TEXT NOT NULL
);
INSERT INTO "answers" VALUES('email','ada@example.com','cv','2026-11-30T08:00:00+00:00');
INSERT INTO "answers" VALUES('phone','+49 30 23125 123','cv','2026-11-30T08:00:00+00:00');
INSERT INTO "answers" VALUES('location','Berlin','cv','2026-11-30T08:00:00+00:00');
INSERT INTO "answers" VALUES('linkedin','https://linkedin.com/in/ada-example','cv','2026-11-30T08:00:00+00:00');
INSERT INTO "answers" VALUES('notice_period','one month','person','2026-11-30T08:00:00+00:00');
INSERT INTO "answers" VALUES('postal_code','10115','person','2026-11-30T08:00:00+00:00');
INSERT INTO "answers" VALUES('account_password','sealed:invented','generated','2026-11-30T08:00:00+00:00');
CREATE TABLE jobs (
    id TEXT PRIMARY KEY,
    company TEXT NOT NULL,
    title TEXT NOT NULL,
    location TEXT NOT NULL,
    url TEXT NOT NULL,
    apply_url TEXT NOT NULL,
    description TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'new',
    score REAL,
    lexical REAL NOT NULL DEFAULT 0,
    note TEXT,
    sent_at TEXT,
    final_url TEXT,
    verdict TEXT,
    verdict_evidence TEXT,
    page_text TEXT,
    screenshot TEXT,
    first_seen TEXT NOT NULL,
    updated TEXT NOT NULL,
    cost REAL,
    reason TEXT
, key TEXT);
INSERT INTO "jobs" VALUES('https://acme.wd5.myworkdayjobs.com/en-US/External/job/Berlin/Backend-Engineer_R-7','Acme','Backend Engineer','Berlin, Germany','https://acme.wd5.myworkdayjobs.com/en-US/External/job/Berlin/Backend-Engineer_R-7','https://acme.wd5.myworkdayjobs.com/en-US/External/job/Berlin/Backend-Engineer_R-7','','submitted',4.2,0.5,'filled the form','2026-12-01T09:00:00+00:00','https://acme.wd5.myworkdayjobs.com/en-US/External/job/Berlin/Backend-Engineer_R-7/thanks','submitted','Thank you for applying','the page','/shots/1.png','2026-11-30T08:00:00+00:00','2026-12-02T10:00:00+00:00',0.02,'','workday:acme:r-7');
INSERT INTO "jobs" VALUES('https://jobs.example.com/northwind/12','Northwind','Python Developer','Berlin, Germany','https://jobs.example.com/northwind/12','https://jobs.example.com/northwind/12','','unconfirmed',4.2,0.5,'filled the form','2026-12-02T09:00:00+00:00','https://jobs.example.com/northwind/12','unknown','','','','2026-11-30T08:00:00+00:00','2026-12-03T10:00:00+00:00',NULL,'page_silent','jobs.example.com/northwind/12');
INSERT INTO "jobs" VALUES('https://jobs.example.com/globex/3','Globex','Platform Engineer','Berlin, Germany','https://jobs.example.com/globex/3','https://jobs.example.com/globex/3','','blocked',4.2,0.5,'the page asks to sign in',NULL,NULL,NULL,NULL,NULL,NULL,'2026-11-30T08:00:00+00:00','2026-12-04T10:00:00+00:00',NULL,'sign_in','jobs.example.com/globex/3');
INSERT INTO "jobs" VALUES('https://jobs.example.com/initech/4','Initech','Data Engineer','Berlin, Germany','https://jobs.example.com/initech/4','https://jobs.example.com/initech/4','','refused',4.2,0.5,'phone is required',NULL,NULL,NULL,NULL,NULL,NULL,'2026-11-30T08:00:00+00:00','2026-12-05T10:00:00+00:00',NULL,'refused_by_form','jobs.example.com/initech/4');
INSERT INTO "jobs" VALUES('https://jobs.example.com/umbrella/5','Umbrella','Engineer','Berlin, Germany','https://jobs.example.com/umbrella/5','https://jobs.example.com/umbrella/5','','failed',4.2,0.5,'timeout',NULL,NULL,NULL,NULL,NULL,NULL,'2026-11-30T08:00:00+00:00','2026-12-06T10:00:00+00:00',NULL,'other','jobs.example.com/umbrella/5');
INSERT INTO "jobs" VALUES('https://jobs.example.com/hooli/6','Hooli','Backend Engineer','Remote','https://jobs.example.com/hooli/6','https://jobs.example.com/hooli/6','Build things.','scored',4.2,0.5,NULL,NULL,NULL,NULL,NULL,NULL,NULL,'2026-11-30T08:00:00+00:00','2026-12-07T10:00:00+00:00',NULL,NULL,'jobs.example.com/hooli/6');
INSERT INTO "jobs" VALUES('https://jobs.example.com/soylent/7','Soylent','Engineer','Berlin, Germany','https://jobs.example.com/soylent/7','https://jobs.example.com/soylent/7','','new',NULL,0.5,NULL,NULL,NULL,NULL,NULL,NULL,NULL,'2026-11-30T08:00:00+00:00','2026-12-08T10:00:00+00:00',NULL,NULL,'jobs.example.com/soylent/7');
CREATE TABLE state (
    name TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
INSERT INTO "state" VALUES('mail_provider','gmail');
CREATE INDEX jobs_key ON jobs (key);
COMMIT;
PRAGMA user_version = 6;
