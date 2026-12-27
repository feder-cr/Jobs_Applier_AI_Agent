//! Invented people for the tests and the pictures of the templates. The phone numbers are ones reserved for fiction.

use crate::{Location, ResumeDocument};

fn read(json: &str) -> ResumeDocument {
    serde_json::from_str(json).expect("the samples are resumes")
}

/// A short career, one page.
pub fn nurse() -> ResumeDocument {
    read(include_str!("samples/nurse.json"))
}

/// A long technical career, two pages, with names and tools that break careless readers. Its first page on letter paper
/// is the picture of each template.
pub fn engineer() -> ResumeDocument {
    read(include_str!("samples/engineer.json"))
}

/// A German Lebenslauf.
pub fn buyer() -> ResumeDocument {
    read(include_str!("samples/buyer.json"))
}

/// The nurse's resume with the letters of other scripts and languages in it.
pub fn written(name: &str, city: &str, highlights: &[&str]) -> ResumeDocument {
    let mut person = nurse();
    person.basics.name = name.into();
    person.basics.location = Location {
        city: Some(city.into()),
        region: None,
        country_code: None,
    };
    person.work[0].highlights = highlights.iter().map(|&line| line.into()).collect();
    person
}

pub fn scripts() -> [ResumeDocument; 5] {
    [
        written(
            "Олександра Ґудзенко",
            "Київ",
            &[
                "Провела 120 зустрічей із пацієнтами їхньою мовою.",
                "Ёлка, вьюга, съезд.",
            ],
        ),
        written(
            "Ελένη Παπαδοπούλου",
            "Αθήνα",
            &["Φρόντισα 40 ασθενείς σε κάθε βάρδια.", "Ήταν ένα δύσκολο έργο."],
        ),
        written(
            "Nguyễn Thị Hồng Đào",
            "Đà Nẵng",
            &["Chăm sóc bệnh nhân tại khoa cấp cứu.", "Hướng dẫn các điều dưỡng mới."],
        ),
        written(
            "İpek Yıldız-Çağlar",
            "Eskişehir",
            &["Gece vardiyasında ağır hastaların bakımını üstlendi."],
        ),
        written(
            "Ștefan Țăranu",
            "Brașov",
            &["Îngrijirea pacienților în secția de urgențe."],
        ),
    ]
}
