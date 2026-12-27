//! The stand-in for GitHub as a program, for the tests of an app:
//!
//!     github FOLDER [PORT]
//!
//! It prints its address and serves FOLDER (see `src/standin.rs`) until it is
//! ended.

use olo_app_update::standin::Github;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(folder) = args.first() else {
        eprintln!("usage: github FOLDER [PORT]");
        std::process::exit(2);
    };
    let port = args.get(1).and_then(|p| p.parse().ok()).unwrap_or(0);
    let server = Github::serve(folder.as_ref(), port).unwrap_or_else(|e| panic!("serving {folder}: {e}"));
    println!("{}", server.url());
    loop {
        std::thread::park();
    }
}
