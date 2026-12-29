//! With real clones, and files for Olo's programs.

use std::{os::unix::fs::symlink, path::PathBuf, time::SystemTime};

use super::*;
use crate::release::installed_in;

const DAY: i64 = 24 * 3600;
/// When the first thing happens here.
const START: i64 = 1_798_000_000;

/// A computer with an Olo in `prefix`, built in `clone`, which is a clone of
/// `olo`.
struct Desk(tempfile::TempDir);

impl Desk {
    /// Olo's repository, with 2026.12.25 on the second day and 2026.12.30 on
    /// the fourth, and work after each.
    fn new() -> Desk {
        let d = Desk(tempfile::tempdir().unwrap());
        d.git(0, "", &["init", "-q", "-b", "main", "olo"]);
        for (day, tag) in [(0, "v2026.12.23"), (1, "v2026.12.25"), (2, ""), (3, "v2026.12.30"), (4, "")] {
            d.git(day, "olo", &["commit", "-q", "--allow-empty", "-m", "Work"]);
            if !tag.is_empty() {
                d.git(day, "olo", &["tag", tag]);
            }
        }
        d
    }

    fn at(&self, p: &str) -> PathBuf {
        self.0.path().join(p)
    }

    fn git(&self, day: i64, folder: &str, args: &[&str]) {
        let when = format!("@{} +0100", START + day * DAY);
        let mut c = Command::new("git");
        c.arg("-C").arg(self.at(folder)).args(["-c", "user.name=Sam", "-c", "user.email=sam@example.com", "-c", "protocol.file.allow=always"]).args(args);
        c.env("GIT_CONFIG_GLOBAL", "/dev/null").env("GIT_CONFIG_NOSYSTEM", "1").env("GIT_AUTHOR_DATE", &when).env("GIT_COMMITTER_DATE", &when);
        let said = c.output().unwrap();
        assert!(said.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&said.stderr));
    }

    /// Somebody clones Olo on that day, as it is at `what`.
    fn clones(&self, day: i64, what: &str) {
        self.git(day, "", &["clone", "-q", "olo", "clone"]);
        self.checks_out(day, what);
    }

    fn checks_out(&self, day: i64, what: &str) {
        self.git(day, "clone", &["checkout", "-q", what]);
    }

    /// And builds it, half a day later.
    fn builds(&self, day: i64, said: &str) {
        let folder = self.at("clone/target/release");
        std::fs::create_dir_all(&folder).unwrap();
        for p in PROGRAMS {
            let to = folder.join(p);
            std::fs::write(&to, format!("{p} {said}")).unwrap();
            let when = SystemTime::UNIX_EPOCH + Duration::from_secs((START + day * DAY + DAY / 2) as u64);
            File::options().write(true).open(to).unwrap().set_modified(when).unwrap();
        }
    }

    /// And installs it: what is there is a copy of today, and the folder is
    /// written down as `tools/install-session.sh` does it.
    fn installs(&self) {
        let share = self.at("prefix/share/olo");
        std::fs::create_dir_all(self.at("prefix/bin")).unwrap();
        std::fs::create_dir_all(&share).unwrap();
        for p in PROGRAMS {
            let (new, to) = (self.at("prefix/bin").join(format!(".{p}.new")), self.at("prefix/bin").join(p));
            std::fs::write(&new, std::fs::read(self.at("clone/target/release").join(p)).unwrap()).unwrap();
            std::fs::rename(new, to).unwrap();
        }
        std::fs::write(share.join("build-dir"), format!("{}\n", self.at("clone/target/release").display())).unwrap();
        self.records(r#"{"recorded":true}"#);
    }

    fn records(&self, said: &str) {
        std::fs::write(self.at("prefix/share/olo/release.json"), said).unwrap();
    }

    /// What an app finds that keeps its state in that folder.
    fn found(&self, app: &str) -> Option<String> {
        installed_in(&self.at("prefix/bin"), &self.at(app)).map(Olo::tag)
    }

    fn finds(&self, tag: &str) {
        assert_eq!(self.found("state").as_deref(), Some(tag));
    }
}

#[test]
fn the_newest_release_in_the_source_it_was_built_from() {
    let d = Desk::new();
    d.clones(1, "v2026.12.25");
    d.builds(1, "one");
    d.installs();
    d.finds("v2026.12.25");
    // Some work past it, and written down as Olo's session does it.
    d.checks_out(2, "v2026.12.30~1");
    d.builds(2, "two");
    d.installs();
    d.records(&format!(r#"{{"recorded":true,"folder":"{}"}}"#, d.at("clone/target/release").display()));
    std::fs::remove_file(d.at("prefix/share/olo/build-dir")).unwrap();
    d.finds("v2026.12.25");
    d.checks_out(4, "main");
    d.builds(4, "three");
    d.installs();
    d.finds("v2026.12.30");
}

/// The next Olo is fetched and built, and the one that is here stays for a
/// while.
#[test]
fn source_that_is_ahead_of_what_is_installed_doesnt_count() {
    let d = Desk::new();
    d.clones(1, "v2026.12.25");
    d.builds(1, "one");
    d.installs();
    d.checks_out(3, "v2026.12.30");
    d.finds("v2026.12.25");
    d.builds(3, "two");
    d.finds("v2026.12.25");
    // An app that never looked before can't tell.
    assert_eq!(d.found("another"), None);
    d.installs();
    d.finds("v2026.12.30");
    assert_eq!(d.found("another").as_deref(), Some("v2026.12.30"));
    // Half of a build is there.
    d.checks_out(4, "main");
    d.builds(4, "three");
    d.installs();
    std::fs::write(d.at("clone/target/release/olo-app-server"), "four").unwrap();
    assert_eq!(d.found("state"), None);
}

/// A fork that merges Olo's releases, also one from a branch beside the
/// others, and names its own otherwise.
#[test]
fn a_fork_has_the_releases_that_it_merged() {
    let d = Desk::new();
    d.git(2, "olo", &["checkout", "-q", "-b", "mends", "v2026.12.25"]);
    for _ in 0..5 {
        d.git(2, "olo", &["commit", "-q", "--allow-empty", "-m", "A mend"]);
    }
    d.git(2, "olo", &["tag", "v2026.12.25.2"]);
    d.git(2, "olo", &["checkout", "-q", "main"]);
    d.clones(1, "v2026.12.25");
    d.git(1, "clone", &["checkout", "-q", "-b", "ours"]);
    d.git(2, "clone", &["commit", "-q", "--allow-empty", "-m", "Ours"]);
    d.git(2, "clone", &["tag", "v2027.1-ours"]);
    d.git(2, "clone", &["merge", "-q", "-m", "Merge", "v2026.12.25.2"]);
    d.builds(2, "ours");
    d.installs();
    d.finds("v2026.12.25.2");
    // Fewer commits lead to that one than to the next, which is newer.
    d.git(3, "clone", &["merge", "-q", "-m", "Merge", "v2026.12.30"]);
    d.builds(3, "ours again");
    d.installs();
    d.finds("v2026.12.30");
}

#[test]
fn what_doesnt_tell_is_no_guess() {
    // One commit deep, at a release: that tells.
    let d = Desk::new();
    let olo = format!("file://{}", d.at("olo").display());
    d.git(3, "", &["clone", "-q", "--depth", "1", "--branch", "v2026.12.30", &olo, "clone"]);
    d.builds(3, "one");
    d.installs();
    d.finds("v2026.12.30");
    // Without tags it doesn't, until they are fetched.
    std::fs::remove_dir_all(d.at("clone")).unwrap();
    d.git(3, "", &["clone", "-q", "--no-tags", "olo", "clone"]);
    d.builds(3, "two");
    d.installs();
    assert_eq!(d.found("state"), None);
    d.git(4, "clone", &["fetch", "-q", "--tags"]);
    d.finds("v2026.12.30");
    // Built before all that git remembers.
    d.builds(1, "three");
    d.installs();
    assert_eq!(d.found("state"), None);
    // Its folder is gone, or is no clone.
    d.builds(3, "four");
    d.installs();
    d.finds("v2026.12.30");
    std::fs::rename(d.at("clone/.git"), d.at("clone/no.git")).unwrap();
    assert_eq!(d.found("state"), None);
    std::fs::remove_dir_all(d.at("clone")).unwrap();
    assert_eq!(d.found("state"), None);
}

/// Olo's own release says what it is, and a fork's says that it is a fork's.
/// Neither is looked for in a folder.
#[test]
fn a_release_says_so_itself() {
    let d = Desk::new();
    d.clones(1, "v2026.12.25");
    d.builds(1, "one");
    d.installs();
    d.records(r#"{"recorded":true,"version":"2026.12.30-abc","tag":"v2026.12.30","repo":"benmyles/olo"}"#);
    d.finds("v2026.12.30");
    d.records(r#"{"recorded":true,"version":"2026.12.30-abc","tag":"v2026.12.30","repo":"sam/olo"}"#);
    assert_eq!(d.found("state"), None);
    d.records(r#"{"recorded":true,"version":"2026.12.30-abc"}"#);
    assert_eq!(d.found("state"), None);
}

/// A build tree that somebody has by another name, as with a link in a home.
#[test]
fn the_folder_can_be_a_link() {
    let d = Desk::new();
    d.clones(1, "v2026.12.25");
    d.builds(1, "one");
    d.installs();
    symlink(d.at("clone"), d.at("link")).unwrap();
    d.records(&format!(r#"{{"recorded":true,"folder":"{}"}}"#, d.at("link/target/release").display()));
    d.finds("v2026.12.25");
}
