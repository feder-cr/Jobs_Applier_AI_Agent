//! The people who sign in here: Ada Rossi, nine days in, and someone who has just come.

use chrono::{DateTime, TimeDelta, Utc};
use contract::{
    Details, Mail, Message, MessageDetail, MissingPart, Profile, Ready, ResumeDocument, ResumeFile, Search,
    Suggestions, Time,
};
use rules::details::{Permit, empty_details};
use rules::search::empty_search;
use serde::Deserialize;

/// Where companies write to, from the first application on.
pub(crate) const ADDRESS: &str = "ada.rossi@inbox.example.com";

const PHONE: &str = "+49 30 23125 014";
const LINKEDIN: &str = "https://www.linkedin.com/in/ada-rossi-example";
const GITHUB: &str = "https://github.com/ada-rossi-example";

fn strings(words: &[&str]) -> Vec<String> {
    words.iter().map(|&word| word.into()).collect()
}

pub(crate) fn nobody_yet(email: &str) -> Profile {
    Profile {
        details: empty_details(email),
        resume: None,
        search: Search {
            posted_within_days: 30,
            ..empty_search()
        },
        mail: Mail { address: None },
        ready: Ready {
            resume: false,
            details: false,
            missing: vec![MissingPart::Resume, MissingPart::Details],
            to_check: false,
        },
    }
}

pub(crate) fn ada_rossi(email: &str, now: DateTime<Utc>) -> Profile {
    Profile {
        details: Details {
            first_name: "Ada".into(),
            last_name: "Rossi".into(),
            phone: PHONE.into(),
            country: "DE".into(),
            postal_code: "10999".into(),
            street: Some("Oranienstraße 25".into()),
            city: Some("Berlin".into()),
            linkedin: Some(LINKEDIN.into()),
            github: Some(GITHUB.into()),
            work_authorizations: vec![Permit::Yes.in_country("DE")],
            ..empty_details(email)
        },
        resume: Some(ResumeFile {
            file_name: "Ada-Rossi.pdf".into(),
            bytes: 81_234,
            uploaded_at: (now - TimeDelta::days(9)).into(),
        }),
        search: Search {
            titles: strings(&["Backend Engineer", "Platform Engineer"]),
            places: strings(&["Berlin", "Amsterdam"]),
            remote: true,
            exclude: strings(&["junior"]),
            posted_within_days: 14,
            ..empty_search()
        },
        mail: Mail {
            address: Some(ADDRESS.into()),
        },
        ready: Ready {
            resume: true,
            details: true,
            missing: vec![],
            to_check: false,
        },
    }
}

/// What the upload finds in Ada's resume, whatever is uploaded.
pub(crate) fn suggestions() -> Suggestions {
    Suggestions {
        first_name: Some("Ada".into()),
        last_name: Some("Rossi".into()),
        phone: Some(PHONE.into()),
        linkedin: Some(LINKEDIN.into()),
        github: Some(GITHUB.into()),
        titles: Some(strings(&["Backend Engineer", "Software Engineer"])),
        ..Suggestions::default()
    }
}

/// What the reader is not sure of in Ada's resume.
pub(crate) const GUESSES: [&str; 13] = [
    "basics.name",
    "basics.label",
    "basics.location.city",
    "basics.location.countryCode",
    "work.0.name",
    "work.0.position",
    "work.0.location",
    "work.1.name",
    "work.1.position",
    "work.1.location",
    "education.0.institution",
    "education.0.studyType",
    "education.0.area",
];

/// What Ada uploaded nine days ago.
pub(crate) fn adas_resume() -> ResumeDocument {
    serde_json::from_str(include_str!("ada.json")).expect("Ada's resume is written as a resume is")
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Letter {
    minutes_ago: i64,
    from: String,
    from_name: Option<String>,
    subject: Option<String>,
    preview: Option<String>,
    is_code: bool,
    text: String,
}

pub(crate) fn adas_mail(now: DateTime<Utc>) -> Vec<MessageDetail> {
    let letters: Vec<Letter> =
        serde_json::from_str(include_str!("mail.json")).expect("Ada's mail is written as letters are");
    let letters = letters.into_iter().zip(1..).map(|(letter, number)| MessageDetail {
        message: Message {
            message_id: format!("msg_{number}").into(),
            from: letter.from,
            from_name: letter.from_name,
            subject: letter.subject,
            preview: letter.preview,
            received_at: Time::from(now - TimeDelta::minutes(letter.minutes_ago)),
            is_code: letter.is_code,
        },
        to: ADDRESS.into(),
        text: letter.text,
    });
    letters.collect()
}
