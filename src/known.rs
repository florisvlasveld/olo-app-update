//! What a look found, for every program of the app: `updates.json`.

use std::{
    fs::File,
    io::{self, Write as _},
    path::Path,
};

use serde::{Deserialize, Serialize};

use crate::{Answer, Olo, Release, answer};

pub const HOUR: i64 = 3600;
pub const DAY: i64 = 24 * HOUR;

/// The releases themselves are kept, and not the answer: that depends on
/// which app and which Olo ask, and both can be others the next time.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Known {
    /// When it last asked, in seconds since 1970. 0: never.
    asked: i64,
    /// It had no answer then. What is here is from before.
    failed: bool,
    /// Olo's tag at that time.
    olo: Option<String>,
    releases: Vec<String>,
    /// The offer stays away until then.
    later: i64,
    /// The versions that a person was told of and needn't be again.
    told: Vec<String>,
    /// The programs of an Olo from source that were here last, and when they
    /// were built.
    built: Option<(String, i64)>,
}

impl Known {
    fn file(folder: &Path) -> std::path::PathBuf {
        folder.join("updates.json")
    }

    /// (A file that can't be read is one that never was: it asks again.)
    pub fn read(folder: &Path) -> Known {
        std::fs::read(Known::file(folder)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    /// Reads, changes and writes it with no other program in between.
    pub fn change(folder: &Path, change: impl FnOnce(&mut Known)) -> io::Result<Known> {
        std::fs::create_dir_all(folder)?;
        // (The folder's own lock, as Olo does for files that programs share.)
        let _alone = File::open(folder).and_then(|f| f.lock().map(|()| f))?;
        let mut known = Known::read(folder);
        change(&mut known);
        let new = folder.join(".updates.json.new");
        File::create(&new)?.write_all(&serde_json::to_vec_pretty(&known)?)?;
        std::fs::rename(new, Known::file(folder))?;
        Ok(known)
    }

    /// `found`: the releases there are. None: no answer.
    pub fn heard(&mut self, now: i64, olo: Option<Olo>, found: Option<&[Release]>) {
        (self.asked, self.failed, self.olo) = (now, found.is_none(), olo.map(Olo::tag));
        if let Some(all) = found {
            self.releases = all.iter().map(|r| r.tag()).collect();
        }
    }

    pub fn put_off(&mut self, until: i64) {
        self.later = until;
    }

    pub fn tell(&mut self, r: Release) {
        if !self.told(r) {
            self.told.push(r.tag());
            // (GitHub is asked for the last hundred.)
            let old = self.told.len().saturating_sub(100);
            self.told.drain(..old);
        }
    }

    pub fn told(&self, r: Release) -> bool {
        self.told.contains(&r.tag())
    }

    pub fn was_built(&mut self, programs: String, at: i64) {
        self.built = Some((programs, at));
    }

    /// When these programs of Olo's were built, if they are the same as then.
    pub fn built(&self, programs: &str) -> Option<i64> {
        self.built.as_ref().filter(|(p, _)| p == programs).map(|(_, at)| *at)
    }

    pub fn answer(&self, own: Release, olo: Option<Olo>) -> Answer {
        answer(own, olo, &self.listed())
    }

    pub fn listed(&self) -> Vec<Release> {
        self.releases.iter().filter_map(|t| Release::parse(t)).collect()
    }

    /// How many seconds until it is time to look. 0: now.
    pub fn wait(&self, own: Release, olo: Option<Olo>, now: i64) -> i64 {
        let long = if self.failed || matches!(self.answer(own, olo), Answer::NotYet(_)) { HOUR } else { DAY };
        let since = now - self.asked;
        // (A clock that was set back by more than an hour is no reason to
        // wait for the time it had. By less it is the same clock.)
        if self.asked == 0 || self.olo != olo.map(Olo::tag) || since < -HOUR { 0 } else { (long - since).clamp(0, long) }
    }

    /// Whether Later was said, and it isn't later yet.
    pub fn hides(&self, now: i64) -> bool {
        (1..=DAY + HOUR).contains(&(self.later - now))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_800_000_000;

    #[test]
    fn once_a_day_and_at_once_for_another_olo() {
        let own = Release::parse("v2026.12.25-4").unwrap();
        let (here, next) = (Olo::parse("v2026.12.25"), Olo::parse("v2026.12.27"));
        let known = |ago: i64, olo, found: Option<&[Release]>| {
            let mut k = Known::default();
            k.heard(NOW - ago, olo, found);
            k
        };
        assert_eq!(Known::default().wait(own, here, NOW), 0);
        assert_eq!(known(60, here, Some(&[own])).wait(own, here, NOW), DAY - 60);
        assert_eq!(known(DAY, here, Some(&[own])).wait(own, here, NOW), 0);
        // No answer: an hour.
        assert_eq!(known(60, here, None).wait(own, here, NOW), HOUR - 60);
        // Another Olo: now, also when the last try had no answer. After that
        // every hour until there is one for it.
        assert_eq!(known(60, here, Some(&[own])).wait(own, next, NOW), 0);
        assert_eq!(known(60, here, None).wait(own, next, NOW), 0);
        assert_eq!(known(60, next, Some(&[own])).wait(own, next, NOW), HOUR - 60);
        assert_eq!(known(60, next, Some(&[Release::parse("v2026.12.27-1").unwrap()])).wait(own, next, NOW), DAY - 60);
        // From source, and then from a release.
        assert_eq!(known(60, None, Some(&[own])).wait(own, None, NOW), DAY - 60);
        assert_eq!(known(60, None, Some(&[own])).wait(own, here, NOW), 0);
        // A clock that was set back.
        assert_eq!(known(-5, here, Some(&[own])).wait(own, here, NOW), DAY);
        assert_eq!(known(-2 * HOUR, here, Some(&[own])).wait(own, here, NOW), 0);
    }

    #[test]
    fn later_is_a_day_and_no_longer() {
        let hides = |until| Known { later: until, ..Known::default() }.hides(NOW);
        assert!(hides(NOW + DAY) && hides(NOW + 1) && hides(NOW + DAY + 5));
        assert!(!hides(0) && !hides(NOW) && !hides(NOW + 3 * DAY));
    }

    /// Nobody's change is lost, and a failed look keeps what was found.
    #[test]
    fn many_programs_change_it() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("state/planner");
        assert_eq!(Known::read(&folder), Known::default());
        let own = Release::parse("v2026.12.25-4").unwrap();
        Known::change(&folder, |k| k.heard(NOW, None, Some(&[own]))).unwrap();
        std::thread::scope(|s| {
            for _ in 0..8 {
                s.spawn(|| (0..20).for_each(|_| _ = Known::change(&folder, |k| k.later += 1).unwrap()));
            }
        });
        let known = Known::change(&folder, |k| k.heard(NOW + 9, None, None)).unwrap();
        assert_eq!((known.later, known.asked, known.failed, known.listed()), (160, NOW + 9, true, vec![own]));
        let known = Known::change(&folder, |k| (1..=120).for_each(|n| k.tell(Release { n, ..own }))).unwrap();
        assert!(known.told(Release { n: 120, ..own }) && !known.told(Release { n: 20, ..own }) && known.told.len() == 100);
        assert_eq!(Known::read(&folder), known);
        std::fs::write(folder.join("updates.json"), "{\"asked\":").unwrap();
        assert_eq!(Known::read(&folder), Known::default());
    }
}
