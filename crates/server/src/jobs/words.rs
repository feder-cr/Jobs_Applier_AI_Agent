//! A job of the service's jobs database as the person reads it.

use contract::{Job, Time, Workplace};
use store::text::{clean_line, web_link};
use url::form_urlencoded::Serializer;

use super::places::{country_name, country_of_code, is_state_code};
use crate::Server;
use crate::service::{CatalogEmploymentType, CatalogJob, WorkplaceType};

/// Draws the logo of a company, or a letter for one it does not know.
pub const LOGOS: &str = "https://logos.context.dev";

/// The job alone, before anything of the person's is put to it.
pub(super) fn job_of(server: &Server, job: CatalogJob) -> Job {
    let mut locations: Vec<String> = Vec::with_capacity(job.locations.len());
    for place in &job.locations {
        let place = place_of(place, &job.countries);
        if !place.is_empty() && !locations.contains(&place) {
            locations.push(place);
        }
    }
    Job {
        title: clean_line(&job.title),
        company: clean_line(&job.company_name),
        logo: logo_of(server, job.company_domain.as_deref()),
        locations,
        workplace: match job.workplace_type {
            WorkplaceType::Remote => Some(Workplace::Remote),
            WorkplaceType::Hybrid => Some(Workplace::Hybrid),
            WorkplaceType::Onsite => Some(Workplace::Onsite),
            _ => None,
        },
        employment: match job.employment_type {
            Some(CatalogEmploymentType::FullTime) => Some("Full-time".into()),
            Some(CatalogEmploymentType::PartTime) => Some("Part-time".into()),
            Some(CatalogEmploymentType::Contract) => Some("Contract".into()),
            _ => None,
        },
        salary: salary_of(&job),
        url: web_link(&job.url).unwrap_or_default(),
        listing_id: job.listing_id.into(),
        posted_at: Some(Time::new(job.posted_at)),
        application: None,
        score: None,
        fit: None,
    }
}

/// Where the company's logo is, by its web address.
fn logo_of(server: &Server, domain: Option<&str>) -> Option<String> {
    let client = server.settings.logos_client_id.as_deref()?;
    let domain = domain.filter(|domain| !domain.is_empty())?;
    let query = Serializer::new(String::new())
        .extend_pairs([
            ("publicClientId", client),
            ("domain", domain),
            ("type", "icon"),
            ("theme", "light"),
        ])
        .finish();
    Some(format!("{LOGOS}/?{query}"))
}

/// "Muscat, Muscat, Oman" and "Weston, , Kent" as someone would write them, and "Worthing, GB-WSX, GBR" without codes.
fn place_of(place: &str, countries: &[String]) -> String {
    let place = clean_line(place);
    let mut parts: Vec<&str> = place
        .split(',')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect();
    let among = |code: &str| countries.iter().any(|country| country == code);
    // "CA" after a city is a state, and in a job of both countries nobody can tell California from Canada.
    let country = parts.last().and_then(|last| {
        let is_state = is_state_code(last) && (parts.len() == 2 || among("US"));
        country_of_code(last).filter(|country| !is_state && among(country))
    });
    if let Some((code, name)) = country.and_then(|code| Some((code, country_name(code)?))) {
        parts.pop();
        parts.retain(|part| !is_region(part, code));
        parts.push(name);
    }
    parts.dedup_by_key(|part| part.to_lowercase());
    parts.join(", ")
}

/// "GB-WSX"
fn is_region(part: &str, country: &str) -> bool {
    let region = part.strip_prefix(country).and_then(|rest| rest.strip_prefix('-'));
    region.is_some_and(|region| {
        (1..=3).contains(&region.len())
            && region
                .bytes()
                .all(|one| one.is_ascii_uppercase() || one.is_ascii_digit())
    })
}

/// "$120k to $150k a year"
fn salary_of(job: &CatalogJob) -> Option<String> {
    let said = |amount: Option<f64>| {
        let amount = amount.filter(|amount| *amount != 0.0)?;
        Some(money(amount, job.salary_currency.as_deref().unwrap_or_default()))
    };
    let range = match (said(job.salary_min), said(job.salary_max)) {
        (Some(from), Some(to)) if from != to => format!("{from} to {to}"),
        (Some(same), Some(_)) => same,
        (Some(from), None) => format!("From {from}"),
        (None, Some(to)) => format!("Up to {to}"),
        (None, None) => return None,
    };
    let period = match job.salary_period.as_deref() {
        Some("hourly") => " an hour",
        Some("weekly") => " a week",
        Some("monthly") => " a month",
        Some("yearly") => " a year",
        _ => "",
    };
    Some(range + period)
}

fn money(amount: f64, currency: &str) -> String {
    let sign = sign_of(currency);
    if amount >= 10_000.0 {
        format!("{sign}{}k", rounded(amount / 1000.0, 1))
    } else {
        format!("{sign}{}", rounded(amount, 2))
    }
}

/// What stands before an amount in the English of the United States: the sign people know, or the code itself.
fn sign_of(currency: &str) -> String {
    let sign = match currency {
        "USD" => "$",
        "EUR" => "€",
        "GBP" => "£",
        "INR" => "₹",
        "JPY" => "¥",
        "AUD" => "A$",
        "BRL" => "R$",
        "CAD" => "CA$",
        "CNY" => "CN¥",
        "HKD" => "HK$",
        "ILS" => "₪",
        "KRW" => "₩",
        "MXN" => "MX$",
        "NZD" => "NZ$",
        "PHP" => "₱",
        "TWD" => "NT$",
        "VND" => "₫",
        "XCD" => "EC$",
        "XAF" => "FCFA\u{a0}",
        "XOF" => "F\u{202f}CFA\u{a0}",
        "XPF" => "CFPF\u{a0}",
        "XCG" => "Cg.\u{a0}",
        "XXX" => "¤",
        code if code.len() == 3 && code.bytes().all(|one| one.is_ascii_uppercase()) => {
            return format!("{code}\u{a0}");
        }
        _ => "",
    };
    sign.into()
}

/// "1,234.5": with commas, and with at most so many places behind the point.
fn rounded(amount: f64, places: u32) -> String {
    let parts = 10_u64.pow(places);
    // 1.005 is a little less than that as a double. People round what they read, which is 1.01.
    let all = (amount * parts as f64 * (1.0 + 1e-12)).round() as u64;
    let whole = (all / parts).to_string();
    let mut said = String::new();
    for (at, digit) in whole.char_indices() {
        if at > 0 && (whole.len() - at).is_multiple_of(3) {
            said.push(',');
        }
        said.push(digit);
    }
    let rest = format!("{:0width$}", all % parts, width = places as usize);
    match rest.trim_end_matches('0') {
        "" => said,
        rest => said + "." + rest,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pay_in(currency: &str, least: Option<f64>, most: Option<f64>, period: Option<&str>) -> Option<String> {
        salary_of(&CatalogJob {
            salary_min: least,
            salary_max: most,
            salary_currency: Some(currency.into()),
            salary_period: period.map(Into::into),
            ..CatalogJob::default()
        })
    }

    #[test]
    fn pay_is_said_the_way_people_say_it() {
        for (currency, least, most, period, words) in [
            (
                "USD",
                Some(120_000.0),
                Some(150_000.0),
                Some("yearly"),
                "$120k to $150k a year",
            ),
            (
                "USD",
                Some(127_500.0),
                Some(127_500.0),
                Some("yearly"),
                "$127.5k a year",
            ),
            ("USD", Some(25.0), Some(30.5), Some("hourly"), "$25 to $30.5 an hour"),
            ("EUR", Some(60_000.0), None, Some("yearly"), "From €60k a year"),
            ("GBP", None, Some(4500.0), Some("monthly"), "Up to £4,500 a month"),
            ("", Some(9000.0), Some(12_000.0), None, "9,000 to 12k"),
            (
                "CHF",
                Some(9000.0),
                None,
                Some("monthly"),
                "From CHF\u{a0}9,000 a month",
            ),
            ("CAD", Some(1_250_000.0), None, None, "From CA$1,250k"),
            ("dollars", Some(20.0), None, Some("daily"), "From 20"),
        ] {
            assert_eq!(pay_in(currency, least, most, period).as_deref(), Some(words));
        }
        assert_eq!(pay_in("USD", None, None, Some("yearly")), None);
        assert_eq!(pay_in("USD", Some(0.0), Some(0.0), Some("yearly")), None);
    }

    #[test]
    fn halves_are_rounded_up_as_they_are_read() {
        let two = [1.005, 2.675, 0.125, 9999.999, 0.001, 30.5].map(|amount| rounded(amount, 2));
        assert_eq!(two, ["1.01", "2.68", "0.13", "10,000", "0", "30.5"]);
        let one = [127.25, 127.35, 10.05, 999.95, 1_234_567.85].map(|amount| rounded(amount, 1));
        assert_eq!(one, ["127.3", "127.4", "10.1", "1,000", "1,234,567.9"]);
    }

    fn at(place: &str, countries: &[&str]) -> String {
        let countries: Vec<_> = countries.iter().map(|&code| code.to_owned()).collect();
        place_of(place, &countries)
    }

    #[test]
    fn a_place_is_said_once_without_the_holes_in_it() {
        for (place, countries, words) in [
            (
                "Sedgemoor, Weston-Super-Mare, , United Kingdom",
                &["GB"][..],
                "Sedgemoor, Weston-Super-Mare, United Kingdom",
            ),
            ("Muscat, Muscat, Oman", &["OM"], "Muscat, Oman"),
            ("SAU,,", &["SA"], "Saudi Arabia"),
            ("Worthing, GB-WSX, GBR", &["GB"], "Worthing, United Kingdom"),
            (
                "Waltham Abbey, England, GB",
                &["GB"],
                "Waltham Abbey, England, United Kingdom",
            ),
            ("Los Angeles, CA", &["US", "CA"], "Los Angeles, CA"),
            // California is not Canada, and New York City is not the whole country.
            ("CA", &["US"], "CA"),
            ("NYC", &["US"], "NYC"),
            (" , ", &["US"], ""),
            // In a job of both countries nobody can tell which one it is.
            ("Suite 4, Los Angeles, CA", &["US", "CA"], "Suite 4, Los Angeles, CA"),
            ("Toronto, Ontario, CA", &["CA"], "Toronto, Ontario, Canada"),
            ("Paris, FR", &["FR"], "Paris, France"),
            ("Singapore, SGP", &["SG"], "Singapore"),
            ("United States, USA", &["US"], "United States"),
        ] {
            assert_eq!(at(place, countries), words);
        }
    }

    #[test]
    fn three_letters_name_one_country_also_in_a_job_of_many() {
        let all = ["CH", "CN", "AR", "AE", "AT", "AU", "IR", "IE", "PL", "PT"];
        for (place, words) in [
            ("Shanghai, CHN", "Shanghai, China"),
            ("Dubai, ARE", "Dubai, United Arab Emirates"),
            ("Vienna, AUT", "Vienna, Austria"),
            ("Dublin, IRL", "Dublin, Ireland"),
            ("Warsaw, POL", "Warsaw, Poland"),
            ("Lisbon, PRT", "Lisbon, Portugal"),
        ] {
            assert_eq!(at(place, &all), words);
        }
        let codes = ["USA", "GBR", "ZWE", "DEU", "MEX", "DNK", "SWE", "XXX"].map(country_of_code);
        assert_eq!(
            codes,
            [
                Some("US"),
                Some("GB"),
                Some("ZW"),
                Some("DE"),
                Some("MX"),
                Some("DK"),
                Some("SE"),
                None
            ]
        );
    }
}
