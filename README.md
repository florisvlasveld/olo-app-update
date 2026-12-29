# olo-app-update

How five apps for the [Olo](https://github.com/benmyles/olo) desktop find a
newer release of themselves on GitHub, offer it and install it: Shelf,
Datebook, Mailroom, Tickbox and Carbon. Neither Olo's authors nor GitHub make
it. [SPEC.md](SPEC.md) says what a person sees and what each app does. This
crate does the looking, downloading, checking and placing.

## Using it

It is built inside a checkout of an Olo release, from crates that are in
Olo's own lock file. An app's `tools/build` copies it to
`apps/olo-app-update/` at the commit that the app pins, beside the app
itself, and the app depends on it by path:

```toml
olo-app-update = { path = "../olo-app-update" }
```

```rust
let app = App {
    name: "Datebook",
    repo: "florisvlasveld/olo-datebook",
    program: "datebook",
    id: "io.github.florisvlasveld.Datebook",
    release: option_env!("DATEBOOK_RELEASE").map(str::to_owned),
    state,                 // ~/.local/state/datebook
    largest: 64 << 20,     // bytes of the archive
    unpacked: 512 << 20,   // bytes of what is in it
    standin: "DATEBOOK_UPDATES_FROM",
    clock: olo_app_update::now,
};
// Before the arguments go to a window that is open.
if let Some(code) = olo_app_update::command(app.clone(), &args, || None) {
    return code;
}
let updates = Updates::of(app); // None for a build that never looks
```

| Call | When |
| --- | --- |
| `wake(automatic)` | The window opens or comes to the front, and at each round of a service. It asks GitHub when it is time, and says what the line at the foot tells |
| `offer()` | The same without ever asking |
| `ask(&stop)` | Check for Updates… |
| `later()` | Later, for both kinds of offer |
| `tell(release)`, `told(release)` | For what is said once for each version, such as a notification |
| `prefix()` | None: this program can't be replaced, so there is no Install |
| `prepare(release, &stop, progress)` | Install: fetched, checked, unpacked beside the program and tried |
| `Prepared::place()` | Now it takes the place of the old one, or everything stays |
| `restart()`, `restarts()` | The window goes on as the new program, where the kit can do that |
| `wait()` | How long until the next look, for an app that has to wake itself |

Stop answers at once, also on a connection that stands still. What was begun
ends by itself.

Everything but `restart` reads files or waits for the network, so it belongs
on a thread of its own. `Fault::words` gives the English of a fault, which is
one of `WORDS`: put those in the app's catalogs. The detail goes to the log.

## Which Olo is here

A release of Olo's says which it is. For an Olo that was built from source the
crate asks `git`, in the folder it was built in, for the newest release that
was in it then. `git` only reads there. Where that has no answer, the offer is
`Offer::NewerOlo`, and the app asks the person before it installs.
[SPEC.md](SPEC.md) has it all under “An Olo built from source”.

## Testing

```sh
tools/test TREE
```

TREE is a checkout of an Olo release, as an app's `tools/build` makes one.

For the tests of an app there is a stand-in for GitHub: a folder with a
folder for each release, served on this computer. `src/standin.rs` says how a
test in any language tells it what to do.

```sh
cargo run -p olo-app-update --example github -- FOLDER
DATEBOOK_UPDATES_FROM=http://127.0.0.1:PORT datebook
```

The Olo that is installed is found by its `olo-session`, first beside the
program that asks and then on the PATH. A program in a build folder finds the
one that was built there, which says no release: put a copy of it elsewhere for
a test that says which Olo there is. The crate's own tests need `git`.

An app follows that variable only to this computer. With any other address in
it, the app never looks for updates at all.

## Licence

MIT, see [LICENSE](LICENSE).
