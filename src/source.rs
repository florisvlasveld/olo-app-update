//! Which release an Olo contains that was built from its source. It doesn't
//! say so itself, but its installer writes down which folder it was built in,
//! and that folder is in a clone of its repository: `git` tells which
//! releases are in there.
//!
//! The source can be ahead of what is installed: somebody fetches the next
//! Olo, builds it, and upgrades later, or not. So it is asked what was
//! checked out when the programs that are installed here were built. Without
//! an answer to each part of that there is none at all, and the person is
//! asked.

use std::{
    fs::File,
    io::{self, Read as _},
    os::unix::fs::MetadataExt as _,
    path::Path,
    process::{Command, Stdio},
    sync::mpsc::channel,
    time::Duration,
};

use crate::{Olo, known::Known};

/// Olo's programs that tell one build from another: they have nearly all of
/// its libraries in them.
const PROGRAMS: [&str; 2] = ["olo-session", "olo-app-server"];

/// How long `git` may take. It takes some milliseconds.
const PATIENCE: Duration = Duration::from_secs(10);

/// The newest release of Olo in the source of the programs in `bin`. `state`
/// is the app's folder for state.
pub fn release(bin: &Path, state: &Path) -> Option<Olo> {
    // (As Olo's own session finds it, which upgrades from there.)
    let folder = olo_protocol::updates::sources(bin, false).build?;
    let built = built(bin, &folder, state)?;
    // Where HEAD was, the newest first: “<commit> HEAD@{1798539541}”.
    let was = git(&folder, &["log", "--walk-reflogs", "--max-count=10000", "--format=%H %gd", "--date=unix", "HEAD"])?;
    let commit = was.lines().find_map(|l| {
        let (commit, since) = l.split_once(" HEAD@{")?;
        (since.strip_suffix('}')?.parse::<i64>().ok()? <= built).then_some(commit)
    })?;
    // (Not the nearest, which `git describe` gives. That can be an older one,
    // from a branch beside the others.)
    git(&folder, &["tag", "--merged", commit, "--list", "v*"])?.lines().filter_map(Olo::parse).max()
}

/// When the programs in `bin` were built, in seconds since 1970: what lies in
/// `folder` tells, for as long as it is the same. It is written down for when
/// the next build lies there already.
fn built(bin: &Path, folder: &Path, state: &Path) -> Option<i64> {
    let here = PROGRAMS.iter().map(|p| std::fs::metadata(bin.join(p)).ok().map(|m| format!("{}:{}:{}.{}", m.ino(), m.size(), m.mtime(), m.mtime_nsec()))).collect::<Option<Vec<_>>>()?.join(" ");
    if let Some(at) = Known::read(state).built(&here) {
        return Some(at);
    }
    let mut last = 0;
    for p in PROGRAMS {
        let from = folder.join(p);
        last = last.max(std::fs::metadata(&from).ok()?.mtime());
        if !same(&bin.join(p), &from).unwrap_or(false) {
            return None;
        }
    }
    if let Err(e) = Known::change(state, |k| k.was_built(here, last)) {
        tracing::warn!("updates.json in {}: {e}", state.display());
    }
    Some(last)
}

fn same(a: &Path, b: &Path) -> io::Result<bool> {
    let (mut a, mut b) = (File::open(a)?, File::open(b)?);
    let size = a.metadata()?.len();
    if b.metadata()?.len() != size {
        return Ok(false);
    }
    let (mut left, mut one, mut other) = (size, vec![0; 1 << 20], vec![0; 1 << 20]);
    while left > 0 {
        let n = left.min(1 << 20) as usize;
        a.read_exact(&mut one[..n])?;
        b.read_exact(&mut other[..n])?;
        if one[..n] != other[..n] {
            return Ok(false);
        }
        left -= n as u64;
    }
    Ok(true)
}

/// What `git` says about the clone that `folder` is in. It only reads there:
/// it takes no lock, asks no server and starts no other program.
fn git(folder: &Path, args: &[&str]) -> Option<String> {
    let mut c = Command::new("git");
    c.arg("-C").arg(folder).args(["--no-pager", "-c", "log.showSignature=false"]).args(args).env("GIT_OPTIONAL_LOCKS", "0").env("GIT_NO_LAZY_FETCH", "1");
    // (Of a git that the app was started from.)
    for v in ["GIT_DIR", "GIT_WORK_TREE", "GIT_COMMON_DIR", "GIT_NAMESPACE", "GIT_OBJECT_DIRECTORY"] {
        c.env_remove(v);
    }
    let mut child = c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().inspect_err(|e| tracing::info!("no git to ask about Olo's source: {e}")).ok()?;
    let mut out = child.stdout.take()?;
    let (to, from) = channel();
    std::thread::spawn(move || {
        let mut said = String::new();
        _ = to.send(out.read_to_string(&mut said).map(|_| said));
    });
    let said = from.recv_timeout(PATIENCE);
    if said.is_err() {
        tracing::warn!("git was still busy in {} after {} seconds", folder.display(), PATIENCE.as_secs());
        _ = child.kill();
    }
    child.wait().ok()?.success().then_some(said.ok()?.ok()?)
}

#[cfg(test)]
mod tests;
