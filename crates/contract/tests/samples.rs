//! The same input is taken or refused as it was before the site was in Rust, and comes out the same: terminals and apps
//! from then still call it. `samples.json` holds good and bad values of every type, with what zod said about each.

use contract::*;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

#[derive(serde::Deserialize)]
struct Samples {
    /// A value that fits.
    good: Value,
    cases: Vec<Case>,
}

/// One change to the good value: where, what stands there now, whether it fits, and what it is read as when that differs.
struct Case {
    path: String,
    value: Value,
    fits: bool,
    read_as: Option<Value>,
}

impl<'de> serde::Deserialize<'de> for Case {
    fn deserialize<D: serde::Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        let mut parts = Vec::<Value>::deserialize(from)?.into_iter();
        let mut next = || parts.next();
        let (path, value, fits) = (next(), next().unwrap_or_default(), next() == Some(json!(1)));
        let path = path.as_ref().and_then(Value::as_str).unwrap_or_default().to_owned();
        Ok(Self {
            path,
            value,
            fits,
            read_as: next(),
        })
    }
}

/// `{"$times": [3, "x"]}` is "xxx", and with anything but a text a list of three.
fn expanded(value: &Value) -> Value {
    match value {
        Value::Array(items) => items.iter().map(expanded).collect(),
        Value::Object(fields) => match fields.get("$times") {
            Some(times) => {
                let n = times[0].as_u64().expect("a number of times") as usize;
                match &times[1] {
                    Value::String(text) => json!(text.repeat(n)),
                    one => vec![expanded(one); n].into(),
                }
            }
            None => fields
                .iter()
                .map(|(name, field)| (name.clone(), expanded(field)))
                .collect::<Map<_, _>>()
                .into(),
        },
        plain => plain.clone(),
    }
}

/// The good value with something else at a place. `{"$gone": 1}` takes the field away.
fn changed(good: &Value, path: &str, made: &Value) -> Value {
    if path.is_empty() {
        return expanded(made);
    }
    let (parent, name) = path.rsplit_once('.').unwrap_or(("", path));
    let mut value = expanded(good);
    let parent = if parent.is_empty() {
        "".to_owned()
    } else {
        format!("/{}", parent.replace('.', "/"))
    };
    match value
        .pointer_mut(&parent)
        .unwrap_or_else(|| panic!("nothing at {path}"))
    {
        Value::Array(items) => items[name.parse::<usize>().expect("a place in a list")] = expanded(made),
        Value::Object(fields) if made.get("$gone").is_some() => {
            fields.shift_remove(name);
        }
        Value::Object(fields) => {
            fields.insert(name.to_owned(), expanded(made));
        }
        _ => panic!("nothing can stand at {path}"),
    }
    value
}

fn through<T: Serialize, E: std::fmt::Debug>(read: Result<T, E>) -> Result<Value, String> {
    read.map(|read| serde_json::to_value(read).expect("it is plain data"))
        .map_err(|error| format!("{error:?}"))
}
fn shape<T: Serialize + DeserializeOwned + garde::Validate<Context = ()>>(input: Value) -> Result<Value, String> {
    through(read::<T>(input))
}
fn name<T: Serialize + DeserializeOwned>(input: Value) -> Result<Value, String> {
    through(serde_json::from_value::<T>(input))
}

type Reader = fn(Value) -> Result<Value, String>;
const READERS: &[(&str, Reader)] = &[
    ("packSchema", shape::<Pack>),
    ("offerSchema", shape::<Offer>),
    ("signInStartInput", shape::<SignInStart>),
    ("signInStartedSchema", shape::<SignInStarted>),
    ("signInVerifyInput", shape::<SignInVerifyInput>),
    ("signedInSchema", shape::<SignedIn>),
    ("missingPart", name::<MissingPart>),
    ("readySchema", shape::<Ready>),
    ("accountSchema", shape::<Account>),
    ("keySchema", shape::<DeviceKey>),
    ("workAuthorizationSchema", shape::<WorkAuthorization>),
    ("detailsSchema", shape::<Details>),
    ("searchSchema", shape::<Search>),
    ("resumeSchema", shape::<ResumeFile>),
    ("mailSchema", shape::<Mail>),
    ("profileSchema", shape::<Profile>),
    ("profilePatchInput", shape::<ProfilePatch>),
    ("resumeUploadedSchema", shape::<ResumeUploaded>),
    ("applicationStatus", name::<ApplicationStatus>),
    ("scoreSchema", shape::<Score>),
    ("jobSchema", shape::<Job>),
    ("jobDetailSchema", shape::<JobDetail>),
    ("jobSearchInput", shape::<JobSearch>),
    ("jobPageSchema", shape::<JobPage>),
    ("applicationSchema", shape::<Application>),
    ("questionSchema", shape::<Question>),
    ("fieldValue", name::<FieldValue>),
    ("reviewFieldSchema", shape::<ReviewField>),
    ("editSchema", shape::<Edit>),
    ("reviewSchema", shape::<Review>),
    ("reviewDraftInput", shape::<ReviewDraftInput>),
    ("reviewRejectInput", shape::<ReviewRejectInput>),
    ("applicationDetailSchema", shape::<ApplicationDetail>),
    ("applicationPageSchema", shape::<ApplicationPage>),
    ("applicationListInput", shape::<ApplicationList>),
    ("applyInput", shape::<ApplyInput>),
    ("applyRefusal", name::<ApplyRefusal>),
    ("applyResultSchema", shape::<ApplyResult>),
    ("answersInput", shape::<AnswersInput>),
    ("messageSchema", shape::<Message>),
    ("messageDetailSchema", shape::<MessageDetail>),
    ("messagePageSchema", shape::<MessagePage>),
    ("pageInput", shape::<PageInput>),
    ("deletedSchema", shape::<Deleted>),
    ("purchaseInput", shape::<PurchaseInput>),
    ("purchaseSchema", shape::<Purchase>),
    ("startedPurchaseSchema", shape::<StartedPurchase>),
    ("resumeDocumentSchema", shape::<ResumeDocument>),
    ("templateName", name::<Template>),
    ("resumeLook", shape::<ResumeLook>),
    ("resumeDraftSchema", shape::<ResumeDraft>),
    ("resumeDraftInput", shape::<ResumeDraftInput>),
    ("resumeChange", shape::<ResumeChange>),
    ("tailoredResumeSchema", shape::<TailoredResume>),
    ("aiPlan", name::<AiPlan>),
    ("aiProviderId", name::<AiProviderId>),
    ("aiStatusSchema", shape::<AiStatus>),
    ("aiTaskKind", name::<AiTaskKind>),
    ("aiTaskInput", shape::<AiTaskInput>),
    ("aiTaskSchema", shape::<AiTask>),
];

#[test]
fn takes_and_refuses_what_zod_does() {
    let all: BTreeMap<String, Samples> =
        serde_json::from_str(include_str!("samples.json")).expect("the samples are JSON");
    let names: Vec<_> = all.keys().map(String::as_str).collect();
    let mut read: Vec<_> = READERS.iter().map(|(name, _)| *name).collect();
    read.sort_unstable();
    assert_eq!(names, read, "every schema has a type");

    let mut wrong = Vec::new();
    for (name, reader) in READERS {
        let Samples { good, cases } = &all[*name];
        assert_eq!(reader(good.clone()).as_ref(), Ok(good), "{name}");
        for Case {
            path,
            value,
            fits,
            read_as,
        } in cases
        {
            let found = reader(changed(good, path, value));
            let expected = fits.then(|| changed(good, path, read_as.as_ref().unwrap_or(value)));
            if found.as_ref().ok() != expected.as_ref() {
                let expected = if *fits { "taken" } else { "refused" };
                let short = |text: String| text.chars().take(300).collect::<String>();
                wrong.push(format!(
                    "{name} {path} = {value} should be {expected}: {}",
                    short(format!("{found:?}"))
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{} differ:\n{}", wrong.len(), wrong.join("\n"));
}

/// The program on a computer can be newer than the server it asks.
#[test]
fn what_an_older_server_does_not_say_yet_may_be_missing() {
    let all: BTreeMap<String, Samples> =
        serde_json::from_str(include_str!("samples.json")).expect("the samples are JSON");
    let mut said = all["detailsSchema"].good.clone();
    said.as_object_mut().expect("it is an object").remove("street");
    let details: Details = serde_json::from_value(said).expect("the street may be missing");
    assert_eq!((details.street, details.city.is_some()), (None, true));
    let mut said = all["readySchema"].good.clone();
    said.as_object_mut().expect("it is an object").remove("toCheck");
    let ready: Ready = serde_json::from_value(said).expect("this may be missing");
    assert!(!ready.to_check);
}
