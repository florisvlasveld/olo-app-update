//! A stand-in for GitHub, for tests: a folder, served on 127.0.0.1 with
//! GitHub's own paths. An app takes its address from the variable that its
//! [`crate::App::standin`] names.
//!
//! Each folder in it with a release's tag is a release, and the files in
//! that are its files. Other files say how it behaves, so that a test in any
//! language can tell it:
//!
//! | File | |
//! | --- | --- |
//! | `TAG/draft`, `TAG/prerelease` | The release is one |
//! | `fails` | Every answer is an error, with the number in it (503) |
//! | `breaks` | The next download breaks off halfway, and the file goes |
//! | `holds` | Downloads stand still halfway for as long as it is there |
//! | `silent` | And so does the list, before its first word |
//! | `asked` | Written by the stand-in: one line of JSON for each request |

use std::{
    fs::{File, OpenOptions},
    io::{self, BufRead as _, BufReader, Seek as _, SeekFrom, Write as _},
    net::{TcpListener, TcpStream},
    path::{Path, PathBuf},
    time::Duration,
};

use serde_json::{Value, json};

/// Served until the program ends.
pub struct Github {
    port: u16,
    folder: PathBuf,
}

impl Github {
    /// `port` 0 takes one that is free.
    pub fn serve(folder: &Path, port: u16) -> io::Result<Github> {
        std::fs::create_dir_all(folder)?;
        let listener = TcpListener::bind(("127.0.0.1", port))?;
        let served = Github { port: listener.local_addr()?.port(), folder: folder.to_owned() };
        let folder = folder.to_owned();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let folder = folder.clone();
                std::thread::spawn(move || answer(stream, &folder));
            }
        });
        Ok(served)
    }

    /// What the app's variable has to say.
    pub fn url(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    /// Every request so far: `path`, `agent`, `range` and `token`.
    pub fn asked(&self) -> Vec<Value> {
        let said = std::fs::read_to_string(self.folder.join("asked")).unwrap_or_default();
        said.lines().filter_map(|l| serde_json::from_str(l).ok()).collect()
    }
}

fn answer(stream: TcpStream, folder: &Path) -> io::Result<()> {
    let mut lines = BufReader::new(stream.try_clone()?).lines();
    let first = lines.next().unwrap_or(Ok(String::new()))?;
    let path = first.split(' ').nth(1).unwrap_or_default().to_owned();
    let (mut agent, mut token, mut from) = (String::new(), false, None);
    for line in lines {
        let line = line?;
        let Some((name, value)) = line.split_once(':') else { break };
        match name.to_ascii_lowercase().as_str() {
            "user-agent" => value.trim().clone_into(&mut agent),
            "authorization" | "cookie" => token = true,
            "range" => from = value.trim().strip_prefix("bytes=").and_then(|r| r.trim_end_matches('-').parse::<u64>().ok()),
            _ => {}
        }
    }
    let mut log = OpenOptions::new().create(true).append(true).open(folder.join("asked"))?;
    log.write_all(format!("{}\n", json!({ "path": path, "agent": agent, "range": from, "token": token })).as_bytes())?;
    if let Ok(n) = std::fs::read_to_string(folder.join("fails")) {
        return send(stream, &format!("{} No", n.trim()), "", b"{}");
    }
    let parts: Vec<&str> = path.split('?').next().unwrap_or_default().trim_matches('/').split('/').collect();
    match parts[..] {
        ["repos", _, _, "releases"] => {
            while folder.join("silent").exists() {
                std::thread::sleep(Duration::from_millis(20));
            }
            send(stream, "200 OK", "", releases(folder).to_string().as_bytes())
        }
        [_, _, "releases", "download", tag, name] if ![tag, name].contains(&"..") => match File::open(folder.join(tag).join(name)) {
            Ok(file) => download(stream, file, from.unwrap_or(0), folder),
            Err(_) => send(stream, "404 Not Found", "", b"Not Found"),
        },
        _ => send(stream, "404 Not Found", "", b"Not Found"),
    }
}

fn send(mut to: TcpStream, status: &str, more: &str, body: &[u8]) -> io::Result<()> {
    write!(to, "HTTP/1.1 {status}\r\nContent-Length: {}\r\n{more}Connection: close\r\n\r\n", body.len())?;
    to.write_all(body)
}

fn download(mut to: TcpStream, mut file: File, from: u64, folder: &Path) -> io::Result<()> {
    let whole = file.metadata()?.len();
    let left = whole.saturating_sub(from);
    let status = if from > 0 { format!("206 Partial Content\r\nContent-Range: bytes {from}-{}/{whole}", whole.saturating_sub(1)) } else { "200 OK".into() };
    write!(to, "HTTP/1.1 {status}\r\nContent-Length: {left}\r\nETag: \"{whole}\"\r\nConnection: close\r\n\r\n")?;
    file.seek(SeekFrom::Start(from))?;
    // (A checksum is a line, and comes whole.)
    if whole > 1000 {
        io::copy(&mut io::Read::take(&mut file, left / 2), &mut to)?;
        if std::fs::remove_file(folder.join("breaks")).is_ok() {
            return Ok(());
        }
        while folder.join("holds").exists() {
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    io::copy(&mut file, &mut to).map(|_| ())
}

/// As GitHub lists them, the newest first, with what the crate reads.
fn releases(folder: &Path) -> Value {
    let names = |at: &Path| -> Vec<String> { std::fs::read_dir(at).into_iter().flatten().flatten().filter_map(|e| e.file_name().into_string().ok()).collect() };
    let mut tags: Vec<String> = names(folder).into_iter().filter(|n| folder.join(n).is_dir()).collect();
    tags.sort_by_key(|t| std::cmp::Reverse(crate::Release::parse(t)));
    tags.iter()
        .map(|tag| {
            let files = names(&folder.join(tag));
            let is = |what: &str| files.iter().any(|f| f == what);
            json!({ "tag_name": tag, "draft": is("draft"), "prerelease": is("prerelease"), "assets": files.iter().map(|f| json!({ "name": f })).collect::<Value>() })
        })
        .collect()
}
