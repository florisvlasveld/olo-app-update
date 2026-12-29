//! New versions of an app for Olo: found on GitHub, offered, checked and
//! installed. SPEC.md says how the apps tell of them; this does the rest.
//!
//! An app says who it is with an [`App`], and gets [`Updates`] when it was
//! built as a release:
//!
//! - [`Updates::wake`] when its window opens or comes to the front and at
//!   each round of its service. It asks GitHub when it is time, and says
//!   what the line at the foot tells ([`Offer`]).
//! - [`Updates::ask`] for Check for Updates….
//! - [`Updates::later`] for Later.
//! - [`Updates::prepare`], [`Prepared::place`] and [`restart`] for Install,
//!   with the app's own waiting in between.
//! - [`command`] for `--check-update` and `--update`.
//!
//! All of it reads files or waits for the network, so none of it belongs on
//! a window's thread. Only `restart` is quick.

mod command;
mod fault;
mod install;
mod known;
mod place;
mod release;
mod source;
pub mod standin;

use std::{
    fs::File,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

pub use command::command;
pub use fault::{Fault, WORDS};
pub use install::{Prepared, Step, Stop, restart, restarts};
pub use release::{Answer, Olo, Release, answer, installed_olo};
use serde_json::Value;

use crate::known::{DAY, Known};

/// The app, for the crate.
#[derive(Clone, Debug)]
pub struct App {
    /// As a person knows it, and as GitHub hears it: “Datebook”.
    pub name: &'static str,
    /// `florisvlasveld/olo-datebook`.
    pub repo: &'static str,
    /// The program, its archives and the folder in them: `datebook`.
    pub program: &'static str,
    /// Its app ID, which is also the name of its desktop entry:
    /// `io.github.florisvlasveld.Datebook`.
    pub id: &'static str,
    /// The tag it was built as, `v2026.12.25-6`. None, or anything else:
    /// built from source, and it has no updates.
    pub release: Option<String>,
    /// Its own folder for state, `~/.local/state/datebook`.
    pub state: PathBuf,
    /// The most bytes its archive may have.
    pub largest: u64,
    /// The most bytes of what is in it.
    pub unpacked: u64,
    /// The variable that names a stand-in for GitHub (`http://127.0.0.1:…`,
    /// see [`standin`]). It has to be on this computer: with any other
    /// address the app never asks at all.
    pub standin: &'static str,
    /// The time in seconds since 1970. [`now`], but for an app whose tests
    /// have a clock of their own.
    pub clock: fn() -> i64,
}

pub fn now() -> i64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// What the line at the foot tells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Offer {
    /// One to install, until [`Updates::later`].
    New(Release),
    /// One for a newer Olo than the app's, where nothing tells which one is
    /// here. The line is the same, but Install asks first whether it is that
    /// one. Until [`Updates::later`], or [`Updates::tell`].
    NewerOlo(Release),
}

/// An app that can have updates.
#[derive(Clone, Debug)]
pub struct Updates {
    app: App,
    own: Release,
    /// Where it runs from. Looked up once, at the start: after an update
    /// another file has its name.
    exe: PathBuf,
    standin: Option<String>,
    /// [`installed_olo`], but for the tests.
    olo: fn(&Path) -> Option<Olo>,
}

impl Updates {
    /// None for a build that never looks. It has no menu items for it.
    pub fn of(app: App) -> Option<Updates> {
        let own = Release::parse(app.release.as_deref()?)?;
        let standin = std::env::var(app.standin).ok().filter(|v| !v.is_empty());
        if standin.as_ref().is_some_and(|s| !s.starts_with("http://") || !olo_net::http::is_loopback(s)) {
            return None;
        }
        let exe = std::env::current_exe().ok()?;
        let exe = PathBuf::from(exe.to_string_lossy().trim_end_matches(" (deleted)"));
        Some(Updates { app, own, exe, standin, olo: installed_olo })
    }

    /// The Olo that is here, when something tells.
    pub(crate) fn olo(&self) -> Option<Olo> {
        (self.olo)(&self.app.state)
    }

    /// The release that runs.
    pub fn own(&self) -> Release {
        self.own
    }

    /// Its page on GitHub, for What’s New.
    pub fn page(&self, r: Release) -> String {
        format!("https://github.com/{}/releases/tag/{}", self.app.repo, r.tag())
    }

    /// Looks if it is time to, and says what the line at the foot tells.
    /// `automatic`: Check for Updates Automatically is on. Without it nothing
    /// is asked and nothing told.
    pub fn wake(&self, automatic: bool) -> Option<Offer> {
        self.tidy();
        if !automatic {
            return None;
        }
        let olo = self.olo();
        if self.known().wait(self.own, olo, self.now()) == 0
            && (self.standin.is_some() || olo_net::online())
            && let Err(e) = self.look(olo, false, &Stop::default())
        {
            tracing::info!("no answer about new versions: {e}");
        }
        self.offered(olo)
    }

    /// The same without looking.
    pub fn offer(&self) -> Option<Offer> {
        self.offered(self.olo())
    }

    fn offered(&self, olo: Option<Olo>) -> Option<Offer> {
        let known = self.known();
        match known.answer(self.own, olo) {
            _ if known.hides(self.now()) => None,
            Answer::New(r) => Some(Offer::New(r)),
            Answer::Beyond(r) if !known.told(r) => Some(Offer::NewerOlo(r)),
            _ => None,
        }
    }

    /// How long until [`Updates::wake`] looks again, for a program that has to
    /// wake itself.
    pub fn wait(&self) -> Duration {
        Duration::from_secs(self.known().wait(self.own, self.olo(), self.now()).max(0) as u64)
    }

    /// Check for Updates…: asks now, whatever was asked before. It ends a
    /// Later as well.
    pub fn ask(&self, stop: &Stop) -> Result<Answer, Fault> {
        let olo = self.olo();
        self.look(olo, true, stop)?;
        Ok(self.known().answer(self.own, olo))
    }

    /// The person was told of this version, by a line or a notification that
    /// comes once.
    pub fn tell(&self, r: Release) {
        self.change(|k| k.tell(r));
    }

    /// Whether [`Updates::tell`] was called for it.
    pub fn told(&self, r: Release) -> bool {
        self.known().told(r)
    }

    /// The offer stays away until the next day.
    pub fn later(&self) {
        let until = self.now() + DAY;
        self.change(|k| k.put_off(until));
    }

    fn known(&self) -> Known {
        Known::read(&self.app.state)
    }

    fn change(&self, change: impl FnOnce(&mut Known)) {
        if let Err(e) = Known::change(&self.app.state, change) {
            tracing::warn!("updates.json in {}: {e}", self.app.state.display());
        }
    }

    fn now(&self) -> i64 {
        (self.app.clock)()
    }

    /// One program of the app looks at a time. One that waited for another
    /// has its answer.
    fn look(&self, olo: Option<Olo>, asked: bool, stop: &Stop) -> Result<(), Fault> {
        _ = std::fs::create_dir_all(&self.app.state);
        let _alone = File::create(self.app.state.join("updates.lock")).and_then(|f| f.lock().map(|()| f));
        if !asked && self.known().wait(self.own, olo, self.now()) > 0 {
            return Ok(());
        }
        let found = self.list(stop);
        // (Somebody who stops it hasn't had no answer.)
        stop.check()?;
        let now = self.now();
        self.change(|k| {
            k.heard(now, olo, found.as_deref().ok());
            if asked && found.is_ok() {
                k.put_off(0);
            }
        });
        found.map(|_| ())
    }

    /// The releases there are, the last hundred.
    fn list(&self, stop: &Stop) -> Result<Vec<Release>, Fault> {
        let api = self.standin.as_deref().unwrap_or("https://api.github.com");
        let said = self.get(&format!("{api}/repos/{}/releases?per_page=100", self.app.repo), stop)?;
        let list: Value = serde_json::from_str(&said).map_err(|e| Fault::Network(format!("its list of releases can't be read: {e}")))?;
        if !list.is_array() {
            return Err(Fault::Network("its list of releases is no list".into()));
        }
        Ok(release::listed(&list, self.app.program))
    }

    /// A small file. GitHub hears the app's name and no more.
    fn get(&self, url: &str, stop: &Stop) -> Result<String, Fault> {
        olo_pqc::tls::install_default();
        let tls = ureq::tls::TlsConfig::builder().root_certs(ureq::tls::RootCerts::PlatformVerifier).build();
        let agent: ureq::Agent =
            ureq::Agent::config_builder().tls_config(tls).https_only(self.standin.is_none()).user_agent(self.app.name).timeout_global(Some(Duration::from_secs(30))).build().into();
        let (url, flag) = (url.to_owned(), stop.clone());
        install::apart(stop, &mut |_| {}, move |_| {
            let lost = |e: ureq::Error| Fault::Network(format!("{url}: {e}"));
            let answer = olo_net::http::request(&url, Duration::from_secs(30), Some(flag.flag()), || agent.get(&url).call());
            answer.map_err(lost)?.body_mut().with_config().limit(32 << 20).read_to_string().map_err(lost)
        })?
    }
}
