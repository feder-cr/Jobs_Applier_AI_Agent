//! Where someone lives, and where a job is.

use crate::words::plain;
use contract::Workplace;

/// The place on a resume, in parts: "Austin, TX" in "US".
#[derive(Debug, Clone, Default)]
pub struct Home {
    city: Option<String>,
    region: Option<String>,
    country: Option<String>,
}

/// How a job lies to someone's home.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Distance {
    SameCity,
    SameRegion,
    SameCountry,
    /// It can be done from their home.
    Remote,
    /// It can be done from home, and names a place that is not theirs: some of these want people who live there.
    RemoteElsewhere,
    Abroad,
    /// One of the two places is not known.
    Unknown,
}

fn parts(place: &str) -> impl Iterator<Item = String> {
    place
        .split(',')
        .map(|part| plain(part.trim()))
        .filter(|part| !part.is_empty())
}

impl Home {
    pub fn new(place: Option<&str>, country: Option<&str>) -> Self {
        let mut parts = place.into_iter().flat_map(parts);
        Self {
            city: parts.next(),
            region: parts.next(),
            country: country.map(plain),
        }
    }

    pub fn distance(&self, workplace: Option<Workplace>, places: &[String], countries: &[String]) -> Distance {
        let abroad = match &self.country {
            Some(home) if !countries.is_empty() => !countries.iter().any(|country| plain(country) == *home),
            _ => false,
        };
        if abroad {
            return Distance::Abroad;
        }
        let is_there = |part: &Option<String>, nth: usize| {
            let part = part.as_ref();
            part.is_some_and(|part| places.iter().any(|place| parts(place).nth(nth).as_ref() == Some(part)))
        };
        // "Austin, TX", and not "Remote, United States".
        let is_town = |place: &String| parts(place).count() > 1 && !plain(place).contains("remote");
        if is_there(&self.city, 0) {
            Distance::SameCity
        } else if is_there(&self.region, 1) {
            Distance::SameRegion
        } else if workplace == Some(Workplace::Remote) {
            if places.iter().any(is_town) {
                Distance::RemoteElsewhere
            } else {
                Distance::Remote
            }
        } else if self.country.is_some() && !countries.is_empty() {
            Distance::SameCountry
        } else {
            Distance::Unknown
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_job_lies_near_or_far() {
        let home = Home::new(Some("Austin, TX"), Some("US"));
        let distance =
            |workplace, place: &str, country: &str| home.distance(workplace, &[place.into()], &[country.into()]);
        assert_eq!(distance(None, "Austin, TX, United States", "US"), Distance::SameCity);
        assert_eq!(distance(None, "Dallas, TX, United States", "US"), Distance::SameRegion);
        assert_eq!(
            distance(None, "Portland, OR, United States", "US"),
            Distance::SameCountry
        );
        assert_eq!(distance(Some(Workplace::Remote), "Remote", "US"), Distance::Remote);
        assert_eq!(
            distance(Some(Workplace::Remote), "Remote, United States", "US"),
            Distance::Remote
        );
        assert_eq!(
            distance(Some(Workplace::Remote), "Sacramento, CA", "US"),
            Distance::RemoteElsewhere
        );
        assert_eq!(
            distance(Some(Workplace::Remote), "Dallas, TX", "US"),
            Distance::SameRegion
        );
        assert_eq!(
            distance(Some(Workplace::Remote), "Berlin, Germany", "DE"),
            Distance::Abroad
        );
        assert_eq!(home.distance(None, &[], &[]), Distance::Unknown);
        assert_eq!(
            Home::default().distance(None, &["Austin".into()], &["US".into()]),
            Distance::Unknown
        );
    }
}
