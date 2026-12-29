//! The names of releases, and which of them is for this computer.

use std::{fmt, path::Path};

use serde_json::Value;

use crate::source;

/// A release of Olo: its date, and which of that day's it is (0 for the
/// first, whose tag has no number: `v2026.12.16`, then `v2026.12.16.2`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Olo {
    date: [u16; 3],
    nth: u16,
}

impl Olo {
    /// From its tag, exactly as Olo writes it.
    pub fn parse(tag: &str) -> Option<Olo> {
        let parts: Vec<u16> = tag.strip_prefix('v')?.split('.').map(|p| p.parse().ok()).collect::<Option<_>>()?;
        let olo = match parts[..] {
            [y, m, d] => Olo { date: [y, m, d], nth: 0 },
            [y, m, d, nth] => Olo { date: [y, m, d], nth },
            _ => return None,
        };
        (olo.tag() == tag).then_some(olo)
    }

    pub fn tag(self) -> String {
        format!("v{self}")
    }
}

/// As a person reads it: `2026.12.16.2`.
impl fmt::Display for Olo {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let [y, m, d] = self.date;
        write!(f, "{y:04}.{m:02}.{d:02}")?;
        if self.nth > 0 { write!(f, ".{}", self.nth) } else { Ok(()) }
    }
}

/// A release of the app: the Olo it is built for, and which of the app's
/// for that one it is, from 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Release {
    pub olo: Olo,
    pub n: u32,
}

impl Release {
    /// From its tag, exactly as a release has it. A tag goes into addresses
    /// and names of files, so nothing else passes.
    pub fn parse(tag: &str) -> Option<Release> {
        let (olo, n) = tag.rsplit_once('-')?;
        let release = Release { olo: Olo::parse(olo)?, n: n.parse().ok().filter(|n| *n > 0)? };
        (release.tag() == tag).then_some(release)
    }

    pub fn tag(self) -> String {
        format!("v{self}")
    }

    /// Its archive for this processor.
    pub fn archive(self, program: &str) -> String {
        format!("{program}-{self}-{}.tar.zst", std::env::consts::ARCH)
    }
}

/// As a person reads it, and as `--version` says it: `2026.12.25-6`.
impl fmt::Display for Release {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}-{}", self.olo, self.n)
    }
}

/// What there is for the app that asks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    /// One to install.
    New(Release),
    /// It has the newest for its Olo.
    Newest,
    /// Olo is another release than the app was built for, and the app has
    /// none for it yet.
    NotYet(Olo),
    /// One for a newer Olo than the app's, and nothing tells which release
    /// the Olo here is: only the person knows. It can be installed, once they
    /// said that it is that one.
    Beyond(Release),
}

/// For the app's release `own` on the Olo `olo` (None: it doesn't say).
/// Never one for another Olo than that: it may not work with it.
pub fn answer(own: Release, olo: Option<Olo>, listed: &[Release]) -> Answer {
    let newest_for = |olo: Olo| listed.iter().copied().filter(|r| r.olo == olo).max();
    let newer = newest_for(olo.unwrap_or(own.olo)).filter(|r| r.olo != own.olo || r.n > own.n);
    match (newer, olo) {
        (Some(r), _) => Answer::New(r),
        (None, Some(olo)) if olo != own.olo => Answer::NotYet(olo),
        (None, Some(_)) => Answer::Newest,
        (None, None) => beyond(own.olo, listed).map_or(Answer::Newest, Answer::Beyond),
    }
}

/// The newest for a newer Olo than `olo`.
pub fn beyond(olo: Olo, listed: &[Release]) -> Option<Release> {
    listed.iter().copied().filter(|r| r.olo > olo).max()
}

/// Those in GitHub's list that are out, with the archive for this processor
/// and its checksum.
pub(crate) fn listed(list: &Value, program: &str) -> Vec<Release> {
    let out = list.as_array().into_iter().flatten().filter(|r| r["draft"] != true && r["prerelease"] != true);
    out.filter_map(|r| {
        let release = Release::parse(r["tag_name"].as_str()?)?;
        let has = |name: &str| r["assets"].as_array().into_iter().flatten().any(|a| a["name"] == name);
        let archive = release.archive(program);
        (has(&archive) && has(&format!("{archive}.sha256"))).then_some(release)
    })
    .collect()
}

/// The release of Olo that is installed here, or the newest one in the source
/// it was built from ([`source`]). Read at every look: Olo can be upgraded
/// while the app runs. None when nothing tells, and for a fork's release,
/// whose tags can be the same as Olo's. `state` is the app's folder for state.
pub fn installed_olo(state: &Path) -> Option<Olo> {
    installed_in(olo_xdg::find_program("olo-session")?.parent()?, state)
}

pub(crate) fn installed_in(bin: &Path, state: &Path) -> Option<Olo> {
    let record = olo_protocol::updates::installed_release_in(bin.parent()?).ok()?;
    match (record.tag, record.repo) {
        (_, Some(r)) if !r.eq_ignore_ascii_case(olo_release::REPO) => None,
        (Some(tag), _) => Olo::parse(&tag),
        (None, _) => source::release(bin, state),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn r(tag: &str) -> Release {
        Release::parse(tag).unwrap_or_else(|| panic!("{tag} is a release"))
    }

    fn o(tag: &str) -> Option<Olo> {
        Some(Olo::parse(tag).unwrap_or_else(|| panic!("{tag} is an Olo")))
    }

    #[test]
    fn only_a_tag_as_released_is_read() {
        for tag in ["v2026.12.17-1", "v2026.12.16.2-12"] {
            assert_eq!(r(tag).tag(), tag);
        }
        for tag in ["2026.12.17-1", "v2026.12.17", "v2026.12.17-0", "v2026.12.17-01", "v2026.12.17-1/..", "v2026.12.7-1", "v2026.12.17.0-1", "v2026.12-1", "v2026.12.17-+1", "v2026.12.17-", ""] {
            assert_eq!(Release::parse(tag), None, "{tag}");
        }
    }

    /// Each row of the specification's table.
    #[test]
    fn the_newest_for_the_olo_that_is_here() {
        let listed = ["v2026.12.27-1", "v2026.12.25-9", "v2026.12.25-10", "v2026.12.25-2", "v2026.12.23-12", "v2026.12.23.2-1"].map(r);
        let on = |own: &str, olo: Option<Olo>| answer(r(own), olo, &listed);
        // The one it was built for.
        assert_eq!(on("v2026.12.25-4", o("v2026.12.25")), Answer::New(r("v2026.12.25-10")));
        assert_eq!(on("v2026.12.25-10", o("v2026.12.25")), Answer::Newest);
        assert_eq!(on("v2026.12.25-11", o("v2026.12.25")), Answer::Newest);
        // Another one: newer, older, or the second of a day.
        assert_eq!(on("v2026.12.25-10", o("v2026.12.27")), Answer::New(r("v2026.12.27-1")));
        assert_eq!(on("v2026.12.25-10", o("v2026.12.23")), Answer::New(r("v2026.12.23-12")));
        assert_eq!(on("v2026.12.23-12", o("v2026.12.23.2")), Answer::New(r("v2026.12.23.2-1")));
        assert_eq!(on("v2026.12.25-10", o("v2026.12.28")), Answer::NotYet(o("v2026.12.28").unwrap()));
        // One that doesn't say.
        assert_eq!(on("v2026.12.25-4", None), Answer::New(r("v2026.12.25-10")));
        assert_eq!(on("v2026.12.25-10", None), Answer::Beyond(r("v2026.12.27-1")));
        assert_eq!(on("v2026.12.27-1", None), Answer::Newest);
        assert_eq!(answer(r("v2026.12.25-1"), None, &[]), Answer::Newest);
    }

    #[test]
    fn what_cant_be_installed_is_passed_over() {
        let whole = |tag: &str| {
            let archive = r(tag).archive("planner");
            json!({ "tag_name": tag, "draft": false, "prerelease": false, "assets": [{ "name": archive }, { "name": format!("{archive}.sha256") }] })
        };
        let mut list = json!([whole("v2026.12.25-7"), whole("v2026.12.25-6"), whole("v2026.12.25-5"), whole("v2026.12.25-4"), whole("v2026.12.25-3"), { "tag_name": "nightly" }]);
        list[0]["draft"] = true.into();
        list[1]["prerelease"] = true.into();
        // Another processor's, and one whose checksum is still on its way.
        list[2]["assets"] = json!([{ "name": "planner-2026.12.25-5-riscv64.tar.zst" }, { "name": "planner-2026.12.25-5-riscv64.tar.zst.sha256" }]);
        list[3]["assets"].as_array_mut().unwrap().pop();
        assert_eq!(listed(&list, "planner"), [r("v2026.12.25-3")]);
        assert_eq!(listed(&list, "other"), []);
        assert_eq!(listed(&json!({ "message": "rate limit" }), "planner"), []);
    }
}
