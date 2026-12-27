//! Getting a release ready beside the app that runs, and putting it in its
//! place. Until [`Prepared::place`] nothing has changed.

use std::{
    fs::{File, TryLockError},
    io,
    os::unix::{fs::PermissionsExt as _, process::CommandExt as _},
    path::{Component, Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU32, Ordering},
        mpsc::{RecvTimeoutError, channel},
    },
    time::{Duration, Instant},
};

use crate::{Fault, Release, Updates, place};

/// How long the new program has to say its version.
const TRIAL: Duration = Duration::from_secs(10);

/// What the line at the foot says meanwhile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// So many percent of the download.
    Getting(u8),
    /// Unpacking it and trying it out. (Placing it takes a moment.)
    Installing,
}

/// The Stop button. A new one for each time something is asked or prepared.
#[derive(Clone, Debug, Default)]
pub struct Stop(Arc<AtomicBool>);

impl Stop {
    pub fn stop(&self) {
        self.0.store(true, Ordering::Relaxed);
        // (One that waits for the network looks up.)
        olo_net::nudge();
    }

    pub(crate) fn check(&self) -> Result<(), Fault> {
        if self.0.load(Ordering::Relaxed) { Err(Fault::Stopped) } else { Ok(()) }
    }

    pub(crate) fn flag(&self) -> &AtomicBool {
        &self.0
    }
}

/// A release that was fetched, checked and tried, and lies ready beside the
/// program. An app may wait with [`Prepared::place`] for as long as it has
/// to. Dropped, it leaves nothing behind.
#[derive(Debug)]
pub struct Prepared {
    release: Release,
    program: &'static str,
    prefix: PathBuf,
    /// Where it was unpacked.
    staged: Arc<Staged>,
    /// No other program of the app installs meanwhile.
    _alone: File,
}

/// The folder of one attempt. A download that was stopped can still hold on
/// to it for a while, when another one has begun.
#[derive(Debug)]
struct Staged(PathBuf);

impl Drop for Staged {
    fn drop(&mut self) {
        _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Prepared {
    pub fn release(&self) -> Release {
        self.release
    }

    /// The unpacked release, with its `bin`, `share` and `lib`.
    pub fn folder(&self) -> PathBuf {
        self.staged.0.join(self.program)
    }

    /// Puts it in the place of the old one, the program last. After a fault
    /// everything is as it was. After it, the app that runs is still the old
    /// one, until [`restart`].
    pub fn place(self) -> Result<(), Fault> {
        let done = place::place(&self.folder(), &self.prefix, self.program);
        match &done {
            Ok(()) => tracing::info!("{} {} is in {}", self.program, self.release, self.prefix.display()),
            Err(e) => tracing::warn!("{} {} wasn't installed: {e}", self.program, self.release),
        }
        done
    }
}

impl Updates {
    /// Where the app was installed, `~/.local`, if that is how its installer
    /// does it and the person may write there. Only then is there an Install
    /// button.
    pub fn prefix(&self) -> Option<PathBuf> {
        prefix_of(&self.exe, self.app.program, self.app.id).filter(|p| writable(&p.join("bin")) && writable(&p.join("share/applications")))
    }

    fn staging(&self) -> String {
        format!(".{}.update-", self.app.program)
    }

    /// Fetches `r`, checks it and tries it. `tell` hears each step, and each
    /// percent of the download. While another program of the app does so, or
    /// has one lying ready, it waits.
    pub fn prepare(&self, r: Release, stop: &Stop, tell: &mut dyn FnMut(Step)) -> Result<Prepared, Fault> {
        self.prepare_by(None, r, stop, tell).and_then(|p| p.ok_or(Fault::Stopped))
    }

    /// Without the wait, or with this much of it. None: another one has it.
    pub(crate) fn prepare_by(&self, until: Option<Instant>, r: Release, stop: &Stop, tell: &mut dyn FnMut(Step)) -> Result<Option<Prepared>, Fault> {
        let done = self.fetch(until, r, stop, tell);
        match &done {
            Err(e) if *e != Fault::Stopped => tracing::warn!("{} {r} wasn't installed: {e}", self.app.name),
            _ => {}
        }
        done
    }

    fn fetch(&self, until: Option<Instant>, r: Release, stop: &Stop, tell: &mut dyn FnMut(Step)) -> Result<Option<Prepared>, Fault> {
        let nowhere = || Fault::CantWrite(self.exe.parent().unwrap_or(&self.exe).display().to_string(), format!("{} can't be replaced", self.exe.display()));
        let prefix = self.prefix().ok_or_else(nowhere)?;
        // One at a time: the window and `--update` could both be at it.
        let alone = self.alone()?;
        while let Err(e) = alone.try_lock() {
            match e {
                TryLockError::WouldBlock if until.is_some_and(|t| Instant::now() > t) => return Ok(None),
                TryLockError::WouldBlock => stop.check()?,
                TryLockError::Error(e) => return Err(Fault::disk(&self.app.state, &e)),
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        // Beside the program, where programs may run.
        static ATTEMPT: AtomicU32 = AtomicU32::new(0);
        let name = format!("{}{}-{}", self.staging(), std::process::id(), ATTEMPT.fetch_add(1, Ordering::Relaxed));
        let staged = Arc::new(Staged(prefix.join("bin").join(name)));
        let folder = &staged.0;
        _ = std::fs::remove_dir_all(folder);
        std::fs::create_dir_all(folder).map_err(|e| Fault::disk(folder, &e))?;
        let archive = self.download(r, &staged, stop, tell)?;
        tell(Step::Installing);
        unpack(&archive, folder, self.app.program, self.app.unpacked, stop)?;
        _ = std::fs::remove_file(archive);
        let new = folder.join(self.app.program);
        // (“Olo v2026.12.25 d361e8ec9…”)
        let built_for = std::fs::read_to_string(new.join("BUILT-FOR")).unwrap_or_default();
        if built_for.split_whitespace().nth(1) != Some(&*r.olo.tag()) {
            return Err(Fault::Contents(format!("it is for “{}”", built_for.trim())));
        }
        try_out(&new, self.app.program, r, folder, stop)?;
        stop.check()?;
        Ok(Some(Prepared { release: r, program: self.app.program, prefix, staged, _alone: alone }))
    }

    fn alone(&self) -> Result<File, Fault> {
        let at = self.app.state.join("install.lock");
        std::fs::create_dir_all(&self.app.state).and_then(|()| File::create(&at)).map_err(|e| Fault::disk(&at, &e))
    }

    /// What a program left that ended while an update lay ready.
    pub(crate) fn tidy(&self) {
        let Some(prefix) = prefix_of(&self.exe, self.app.program, self.app.id) else { return };
        let ours = |e: &std::fs::DirEntry| e.file_name().to_string_lossy().starts_with(&self.staging());
        let left: Vec<PathBuf> = std::fs::read_dir(prefix.join("bin")).into_iter().flatten().flatten().filter(ours).map(|e| e.path()).collect();
        if !left.is_empty()
            && let Ok(alone) = self.alone()
            && alone.try_lock().is_ok()
        {
            left.iter().for_each(|at| _ = std::fs::remove_dir_all(at));
        }
    }

    fn download(&self, r: Release, staged: &Arc<Staged>, stop: &Stop, tell: &mut dyn FnMut(Step)) -> Result<PathBuf, Fault> {
        let name = r.archive(self.app.program);
        // (Put together here, and not read from GitHub's answer.)
        let url = format!("{}/{}/releases/download/{}/{name}", self.standin.as_deref().unwrap_or("https://github.com"), self.app.repo, r.tag());
        if self.standin.is_none() && !olo_release::is_github_download_url(&url) {
            return Err(Fault::Network(format!("{url} isn't GitHub's")));
        }
        tell(Step::Getting(0));
        let sums = self.get(&format!("{url}.sha256"), stop)?;
        let sum = olo_release::sums_of(&sums).into_iter().find(|(h, n)| *n == name && h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit()));
        let sum = sum.ok_or_else(|| Fault::Damaged(format!("no checksum in {name}.sha256")))?.0.to_ascii_lowercase();
        let (most, large) = (self.app.largest, Arc::new(AtomicBool::new(false)));
        let (too, kept, flag, file) = (large.clone(), staged.clone(), stop.clone(), name.clone());
        let got = apart(stop, &mut |n| tell(Step::Getting(n)), move |percent| {
            let mut shown = 0;
            olo_release::fetch_file(&file, &url, &sum, &kept.0, flag.flag(), &mut |got, total| {
                if got.max(total) > most {
                    too.store(true, Ordering::Relaxed);
                    flag.flag().store(true, Ordering::Relaxed);
                }
                let now = (got * 100).checked_div(total).unwrap_or(0).min(100) as u8;
                if now > shown {
                    shown = now;
                    percent(now);
                }
            })
        });
        let folder = staged.0.parent().unwrap_or(&staged.0).display();
        match got {
            _ if large.load(Ordering::Relaxed) => Err(Fault::Contents(format!("{name} has more than {most} bytes"))),
            Err(e) => Err(e),
            Ok(Ok(at)) => Ok(at),
            Ok(Err(e)) => Err(match e {
                _ if stop.check().is_err() => Fault::Stopped,
                e if e.contains("isn't what was published") => Fault::Damaged(e),
                e if e.starts_with("the download") => Fault::Network(e),
                e if e.contains("(os error 28)") || e.contains("(os error 122)") => Fault::DiskFull(e),
                e => Fault::CantWrite(folder.to_string(), e),
            }),
        }
    }

    /// Windows of the app that are open, in processes of their own, go on as
    /// the new program as well: those that run the file that was replaced.
    pub(crate) fn restart_others(&self) {
        let old = format!("{} (deleted)", self.exe.display());
        for p in std::fs::read_dir("/proc").into_iter().flatten().flatten() {
            let pid = p.file_name().to_str().and_then(|n| n.parse().ok()).and_then(rustix::process::Pid::from_raw);
            if let Some(pid) = pid
                && pid != rustix::process::getpid()
                && std::fs::read_link(p.path().join("exe")).is_ok_and(|e| e.as_os_str() == &*old)
            {
                _ = rustix::process::kill_process(pid, rustix::process::Signal::URG);
            }
        }
    }
}

/// Does it on a thread of its own, so that Stop answers at once: a connection
/// that stands still looks at no flag. What was begun then ends by itself.
/// `tell` hears the percentages that it says.
pub(crate) fn apart<T: Send + 'static>(stop: &Stop, tell: &mut dyn FnMut(u8), does: impl FnOnce(&dyn Fn(u8)) -> T + Send + 'static) -> Result<T, Fault> {
    enum Said<T> {
        Percent(u8),
        Done(T),
    }
    let (to, from) = channel();
    std::thread::spawn(move || {
        let done = does(&|n| _ = to.send(Said::Percent(n)));
        _ = to.send(Said::Done(done));
    });
    loop {
        match from.recv_timeout(Duration::from_millis(50)) {
            Ok(Said::Done(done)) => return Ok(done),
            Ok(Said::Percent(n)) => tell(n),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return Err(Fault::Network("the thread that asked has ended".into())),
        }
        stop.check()?;
    }
}

/// The window goes on as the program that is now in this one's place, with
/// what is open in it: olo-session asks for the same after an upgrade
/// (SIGURG), and the kit does it as soon as the app allows.
pub fn restart() {
    _ = rustix::process::kill_process(rustix::process::getpid(), rustix::process::Signal::URG);
}

/// Whether the kit listens for [`restart`]. Outside a session of Olo's it
/// doesn't, and the new version is there at the next start.
pub fn restarts() -> bool {
    std::env::var_os("OLO_SESSION").is_some()
}

fn prefix_of(exe: &Path, program: &str, id: &str) -> Option<PathBuf> {
    let exe = exe.canonicalize().ok()?;
    let said = std::fs::read_to_string(exe.parent()?.parent()?.join(format!("share/applications/{id}.desktop"))).ok()?;
    // (By the name that the entry has for it. A home can have two: /home is
    // a link on some systems.)
    let exec = Path::new(said.lines().find_map(|l| l.strip_prefix("Exec="))?.split(' ').next()?);
    let ours = exec.is_absolute() && exec.ends_with(Path::new("bin").join(program)) && exec.canonicalize().ok()? == exe;
    ours.then(|| exec.parent()?.parent().map(Path::to_owned)).flatten()
}

/// Whether a file can be made there, also as far as the disk goes. Nothing
/// is made to find out: Olo watches the folder of the desktop entries, and an
/// app asks this each time its window comes to the front.
fn writable(folder: &Path) -> bool {
    rustix::fs::access(folder, rustix::fs::Access::WRITE_OK | rustix::fs::Access::EXEC_OK).is_ok()
}

/// Whether the new program runs here and is the one that was asked for:
/// `--version` says “datebook 2026.12.25-6”. It catches another processor's,
/// and a library that this computer lacks.
fn try_out(new: &Path, program: &str, r: Release, folder: &Path, stop: &Stop) -> Result<(), Fault> {
    // (Into files: something that the program starts could hold a pipe open.)
    let (out, err) = (folder.join("said"), folder.join("complained"));
    let file = |at: &Path| File::create(at).map_err(|e| Fault::disk(at, &e));
    let mut c = Command::new(new.join("bin").join(program));
    c.arg("--version").stdin(Stdio::null()).stdout(file(&out)?).stderr(file(&err)?).process_group(0);
    let mut child = c.spawn().map_err(|e| Fault::WontStart(e.to_string()))?;
    let until = Instant::now() + TRIAL;
    let ended = loop {
        match child.try_wait().map_err(|e| Fault::WontStart(e.to_string()))? {
            Some(status) => break Some(status),
            None if Instant::now() > until || stop.check().is_err() => break None,
            None => std::thread::sleep(Duration::from_millis(20)),
        }
    };
    let Some(ended) = ended else {
        if let Some(group) = i32::try_from(child.id()).ok().and_then(rustix::process::Pid::from_raw) {
            _ = rustix::process::kill_process_group(group, rustix::process::Signal::KILL);
        }
        _ = child.wait();
        stop.check()?;
        return Err(Fault::WontStart(format!("no version after {} seconds", TRIAL.as_secs())));
    };
    let first = |at: &Path| std::fs::read(at).ok().and_then(|b| Some(String::from_utf8_lossy(&b).lines().next()?.trim().to_owned())).unwrap_or_default();
    let said = first(&out);
    if ended.success() && said.split_whitespace().eq([program, &*r.to_string()]) {
        return Ok(());
    }
    let why: Vec<String> = [said, first(&err), ended.to_string()].into_iter().filter(|s| !s.is_empty()).collect();
    Err(Fault::WontStart(why.join(", ").chars().take(300).collect()))
}

/// The folder `program` in the archive, of at most `most` bytes: files and
/// folders. No links, and nothing outside it.
fn unpack(archive: &Path, folder: &Path, program: &str, most: u64, stop: &Stop) -> Result<(), Fault> {
    let odd = |e: io::Error| Fault::Contents(e.to_string());
    let open = zstd::stream::read::Decoder::new(File::open(archive).map_err(odd)?).map_err(odd)?;
    // (The names of its files are part of it, and small.)
    let mut tar = tar::Archive::new(io::Read::take(open, most));
    for one in tar.entries().map_err(odd)? {
        stop.check()?;
        let mut one = one.map_err(odd)?;
        let path = one.path().map_err(odd)?.into_owned();
        if !path.starts_with(program) || !path.components().all(|c| matches!(c, Component::Normal(_))) {
            return Err(Fault::Contents(format!("{} is outside its folder", path.display())));
        }
        let to = folder.join(&path);
        let disk = |e: io::Error| Fault::disk(&to, &e);
        match one.header().entry_type() {
            tar::EntryType::Directory => std::fs::create_dir_all(&to).map_err(disk)?,
            tar::EntryType::Regular => {
                let runs = one.header().mode().map_err(odd)? & 0o100 != 0;
                std::fs::create_dir_all(to.parent().unwrap_or(folder)).map_err(disk)?;
                if to.exists() {
                    return Err(Fault::Contents(format!("{} is in it twice", path.display())));
                }
                let mut file = File::create_new(&to).map_err(disk)?;
                copy(&mut one, &mut file, odd, disk)?;
                file.set_permissions(std::fs::Permissions::from_mode(if runs { 0o755 } else { 0o644 })).map_err(disk)?;
            }
            _ => return Err(Fault::Contents(format!("{} is no file", path.display()))),
        }
    }
    Ok(())
}

/// `io::copy` that knows which side failed.
fn copy(from: &mut impl io::Read, to: &mut File, reading: impl Fn(io::Error) -> Fault, writing: impl Fn(io::Error) -> Fault) -> Result<(), Fault> {
    let mut part = vec![0; 1 << 16];
    loop {
        match from.read(&mut part).map_err(&reading)? {
            0 => return Ok(()),
            n => io::Write::write_all(to, &part[..n]).map_err(&writing)?,
        }
    }
}

#[cfg(test)]
mod tests;
