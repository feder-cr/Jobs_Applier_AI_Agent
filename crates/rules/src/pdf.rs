//! A PDF of the person's own, shown by the browser and never kept by it.

use crate::links::encoded;

/// The headers it goes out with.
pub fn headers(file_name: &str) -> [(&'static str, String); 4] {
    [
        ("Content-Type", "application/pdf".into()),
        (
            "Content-Disposition",
            format!("inline; filename*=UTF-8''{}", encoded(file_name)),
        ),
        ("Cache-Control", "no-store".into()),
        ("Cross-Origin-Resource-Policy", "same-origin".into()),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_name_cannot_write_a_header_of_its_own() {
        let [_, (_, shown), ..] = headers("Zoë Example.pdf\r\nX: \"1\"");
        assert_eq!(
            shown,
            "inline; filename*=UTF-8''Zo%C3%AB%20Example.pdf%0D%0AX%3A%20%221%22"
        );
    }
}
