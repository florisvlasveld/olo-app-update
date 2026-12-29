# New versions of Floris's Olo apps

How Shelf, Datebook, Mailroom, Tickbox and Carbon find a newer release of
themselves, tell the person and install it. All five work the same way,
and one crate, `olo-app-update`, does the work for them.

Floris decided these on 2026-12-27, after comparing the five designs and
reading what the five sessions found:

1. No app checks a signature. An update is checked against the SHA-256
   that its release publishes, and the new program has to start before it
   replaces the old one. Olo's own Software Update works the same way.
   Tickbox's and Mailroom's signing is set aside.
2. A line at the foot of the main window tells of a new version. No app
   sends a notification for it. The Shelf has no window, so it sends one,
   once for each version.
3. One crate in a repository of its own does the looking, downloading,
   checking and installing. Each app's `tools/build` pins it. The crate
   may go on GitHub as the public repository
   `florisvlasveld/olo-app-update` once its tests pass.
4. The crate puts an update in place in Rust, as Olo's own updater does
   (`olo_release::place_files`). It doesn't run the archive's
   `install.sh`, which stays for installing by hand. This keeps the
   apps' rule against shelling out to other tools.
5. Beside an Olo built from source (every aarch64 computer, since Olo's
   own archives are for x86_64 only), the crate finds out by itself which
   release that Olo contains, and an app then offers what it offers beside
   that release. Only where nothing tells does Install ask the person
   first. (Decided on 2026-12-29. Until then an app told once of a version
   for a newer Olo, without Install. With an Olo every two to four days
   and five apps, that was a lot to install by hand.)
6. For that the crate runs `git`, the one exception to the rule in 4. It
   only reads. (Decided on 2026-12-29.)

The rest of this file was settled the same day to fit those decisions and
what the five apps had built. Where an app's design says otherwise, this
file wins. An app may add a hold of its own (Carbon waits while it
records, Tickbox while a form is open), but not a different flow.

## What every release publishes

Every installed app relies on this, so it stays as it is. The points
marked "to do" aren't true of every app yet.

- The tag `vOLO-N`, such as `v2026.12.25-6`: the sixth release of the app
  for Olo `v2026.12.25`. N counts from 1 and is compared as a number, so
  `-10` comes after `-9`.
- For each processor, `APP-OLO-N-ARCH.tar.zst` and beside it
  `APP-OLO-N-ARCH.tar.zst.sha256`, where ARCH is `x86_64` or `aarch64`.
- Inside the archive, one folder that holds `bin/`, `share/` and, for
  Mailroom, `lib/`, laid out as they go under the prefix. Beside them:
  `BUILT-FOR` (one line, `Olo TAG COMMIT`), `install.sh PREFIX`, and the
  README and licences, which aren't placed.
- Regular files and folders only, no links. (Mailroom's archives up to
  `-5` have one link. Its `tools/package` no longer makes it.)
- `install.sh` copies everything into place first and renames the
  program over the old one last. (To do: all five rename the program
  before the desktop entry and the icon, so if a later step fails, the
  new program is already in place.)
- `APP --version` prints the program's name and its version, such as
  `datebook 2026.12.25-6`, and exits. (To do: the Shelf doesn't answer
  `--version` yet.)
- The release's notes start with what changed since the previous
  release. How to install comes after that. (To do: the Shelf's
  automatic notes say only which Olo it is for and how to install it.
  Each app checks its own workflow.)

Drafts, prereleases (such as Mailroom's `engine-2.54.6`) and releases
without an archive for this processor are passed over.

## Which release is offered

The Olo installed is the `tag` in `share/olo/release.json` beside the
`olo-session` on the PATH (`olo_protocol::updates::installed_release_in`).
The file is read at every look, because Olo can be upgraded while the app
runs.

| Olo here | What is offered | What the person is also told |
| --- | --- | --- |
| The release the app was built for | The highest N for that tag, when it is higher than the app's own | |
| Another release | The highest N for that release's tag | |
| Built from source, and its folder tells which release is in it | As beside that release | |
| Nothing tells: that folder is gone or is no clone, has no tags, or it is a fork's own release | The highest N for the tag the app was built for. When there is none, the newest for a newer Olo, and Install asks first | |

A build without a release tag compiled in (one built from source) never
looks, and has none of this in its menus.

### An Olo built from source

Olo's `tools/install-session.sh` writes down in which folder it was built
(`share/olo/build-dir`), and so does the session when it upgrades from
there (`folder` in `release.json`). The crate finds it as the session does
(`olo_protocol::updates::sources`). A fork needs nothing of its own for it.

1. The source can be ahead of what is installed: somebody fetches and
   builds the next Olo and upgrades later. So the crate first looks when
   the installed Olo was built. While `olo-session` and `olo-app-server`
   in that folder are the same as the installed ones, byte for byte, that
   is the time of those files. It keeps that time in `updates.json` with
   the numbers of the installed files, and so it still knows when the next
   build lies in the folder.
2. `git log --walk-reflogs` says which commit was checked out then.
3. `git tag --merged` says which releases that commit contains. The newest
   is the one that counts, also where a fork has commits of its own.

Where a step has no answer, the crate doesn't guess: nothing tells, and
Install asks. It asks no server, takes no lock in the clone, and gives
`git` 10 seconds at most. The first look at a new Olo takes some tens of
milliseconds, and each one after it less than ten.

Two things it can't see. A clone that got a release's commits without its
tag (`git fetch --no-tags`) counts as the release before it, until the tag
is there. And somebody who checks out another Olo while a build runs gets
the later one.

## When an app looks

- Once a day: when the last answer is 24 hours old.
- At once when Olo's tag has changed since the last look.
- Every hour while the Olo installed has no release of the app yet.
- An hour after a look that failed. A failed look is never shown, except
  in the answer to Check for Updates….

Times are compared on the wall clock, from what `updates.json` holds, so
that time while the computer sleeps counts.

No app starts a timer for this. The look happens on a wakeup the app
already has: the service's rounds where there is a service, and the main
window when it opens or comes to the front. Carbon's service has no
rounds, so only its window looks. The Shelf, which has neither, keeps one
thread asleep between looks. `updates.json` in the app's state folder
(`~/.local/state/APP/`) keeps the time of the last look, the Olo tag it
saw, the answer, Later, and the versions already told of. Beside it,
`updates.lock` makes sure the window and the service don't both ask, and
`install.lock` allows one install at a time.

When Check for Updates Automatically is off, no request is made unless
the person chooses Check for Updates….

## What a person sees

### The line at the foot of the window

This is the line each app already uses for sync and network states. The
update comes after every state that passes by itself (syncing, offline, a
refused change) and before the states that can stay for good, such as
Read-only, and before other offers, such as which app opens email links
or calendar files. Otherwise someone who leaves one of those standing
would never hear of an update.

| When | The line says | Buttons |
| --- | --- | --- |
| A newer version | “Datebook 2026.12.25-6 is available.” | Later, What’s New, Install |
| The same, where the app can't replace itself | The same | Later, What’s New |
| A version for a newer Olo, where nothing tells which one is here | The same as for a newer version, but Install asks first | Later, What’s New, Install |
| Check for Updates… is asking | “Asking GitHub…” | Stop |
| Downloading | “Getting Datebook 2026.12.25-6… 40%” | Stop |
| Installing | “Installing Datebook 2026.12.25-6…” | none |
| Ready, held before it is placed | “Carbon 2026.12.25-6 is ready. It is installed when the recording is over.” (the app names what holds it) | none |
| Installed, held before it starts | “Tickbox 2026.12.25-6 is installed. It starts when you close the form.” (the app names what holds it) | none |
| Installed, and the kit can't restart it in place (no `OLO_SESSION`) | “Tickbox 2026.12.25-6 is installed. Quit Tickbox and start it again.” | none |
| It failed | “Datebook 2026.12.25-6 couldn’t be installed: REASON. Nothing was changed.” | Later, Try Again |

- The buttons stand in this order from left to right, as in the alerts:
  what goes on is at the right. (Floris, 2026-12-27.) Stop then comes in
  the place of Install. Olo's buttons let the second half of a double
  click go by there (`CLICK_GUARD`), so an app adds nothing for it, as
  long as Install and Stop keep ids of their own. The kit takes a
  button's id from its words; one `.id()` given to both would keep the
  same element there, and the second click would press Stop.
- Install downloads, checks, tries and places the update, then the window
  goes on as the new version where it stands, with what was open and
  typed in it (the kit's in-place restart, as after an Olo upgrade).
  Nobody presses Restart.
- What’s New opens the release's page in the browser.
- Later hides the line until the next day.
- Install asks first where nothing tells which Olo is here
  (`Offer::NewerOlo`, and `Answer::Beyond` in the alert of Check for
  Updates…). An alert says “Does your Olo include release 2026.12.30?”
  and under it “Datebook 2026.12.30-1 is made for it. Datebook can’t tell,
  because your Olo was built from source. Without that release, Datebook
  may not work properly.” Its buttons are Install and Cancel, in that
  order, as in Olo's own alerts where Cancel is the safe answer. Return,
  Escape and closing it from its tab are all Cancel, because a wrong
  answer can leave an app that doesn't work. After Install it goes on as
  always. Cancel leaves the line as it was.
  - The kit finds the button for Escape by the English word “Cancel”, and
    translates it itself. An app that hands over its own translation gets
    the first button for Escape, which is Install here.
  - Closed from its tab, the alert answers with `None`. That isn't the
    first button here either.
  - `Updates::offer` has nothing for a version that was told of before
    (`tell`, as the old line's OK did). So the alert of Check for
    Updates… goes by `Answer::Beyond`, and not by the offer.
- There is no Skip This Version. Turning off Check for Updates
  Automatically stops the lines that a look brings.
- In a window too narrow for the buttons, the "is available" lines don't
  show (Install is also in the alert of Check for Updates…). The lines
  for asking, progress, holds and failures always show, their text cut
  short where it must be.
- An app can replace itself only where it was installed with its
  prefix layout (`PREFIX/bin/APP`, with its desktop entry in the same
  `PREFIX`) and where the person may write. Anywhere else, the line has
  no Install.

REASON is one of these, worded by each app in its catalogs, with the
detail in the log:

| Kind | REASON |
| --- | --- |
| network | “GitHub couldn’t be reached” |
| damaged | “the download was damaged” |
| contents | “the archive doesn’t hold what it should” |
| doesn't start | “the new version didn’t start on this computer” |
| disk full | “the disk is full” |
| can't write | “it couldn’t write to FOLDER” |

### The menu

In the app's first menu (Calendar, Tasks, Mail, Carbon), right after
About:

- **Check for Updates…** asks at once, also when the daily look is off.
  The line says “Asking GitHub…” meanwhile, and an alert answers:
  - “Datebook 2026.12.25-6 is available.” with Later, What’s New and
    Install (the default).
  - “You have the newest Datebook for your Olo (2026.12.25-5).” with OK.
  - “There is no Datebook for Olo 2026.12.30 yet. The one you have was
    made for Olo 2026.12.25.” with OK.
  - Where nothing tells which Olo is here, and there is a Datebook for a
    newer one: the first of these, and Install asks (above).
  - “Datebook couldn’t look for a new version: REASON.” with OK.
- **Check for Updates Automatically**, a check mark, on by default.

An app with a settings window (Tickbox's Account, Mailroom's settings)
may show the same switch there too, with the same words, and under it:
“Asks GitHub which versions there are. Nothing about you or your DATA is
sent.”

These menu items don't exist in a build that never looks.

### The Shelf

The Shelf has no window, so it sends one notification for each version:
“Shelf 2026.12.25-6 is available.” with Install and What’s New. Where
nothing tells which Olo is here it is the same, and Install opens the
alert that asks. Its own menu has Check
for Updates…, Check for Updates Automatically, and “Install Shelf
2026.12.25-6” while there is one to install. Its progress and failures
use the foot line's words, with Stop and Try Again, and its alerts are
the same as above.

### Words

The English words above are the source. An app with catalogs translates
them into all of Olo's languages. Carbon has English only for now.
“Later”, “Install” and “Check for Updates” match Olo's own catalog, and
“Not Now” stays for the other offers, such as which app opens calendar
files or email links.

## Installing

All of this runs off the window's thread. Steps 1 to 4 prepare the
update and step 5 places it, as two calls of the crate, so that an app
may hold between them. Stop works until step 5. A failure leaves the old
program as it was: before step 5 the crate removes what it staged, and if
a rename fails partway through step 5, it puts back what it had already
replaced. An unpacked update that a closed app left behind is removed at
the next look.

1. Fetch the `.sha256` file, then the archive with `olo_release`'s
   download (which resumes after a broken connection), up to the size the
   app allows. Downloads come only from GitHub's hosts
   (`olo_release::is_github_download_url`).
2. Compare its SHA-256.
3. Unpack it into a new folder beside the program, up to the unpacked
   size the app allows: regular files and folders only, no links,
   nothing outside that folder. The second word of `BUILT-FOR` has to be
   the Olo tag that was asked for.
4. Start the new program with `--version`. Within 10 seconds it has to
   print its name and the version that was asked for, or it is stopped
   and refused. This catches a wrong processor or a missing library while
   the old program is still in place.
5. Place it, in Rust: copy each file of `bin/`, `share/` and `lib/` to a
   hidden name beside where it goes in the prefix. In every desktop entry
   in `share/applications` (Tickbox has two), `Exec=APP` becomes
   `Exec=PREFIX/bin/APP`, as `install.sh` does: Olo's session has only
   Olo's own folder on its PATH, and the prefix check needs an absolute
   path. Then rename the desktop entries, the icons and folders such as
   `lib/mailroom` into place, then the other programs in `bin/` (such as
   `carbon-engine`), and the program over the old one last. A test checks
   that this puts the same files, with the same contents, in place as
   `install.sh`.
6. The window restarts in place as the new program, as soon as the app
   allows it. It sends itself SIGURG, as olo-session does after an Olo
   upgrade. `APP --update` runs in a process of its own, so it sends
   SIGURG to every process that still runs the replaced program (found
   through `/proc`): the window and the service alike, also from a
   terminal without the session's display. A process without a handler
   ignores SIGURG. The service also sees its program replaced and starts
   itself again in the same way.

Holds:

- Carbon holds before step 5 while it records, transcribes or downloads
  a model. Its service starts `carbon-engine` from beside the program, so
  a new engine must never meet an old service. If the window closes
  during such a hold, nothing is placed, and the line is there again the
  next time.
- Carbon also holds before step 5 while a form is open, because its
  service restarts as soon as `carbon` is replaced, and a form would then
  talk to a newer service. Carbon does this itself between prepare and
  place.
- Tickbox holds step 6 while a form is open.
- Mailroom checks the new engine's libraries on the prepared folder,
  between steps 4 and 5, in Rust. When something is missing, it says what
  and gives the command that installs it, before anything has changed.
  After step 5 it restarts at once, so that the old Mailroom never starts
  the new engine from `lib/mailroom`.

### What the SHA-256 protects against

It catches a damaged download. It doesn't stop someone who takes over the
GitHub account, because they could replace the checksum as well. That is
as safe as downloading the archive by hand, and as safe as Olo's own
updates. If signing comes later, it comes to all five apps at once,
through the crate.

## Agents

- `APP --check-update` asks GitHub and prints JSON: the version
  installed, the Olo tag, what is offered (or `null`), its page, and a
  release for a newer Olo where there is one.
- `APP --update` does the same, installs what is offered, and restarts
  the running window. Where nothing tells which Olo is here, it installs
  nothing for a newer one: `for_a_newer_olo` names it, and the person
  decides in the window. It also helps when a new Olo leaves the window
  unable to open. While the app holds before step 5 (Carbon recording or
  transcribing), it says so and changes nothing.
- An app answers `--version`, `--check-update` and `--update` before it
  forwards its arguments to a running instance
  (`olo_kit::instance::forward`).
- The line, its buttons and the menu items are in the window's widget
  tree with these names, so an agent can read and press them.

## What is sent

One request to `api.github.com` for the repository's list of releases
(`per_page=100`), with the app's name as User-Agent and no token, no
version and no identifier. Then the downloads, from GitHub. GitHub sees
the computer's internet address, as with any download. Each README says
this in its section about updates.

## The crate

`olo-app-update`, in `~/Projects/olo-app-update` and then
`florisvlasveld/olo-app-update`. Each app's `tools/build` copies it into
the Olo checkout's `apps/` at the commit the app pins, as it does with the
app itself. It uses only crates already in Olo's lock file (`olo-release`,
`olo-protocol`, `ureq`, `tar`, `zstd`, `serde_json`).

The app gives it its name, repository, program name, app ID, the release
tag it was built with, its state folder, the largest archive and
unpacked size it accepts (Datebook 64 MB and 512 MB, Mailroom 128 MB),
and its own environment variable for a stand-in. The crate gives:

- whether a look is due, the look itself, and what is known
  (`updates.json`, with its lock)
- Later, and which versions were told of
- whether this program can replace itself, and the prefix
- prepare (steps 1 to 4) and place (step 5), with progress and Stop. An
  app that holds only the restart calls them one after the other. Both
  return before the restart, so that the app decides when to restart.
- errors as one of the kinds above, with the detail for the log
- the in-place restart, of this process or of every process that runs
  the replaced program
- `--check-update` and `--update`
- a stand-in for GitHub for tests. The stand-in address is taken only
  when it is a loopback address, so no released app follows it elsewhere.

It starts from Datebook's `engine/src/update.rs` (the trial start, the
prefix check, the size limits) and takes the Shelf's use of
`olo_release::fetch_file`, `BUILT-FOR` and SIGURG, and Tickbox's placing
in Rust. Datebook's trial start has no time limit yet: the crate's has
10 seconds.

Its tests, against the stand-in:

- which release is offered, for each row of the table, with `-10` after
  `-9`, a missing processor, a prerelease, and a release for a newer Olo
  where nothing tells which one is here
- which release an Olo from source contains, with real clones: at a
  release and past it, a fork, source that is ahead of what is installed,
  one commit deep, without tags, and with the folder gone
- a damaged archive, a `BUILT-FOR` for another Olo, a program that
  doesn't start, hangs or names another version, a path outside the
  folder, a link in place of a file: the old program stays and the error
  has the right kind
- a full disk during step 5: the old program stays
- Stop during the download, and a connection that breaks and comes back
- the switch off: no request on any look
- Later, also for a newer Olo, and the hourly look while there is no
  release for the Olo
- placing and `install.sh` put the same files in place

Each app keeps one end-to-end test in a test desktop (as the Shelf's
`tools/update-check` does): build as `TAG-1`, offer `TAG-2`, press
Install, and check that the same window now runs `TAG-2` with what it
showed. A second one runs `APP --update` beside the open window.

## What each app changes

All five reorder their `install.sh` so that the program comes last, and
make their release notes start with what changed.

- **Shelf**: Update becomes Install, Update Shelf becomes Install Shelf
  VERSION, Skip goes, and the notification gets What’s New. Its line for
  an Olo built from source goes. Add
  Check for Updates…, `--version`, `--check-update` and `--update`,
  answered before `instance::forward`. Looks follow the rules above
  instead of every 6 hours. Move to the crate.
- **Datebook**: the Updates submenu becomes the two items in the Calendar
  menu, Check Every Day becomes Check for Updates Automatically, Not Now
  becomes Later, and `--check-update` and `--update` are added. Its
  session builds the crate first.
- **Mailroom**: `tools/sign`, `release-keys` and the signature checks go,
  and so do the service's notification and the Restart button. Later is
  one day, not three, and the line about another Olo is the plain
  “is available” line. The library check moves from `install.sh` into
  Mailroom, between prepare and place (Holds, above). Add the menu items
  and the commands. Move to the crate.
- **Tickbox**: signing goes (`tools/sign`, `keys.txt`, the `.sig` files),
  and its own placing of four files moves into the crate, for every file
  of the archive. The Update window, Show…, Skip This Version and the
  line about an Olo without a Tickbox go too. The foot line carries
  Later, What’s New and Install, and the alert answers Check for
  Updates…. Keep `--check-update` and `--update`, now from the crate, and
  the switch in Account.
- **Carbon**: the design's notification becomes the foot line, “Install
  VERSION” in the menu becomes Check for Updates…, Look for New Versions
  becomes Check for Updates Automatically, and Look Now becomes Check for
  Updates…. Its holds stay: recording, transcribing or a model
  downloading, and an open form, hold before step 5.
  Only the window looks. Carbon has no foot line yet, so this adds one,
  and Floris sees a picture of it before it is finished. Build it on the
  crate before the first release, as decided.

For decision 5 of 2026-12-29 each app pins the commit that has it. That
alone is enough where the folder tells. For where nothing does, the line
and the alert for `Offer::NewerOlo` and `Answer::Beyond` change as above,
in every language of the app. An app that hasn't changed them yet still
shows its old line, with OK.

## Order of work

1. Datebook's session builds the crate, with its tests, puts it on
   GitHub once they pass, and moves Datebook to it. It tells the other
   four sessions the commit to pin.
2. Meanwhile the other sessions change their windows, menus, words,
   `install.sh` and release notes to this file. Those parts don't depend
   on the crate.
3. Mailroom, Tickbox and the Shelf move to the crate. Carbon builds on it
   before its first release.
4. No app pushes its updater to GitHub or releases it until it uses the
   crate. The Shelf's own updater is already on GitHub's `main`, and the
   automatic release for the next Olo will carry it. A Shelf from that
   release can still install the one after it, which brings these words:
   it runs the archive's `install.sh`, which stays.
