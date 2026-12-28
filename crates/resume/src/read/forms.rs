//! Resumes that are filled-in forms: what a form prints before a value is not part of it.

use super::said::is_role;
use crate::pattern::patterns;
use regex::Regex;

patterns! {
    /// "2. Site Engineer".
    NUMBERED = r"^\d{1,2}[.)]\s+(\p{Lu}.*[^.;:])$";
    /// "Company: Acme", "Cargo: Contador".
    LABELLED = r"(?i)^(?:company|company name|employer|organi[sz]ation|designation|position|position held|role|job title|title|location|city|firma|unternehmen|arbeitgeber|funktion|stelle|ort|entreprise|société|employeur|poste|fonction|lieu|empresa|cargo|puesto|función|função|localidade?|ciudad|cidade|azienda|datore di lavoro|ruolo|posizione|mansione|luogo|sede|bedrijf|werkgever|functie|plaats)\s*:\s*(\S.*)$";
    /// The first form of Europass, with the names on the left: "• Nome e indirizzo del datore di lavoro   Hotel Belvedere".
    EUROPASS = r"(?i)^[•·-]?\s*(?:(?:dat\p{L}+|fechas?) \([^)]*\)|(?:name|nom|nome|nombre|naam) (?:and|und|et|y|e|en) (?:address|adresse|dirección|endereço|indirizzo|adres) (?:of|des|de|del|do|van)(?: (?:l['’])?(?:employer|arbeitgebers|employeur|empleador|empregador|datore|werkgever)(?: di(?: lavoro)?)?)?|occupation or position held|beruf oder funktion|fonction ou poste occupé|(?:puesto|profesión|función|função) [ou]u? cargo \p{L}+|tipo di impiego|beroep of functie|main activities and responsibilities|wichtigste tätigkeiten und zuständigkeiten|principales activités et responsabilités|principales actividades y responsabilidades|principais actividades e responsabilidades|principali mansioni e(?: responsabilità)?|voornaamste taken en verantwoordelijkheden)\s*:?(?:\s+(\S.*))?$";
    /// Its lines that say nothing of a job: the branch, and what is left of a name that took two lines.
    LEFT_OUT = r"(?i)^[•·-]?\s*(?:(?:type of business or sector|tätigkeitsbereich oder branche|type ou secteur d.activité|tipo de empresa ou? sector|tipo di azienda o settore|soort bedrijf of sector)\b.*|(?:di )?lavoro|responsabilità)$";
}

/// "2. Site Engineer" and "Position: Site Engineer" as "Site Engineer". Nothing when the line is all the form's.
fn value_of(line: &str) -> Option<&str> {
    if LEFT_OUT.is_match(line) {
        return None;
    }
    let behind = |label: &Regex| Some(label.captures(line)?.get(1).map(|value| value.as_str()));
    let numbered =
        behind(&NUMBERED).filter(|title| title.is_some_and(|title| is_role(title) && title.split(' ').count() <= 6));
    numbered
        .or_else(|| behind(&LABELLED))
        .or_else(|| behind(&EUROPASS))
        .unwrap_or(Some(line))
}

pub(super) fn values_of<'a>(lines: &[&'a str]) -> Vec<&'a str> {
    lines.iter().filter_map(|line| value_of(line)).collect()
}
