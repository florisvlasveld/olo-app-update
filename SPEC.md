# New versions of Floris's Olo apps

How Shelf, Datebook, Mailroom, Tickbox and Carbon find a newer release of
themselves, tell the person and install it. All five work the same way,
and one crate, `olo-app-update`, does the work for them.

Floris decided three things on 2026-12-27, after comparing the five
designs:

1. No app checks a signature. An update is checked against the SHA-256
   that its release publishes, and the new program has to start before it
   replaces the old one. Olo's own Software Update works the same way.
   Tickbox's and Mailroom's signing is set aside.
2. A line at the foot of the main window tells of a new version. No app
   sends a notification for it. The Shelf has no window, so it sends one,
   once for each version.
3. One crate in a repository of its own does the looking, downloading,
   checking and installing. Each app's `tools/build` pins it.

The rest of this file was settled the same day to fit those decisions and
what the five apps had already built. Where an app's design says
otherwise, this file wins. An app may add a hold of its own (Carbon waits
while it records, Tickbox while a form is open), but not a different
flow.

## What every release publishes

All five apps already publish this, and every installed app relies on it,
so it stays as it is:

- The tag `vOLO-N`, such as `v2026.12.25-6`: the sixth release of the app
  for Olo `v2026.12.25`. N counts from 1 and is compared as a number, so
  `-10` comes after `-9`.
- For each processor, `APP-OLO-N-ARCH.tar.zst` and beside it
  `APP-OLO-N-ARCH.tar.zst.sha256`, where ARCH is `x86_64` or `aarch64`.
- Inside the archive, a folder with the program, `BUILT-FOR` (one line,
  `Olo TAG COMMIT`) and `install.sh PREFIX`, which copies everything into
  place first and then renames the program over the old one.
- `APP --version` prints the program's name and its version, such as
  `datebook 2026.12.25-6`, and exits. (The Shelf doesn't answer
  `--version` yet. It needs to.)
- The release's notes start with what changed. How to install comes
  after that.

Drafts, prereleases and releases without an archive for this processor
are passed over.

## Which release is offered

The Olo installed is the `tag` in `share/olo/release.json` beside the
`olo-session` on the PATH (`olo_protocol::updates::installed_release_in`).
The file is read at every look, because Olo can be upgraded while the app
runs.

| Olo here | What is offered |
| --- | --- |
| The release the app was built for | The highest N for that tag, when it is higher than the app's own |
| Another release | The highest N for that release's tag |
| Built from source or a fork, with no tag | The highest N for the tag the app was built for. A release for a newer Olo is only named in the answer to Check for Updates…, with a link to its page |

A build without a release tag compiled in (one built from source) never
looks, and has none of this in its menus.

## When an app looks

- Once a day: when the last answer is 24 hours old.
- At once when Olo's tag has changed since the last look.
- Every hour while the Olo installed has no release of the app yet.
- An hour after a look that failed. A failed look is never shown, except
  in the answer to Check for Updates….

No app starts a timer for this. The look happens on a wakeup the app
already has: the service's rounds where there is a service, and the main
window when it opens or comes to the front. The Shelf, which has neither,
is the exception and keeps one thread asleep between looks.
`updates.json` in the app's state folder (`~/.local/state/APP/`) keeps the
time of the last look, the Olo tag it saw, the answer and Later. A lock on
that file makes sure the window and the service don't both ask.

When Check for Updates Automatically is off, no request is made unless
the person chooses Check for Updates….

## What a person sees

### The line at the foot of the window

This is the line each app already uses for sync and network states, and
an update is the last thing it shows: every other state goes before it.
It shows only when the window is wide enough for its buttons.

| When | The line says | Buttons |
| --- | --- | --- |
| A newer version | “Datebook 2026.12.25-6 is available.” | Install, What’s New, Later |
| The same, where the app can't replace itself | The same | What’s New, Later |
| Downloading | “Getting Datebook 2026.12.25-6… 40%” | Stop |
| Installing | “Installing Datebook 2026.12.25-6…” | none |
| Ready, held before it is installed | “Carbon 2026.12.25-6 is ready. It is installed when the recording is over.” (the app names what holds it) | none |
| Installed, held before it starts | “Tickbox 2026.12.25-6 is installed. It starts when you close the form.” (the app names what holds it) | none |
| It failed | “Datebook 2026.12.25-6 couldn’t be installed: REASON. Nothing was changed.” | Try Again, Later |

- Install downloads, checks, tries and installs the update, then the
  window goes on as the new version where it stands, with what was open
  and typed in it (the kit's in-place restart, as after an Olo upgrade).
  Nobody presses Restart.
- What’s New opens the release's page in the browser.
- Later hides the line until the next day.
- There is no Skip This Version. Turning off Check for Updates
  Automatically stops the line.
- An app can replace itself only where its `install.sh` put it
  (`PREFIX/bin/APP`, with its desktop entry in the same `PREFIX`) and
  where the person may write. Anywhere else, the line has no Install.

### The menu

In the app's first menu (Calendar, Tasks, Mailroom, Carbon), right after
About:

- **Check for Updates…** asks at once, also when the daily look is off,
  and always answers in an alert:
  - “Datebook 2026.12.25-6 is available.” with Later, What’s New and
    Install (the default).
  - “You have the newest Datebook for your Olo (2026.12.25-5).” with OK.
  - “There is no Datebook for Olo 2026.12.30 yet. The one you have was
    made for Olo 2026.12.25.” with OK. With an Olo built from source,
    when there is a Datebook for a newer Olo: “Datebook 2026.12.30-1 is
    for Olo 2026.12.30. Your Olo was built from source.” with OK and
    What’s New.
  - “Datebook couldn’t look for a new version: REASON” with OK.
- **Check for Updates Automatically**, a check mark, on by default.

An app with a settings window (Tickbox's Account, Mailroom's settings)
may show the same switch there too, with the same words, and under it:
“Asks GitHub which versions there are. Nothing about you or your DATA is
sent.”

These menu items don't exist in a build that never looks.

### The Shelf

The Shelf has no window, so it sends one notification for each version:
“Shelf 2026.12.25-6 is available.” with Install and What’s New. Its own
menu has Check for Updates…, Check for Updates Automatically, and
“Install Shelf 2026.12.25-6” while there is one to install. The
alerts and failure words are the same as above.

### Words

The English words above are the source. An app with catalogs translates
them into all of Olo's languages. Carbon has English only for now. “Later”, “Install” and “Check for
Updates” match Olo's own catalog, and “Not Now” stays for the other
offers, such as which app opens calendar files or email links.

## Installing

All of this runs off the window's thread, can be stopped until step 5,
and changes nothing before step 5. Steps 1 to 4 prepare the update and
step 5 places it. An app may hold between them, or between steps 5 and 6:

1. Fetch the `.sha256` file, then the archive with `olo_release`'s
   download (which resumes after a broken connection), up to the size the
   app allows. Downloads come only from GitHub's hosts
   (`olo_release::is_github_download_url`).
2. Compare its SHA-256.
3. Unpack it into a new folder beside the program: regular files and
   folders only, no links, nothing outside that folder. The tag in
   `BUILT-FOR` has to be the Olo tag that was asked for.
4. Start the new program with `--version`. Within 10 seconds it has to
   print its name and the version that was asked for. This catches a
   wrong processor or a missing library while the old program is still in
   place.
5. Run the archive's own `install.sh` for the prefix the app runs from.
   Carbon holds before this step while it records, transcribes or
   downloads a model: its service starts `carbon-engine` from beside the
   program, so a new engine must never meet an old service. If the window
   closes during such a hold, nothing is installed, and the line is there
   again the next time.
6. The window restarts in place as the new program (the app sends itself
   SIGURG, as olo-session does after an Olo upgrade), as soon as the app
   allows it: Tickbox and Carbon wait while a form is open. The service
   sees its program replaced and starts itself again in the same way.

When an app needs something on the computer that the new version lacks
(Mailroom's engine libraries), it says so after step 5 with the command
that installs it, as Mailroom does now.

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
- `APP --update` does the same and installs what is offered. It also
  helps when a new Olo leaves the window unable to open. While the app
  holds before step 5 (Carbon recording or transcribing), it says so and
  changes nothing.
- The line, its buttons and the menu items are in the window's widget
  tree with these names, so an agent can read and press them.

## What is sent

One request to `api.github.com` for the repository's list of releases,
with the app's name as User-Agent and no token, no version and no
identifier. Then the downloads, from GitHub. GitHub sees the computer's
internet address, as with any download. Each README says this in its
section about updates.

## The crate

`olo-app-update`, in `~/Projects/olo-app-update` and later
`florisvlasveld/olo-app-update`. Each app's `tools/build` copies it into
the Olo checkout's `apps/` at the commit the app pins, as it does with the
app itself. It uses only crates already in Olo's lock file (`olo-release`,
`olo-protocol`, `ureq`, `tar`, `zstd`, `serde_json`).

The app gives it its name, repository, program name, the release tag it
was built with, its state folder, the largest archive it accepts, and
its own environment variable for a stand-in. The crate gives:

- whether a look is due, the look itself, and what is known
  (`updates.json`, with its lock)
- Later
- whether this program can replace itself, and the prefix
- the install as two calls, with progress and Stop: prepare (steps 1 to
  4) and place (step 5). An app that holds only the restart calls them
  one after the other. Both return before the restart, so the app
  decides when to restart
- the in-place restart
- `--check-update` and `--update`
- a stand-in for GitHub for tests. The stand-in address is taken only
  when it is a loopback address, so no released app follows it elsewhere.

It starts from Datebook's `engine/src/update.rs` (trial start,
`install.sh`, the prefix check, size limit) and takes the Shelf's use of
`olo_release::fetch_file`, `BUILT-FOR` and SIGURG.

Its tests, against the stand-in:

- which release is offered, for each row of the table, with `-10` after
  `-9`, a missing processor, a prerelease, and an Olo from source
- a damaged archive, a `BUILT-FOR` for another Olo, a program that
  doesn't start or names another version, a path outside the folder, a
  link in place of a file: the old program stays and the error says why
- Stop during the download, and a connection that breaks and comes back
- the switch off: no request on any look
- Later, and the hourly look while there is no release for the Olo

Each app keeps one end-to-end test in a test desktop (as the Shelf's
`tools/update-check` does): build as `TAG-1`, offer `TAG-2`, press
Install, and check that the same window now runs `TAG-2` with what it
showed.

## What each app changes

- **Shelf**: Update becomes Install, Update Shelf becomes Install Shelf
  VERSION, Skip goes, and the notification gets What’s New. Add Check for
  Updates… and `--version`. Looks follow the rules above instead of every
  6 hours. Move to the crate.
- **Datebook**: the Updates submenu becomes the two items in the Calendar
  menu, Check Every Day becomes Check for Updates Automatically, Not Now
  becomes Later, and `--check-update` and `--update` are added. Its session
  builds the crate first.
- **Mailroom**: `tools/sign`, `release-keys` and the signature checks go,
  and so do the service's notification and the Restart button. Later is
  one day, not three, and the line about another Olo is the plain
  “is available” line. Add the menu items and the commands. Move to the
  crate.
- **Tickbox**: signing goes (`tools/sign`, `keys.txt`, the `.sig` files),
  and so does its own unpacking of four files. The archive's `install.sh`
  does that. The Update window, Show…, Skip This Version and the line about
  an Olo without a Tickbox go too. The foot line carries Install, What’s
  New and Later, and the alert answers Check for Updates…. Keep
  `--check-update` and `--update`, now from the crate, and the switch in
  Account.
- **Carbon**: the design's notification becomes the foot line, “Install
  VERSION” in the menu becomes Check for Updates…, Look for New Versions
  becomes Check for Updates Automatically, and Look Now becomes Check for
  Updates…. Its holds stay: recording, transcribing or a model
  downloading hold before step 5, and an open form holds the restart.
  Its service has no rounds, so only the window looks. Carbon has no foot
  line yet, so this adds one, and Floris sees a picture of it before it
  is finished. Build it on the crate before the first release, as
  decided.

## Order of work

1. Datebook's session builds the crate, with its tests, then moves Datebook
   to it. Before the repository goes on GitHub, it asks Floris.
2. Meanwhile the other sessions change their windows, menus and words to
   this file. Those parts don't depend on the crate.
3. Mailroom, Tickbox and the Shelf move to the crate. Carbon builds on it
   before its first release.
4. No app pushes its updater to GitHub or releases it until it uses the
   crate. The Shelf's own updater is already on GitHub's `main`, and the
   automatic release for the next Olo will carry it. A Shelf from that
   release can still install the one after it, which brings these words,
   because its archives and `install.sh` follow the contract above.
