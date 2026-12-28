# Matching

Says how well a job fits a resume: a value from 1 to 5, one sentence that says why, and which of the job's skills the resume shows. It does so by plain rules. No AI has a part in it, so it costs nothing, gives the same answer each time, and everyone can read why a job got the value it has.

You can make it better without knowing Rust. Most of what it knows are words in text files, and [a line more](#add-a-word) is often all that a wrong match needs.

## How a job is judged

### 1. Which work it is

The title counts most, because it is the one thing that every job has. It is taken apart into the name of the work ("registered nurse"), the level ("senior"), words that say more ("emergency"), and words that say nothing of the work ("full time").

The name is looked up in `src/words/work`, where the kinds of work stand with their names in seven languages. From there it is known how close two kinds are:

| Closeness | The two kinds of work are | For example |
| --- | --- | --- |
| 1.00 | the same | waiter and waitress |
| 0.90 | one a part of the other, or work they can do as well | software engineer and backend engineer, or a master electrician and the job of an electrician |
| 0.68 | near to each other | barista and waiter |
| 0.62 | parts of the same work | backend engineer and frontend engineer |
| 0.42 | in one group | cook and barista |
| 0.25 | in one field | cook and truck driver |
| 0 | nothing to each other | nurse and electrician |

**A title with two works**, such as "Accountant / Office Manager", is both of them. Neither half is older than the other, and a job is held to the level of the half that it is about.

**A title with several meanings** has the one that the rest of the resume speaks of. An "architect" builds houses or software, and a "planner" plans cities or production. The other titles say it first. Then all that goes with a kind of work speaks for it and for those near to it: the words of its `about` line, what everyone in it `knows`, and the skills in its names, as in "CAD designer". What stands among the skills counts twice as much as what a sentence says. A meaning that has half as much for it as the best one, or less, is dropped, and jobs for it are another kind of work. When the resume says too little, all meanings stay, and no job is more than a 4.

A job of the very same words is the same work all the same, when they say more than a name does: two "conformity engineers" do one thing, whichever kind of engineer that is, and two "engineers" need not.

**A "scientist" or a "researcher"** can be one of anything. A job for one is the same work only when the resume shows its subject: half of the other words in the title, a skill that the lists know, or two that they do not. Else it is a 3 at most.

A job is compared with every title of the resume, and the one that comes closest counts. Older titles count less. The newest title counts in full, and each step back takes 3 percent when it is the same work. Other work in the same group starts at 90 percent and loses 4 with each step. Work of a group they left starts at 80 percent and loses 5. No title counts less than 40 percent.

"HVAC service technician" is an HVAC technician, because a trade says more than "service technician" does. "Owner" says nothing of the work, so there the name of the business is read: the owner of a bakery bakes.

**Leave, a career break and care for one's own family** are no work. They count neither as a title nor as years, but what someone says they learned in that time does. A "family caregiver" without a company beside it has cared for their own family, unless there is no other work on the resume.

**Who still studies** has one more title: what their studies lead to. When their work is in the same field, as with an electrician who studies electrical engineering, they are both now. When it is in the same group, as with a nursing assistant who studies nursing, the work they have says it all until they are done.

A title that is in no list is compared by its words, so a falconer still finds the jobs for falconers. When it shares none, the two count as in one group if the job is filed under the field of the resume, and as in one field if not.

### 2. Points

A job gets from 0 to 100 points.

| What | Points |
| --- | --- |
| **The work** | 80 times the closeness, times what the title of the resume counts. 8 percent less when it is only a guess which work the title means. The same words are the same work, and no guess. |
| **The rest of the title** | 2 when there is no more to it than the name, or the name once again, as in "Registered Nurse (RN)". 3 when the resume has one of its other words, and 3 less when it has none. 5 when it names a tool the resume shows, 10 when one kind of work is a part of the other as well, and 16 less when it names only tools the resume does not show. |
| **The level** | 3 when it is right. One step up takes 9, two take 24, more take 40. One step down takes 7, two take 20, more take 35. |
| **Skills** | From 12 more to 15 less, by how much of what the job names the resume shows. 40 percent is neither good nor bad. |
| **The place** | 5 in the same city, 4 in the same region, 3 when it is remote, 1 in the same country or remote for another town, 12 less in another country. |

**What nobody knows counts neither way.** A job without a place, a level or skills loses nothing for it.

- **The level** comes from the title of the job, else from the years it asks for, else from the level it is filed under. That last one is often a guess, so it moves a job by one step at most, and "mid" says nothing. A job for "3 to 5 years" is right for everyone from three to five. When a job asks for more years than the resume has, every two years that are missing are a step.
- **In some work years do not count**: a nurse of one year and one of twenty do the same. There it counts only whether someone still learns, and whether they lead others, as the title says it. A supervisor, a foreman and a manager do. A "lead electrician" is one step up, and need not lead anyone. To lead others when they do not yet takes 24, and the other way round 20. Whoever only starts loses by the steps that are between, which is more.
- **Skills** count by what they tell. A tool or a language counts 1, a craft such as welding 0.8, words that no list knows 0.4, and what everybody says they can, such as Excel, 0.25. "Teamwork" and "good communication" are left out. A job that names one skill says less than one that names ten, so to all of them 1.5 more are added, of which the resume has 45 percent.
- **A job that lists no skills** is searched for them in its text. There "childcare" can be what the company offers, so a craft counts only 0.25, and nobody is told that they lack it. Tools and languages count as always.
- **The language a resume is written in** is one it shows. When it does not name it, that counts 0.25: nearly every resume is written in the language of its jobs.
- **Everyday words** such as "Chef", "Go" and "R" are tools too. They count in work with software, data or computers, and "Spring" in the title of an internship is the season even there. In the text of other jobs they count only when the resume shows them: an economist can have R, and nobody lacks the "C" of "Series C". A sous chef needs no Chef.

### 3. A value

| Value | From | A job can get it when |
| --- | --- | --- |
| 5 | 84 points | its title names the same work, the level is right or one step away, and it is not in another country |
| 4 | 68 points | its work is near, or what they did before, or most likely the same |
| 3 | 46 points | nobody can tell what its work is, or whether its subject is theirs, or the level is two steps away, or only one of the two leads others |
| 2 | 26 points | its work is in the same group, or the level is more than two steps away |
| 1 | 0 points | always |

The last column is a limit. Skills and a place never lift a job above it, so a job in another profession is a 1 however well the rest fits, and one in the same group is a 2 at most. A job that a limit holds back is still in the right order among the others of its value, by the points it would have had.

A 5 is meant to be rare and right. When you are in doubt about a rule, take the one that gives fewer of them.

## What is searched for

At most three titles of the resume, each without its level and without what is there for the reader only, such as "full time". The name of a company is never searched for. What the work is about stays: a "buyer in fashion" is not any buyer. A name in several parts is put together, so "Clerk, Accounts Payable" is searched for as "Accounts Payable Clerk".

Few ads have all the words of a long title. So that someone may do the work is left out ("licensed", "staatlich anerkannt"), and when there are fewer than three, the plain name of the work comes behind the title: "OTR Truck Driver", and then "Truck Driver".

Most ads have a title in the form for a man, with "(m/w/d)" or "H/F" behind it. For "Projektleiterin", `as_most_ads_say` gives "Projektleiter", and AIHawk searches for both at once.

## An example

A resume says: Registered Nurse, Emergency, and before that Staff Nurse. Seven years. Triage, Wound care, IV therapy, Epic. "Trained new nurses on sepsis screening." Austin, TX.

A job says: Registered Nurse - Emergency Department, in Round Rock, TX. "Two years of experience in emergency care." It names Triage, BLS, IV insertion, Epic, Trauma care and Compassion.

| What | Points | Why |
| --- | --- | --- |
| The work | 80 | The same work as the newest title. |
| The rest of the title | 3 | "Emergency" is on the resume, and one word is enough. |
| The level | 3 | Years do not count for nurses, and neither of the two leads others. |
| Skills | 8 | The resume shows Triage, IV insertion and Epic. It does not show BLS and Trauma care. Compassion is left out. That is 60 percent. |
| The place | 4 | The same region. |
| **Together** | **98** | A 5: "The same work and level as in your resume." |

The same job with the title "ICU Nurse Manager" gets 39 points. The work is near and not the same, which is 54. "ICU" is new, which takes 3. It is to lead others, which takes 24. Skills and place add the same 12. That is a 2: "Close to your work, but with a team to lead."

A test holds both to these numbers: `the_example_of_the_readme` in `tests/it/fits.rs`.

## Add a word

All lists are in `src/words`. A line that begins with `#` is a remark. Upper and lower case, accents, one or many, and forms for women and men make no difference, so one form of a word is enough. Only Dutch needs both: "verkoper" and "verkoopster". A list with a mistake in it fails the tests, which say what is wrong.

| File | What is in it |
| --- | --- |
| `work/*.txt` | The kinds of work, the names they go by, and how close they are |
| `levels.txt` | The words of a title that say a level, and which of them say that one leads others |
| `skills.txt` | Skills, their other names, and what comes with them |
| `languages.txt` | The small words that tell in which language a resume is written |
| `soft.txt` | Words that say how someone is, which are left out of skills |
| `studies.txt` | What someone can start as after their studies |
| `leave.txt` | Parental leave, career breaks and the like, which are no work |
| `heads.txt` | Words such as "specialist", which go with any work |
| `quiet.txt` | Words of a title that say nothing of the work, such as "full time" and "licensed" |
| `spellings.txt` | Short forms and other spellings: "Sr" is "senior" |

### A kind of work

```text
== restaurants and hotels: operations, any years
barista
  near: waiter, bartender, fast food worker, cashier
  knows: Espresso, Beverage preparation, Customer service
  en: coffee maker, coffee shop worker, cafe attendant
  about: coffee, espresso
```

- `==` begins a group: kinds of work that have something to do with each other. Behind the colon stands its field, or a dash when it has none, and `any years` where years do not count.
- A line without room before it is a kind of work. That is a name for it as well.
- All names of one kind are the same work: whoever does one could do any other tomorrow, and gets a 5 for it. A paramedic and a lifeguard could not, so each has a line of its own, and `near` or the group says how close they are. Who helps an electrician is no electrician, and an X-ray technician may not do an ultrasound: work that needs a licence stands apart from the work of those who assist, and from work that needs another one. When in doubt, take two lines.
- `part of` names the wider work it belongs to, and `near` the kinds that someone could do next month. It is enough to say it on one side.
- `also` names work that whoever does this can do as well, when it does not go the other way round: a master electrician can take the job of an electrician, and is as near to a lineman as an electrician is. The way back is what `near` or the group says.
- `leads: yes` says that this work is to lead others.
- `of any subject: yes` says that its names mean little without the subject, as "researcher" does.
- `knows` has the skills that everyone who does this work has, so a resume need not say them. Its own craft is one: nobody should read that a baker lacks baking. They have to stand in `skills.txt`.
- `en`, `de`, `fr`, `es`, `pt`, `it` and `nl` have its names in a language. Between their words others may stand: "registered nurse" is found in "Registered Night Nurse". A name that begins with a dash is the end of longer words: `-fahrer`. In English, German and Dutch the last name of a title counts, and in the others the first: a "nurse recruiter" recruits, and an "infirmier coordinateur" is a nurse.
- `about` has words that say the line of work and are no name for it. They count when a title has no name in it, or only one of `heads.txt`, and then it is a guess. In the text of a resume they say which of several meanings its title has.

A name may stand with several kinds of work when it goes for all of them, such as "analyst". The rest of the title and the field of the job then say which one it is.

### A skill

```text
PostgreSQL, postgres, postgre sql > SQL
```

First its name, then the other names it goes by, and behind `>` what someone who has it can do as well. Write them with the capitals they have: a job that says "seo" in small letters is shown with "SEO".

## Try a change

```sh
cargo test -p matching
```

`tests/it/fits.rs` has a table of titles and the value that each of four people should see. When you find a match that is wrong, add a line there first and see it fail. Then ask which rule or which word let it through, and change that one. An exception for a single title helps one person once, and a better rule helps everyone.

Invent the resumes, the jobs and the companies in tests. Real ones have no place here.

| Where | What |
| --- | --- |
| `facts.rs` | What is taken from a resume. Names, addresses, links and phone numbers are left out. |
| `leave.rs` | Which entries among the jobs of a resume are no work |
| `studies.rs` | What someone starts as after their studies |
| `title.rs` | What a title says, and what of it is worth a search |
| `own.rs` | What the titles of a resume mean there |
| `work.rs` | The kinds of work, and how close they are |
| `career.rs` | How the work and the level of a job compare with a resume |
| `skills.rs` | Which skills a resume shows |
| `place.rs` | Where a job is, seen from home |
| `score.rs` | The points, the values and the sentence |
