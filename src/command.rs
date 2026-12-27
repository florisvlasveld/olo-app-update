//! `--check-update` and `--update`, for an agent and for who upgraded Olo
//! and has an app that doesn't open any more.

use std::{
    process::ExitCode,
    time::{Duration, Instant},
};

use serde_json::{Value, json};

use crate::{Answer, App, Release, Stop, Updates, release::beyond};

/// How long `--update` waits for a window that installs one too. It may also
/// have one lying ready, for as long as it has to.
const OTHERS: Duration = Duration::from_secs(5);

/// Does what the first of `args` asks, when it is one of the two. They print
/// JSON, or say on stderr why not and end with 1. An app calls it before it
/// hands its arguments to a window that is open. `held` says why nothing may
/// be placed now, such as “it is recording”.
pub fn command(app: App, args: &[String], held: impl Fn() -> Option<String>) -> Option<ExitCode> {
    let installs = match args.first()?.as_str() {
        "--check-update" => false,
        "--update" => true,
        _ => return None,
    };
    let (name, program, repo) = (app.name, app.program, app.repo);
    let source = || format!("this {name} was built from its source, so it has no updates. The releases: https://github.com/{repo}/releases");
    Some(match Updates::of(app).ok_or_else(source).and_then(|u| run(&u, installs, &held)) {
        Ok(said) => {
            println!("{said:#}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{program}: {e}");
            ExitCode::FAILURE
        }
    })
}

pub fn run(updates: &Updates, installs: bool, held: &dyn Fn() -> Option<String>) -> Result<Value, String> {
    let answer = updates.ask(&Stop::default()).map_err(|e| format!("couldn't look for a new version: {e}"))?;
    let olo = (updates.olo)();
    let of = |r: Release| json!({ "version": r.to_string(), "page": updates.page(r) });
    let offered = if let Answer::New(r) = answer { Some(r) } else { None };
    let mut said = json!({
        "version": updates.own().to_string(),
        "olo": olo.map(|o| o.to_string()),
        "offered": offered.map(of),
        "for_a_newer_olo": beyond(olo.unwrap_or(updates.own().olo), &updates.known().listed()).map(of),
    });
    if let (true, Some(r)) = (installs, offered) {
        if updates.prefix().is_none() {
            return Err(format!("{} can't be replaced here: it wasn't installed as its installer does it, or you may not write there. {}", updates.exe.display(), updates.page(r)));
        }
        let free = || held().map_or(Ok(()), |why| Err(format!("{r} isn't installed now, and nothing was changed: {why}")));
        let failed = |e| format!("{r} couldn't be installed, and nothing was changed: {e}");
        free()?;
        let ready = updates.prepare_by(Some(Instant::now() + OTHERS), r, &Stop::default(), &mut |_| {}).map_err(failed)?;
        let ready = ready.ok_or_else(|| format!("{r} isn't installed now, and nothing was changed: a window that is open is installing one already"))?;
        free()?;
        ready.place().map_err(failed)?;
        updates.restart_others();
        said["installed"] = true.into();
    }
    Ok(said)
}
