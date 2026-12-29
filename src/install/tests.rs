//! Against the stand-in, with real archives, files and programs.

use std::collections::BTreeMap;

use serde_json::json;
use tar::EntryType::{Directory, Fifo, Link, Regular, Symlink};

use super::*;
use crate::{Answer, App, Offer, standin::Github};

/// As the five apps have it: everything first, and the program last.
const INSTALL: &str = r#"set -eu
PREFIX=$1 HERE=$(cd "$(dirname "$0")" && pwd)
mkdir -p "$PREFIX/bin" "$PREFIX/lib" "$PREFIX/share/applications" "$PREFIX/share/icons/hicolor/scalable/apps"
for entry in org.planner org.planner.Quick; do
    sed "s|^Exec=planner|Exec=$PREFIX/bin/planner|" "$HERE/share/applications/$entry.desktop" > "$PREFIX/share/applications/$entry.desktop"
done
cp "$HERE/share/icons/hicolor/scalable/apps/org.planner.svg" "$PREFIX/share/icons/hicolor/scalable/apps/org.planner.svg"
rm -rf "$PREFIX/lib/planner"
cp -R "$HERE/lib/planner" "$PREFIX/lib/planner"
for program in planner-engine planner; do
    cp "$HERE/bin/$program" "$PREFIX/bin/.$program.new"
    chmod 755 "$PREFIX/bin/.$program.new"
    mv -f "$PREFIX/bin/.$program.new" "$PREFIX/bin/$program"
done
"#;

const OLO: &str = "Olo v2026.12.25 d361e8ec9a46\n";

fn r(tag: &str) -> Release {
    Release::parse(tag).unwrap()
}

/// One of an archive: its name, what is in it, and what kind it is.
type One<'a> = (&'a str, &'a str, tar::EntryType);

/// A computer with Planner on it, and a stand-in.
struct Desk {
    dir: tempfile::TempDir,
    github: Github,
    updates: Updates,
}

impl Desk {
    fn new() -> Desk {
        let dir = tempfile::tempdir().unwrap();
        let at = |p: &str| dir.path().join(p);
        let old = [("bin/planner", "old"), ("bin/planner-engine", "old"), ("bin/other", "theirs"), ("lib/planner/libpage.so", "old"), ("lib/planner/gone.so", "old"), ("share/icons/hicolor/scalable/apps/org.planner.svg", "old")];
        let entry = format!("[Desktop Entry]\nExec={}/prefix/bin/planner %F\n", dir.path().display());
        for (name, said) in old.into_iter().chain([("share/applications/org.planner.desktop", &*entry)]) {
            let to = at("prefix").join(name);
            std::fs::create_dir_all(to.parent().unwrap()).unwrap();
            std::fs::write(to, said).unwrap();
        }
        let github = Github::serve(&at("github"), 0).unwrap();
        let app = App {
            name: "Planner",
            repo: "someone/planner",
            program: "planner",
            id: "org.planner",
            release: None,
            state: at("state/planner"),
            largest: 1 << 20,
            unpacked: 4 << 20,
            standin: "",
            clock: crate::now,
        };
        let updates = Updates { app, own: r("v2026.12.25-4"), exe: at("prefix/bin/planner"), standin: Some(github.url()), olo: |_| None };
        Desk { dir, github, updates }
    }

    fn at(&self, p: &str) -> PathBuf {
        self.dir.path().join(p)
    }

    /// Lays a release out at the stand-in.
    fn publish(&self, tag: &str, files: &[One]) {
        let mut tar = tar::Builder::new(zstd::stream::write::Encoder::new(Vec::new(), 1).unwrap());
        for (name, said, kind) in files {
            let mut h = tar::Header::new_gnu();
            // (Straight into the header: the crate refuses odd names.)
            h.as_old_mut().name[..name.len()].copy_from_slice(name.as_bytes());
            h.set_entry_type(*kind);
            h.set_mode(if name.contains("/bin/") { 0o4777 } else { 0o666 });
            let link = matches!(kind, Symlink | Link);
            h.set_size(if link { 0 } else { said.len() as u64 });
            if link {
                h.set_link_name(said).unwrap();
            }
            h.set_cksum();
            tar.append(&h, if link { &[][..] } else { said.as_bytes() }).unwrap();
        }
        let (name, folder) = (r(tag).archive("planner"), self.at("github").join(tag));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join(&name), tar.into_inner().unwrap().finish().unwrap()).unwrap();
        let sum = olo_release::sha256_of(&folder.join(&name)).unwrap();
        std::fs::write(folder.join(format!("{name}.sha256")), format!("{sum}  {name}\n")).unwrap();
    }

    /// A release as it should be, but for the program and for `more`.
    fn whole(&self, tag: &str, program: &str, more: &[One]) {
        let files = [
            ("planner/", "", Directory),
            ("planner/bin/planner", program, Regular),
            ("planner/bin/planner-engine", "engine", Regular),
            ("planner/BUILT-FOR", OLO, Regular),
            ("planner/README.md", "Read this.", Regular),
            ("planner/install.sh", INSTALL, Regular),
            ("planner/lib/planner/libpage.so", "page", Regular),
            ("planner/lib/planner/libexec/helper", "helper", Regular),
            ("planner/share/applications/org.planner.desktop", "[Desktop Entry]\nName=Planner\nExec=planner %F\nTryExec=planner\n\n[Desktop Action new]\nExec=planner --new\n", Regular),
            ("planner/share/applications/org.planner.Quick.desktop", "[Desktop Entry]\nExec=planner --quick", Regular),
            ("planner/share/icons/hicolor/scalable/apps/org.planner.svg", "<svg/>", Regular),
        ];
        self.publish(tag, &[&files, more].concat());
    }

    fn prepare(&self, tag: &str) -> Result<Prepared, Fault> {
        self.updates.prepare(r(tag), &Stop::default(), &mut |_| {})
    }

    fn install(&self, tag: &str) -> Result<(), Fault> {
        self.prepare(tag)?.place()
    }

    /// The folder of an attempt, while there is one.
    fn attempt(&self) -> Option<PathBuf> {
        std::fs::read_dir(self.at("prefix/bin")).unwrap().flatten().map(|e| e.path()).find(|p| p.to_string_lossy().contains("/.planner.update-"))
    }

    /// What was stopped ends by itself, and leaves nothing.
    fn ends(&self) {
        let until = Instant::now() + Duration::from_secs(5);
        while let Some(left) = self.attempt() {
            assert!(Instant::now() < until, "{} is still there", left.display());
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Every file under `folder`, with its mode and what is in it.
    fn files(&self, folder: &str) -> BTreeMap<String, (u32, String)> {
        fn add(at: &Path, from: &Path, all: &mut BTreeMap<String, (u32, String)>) {
            for one in std::fs::read_dir(at).unwrap() {
                let path = one.unwrap().path();
                if path.is_dir() {
                    add(&path, from, all);
                } else {
                    let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o7777;
                    all.insert(path.strip_prefix(from).unwrap().display().to_string(), (mode, String::from_utf8_lossy(&std::fs::read(&path).unwrap()).into_owned()));
                }
            }
        }
        let mut all = BTreeMap::new();
        add(&self.at(folder), &self.at(folder), &mut all);
        all
    }
}

fn says(version: &str) -> String {
    format!("#!/bin/sh\necho planner {version}\n")
}

/// All of it is where `install.sh` puts it, and nothing is left beside it.
#[test]
fn a_release_goes_where_its_installer_puts_it() {
    let d = Desk::new();
    let new = says("2026.12.25-10");
    d.whole("v2026.12.25-10", &new, &[]);
    d.whole("v2026.12.25-9", "no", &[]);
    let newest = d.updates.ask(&Stop::default()).unwrap();
    assert_eq!((newest, d.updates.offer()), (Answer::New(r("v2026.12.25-10")), Some(Offer::New(r("v2026.12.25-10")))));
    let old = d.files("prefix");
    let mut steps = Vec::new();
    let ready = d.updates.prepare(r("v2026.12.25-10"), &Stop::default(), &mut |s| steps.push(s)).unwrap();
    assert!(steps.starts_with(&[Step::Getting(0)]) && steps.ends_with(&[Step::Getting(100), Step::Installing]), "{steps:?}");
    // It lies ready, and nothing has changed.
    assert!(ready.folder().join("lib/planner/libpage.so").exists() && ready.release() == r("v2026.12.25-10"));
    assert!(old.iter().all(|(name, was)| d.files("prefix").get(name) == Some(was)));
    // By hand, in a folder that was the same.
    let hand = d.at("hand");
    let copied = Command::new("cp").arg("-a").arg(d.at("prefix")).arg(&hand).status().unwrap();
    _ = std::fs::remove_dir_all(hand.join("bin").join(d.attempt().unwrap().file_name().unwrap()));
    let ran = Command::new("sh").arg(ready.folder().join("install.sh")).arg(&hand).status().unwrap();
    assert!(copied.success() && ran.success());
    ready.place().unwrap();
    let hand: BTreeMap<_, _> = d.files("hand").into_iter().map(|(name, (mode, said))| (name, (mode, said.replace("/hand/", "/prefix/")))).collect();
    let now = d.files("prefix");
    assert_eq!(now, hand);
    let entry = &now["share/applications/org.planner.desktop"].1;
    assert!(entry.contains(&format!("\nExec={}/prefix/bin/planner %F\nTryExec=planner\n", d.dir.path().display())) && entry.contains("/prefix/bin/planner --new\n"), "{entry}");
    assert_eq!((now["bin/planner"].clone(), &*now["bin/other"].1, now.contains_key("lib/planner/gone.so")), ((0o755, new), "theirs", false));
    // So it can be replaced the next time.
    assert_eq!(d.updates.prefix().as_deref(), Some(&*d.at("prefix")));
    // GitHub hears which app asks, and nothing about who.
    let asked = d.github.asked();
    assert!(asked.len() == 3 && asked.iter().all(|a| a["token"] == false), "{asked:?}");
    assert_eq!((&asked[0]["path"], &asked[0]["agent"]), (&"/repos/someone/planner/releases?per_page=100".into(), &"Planner".into()));
}

/// Whatever is wrong with it, everything stays as it was, and the fault is
/// of the right kind.
#[test]
fn what_isnt_right_isnt_installed() {
    let d = Desk::new();
    let (tag, new, old) = ("v2026.12.25-5", says("2026.12.25-5"), d.files("prefix"));
    let refused = |what: &str| {
        let fault = d.install(tag).expect_err(what);
        d.ends();
        assert_eq!(d.files("prefix"), old, "{what}");
        fault
    };
    for more in [
        ("planner/../../outside", "x", Regular),
        ("/planner/x", "x", Regular),
        ("other/x", "x", Regular),
        ("planner/lib/planner/libpage.so.1", "libpage.so", Symlink),
        ("planner/lib/planner/up", "../../../../..", Symlink),
        ("planner/hard", "planner/install.sh", Link),
        ("planner/pipe", "", Fifo),
        ("planner/install.sh", "twice", Regular),
    ] {
        d.whole(tag, &new, &[more]);
        assert!(matches!(refused(more.0), Fault::Contents(_)), "{more:?}");
    }
    assert!(!d.at("outside").exists() && !d.at("prefix/outside").exists());
    d.whole(tag, &new, &[("planner/large", &" ".repeat(5 << 20), Regular)]);
    assert!(matches!(refused("more than may be unpacked"), Fault::Contents(_)));
    for (what, built_for) in [("another Olo", "Olo v2026.12.27 d361e8ec9a46\n"), ("no Olo", "")] {
        d.publish(tag, &[("planner/bin/planner", &new, Regular), ("planner/BUILT-FOR", built_for, Regular)]);
        assert!(matches!(refused(what), Fault::Contents(_)));
    }
    for (program, why) in [
        (&*says("2026.12.25-50"), "planner 2026.12.25-50"),
        ("#!/bin/sh\necho other 2026.12.25-5\n", "other 2026.12.25-5"),
        ("#!/bin/sh\necho planner 2026.12.25-5\necho libpage.so.1: not found >&2\nexit 127\n", "libpage.so.1: not found"),
        ("\u{7f}ELF", ""),
    ] {
        d.whole(tag, program, &[]);
        assert!(matches!(refused(program), Fault::WontStart(e) if e.contains(why)), "{program}");
    }
    // Not what the checksum says, without one, too large, not there, and no
    // GitHub.
    d.whole(tag, &new, &[]);
    let archive = d.at("github").join(tag).join(r(tag).archive("planner"));
    let sum = archive.with_file_name(format!("{}.sha256", r(tag).archive("planner")));
    let whole = std::fs::read(&archive).unwrap();
    std::fs::write(&archive, [&whole[..whole.len() - 1], b"x"].concat()).unwrap();
    assert!(matches!(refused("damaged"), Fault::Damaged(_)));
    std::fs::write(&sum, "<html>").unwrap();
    assert!(matches!(refused("no checksum"), Fault::Damaged(_)));
    d.whole(tag, &new, &[]);
    std::fs::write(&archive, vec![0; 2 << 20]).unwrap();
    assert!(matches!(refused("large"), Fault::Contents(_)));
    std::fs::remove_file(&archive).unwrap();
    assert!(matches!(refused("gone"), Fault::Network(e) if e.contains("404")));
    std::fs::write(d.at("github/fails"), "503").unwrap();
    assert!(matches!((d.updates.ask(&Stop::default()), refused("fails")), (Err(Fault::Network(_)), Fault::Network(_))));
    let nobody = Updates { standin: Some("http://127.0.0.1:1".into()), ..d.updates.clone() };
    assert!(matches!(nobody.ask(&Stop::default()), Err(Fault::Network(_))));
}

/// A program that opens a window instead of saying its version is ended,
/// with what it started.
#[test]
fn one_that_hangs_is_ended() {
    let d = Desk::new();
    let pid = d.at("pid");
    d.whole("v2026.12.25-5", &format!("#!/bin/sh\nsleep 60 &\necho $! > {}\nwait\n", pid.display()), &[]);
    assert_eq!(d.install("v2026.12.25-5"), Err(Fault::WontStart("no version after 10 seconds".into())));
    // (Ending takes a moment, and then it may wait for somebody to ask how.)
    let stat = format!("/proc/{}/stat", std::fs::read_to_string(pid).unwrap().trim());
    let runs = || std::fs::read_to_string(&stat).is_ok_and(|s| !s.contains(") Z"));
    let until = Instant::now() + Duration::from_secs(5);
    while runs() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(!runs());
    assert_eq!(d.files("prefix")["bin/planner"].1, "old");
}

/// A folder of the last ones may not be written to: nothing has changed, and
/// the fault names it.
#[test]
fn a_folder_that_cant_be_written_to_is_named() {
    let d = Desk::new();
    d.whole("v2026.12.25-5", &says("2026.12.25-5"), &[]);
    let (ready, old) = (d.prepare("v2026.12.25-5").unwrap(), Desk::new().files("prefix"));
    let icons = d.at("prefix/share/icons/hicolor/scalable/apps");
    let lock = |mode| std::fs::set_permissions(&icons, std::fs::Permissions::from_mode(mode)).unwrap();
    lock(0o555);
    let done = ready.place();
    lock(0o755);
    if !rustix::process::geteuid().is_root() {
        assert!(matches!(done, Err(Fault::CantWrite(folder, _)) if folder == icons.display().to_string()));
        assert!(d.files("prefix").keys().eq(old.keys()) && d.files("prefix")["bin/planner"].1 == "old");
    }
}

/// What the commands print, for an agent.
#[test]
fn the_commands_say_what_they_did() {
    use crate::command::run;
    let mut d = Desk::new();
    let page = |tag: &str| json!({ "version": tag[1..], "page": format!("https://github.com/someone/planner/releases/tag/{tag}") });
    let said = |own: &str, olo: Option<&str>, offered: Option<&str>, newer: Option<&str>| json!({ "version": own, "olo": olo, "offered": offered.map(page), "for_a_newer_olo": newer.map(page) });
    let (free, held) = (|| None, || Some("it is recording".to_owned()));
    assert_eq!(run(&d.updates, true, &free), Ok(said("2026.12.25-4", None, None, None)));
    d.whole("v2026.12.25-5", &says("2026.12.25-5"), &[]);
    d.whole("v2026.12.30-1", &says("2026.12.30-1"), &[]);
    assert_eq!(run(&d.updates, false, &held), Ok(said("2026.12.25-4", None, Some("v2026.12.25-5"), Some("v2026.12.30-1"))));
    let no = run(&d.updates, true, &held).unwrap_err();
    assert!(no.ends_with("nothing was changed: it is recording") && d.files("prefix")["bin/planner"].1 == "old", "{no}");
    let mut done = said("2026.12.25-4", None, Some("v2026.12.25-5"), Some("v2026.12.30-1"));
    done["installed"] = true.into();
    assert_eq!(run(&d.updates, true, &free), Ok(done));
    assert_eq!(d.files("prefix")["bin/planner"].1, says("2026.12.25-5"));
    // After an upgrade of Olo that left the window unable to open.
    d.updates.olo = |_| crate::Olo::parse("v2026.12.30");
    let mut done = said("2026.12.25-4", Some("2026.12.30"), Some("v2026.12.30-1"), None);
    assert!(run(&d.updates, true, &free).unwrap_err().contains("doesn’t hold what it should"), "that archive is for the old Olo");
    d.publish("v2026.12.30-1", &[("planner/bin/planner", &says("2026.12.30-1"), Regular), ("planner/BUILT-FOR", "Olo v2026.12.30 d361e8ec9a46\n", Regular)]);
    done["installed"] = true.into();
    assert_eq!(run(&d.updates, true, &free), Ok(done));
    std::fs::write(d.at("github/fails"), "503").unwrap();
    assert!(run(&d.updates, false, &free).unwrap_err().contains("503"));
}

/// The disk is full halfway. A child of the test does it, whose files may
/// not become as large as the library: all of its own have to fit.
#[test]
fn a_full_disk_leaves_the_old_one() {
    const CHILD: &str = "OLO_APP_UPDATE_FULL_DISK";
    if std::env::var_os(CHILD).is_none() {
        // (Without the signal that ends a program for it.)
        let ran = Command::new("sh").args(["-c", "trap '' XFSZ; exec \"$0\" \"$@\""]).arg(std::env::current_exe().unwrap()).args(["--exact", "install::tests::a_full_disk_leaves_the_old_one", "--nocapture"]).env(CHILD, "1").output().unwrap();
        let said = String::from_utf8_lossy(&ran.stdout);
        assert!(ran.status.success() && said.contains("1 passed"), "{said}{}", String::from_utf8_lossy(&ran.stderr));
        return;
    }
    let d = Desk::new();
    d.whole("v2026.12.25-5", &says("2026.12.25-5"), &[("planner/lib/planner/large.so", &" ".repeat(1 << 20), Regular)]);
    let ready = d.prepare("v2026.12.25-5").unwrap();
    let few = rustix::process::Rlimit { current: Some(1 << 19), maximum: None };
    rustix::process::setrlimit(rustix::process::Resource::Fsize, few).unwrap();
    let old = Desk::new().files("prefix").into_keys().collect::<Vec<_>>();
    let done = ready.place();
    assert!(matches!(done, Err(Fault::DiskFull(_))), "{done:?}");
    let now = d.files("prefix");
    assert_eq!((now.keys().cloned().collect::<Vec<_>>(), &*now["bin/planner"].1, &*now["lib/planner/libpage.so"].1), (old, "old", "old"));
}

#[test]
fn a_download_stops_and_goes_on_after_a_break() {
    let d = Desk::new();
    let (tag, new, old) = ("v2026.12.25-5", says("2026.12.25-5"), d.files("prefix"));
    // (Noise, so that half of it is on its way when it stands still.)
    let noise: String = (0..200_000u64).map(|n| char::from(b'!' + (n.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 57) as u8 % 90)).collect();
    d.whole(tag, &new, &[("planner/noise", &noise, Regular)]);
    let archive = r(tag).archive("planner");
    std::fs::write(d.at("github/holds"), "").unwrap();
    // (GitHub doesn't say another word, and it stops all the same. Nor does
    // the next one wait for what the first left.)
    for _ in 0..2 {
        let (stop, came) = (Stop::default(), AtomicU32::new(0));
        std::thread::scope(|s| {
            let went = s.spawn(|| {
                let mut hears = |step| if let Step::Getting(n) = step { came.store(n.into(), Ordering::Relaxed) };
                d.updates.prepare(r(tag), &stop, &mut hears).map(|_| ())
            });
            while came.load(Ordering::Relaxed) < 49 {
                assert!(!went.is_finished());
                std::thread::sleep(Duration::from_millis(5));
            }
            stop.stop();
            assert_eq!(went.join().unwrap(), Err(Fault::Stopped));
        });
    }
    assert_eq!((&d.files("prefix")["bin/planner"], Fault::Stopped.words()), (&old["bin/planner"], None));
    assert!(d.attempt().is_some());
    std::fs::remove_file(d.at("github/holds")).unwrap();
    d.ends();
    assert_eq!(d.files("prefix"), old);
    // The list as well.
    std::fs::write(d.at("github/silent"), "").unwrap();
    let stop = Stop::default();
    std::thread::scope(|s| {
        let asked = s.spawn(|| d.updates.ask(&stop));
        std::thread::sleep(Duration::from_millis(100));
        stop.stop();
        assert_eq!(asked.join().unwrap(), Err(Fault::Stopped));
    });
    std::fs::remove_file(d.at("github/silent")).unwrap();
    std::fs::write(d.at("github/breaks"), "").unwrap();
    d.install(tag).unwrap();
    assert_eq!(d.files("prefix")["bin/planner"].1, new);
    let ranges: Vec<_> = d.github.asked().iter().filter(|a| a["range"].is_number()).map(|a| a["path"].clone()).collect();
    assert!(ranges.len() == 1 && ranges[0].as_str().unwrap().ends_with(&archive), "{ranges:?}");
}

/// One that lies ready is nobody else's to touch. Dropped, or left by a
/// program that ended, it goes.
#[test]
fn nothing_is_left_of_one_that_was_ready() {
    let d = Desk::new();
    d.whole("v2026.12.25-5", &says("2026.12.25-5"), &[]);
    let ready = d.prepare("v2026.12.25-5").unwrap();
    let left = d.attempt().unwrap();
    d.updates.wake(true);
    assert!(left.exists());
    let stop = Stop::default();
    std::thread::scope(|s| {
        let second = s.spawn(|| d.updates.prepare(r("v2026.12.25-5"), &stop, &mut |_| {}).map(|_| ()));
        std::thread::sleep(Duration::from_millis(150));
        assert!(!second.is_finished());
        stop.stop();
        assert_eq!(second.join().unwrap(), Err(Fault::Stopped));
    });
    // Nobody can stop the command, so it says that it is too much.
    let why = crate::command::run(&d.updates, true, &|| None).unwrap_err();
    assert!(why.ends_with("a window that is open is installing one already"), "{why}");
    assert!(left.exists());
    drop(ready);
    assert!(!left.exists());
    std::fs::create_dir_all(left.join("planner/bin")).unwrap();
    d.updates.wake(false);
    assert!(!left.exists() && d.files("prefix")["bin/planner"].1 == "old");
}

#[test]
fn it_looks_when_it_is_time_and_never_when_it_is_off() {
    use std::sync::atomic::AtomicI64;
    static NOW: AtomicI64 = AtomicI64::new(1_800_000_000);
    let mut d = Desk::new();
    d.updates.app.clock = || NOW.load(Ordering::Relaxed);
    let pass = |seconds: i64| _ = NOW.fetch_add(seconds, Ordering::Relaxed);
    let looks = |d: &Desk| d.github.asked().len();
    let new = |n| Some(Offer::New(Release { n, ..r("v2026.12.25-1") }));
    d.whole("v2026.12.25-5", "", &[]);
    assert_eq!((d.updates.wake(false), d.updates.offer(), looks(&d)), (None, None, 0));
    assert_eq!((d.updates.wake(true), looks(&d)), (new(5), 1));
    // Once a day, and all windows share the answer.
    assert_eq!((d.updates.wake(true), d.updates.offer(), looks(&d)), (new(5), new(5), 1));
    // Later is until the next day, also when another comes out meanwhile.
    d.updates.later();
    d.whole("v2026.12.25-6", "", &[]);
    pass(23 * 3600);
    assert_eq!((d.updates.wake(true), looks(&d), d.updates.wait()), (None, 1, Duration::from_secs(3600)));
    pass(3600);
    assert_eq!((d.updates.wake(true), looks(&d)), (new(6), 2));
    // Asking ends a Later. One who stops the asking has changed nothing.
    d.updates.later();
    let stop = Stop::default();
    stop.stop();
    assert_eq!((d.updates.ask(&stop), d.updates.offer(), looks(&d)), (Err(Fault::Stopped), None, 3));
    assert_eq!((d.updates.ask(&Stop::default()), looks(&d)), (Ok(Answer::New(r("v2026.12.25-6"))), 4));
    assert_eq!(d.updates.wake(true), new(6));
    // Without an answer it still has the last one, and tries again in an hour.
    pass(24 * 3600);
    std::fs::write(d.at("github/fails"), "503").unwrap();
    assert_eq!((d.updates.wake(true), d.updates.wake(true), looks(&d)), (new(6), new(6), 5));
    pass(3600);
    assert_eq!((d.updates.wake(true).is_some(), looks(&d)), (true, 6));
    // Two programs at once ask once.
    std::fs::remove_file(d.at("github/fails")).unwrap();
    pass(24 * 3600);
    std::thread::scope(|s| (0..6).for_each(|_| _ = s.spawn(|| d.updates.wake(true).unwrap())));
    assert_eq!(looks(&d), 7);
    // The new version knows at once that it is the newest.
    d.updates.own = r("v2026.12.25-6");
    assert_eq!((d.updates.offer(), looks(&d)), (None, 7));
    // One for a newer Olo, where nothing tells which is here: the same line,
    // with Later. Who was told of it still has it, as with any other: a menu
    // has Install for as long as there is something to install.
    d.whole("v2026.12.30-1", "", &[]);
    pass(24 * 3600);
    let newer = r("v2026.12.30-1");
    assert_eq!((d.updates.wake(true), d.updates.offer()), (Some(Offer::NewerOlo(newer)), Some(Offer::NewerOlo(newer))));
    d.updates.later();
    assert_eq!((d.updates.offer(), d.updates.wake(true)), (None, None));
    pass(24 * 3600);
    assert_eq!(d.updates.wake(true), Some(Offer::NewerOlo(newer)));
    d.updates.tell(newer);
    assert!(d.updates.told(newer) && d.updates.wake(true) == Some(Offer::NewerOlo(newer)));
    assert_eq!(d.updates.ask(&Stop::default()), Ok(Answer::Beyond(newer)));
    // Another Olo: at once, and every hour until there is one for it.
    let before = looks(&d);
    d.updates.olo = |_| crate::Olo::parse("v2026.12.31");
    assert_eq!((d.updates.wake(true), looks(&d), d.updates.wait()), (None, before + 1, Duration::from_secs(3600)));
    pass(3599);
    assert_eq!((d.updates.wake(true), looks(&d)), (None, before + 1));
    d.whole("v2026.12.31-1", "", &[]);
    pass(1);
    assert_eq!((d.updates.wake(true), looks(&d)), (Some(Offer::New(r("v2026.12.31-1"))), before + 2));
    assert_eq!(d.updates.wait(), Duration::from_secs(24 * 3600));
}

#[test]
fn only_what_the_installer_put_there_is_replaced() {
    let d = Desk::new();
    let (exe, entry, home) = (d.at("prefix/bin/planner"), d.at("prefix/share/applications/org.planner.desktop"), d.at("home"));
    let is = |exec: &str| {
        std::fs::write(&entry, format!("[Desktop Entry]\nExec={exec}\n")).unwrap();
        d.updates.prefix()
    };
    // (Looking leaves the folder alone.)
    let touched = || std::fs::metadata(entry.parent().unwrap()).unwrap().modified().unwrap();
    let before = touched();
    assert_eq!(d.updates.prefix().as_deref(), Some(&*d.at("prefix")));
    assert_eq!(touched(), before);
    // By the name that the person has for it.
    std::os::unix::fs::symlink(d.at("prefix"), &home).unwrap();
    assert_eq!(is(&home.join("bin/planner").display().to_string()), Some(home));
    // Another one's entry, one that finds it on the PATH, and none.
    for exec in ["/usr/bin/true", "planner %F", ""] {
        assert_eq!(is(exec), None, "{exec}");
    }
    std::fs::remove_file(&entry).unwrap();
    assert_eq!(d.updates.prefix(), None);
    assert!(is(&exe.display().to_string()).is_some());
    // Where the person may not write. (Root may, everywhere.)
    std::fs::set_permissions(d.at("prefix/bin"), std::fs::Permissions::from_mode(0o555)).unwrap();
    let (no, fault) = (d.updates.prefix().is_none(), d.install("v2026.12.25-5"));
    std::fs::set_permissions(d.at("prefix/bin"), std::fs::Permissions::from_mode(0o755)).unwrap();
    assert!(rustix::process::geteuid().is_root() || no && fault.is_err_and(|e| matches!(e, Fault::CantWrite(..))));
}

/// The stand-in is on this computer, or there is none: with another address
/// the app doesn't fall back on GitHub either.
#[test]
fn only_a_release_has_updates() {
    let has = |release: Option<&str>, standin| Updates::of(App { release: release.map(str::to_owned), standin, ..Desk::new().updates.app }).is_some();
    let none = "OLO_APP_UPDATE_NO_SUCH_VARIABLE";
    assert!(has(Some("v2026.12.25-4"), none));
    for odd in [None, Some(""), Some("v2026.12.25"), Some("2026.12.25-dev")] {
        assert!(!has(odd, none), "{odd:?}");
    }
    // (PATH is set, and is no address of this computer.)
    assert!(!has(Some("v2026.12.25-4"), "PATH"));
}
