//! What every company's form asks. It is typed once, here.
use super::forms::Mistakes;
use contract::{Details, WorkAuthorization};
use dioxus::prelude::*;
use rules::countries::{countries, country_name, has_postal_codes};
use rules::details::Permit;
use ui::{Button, Cross, Field, Select};

/// The contract's.
const MOST_COUNTRIES: usize = 20;

/// The fields, without a button.
#[component]
pub fn DetailsFields(
    details: Signal<Details>,
    wrong: Mistakes,
    /// Setting up is short: it asks for what has to be there, and shows of the rest what is known already, because all of it
    /// goes into applications. The profile has every field.
    known: Option<Details>,
) -> Element {
    let is = details.read();
    let wrong = |field: &str| wrong.get(field).cloned();
    let some = |text: &Option<String>| text.clone().unwrap_or_default();
    let everywhere = countries().map(|one| (one.code.to_owned(), one.name.to_owned()));
    let own = "Forms get your AIHawk address instead, so that you read the answers here.";
    let shows = |rest: fn(&Details) -> &Option<String>| {
        let is_there = |known| rest(known).as_ref().is_some_and(|text| !text.is_empty());
        known.as_ref().is_none_or(is_there)
    };
    let no_codes = (!has_postal_codes(&is.country)).then_some("optional");
    // A link is text here: a field for addresses refuses "linkedin.com/in/ada", which is how people write it.
    rsx! {
        div { class: "form",
            Field { id: "first-name", label: "First name", value: "{is.first_name}", wrong: wrong("firstName"), oninput: move |to| details.write().first_name = to, autocomplete: "given-name", maxlength: "200" }
            Field { id: "last-name", label: "Last name", value: "{is.last_name}", wrong: wrong("lastName"), oninput: move |to| details.write().last_name = to, autocomplete: "family-name", maxlength: "200" }
            Field { id: "email", label: "Email", value: "{is.email}", wrong: wrong("email"), oninput: move |to| details.write().email = to, kind: "email", hint: own, whole: true, autocomplete: "email", autocapitalize: "none", maxlength: "200" }
            Field { id: "phone", label: "Phone, with country code", value: "{is.phone}", wrong: wrong("phone"), oninput: move |to| details.write().phone = to, kind: "tel", autocomplete: "tel", placeholder: "+1 555 0100", maxlength: "200" }
            Select { id: "country", label: "Country you live in", options: everywhere.collect::<Vec<_>>(), value: "{is.country}", wrong: wrong("country"), onchange: move |to| details.write().country = to, autocomplete: "country" }
            Field { id: "street", label: "Street and number", soft: "optional", value: some(&is.street), wrong: wrong("street"), oninput: move |to| details.write().street = Some(to), hint: "Some companies’ forms cannot go without it.", whole: true, autocomplete: "street-address", maxlength: "200" }
            Field { id: "city", label: "City", soft: "optional", value: some(&is.city), wrong: wrong("city"), oninput: move |to| details.write().city = Some(to), autocomplete: "address-level2", maxlength: "200" }
            if shows(|one| &one.state) {
                Field { id: "state", label: "State or region", soft: "optional", value: some(&is.state), wrong: wrong("state"), oninput: move |to| details.write().state = Some(to), autocomplete: "address-level1", maxlength: "200" }
            }
            Field { id: "zip", label: "ZIP or postal code", soft: no_codes, value: "{is.postal_code}", wrong: wrong("postalCode"), oninput: move |to| details.write().postal_code = to, autocomplete: "postal-code", maxlength: "200" }
            if shows(|one| &one.linkedin) {
                Field { id: "linkedin", label: "LinkedIn", soft: "optional", value: some(&is.linkedin), wrong: wrong("linkedin"), oninput: move |to| details.write().linkedin = Some(to), inputmode: "url", autocapitalize: "none", autocomplete: "off", placeholder: "linkedin.com/in/your-name", maxlength: "200" }
            }
            if shows(|one| &one.github) {
                Field { id: "github", label: "GitHub", soft: "optional", value: some(&is.github), wrong: wrong("github"), oninput: move |to| details.write().github = Some(to), inputmode: "url", autocapitalize: "none", autocomplete: "off", placeholder: "github.com/your-name", maxlength: "200" }
            }
            if shows(|one| &one.website) {
                Field { id: "website", label: "Website", soft: "optional", value: some(&is.website), wrong: wrong("website"), oninput: move |to| details.write().website = Some(to), inputmode: "url", autocapitalize: "none", autocomplete: "off", maxlength: "200" }
            }
        }
        Permits {
            permits: is.work_authorizations.clone(),
            home: "{is.country}",
            wrong: wrong("workAuthorizations"),
            onchange: move |to| details.write().work_authorizations = to,
        }
    }
}

/// The country that is added next: the one they live in, or else the first that is not there yet.
fn next_country(permits: &[WorkAuthorization], home: &str) -> Option<&'static str> {
    let is_free = |code: &&str| permits.iter().all(|one| one.country != *code);
    let home = countries().map(|one| one.code).find(|code| *code == home);
    let all = home.into_iter().chain(countries().map(|one| one.code));
    all.into_iter().find(is_free).filter(|_| permits.len() < MOST_COUNTRIES)
}

#[component]
fn Permits(
    permits: Vec<WorkAuthorization>,
    home: String,
    wrong: Option<String>,
    onchange: EventHandler<Vec<WorkAuthorization>>,
) -> Element {
    let next = next_country(&permits, &home);
    let had = permits.clone();
    // Its own country, and those that are not in the list yet.
    let open_to = |own: &str| {
        let is_open = |code: &str| code == own || had.iter().all(|one| one.country != code);
        let open = countries().filter(|one| is_open(one.code));
        open.map(|one| (one.code.to_owned(), one.name.to_owned()))
            .collect::<Vec<_>>()
    };
    let ways = Permit::ALL.map(|permit| (format!("{permit:?}"), permit.words().to_owned()));
    let set = |at: usize| {
        let permits = permits.clone();
        move |one: WorkAuthorization| {
            let mut permits = permits.clone();
            permits[at] = one;
            onchange.call(permits);
        }
    };
    let without = |at: usize| {
        let mut permits = permits.clone();
        permits.remove(at);
        permits
    };
    let add = {
        let permits = permits.clone();
        move |_| {
            let new = next.map(|country| Permit::Yes.in_country(country));
            onchange.call(permits.iter().cloned().chain(new).collect());
        }
    };
    rsx! {
        fieldset { class: "work-in",
            legend { class: "label", "Where you may work" }
            p { class: "soft", "Almost every form asks this. AIHawk answers it with what you say here, and asks you about any other country." }
            for (at , one) in permits.iter().enumerate() {
                div { key: "{at}", class: "where",
                    Select {
                        id: "permit-{at}-country",
                        label: "Country",
                        unnamed: true,
                        options: open_to(&one.country),
                        value: "{one.country}",
                        onchange: {
                            let (set, one) = (set(at), one.clone());
                            move |country| set(WorkAuthorization { country, ..one.clone() })
                        },
                    }
                    div { class: "grow",
                        Select {
                            id: "permit-{at}",
                            label: "Your permission to work there",
                            unnamed: true,
                            options: ways.to_vec(),
                            value: "{Permit::of(one):?}",
                            onchange: {
                                let (set, country) = (set(at), one.country.clone());
                                move |way: String| {
                                    let permit = Permit::ALL.into_iter().find(|permit| format!("{permit:?}") == way);
                                    if let Some(permit) = permit {
                                        set(permit.in_country(country.clone()));
                                    }
                                }
                            },
                        }
                    }
                    button {
                        class: "x",
                        r#type: "button",
                        "aria-label": "Take out {country_name(&one.country).unwrap_or(&one.country)}",
                        onclick: {
                            let without = without(at);
                            move |_| onchange.call(without.clone())
                        },
                        Cross {}
                    }
                }
            }
            if let Some(wrong) = wrong {
                p { class: "wrong", "{wrong}" }
            }
            Button { onclick: add, disabled: next.is_none(), "Add a country" }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_country_one_lives_in_is_added_first_and_none_twice() {
        assert_eq!(next_country(&[], "DE"), Some("DE"));
        let home = [Permit::Yes.in_country("DE")];
        let first = countries().next().expect("there are countries").code;
        assert_eq!(next_country(&home, "DE"), Some(first));
        assert_eq!(next_country(&[], "XX"), Some(first), "a country that is none");
        let many: Vec<_> = countries()
            .take(MOST_COUNTRIES)
            .map(|one| Permit::No.in_country(one.code))
            .collect();
        assert_eq!(next_country(&many, "DE"), None);
    }
}
