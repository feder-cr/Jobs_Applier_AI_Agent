//! The resume of someone who is not signed in. It stays in this tab: what was read from it goes along with each search, and
//! the file goes into their account when they make one. Both are gone with the tab, or as soon as they say so.
use crate::data::jobs::Read;
use crate::data::person::Pdf;
use rules::search::Wanted;
use serde::{Deserialize, Serialize};
use ui::Device;
use ui::device::Keeping;

const READ: &str = "aihawk-resume";
const FILE: &str = "aihawk-resume-file";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Given {
    pub file_name: String,
    pub read: Read,
}

impl Given {
    /// The titles that were found in it, as they are looked for.
    pub fn titles(&self) -> Vec<String> {
        Wanted::read(&self.read.search)
            .map(|search| search.title)
            .unwrap_or_default()
    }

    /// The search that it makes. None without a title: that would find every job there is.
    pub fn search(&self) -> Option<String> {
        (!self.titles().is_empty()).then(|| self.read.search.clone())
    }

    pub fn kept(device: &dyn Device) -> Option<Self> {
        serde_json::from_str(&device.kept(READ, Keeping::Visit)?).ok()
    }

    /// The file may be too large for the tab. Then it is asked for once more when it is needed.
    pub fn keep(&self, device: &dyn Device, bytes: &[u8]) {
        forget(device);
        let read = serde_json::to_string(self).ok();
        device.keep(READ, read.as_deref(), Keeping::Visit);
        device.keep(FILE, Some(&as_text(bytes)), Keeping::Visit);
    }

    pub fn file(&self, device: &dyn Device) -> Option<Pdf> {
        Some(Pdf {
            name: self.file_name.clone(),
            bytes: as_bytes(&device.kept(FILE, Keeping::Visit)?),
        })
    }
}

pub fn forget(device: &dyn Device) {
    for name in [READ, FILE] {
        device.keep(name, None, Keeping::Visit);
    }
}

/// A letter for each byte: a tab keeps only text, and this is a quarter shorter than base64.
fn as_text(bytes: &[u8]) -> String {
    bytes.iter().copied().map(char::from).collect()
}

fn as_bytes(text: &str) -> Vec<u8> {
    text.chars().map(|letter| letter as u8).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_comes_back_as_it_was_given() {
        let file: Vec<u8> = (0..=255).chain(*b"%PDF-1.7\r\n").collect();
        let text = as_text(&file);
        assert_eq!(text.chars().count(), file.len());
        assert_eq!(as_bytes(&text), file);
    }
}
