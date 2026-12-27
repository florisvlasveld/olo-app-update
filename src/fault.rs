//! Why there is no answer, or why nothing was installed.

use std::{fmt, io, path::Path};

/// Each with the detail, which is for the log. [`Fault::words`] is for a
/// person.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fault {
    /// No answer from GitHub, or not the one it should give.
    Network(String),
    /// It isn't what its checksum says.
    Damaged(String),
    /// Too large, for another Olo, or with something in it that doesn't
    /// belong there.
    Contents(String),
    /// What the new program said instead of its version.
    WontStart(String),
    DiskFull(String),
    /// The folder that can't be written to.
    CantWrite(String, String),
    /// By the person: there is nothing to say.
    Stopped,
}

/// The English of every fault, for an app's catalogs. `{}` is a folder. They
/// come after “couldn’t be installed: ”, and before a full stop.
pub const WORDS: [&str; 6] = [
    "GitHub couldn’t be reached",
    "the download was damaged",
    "the archive doesn’t hold what it should",
    "the new version didn’t start on this computer",
    "the disk is full",
    "it couldn’t write to {}",
];

impl Fault {
    /// Which of [`WORDS`], and what goes in the place of `{}`. None for one
    /// that a person made.
    pub fn words(&self) -> Option<(&'static str, &str)> {
        Some(match self {
            Fault::Network(_) => (WORDS[0], ""),
            Fault::Damaged(_) => (WORDS[1], ""),
            Fault::Contents(_) => (WORDS[2], ""),
            Fault::WontStart(_) => (WORDS[3], ""),
            Fault::DiskFull(_) => (WORDS[4], ""),
            Fault::CantWrite(folder, _) => (WORDS[5], folder),
            Fault::Stopped => return None,
        })
    }

    /// Something that went wrong while writing `at`.
    pub(crate) fn disk(at: &Path, e: &io::Error) -> Fault {
        let said = format!("{}: {e}", at.display());
        match e.kind() {
            io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded | io::ErrorKind::FileTooLarge => Fault::DiskFull(said),
            _ => Fault::CantWrite(at.parent().unwrap_or(at).display().to_string(), said),
        }
    }
}

/// In English with the detail: for a log and for an agent.
impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let Some((words, folder)) = self.words() else { return f.write_str("it was stopped") };
        f.write_str(&words.replace("{}", folder))?;
        match self {
            Fault::Network(e) | Fault::Damaged(e) | Fault::Contents(e) | Fault::WontStart(e) | Fault::DiskFull(e) | Fault::CantWrite(_, e) => write!(f, " ({e})"),
            Fault::Stopped => Ok(()),
        }
    }
}

impl std::error::Error for Fault {}
