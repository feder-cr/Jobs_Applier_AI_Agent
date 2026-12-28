//! The terms and what is kept about people. They change only together with the date in `rules::offer`, which is stored
//! with everyone who accepts them.
use super::frame::{Around, Write};
use crate::answer::PublicHead;
use chrono::NaiveDate;
use dioxus::prelude::*;
use rules::offer::{FREE_APPLICATIONS, PRICE_CENTS, TERMS_VERSION, packs};
use rules::words::{dollars, number};

/// A page to be read once and calmly.
#[component]
fn Paper(title: &'static str, path: &'static str, about: &'static str, children: Element) -> Element {
    let day: NaiveDate = TERMS_VERSION.parse()?;
    rsx! {
        PublicHead { title: "{title} · AIHawk", path, about }
        Around {
            main { class: "wrap", id: "page",
                article { class: "reads",
                    h1 { {title} }
                    p { class: "lead",
                        time { datetime: TERMS_VERSION, {day.format("%B %-d, %Y").to_string()} }
                    }
                    div { class: "prose", {children} }
                }
            }
        }
    }
}

#[component]
fn Says(title: &'static str, children: Element) -> Element {
    rsx! {
        h2 { {title} }
        {children}
    }
}

/// A line that begins with what it is about.
#[component]
fn Line(about: &'static str, children: Element) -> Element {
    rsx! {
        li {
            b { {about} }
            " "
            {children}
        }
    }
}

/// "100, 250 or 1,000"
fn sizes() -> String {
    let sizes: Vec<String> = packs().iter().map(|pack| number(pack.applications)).collect();
    super::either(&sizes)
}

#[component]
pub fn Terms() -> Element {
    rsx! {
        Paper {
            title: "Terms",
            path: "/terms",
            about: "What AIHawk does and does not promise, what it costs, and what goes out in your name.",
            Says { title: "Who runs this",
                p {
                    "AIHawk is an open source project, started by Federico Elia. This website is run by Tsenta, Inc., and these \
                     terms are between you and that company. For questions, write to "
                    Write {}
                    "."
                }
            }
            Says { title: "What AIHawk does",
                p {
                    "It finds jobs, fills in the companies’ forms with your resume and your details, and sends them when you \
                     say so."
                }
                p {
                    "It also says how well a job fits your resume. That is an estimate, made by plain rules or by your own AI, and \
                     it can be wrong."
                }
                p {
                    "It does not promise you an interview or a job, that a posting is still open, or that a company reads what \
                     you send. It comes as it is, and may be out of reach at times."
                }
            }
            Says { title: "What goes out in your name",
                p {
                    "Apply for yourself only, and with what is true. You read each form before it goes, or you say yes to a \
                     list of jobs without reading. Either way, what goes out in your name is yours to check. So is what an AI \
                     proposes: it can be wrong."
                }
            }
            Says { title: "Your account",
                p {
                    "It is for you alone. Give nobody the codes we email you, and sign out what you do not know, under "
                    a { class: "link", href: "/account", "Account" }
                    "."
                }
            }
            Says { title: "What it costs",
                p {
                    "Looking is free, and needs no account. So are your first {FREE_APPLICATIONS} applications, once for each person. Each one after \
                     that is {dollars(PRICE_CENTS)}, in packs of {sizes()}. The checkout shows what you pay, with any tax, \
                     before you pay it. Nothing renews by itself."
                }
                p { "An application that fails is not charged, and neither is one you decide not to send." }
            }
            Says { title: "Money back",
                p {
                    "You can have back what you paid for applications you have not used. Write to "
                    Write {}
                    " from the email you sign in with. Rights that the law gives you beyond this stay yours."
                }
            }
            Says { title: "Fair use",
                p {
                    "Do not send companies what you do not mean, copy the list of jobs, try to break in, or take the free \
                     applications twice. AIHawk limits how much one person can ask for at once."
                }
            }
            Says { title: "When it ends",
                p {
                    "You can stop whenever you like, and delete your data under Account. We can close an account that breaks \
                     these terms. AIHawk itself can end too. Then you get back what you paid for applications you have not \
                     used."
                }
            }
            Says { title: "Changes",
                p {
                    "These terms can change. The date at the top says when they last did. What you bought before stays yours."
                }
            }
        }
    }
}

#[component]
pub fn Privacy() -> Element {
    rsx! {
        Paper {
            title: "Privacy",
            path: "/privacy",
            about: "What AIHawk keeps about you and why, who gets what, and how to delete it.",
            Says { title: "Who runs this",
                p {
                    "AIHawk’s website is run by Tsenta, Inc., which also runs the service that finds the jobs and sends the \
                     applications. For questions about your data, write to "
                    Write {}
                    "."
                }
            }
            Says { title: "When you look without an account",
                p { "You can search, read jobs and compare them with your resume before you sign up. Then:" }
                ul {
                    Line { about: "Your resume",
                        "is read to compare jobs with it, and is not kept by us. The file, and what was read from it, stay in that \
                         tab of your browser. What was read goes along when you search or open a job, and is not kept then either. \
                         Close the tab or press Remove, and both are gone. If you sign up, the file goes into your account, unless \
                         there is a resume in it already."
                    }
                    Line { about: "The titles and the place in it",
                        "become your search. A search is in the address of the page, so it stays in the history of your browser \
                         until you delete that."
                    }
                    Line { about: "Your country",
                        "comes from your network address, so that you see jobs near you first."
                    }
                    Line { about: "Your network address",
                        "is kept for a day at most, to hold back programs that copy the list of jobs."
                    }
                    Line { about: "How often",
                        "visitors open a job, add a resume, and sign up from a job is counted for each day, without who it was or \
                         which job."
                    }
                }
            }
            Says { title: "What is kept in your account, and why",
                ul {
                    Line { about: "Your email,", "to sign you in and to tell you when a company wrote." }
                    Line { about: "Your resume, your details and what you look for,", "to find jobs and fill in the forms." }
                    Line { about: "What your resume says about your work,",
                        "such as titles, skills and years, so that each job can be compared with it. It is kept sealed beside the \
                         resume, and deleted with it."
                    }
                    Line { about: "Your applications,",
                        "with the answers and how each one went, so that you can read them and none goes out twice."
                    }
                    Line { about: "What companies write to your AIHawk address,",
                        "so that you can read it here, and because some send a code before they take an application."
                    }
                    Line { about: "What your own AI made for you, and the computers you linked for it,",
                        "if you connect one. AIHawk never gets your sign-in to ChatGPT or Claude."
                    }
                    Line { about: "What you bought and how many applications you used,", "to know what you have left." }
                    Line { about: "What is signed in as you,",
                        "so that you can sign it out. The network address you sign in from is kept for a day at most, to stop \
                         people who guess codes."
                    }
                }
                p { "One cookie keeps you signed in. Another remembers dark mode, if you switch it on. There are no others." }
            }
            Says { title: "Who gets what",
                ul {
                    Line { about: "The company you apply to",
                        "gets its form and your resume. What it does with them is up to its own rules."
                    }
                    Line { about: "The companies that work for us,",
                        "such as those that host the site, send its email and take the payments, get what their part needs. \
                         AIHawk never sees your card."
                    }
                    Line { about: "Context.dev,",
                        "which draws the logos of companies, gets the web address of each company in a list and the network \
                         address you ask from, but not who you are."
                    }
                    Line { about: "Your own AI,",
                        "if you link a computer, gets your resume, the job or the questions you ask it about, and your details \
                         when it answers questions. They go from that computer to OpenAI or Anthropic, under your own account."
                    }
                    Line { about: "An app you connect,",
                        "such as Claude or ChatGPT, can read your details, resume, applications and mail until you disconnect it."
                    }
                    Line { about: "PostHog,",
                        "if you use the terminal app in a version before 1.1, gets how the app is used, without your name, your answers or your jobs."
                    }
                }
            }
            Says { title: "How long",
                p { "Until you delete it. A code to sign in works for ten minutes." }
            }
            Says { title: "How to delete it",
                p {
                    "Press Delete my data, under "
                    a { class: "link", href: "/account", "Account" }
                    ". What is on this website is deleted at once. The rest is deleted as soon as nothing of yours is being \
                     sent any more."
                }
                p {
                    "Your account stays: your email, how many applications you used and what you bought, so that the free ones \
                     are given once. So do totals for billing, and a coded mark of each application, so that none goes out \
                     twice. Companies keep what they already received. To have the account itself deleted, write to "
                    Write {}
                    "."
                }
            }
            Says { title: "Your rights",
                p {
                    "You can ask what is kept about you, get a copy, have it put right or deleted, and say no to a use of it. \
                     Write to "
                    Write {}
                    ". If our answer does not help, you can go to the data protection office of your country."
                }
            }
        }
    }
}
