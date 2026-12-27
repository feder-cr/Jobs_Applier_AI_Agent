//! Whether a mail waits for an answer. A guess, and shown as one.

use Step::{Blank, Maybe, Of, Within};
use chrono::{DateTime, TimeDelta, Utc};
use contract::{Message, is_blank};

/// Nobody tells us that the person has answered, so after this long we stop saying that it waits for them.
const FOR: TimeDelta = TimeDelta::days(14);

/// A part of a phrase. A regular expression would say the same, and be a large part of what a browser has to load.
enum Step {
    /// One of these.
    Of(&'static str),
    Maybe(&'static str),
    Blank,
    /// Up to so many characters of anything, to the beginning of a word.
    Within(usize),
}

/// What people write when they want something back. Only the start of a mail is known here, so it has to be plain.
const ASKS: [&[Step]; 10] = [
    &[
        Of("pick|choose|select|book|suggest|propose"),
        Within(24),
        Of("time|times|slot|date|day|call|appointment"),
    ],
    &[
        Of("would|we'd"),
        Of("like to|love to"),
        Of("talk|speak|meet|chat|invite you|interview you|schedule"),
    ],
    &[
        Of("invite you|invitation"),
        Of("to|for"),
        Within(40),
        Of("interview|call|chat|conversation|test|task|assessment|meeting"),
    ],
    &[Of("first|intro|introductory|phone|video"), Of("call|interview")],
    &[
        Of("when are you|when would you be|when could you be"),
        Of("available|free"),
    ],
    &[Of("your availability")],
    &[
        Of("complete|finish|take|do"),
        Of("the|this|our|a|your"),
        Blank,
        Within(30),
        Of("test|task|assessment|challenge|exercise|questionnaire"),
    ],
    &[
        Of("could you|can you|would you"),
        Maybe("please"),
        Of("send|tell|share|confirm|let us know|answer|reply|clarify"),
    ],
    &[Of("please"), Of("reply|answer|respond|confirm|let us know|get back")],
    &[
        Of("waiting for|need"),
        Of("your|an"),
        Of("answer|reply|response|confirmation"),
    ],
];

const REFUSES: [&[Step]; 3] = [
    &[Of("unfortunately|regret|unsuccessful|no longer")],
    &[Of("other people|other candidates|other applicants")],
    &[
        Of("not"),
        Maybe("to"),
        Maybe("be"),
        Of("move|moving|go|going|proceed|proceeding|progress|progressing"),
        Of("forward|on|ahead|with"),
    ],
];

/// "If we would like to talk, we write to you" asks nothing, and neither does "please do not reply".
const SOME_DAY: &[Step] = &[Of("if|should|in case|once|when we")];
const NO_REPLY: &[Step] = &[Of("do not|don't|cannot|no need to"), Of("reply|respond|answer")];

/// Whether it seems to want something of the person, by its subject and first words.
pub fn asks_something(mail: &Message, now: DateTime<Utc>) -> bool {
    let is_old = mail.received_at.utc().is_some_and(|at| now - at > FOR);
    if mail.is_code || is_old {
        return false;
    }
    let part = |text: &Option<String>| text.clone().unwrap_or_default();
    let words = format!("{}. {}", part(&mail.subject), part(&mail.preview));
    let words = words.to_lowercase().replace('’', "'");
    let asks = |sentence: &str| {
        !goes_on(sentence, SOME_DAY) && !says(sentence, NO_REPLY) && ASKS.iter().any(|ask| says(sentence, ask))
    };
    !REFUSES.iter().any(|refusal| says(&words, refusal)) && sentences(&words).any(asks)
}

/// "Version 2.5 is out." is one: only a blank after a sign ends it.
fn sentences(text: &str) -> impl Iterator<Item = &str> {
    let mut last = ' ';
    text.split(move |one: char| {
        if is_blank(one) {
            return matches!(last, '.' | '?' | '!');
        }
        last = one;
        false
    })
}

fn is_letter(one: char) -> bool {
    one.is_ascii_alphanumeric() || one == '_'
}

/// The text from each of its words on, with the characters before it.
fn words(text: &str) -> impl Iterator<Item = (usize, &str)> {
    let mut last = ' ';
    let starts = text.char_indices().enumerate().filter(move |(_, (_, one))| {
        let is_start = is_letter(*one) && !is_letter(last);
        last = *one;
        is_start
    });
    starts.map(|(count, (at, _))| (count, &text[at..]))
}

fn says(text: &str, phrase: &[Step]) -> bool {
    words(text).any(|(_, text)| goes_on(text, phrase))
}

/// Whether the text goes on with these steps, right here or after a blank.
fn goes_on(text: &str, steps: &[Step]) -> bool {
    let Some((step, steps)) = steps.split_first() else {
        return true;
    };
    let after = |word: &str| {
        let rest = text.strip_prefix(' ').unwrap_or(text).strip_prefix(word);
        rest.is_some_and(|rest| !rest.starts_with(is_letter) && goes_on(rest, steps))
    };
    match step {
        Of(ways) => ways.split('|').any(after),
        Maybe(word) => goes_on(text, steps) || after(word),
        Blank => text.strip_prefix(' ').is_some_and(|rest| goes_on(rest, steps)),
        Within(most) => {
            let line = text.split('\n').next().unwrap_or_default();
            let mut near = words(line).take_while(|(count, _)| count <= most);
            near.any(|(_, text)| goes_on(text, steps))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use contract::Time;

    const NOW: &str = "2026-12-24T12:00:00Z";

    fn mail(subject: &str, preview: &str) -> Message {
        Message {
            message_id: "msg_1".into(),
            from: "jobs@careers.example".into(),
            from_name: None,
            subject: Some(subject.into()),
            preview: Some(preview.into()),
            received_at: Time::new("2026-12-23T12:00:00Z"),
            is_code: false,
        }
    }

    fn asks(mail: &Message) -> bool {
        asks_something(mail, NOW.parse().unwrap())
    }

    #[test]
    fn what_companies_write_when_they_want_something_back() {
        for (subject, preview) in [
            (
                "Interview at Northwind",
                "Hello Ada, please choose a time for a call next week.",
            ),
            ("Your application", "We’d love to meet you."),
            ("Your application", "When are you available?"),
            ("Next step", "We invite you to a short interview with the team."),
            ("A first call about Go Engineer", ""),
            ("Backend Engineer", "Could you send us two references?"),
            ("Backend Engineer", "Can you please share your availability"),
            ("Backend Engineer", "Please complete the coding test by Friday."),
            ("Backend Engineer", "We need your answer. Please let us know."),
            ("PLEASE REPLY", "Version 2.5 of the form is out"),
            ("Your form", "If it fits we write.\u{feff}Pick a time for a call."),
        ] {
            assert!(asks(&mail(subject, preview)), "{subject}: {preview}");
        }
    }

    #[test]
    fn thanks_refusals_maybes_and_notices_ask_nothing() {
        for preview in [
            "Thank you for applying. We will review your application.",
            "Unfortunately we cannot offer you a first call.",
            "We have decided not to move forward. Please reply if you have questions.",
            "We have decided to go on with other candidates.",
            "If your profile fits, we would like to talk to you in the coming weeks.",
            "This mailbox is not read. Please do not reply to this email.",
            "Bookings are open every daytime, and we picked timeless furniture.",
            "We overbook the time of our people.",
            "Take a look at what we wrote about the many years before there was any test.",
        ] {
            assert!(!asks(&mail("Your application", preview)), "{preview}");
        }
    }

    #[test]
    fn codes_never_wait_and_nothing_waits_for_ever() {
        let invites = mail("Hello", "Pick a time that suits you.");
        assert!(asks(&invites));
        assert!(!asks(&Message {
            is_code: true,
            ..invites.clone()
        }));
        let received = |received_at: &str| Message {
            received_at: Time::new(received_at),
            ..invites.clone()
        };
        assert!(asks(&received("2026-12-10T12:00:00Z")));
        assert!(!asks(&received("2026-12-10T11:59:59Z")));
    }
}
