//! The files of a release, put where its `install.sh` puts them.
//!
//! Everything is first copied to a hidden name beside where it goes: what
//! can fail for want of room fails there. Then each takes its place with a
//! rename, the program last. If one can't, those before it go back.

use std::{
    io,
    path::{Path, PathBuf},
};

use crate::Fault;

/// Something that takes a place: a file, or a folder of the app's own.
struct Piece {
    to: PathBuf,
    /// The new one, `.NAME.new`.
    new: PathBuf,
    /// The old one, `.NAME.old`, for as long as it may have to go back.
    old: PathBuf,
    /// It has taken its place.
    placed: bool,
    /// There was an old one.
    had: bool,
}

impl Piece {
    fn at(to: PathBuf) -> Piece {
        let beside = |what: &str| to.with_file_name(format!(".{}.{what}", to.file_name().unwrap_or_default().to_string_lossy()));
        Piece { new: beside("new"), old: beside("old"), to, placed: false, had: false }
    }

    fn take(&mut self) -> io::Result<()> {
        self.had = std::fs::symlink_metadata(&self.to).is_ok();
        if self.had && self.to.is_dir() {
            std::fs::rename(&self.to, &self.old)?;
        } else if self.had {
            // (A second name for it. The place is never empty.)
            std::fs::hard_link(&self.to, &self.old).or_else(|_| std::fs::copy(&self.to, &self.old).map(|_| ()))?;
        }
        std::fs::rename(&self.new, &self.to).inspect_err(|_| _ = std::fs::rename(&self.old, &self.to))?;
        self.placed = true;
        Ok(())
    }

    fn back(&self) {
        if self.placed && self.had {
            if self.to.is_dir() {
                _ = std::fs::rename(&self.to, &self.new);
            }
            if let Err(e) = std::fs::rename(&self.old, &self.to) {
                tracing::error!("{} is still at {}: {e}", self.to.display(), self.old.display());
            }
        } else if self.placed {
            remove(&self.to);
        }
    }
}

/// Neither may hold up an install, and the next one tries again.
fn remove(at: &Path) {
    _ = if std::fs::symlink_metadata(at).is_ok_and(|m| m.is_dir()) { std::fs::remove_dir_all(at) } else { std::fs::remove_file(at) };
}

/// `from`: the unpacked release.
pub fn place(from: &Path, prefix: &Path, program: &str) -> Result<(), Fault> {
    let mut pieces = Vec::new();
    let done = lay_out(from, prefix, program, &mut pieces).and_then(|()| swap(&mut pieces));
    for p in &pieces {
        remove(&p.new);
        remove(&p.old);
    }
    done
}

/// Every new one beside its place, in the order in which they take it: the
/// program last, and its helpers right before it.
fn lay_out(from: &Path, prefix: &Path, program: &str, pieces: &mut Vec<Piece>) -> Result<(), Fault> {
    let mut all = Vec::new();
    for (part, whole) in [("share", false), ("lib", true), ("bin", false)] {
        gather(&from.join(part), &prefix.join(part), whole, &mut all)?;
    }
    let last = prefix.join("bin").join(program);
    all.sort_by_key(|(_, to)| *to == last);
    if all.last().is_none_or(|(_, to)| *to != last) {
        return Err(Fault::Contents(format!("it has no bin/{program}")));
    }
    for (new, to) in all {
        let piece = Piece::at(to);
        remove(&piece.new);
        remove(&piece.old);
        let at = piece.new.clone();
        pieces.push(piece);
        stage(&new, &at, &from.join("bin"), prefix)?;
    }
    Ok(())
}

/// They take their places, or all of them stay where they were.
fn swap(pieces: &mut [Piece]) -> Result<(), Fault> {
    let done = pieces.iter_mut().try_for_each(|p| p.take().map_err(|e| Fault::disk(&p.to, &e)));
    if done.is_err() {
        pieces.iter().rev().for_each(Piece::back);
    }
    done
}

/// What takes a place of its own under `to`, and which. `whole`: a folder does so as
/// one (`lib/mailroom`), or else each file in it.
fn gather(from: &Path, to: &Path, whole: bool, all: &mut Vec<(PathBuf, PathBuf)>) -> Result<(), Fault> {
    let odd = |e: io::Error| Fault::Contents(format!("{}: {e}", from.display()));
    let names = match std::fs::read_dir(from) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        read => read.map_err(odd)?,
    };
    std::fs::create_dir_all(to).map_err(|e| Fault::disk(&to.join("."), &e))?;
    for one in names {
        let one = one.map_err(odd)?;
        let to = to.join(one.file_name());
        if one.path().is_dir() && !whole {
            gather(&one.path(), &to, false, all)?;
        } else {
            all.push((one.path(), to));
        }
    }
    Ok(())
}

fn stage(from: &Path, to: &Path, programs: &Path, prefix: &Path) -> Result<(), Fault> {
    let disk = |e: io::Error| Fault::disk(to, &e);
    if from.is_dir() {
        std::fs::create_dir(to).map_err(disk)?;
        for one in std::fs::read_dir(from).map_err(disk)? {
            let one = one.map_err(disk)?;
            stage(&one.path(), &to.join(one.file_name()), programs, prefix)?;
        }
        return Ok(());
    }
    if from.extension().is_some_and(|e| e == "desktop") {
        let said = std::fs::read_to_string(from).map_err(|e| Fault::Contents(format!("{}: {e}", from.display())))?;
        return std::fs::write(to, by_its_path(&said, programs, prefix)).map_err(disk);
    }
    std::fs::copy(from, to).map(|_| ()).map_err(disk)
}

/// A desktop entry whose programs are named by where they are: Olo's session
/// has only Olo's own folder on its PATH.
fn by_its_path(entry: &str, programs: &Path, prefix: &Path) -> String {
    entry
        .split_inclusive('\n')
        .map(|line| match line.strip_prefix("Exec=") {
            Some(exec) if exec.split_whitespace().next().is_some_and(|p| !p.contains('/') && programs.join(p).is_file()) => format!("Exec={}/bin/{exec}", prefix.display()),
            _ => line.to_owned(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The last one can't take its place: those before it go back, what was
    /// new goes, and nothing is lost.
    #[test]
    fn all_of_them_or_none() {
        let dir = tempfile::tempdir().unwrap();
        let at = |p: &str| dir.path().join(p);
        std::fs::create_dir_all(at("lib/planner")).unwrap();
        for f in ["lib/planner/page.so", "entry", "planner"] {
            std::fs::write(at(f), "old").unwrap();
        }
        let mut pieces: Vec<Piece> = ["icon", "entry", "lib/planner", "planner"].map(|p| Piece::at(at(p))).into();
        let new = |pieces: &[Piece]| {
            pieces[..2].iter().for_each(|p| std::fs::write(&p.new, "new").unwrap());
            std::fs::create_dir(&pieces[2].new).unwrap();
            std::fs::write(pieces[2].new.join("page.so"), "new").unwrap();
        };
        new(&pieces);
        let read = |p: &str| std::fs::read_to_string(at(p)).unwrap_or_default();
        let all = || ["icon", "entry", "lib/planner/page.so", "planner"].map(read);
        // (The program's new file isn't there.)
        assert!(matches!(swap(&mut pieces), Err(Fault::CantWrite(folder, _)) if folder == dir.path().display().to_string()));
        assert_eq!(all(), ["", "old", "old", "old"]);
        assert!(!at("icon").exists());
        let mut pieces: Vec<Piece> = pieces.into_iter().map(|p| Piece::at(p.to)).collect();
        pieces.iter().for_each(|p| [&p.new, &p.old].into_iter().for_each(|f| remove(f)));
        new(&pieces);
        std::fs::write(&pieces[3].new, "new").unwrap();
        swap(&mut pieces).unwrap();
        assert_eq!(all(), ["new"; 4]);
    }
}
