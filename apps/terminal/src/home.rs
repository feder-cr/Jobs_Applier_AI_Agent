//! AIHawk's folder, `~/.aihawk`: the keys, the settings and where everything it remembers is. It is the same one, file by
//! file, that the version in Python kept, so nobody signs in again. docs/configuration.md says what each file is.

use contract::{AiPlan, ApiKey};
use regex::{Captures, Regex};
use serde::de::IgnoredAny;
use serde_json::{Map, Value};
use std::borrow::Cow;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::thread::sleep;
use std::time::Duration;
use std::{env, fs};

pub const KEY_VARIABLE: &str = "AIHAWK_KEY";
/// Set to anything, this run is a trial: everything can be looked at, and nothing is sent or bought.
const TRIAL_VARIABLE: &str = "AIHAWK_DRY_RUN";
/// What the person types to run AIHawk when it is not `aihawk`.
const COMMAND_VARIABLE: &str = "AIHAWK_COMMAND";

#[derive(Debug, thiserror::Error)]
pub enum BadSettings {
    #[error("{} is not valid YAML: {why}", path.display())]
    NotYaml { path: PathBuf, why: String },
    #[error("{} must be a mapping of settings", path.display())]
    NotAMapping { path: PathBuf },
}

#[derive(Debug, Clone)]
pub struct Home {
    folder: PathBuf,
}

impl Home {
    /// The person's own.
    pub fn of_the_person() -> Result<Self, BadSettings> {
        Self::at(env::home_dir().unwrap_or_default().join(".aihawk"))
    }

    /// No setting is read at the moment, but a file that cannot be read is still said.
    pub fn at(folder: PathBuf) -> Result<Self, BadSettings> {
        let path = folder.join("aihawk.yaml");
        if let Ok(text) = fs::read_to_string(&path) {
            let text = text.trim_start_matches('\u{feff}');
            // YAML lets a key stand twice, and the version in Python did.
            let options = || serde_saphyr::options! { duplicate_keys: serde_saphyr::DuplicateKeyPolicy::LastWins };
            if let Err(error) = serde_saphyr::from_str_with_options::<IgnoredAny>(text, options()) {
                let why = error.to_string();
                return Err(BadSettings::NotYaml { path, why });
            }
            if serde_saphyr::from_str_with_options::<Option<Map<String, Value>>>(text, options()).is_err() {
                return Err(BadSettings::NotAMapping { path });
            }
        }
        Ok(Self { folder })
    }

    pub fn data(&self, name: &str) -> PathBuf {
        self.folder.join("data").join(name)
    }

    pub fn store_file(&self) -> PathBuf {
        self.data("jobs.db")
    }

    /// Every application and how it went, for a spreadsheet.
    pub fn applied_file(&self) -> PathBuf {
        self.folder.join("applied.csv")
    }

    pub fn chatgpt_file(&self) -> PathBuf {
        self.folder.join("chatgpt.json")
    }

    /// Until when a Claude plan past its limit is left alone, in seconds since 1970.
    pub fn claude_rest(&self) -> PathBuf {
        self.data("claude_rest")
    }

    fn account_file(&self) -> PathBuf {
        self.folder.join("account")
    }

    fn link_file(&self) -> PathBuf {
        self.folder.join("link")
    }

    fn plan_file(&self) -> PathBuf {
        self.folder.join("plan")
    }

    /// The key to AIHawk: from the environment, or the one kept when the person signed in on this computer.
    pub fn account_key(&self) -> Option<ApiKey> {
        from_environment(KEY_VARIABLE)
            .or_else(|| kept(&self.account_file()))
            .map(ApiKey::new)
    }

    pub fn save_account(&self, key: &ApiKey) -> io::Result<()> {
        save_private(&self.account_file(), key.secret().trim())
    }

    pub fn forget_account(&self) -> io::Result<()> {
        remove(&self.account_file())
    }

    /// The key with which this computer takes work from the website. It opens nothing else.
    pub fn link_key(&self) -> Option<ApiKey> {
        kept(&self.link_file()).map(ApiKey::new)
    }

    pub fn save_link_key(&self, key: &ApiKey) -> io::Result<()> {
        save_private(&self.link_file(), key.secret().trim())
    }

    pub fn forget_link(&self) -> io::Result<()> {
        remove(&self.link_file())
    }

    /// The plan the person chose on this computer.
    pub fn plan(&self) -> Option<AiPlan> {
        kept(&self.plan_file()).and_then(|name| AiPlan::named(&name))
    }

    pub fn choose_plan(&self, plan: AiPlan) -> io::Result<()> {
        fs::create_dir_all(&self.folder)?;
        fs::write(self.plan_file(), plan.as_str())
    }

    pub fn forget_plan(&self) -> io::Result<()> {
        remove(&self.plan_file())?;
        remove(&self.claude_rest())
    }

    /// Whether the version that opened a browser read a resume here: its person knows AIHawk as a program that sends
    /// nothing to anyone.
    pub fn was_here_before(&self) -> bool {
        let is_resume = |file: fs::DirEntry| file.file_name().to_string_lossy().starts_with("original-cv.");
        self.folder.join("cv.md").is_file()
            || fs::read_dir(self.data("cvs")).is_ok_and(|files| files.flatten().any(is_resume))
    }
}

fn from_environment(variable: &str) -> Option<String> {
    let value = env::var(variable).ok()?.trim().to_owned();
    (!value.is_empty()).then_some(value)
}

pub fn key_is_in_the_environment() -> bool {
    from_environment(KEY_VARIABLE).is_some()
}

pub fn is_a_trial() -> bool {
    from_environment(TRIAL_VARIABLE).is_some()
}

/// How the person starts AIHawk.
pub fn command() -> String {
    env::var(COMMAND_VARIABLE)
        .ok()
        .filter(|command| !command.is_empty())
        .unwrap_or_else(|| "aihawk".into())
}

/// A line for the person, with every `aihawk` command in it as they can type it.
pub fn typed<'a>(words: &'a str, command: &str) -> Cow<'a, str> {
    static COMMAND: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\baihawk( [a-z])").expect("a test uses it"));
    COMMAND.replace_all(words, |found: &Captures<'_>| format!("{command}{}", &found[1]))
}

/// What a file of one word says. One that a person wrote on Windows may begin with a mark.
fn kept(path: &Path) -> Option<String> {
    let text = fs::read_to_string(path).ok()?;
    let word = text.trim_start_matches('\u{feff}').trim();
    (!word.is_empty()).then(|| word.to_owned())
}

pub fn remove(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// A secret in a file only its owner reads. It is written beside the old one, made that way from the start, and takes its
/// place whole: nobody else can read it even for a moment, and it is never half written.
pub fn save_private(path: &Path, text: &str) -> io::Result<()> {
    let beside = beside(path);
    remove(&beside)?;
    let mut open = fs::OpenOptions::new();
    open.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut open, 0o600);
    let mut file = open.open(&beside)?;
    file.write_all(text.as_bytes())?;
    drop(file);
    for _ in 0..20 {
        match fs::rename(&beside, path) {
            // Windows: another run of AIHawk is reading the old one at this moment.
            Err(error) if error.kind() == io::ErrorKind::PermissionDenied => sleep(Duration::from_millis(50)),
            done => return done,
        }
    }
    fs::rename(&beside, path)
}

/// Where a file is written before it takes the place of the one at `path`. Makes the folder.
pub fn beside(path: &Path) -> PathBuf {
    if let Some(folder) = path.parent() {
        // A folder that cannot be made is said by whoever writes in it.
        let _ = fs::create_dir_all(folder);
    }
    let mut name = path.file_name().unwrap_or_default().to_owned();
    name.push(".tmp");
    path.with_file_name(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn home() -> (tempfile::TempDir, Home) {
        let folder = tempfile::tempdir().unwrap();
        let home = Home::at(folder.path().join(".aihawk")).unwrap();
        (folder, home)
    }

    #[test]
    fn a_new_folder_holds_nothing_and_none_is_made_to_look() {
        let (_folder, home) = home();
        assert!(home.link_key().is_none() && home.plan().is_none() && !home.was_here_before());
        assert!(!home.folder.exists());
        home.forget_plan().unwrap();
        home.forget_link().unwrap();
    }

    #[test]
    fn a_key_is_in_a_file_that_only_its_owner_reads_and_takes_the_place_of_the_one_before() {
        let (_folder, home) = home();
        home.save_link_key(&ApiKey::new(" ahk_1\n")).unwrap();
        home.save_link_key(&ApiKey::new("ahk_2")).unwrap();
        assert_eq!(home.link_key(), Some(ApiKey::new("ahk_2")));
        assert_eq!(fs::read_to_string(home.link_file()).unwrap(), "ahk_2");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(home.link_file()).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
        let files: Vec<_> = fs::read_dir(&home.folder).unwrap().flatten().collect();
        assert_eq!(files.len(), 1, "nothing is left beside it");
        // What was left by a run that was killed does not stop the next one.
        fs::write(beside(&home.link_file()), "half").unwrap();
        home.save_link_key(&ApiKey::new("ahk_3")).unwrap();
        assert_eq!(home.link_key(), Some(ApiKey::new("ahk_3")));
        home.forget_link().unwrap();
        assert!(home.link_key().is_none());
    }

    #[test]
    fn a_file_somebody_wrote_by_hand_is_read_with_its_mark_and_its_line() {
        let (_folder, home) = home();
        fs::create_dir_all(&home.folder).unwrap();
        fs::write(home.link_file(), "\u{feff}ahk_1\r\n").unwrap();
        assert_eq!(home.link_key(), Some(ApiKey::new("ahk_1")));
        for (said, plan) in [
            ("claude\n", Some(AiPlan::Claude)),
            ("chatgpt", Some(AiPlan::Chatgpt)),
            ("gemini", None),
        ] {
            fs::write(home.plan_file(), said).unwrap();
            assert_eq!(home.plan(), plan, "{said}");
        }
    }

    #[test]
    fn to_forget_the_plan_forgets_how_long_it_rests() {
        let (_folder, home) = home();
        home.choose_plan(AiPlan::Claude).unwrap();
        assert_eq!(home.plan(), Some(AiPlan::Claude));
        fs::create_dir_all(home.claude_rest().parent().unwrap()).unwrap();
        fs::write(home.claude_rest(), "1").unwrap();
        home.forget_plan().unwrap();
        assert!(home.plan().is_none() && !home.claude_rest().exists());
    }

    #[test]
    fn a_settings_file_that_cannot_be_read_is_said_and_any_other_is_left_alone() {
        let folder = tempfile::tempdir().unwrap();
        let read = |text: &str| {
            fs::write(folder.path().join("aihawk.yaml"), text).unwrap();
            Home::at(folder.path().into()).map(|_| ())
        };
        for fine in [
            "",
            "# nothing\n",
            "\u{feff}max_age_days: 7\n",
            "filters:\n  include: [a, b]\n1: x\na: 1\na: 2\n",
        ] {
            assert!(read(fine).is_ok(), "{fine:?}");
        }
        let broken = read("a: [1, 2\nb: }").unwrap_err().to_string();
        assert!(broken.contains("aihawk.yaml is not valid YAML: "), "{broken}");
        for not_settings in ["- a\n- b\n", "hello"] {
            let wrong = read(not_settings).unwrap_err().to_string();
            assert!(wrong.ends_with("aihawk.yaml must be a mapping of settings"), "{wrong}");
        }
    }

    #[test]
    fn the_version_that_opened_a_browser_is_known_by_the_resume_it_read() {
        let (_folder, home) = home();
        fs::create_dir_all(home.data("cvs")).unwrap();
        fs::write(home.data("cvs/cv-name.txt"), "").unwrap();
        assert!(!home.was_here_before());
        fs::write(home.data("cvs/original-cv.pdf"), "").unwrap();
        assert!(home.was_here_before());
    }

    #[test]
    fn a_command_in_a_line_is_the_one_the_person_types() {
        let typed = |words| typed(words, "uvx aihawk").into_owned();
        assert_eq!(typed("Run: aihawk login"), "Run: uvx aihawk login");
        assert_eq!(
            typed("run: aihawk link --sign-out, then: aihawk link chatgpt"),
            "run: uvx aihawk link --sign-out, then: uvx aihawk link chatgpt"
        );
        for other in ["AIHawk lost it", "https://aihawk.app/link", "myaihawk is", "aihawk"] {
            assert_eq!(typed(other), other);
        }
    }
}
