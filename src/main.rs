//! pathdeck: tick named PATH folders on/off from a window (--gui) or the system tray.
//! Linux: writes ~/.config/pathdeck, pathdeck.sh applies it at each shell prompt.
//! Windows: writes %APPDATA%\pathdeck and rewrites the user PATH in the registry.
#![cfg_attr(windows, windows_subsystem = "windows")]
use std::{collections::HashSet, fs, path::PathBuf};

mod gui;
#[cfg(unix)]
mod linux;
#[cfg(windows)]
mod windows;

/// App icon as raw RGBA (rendered from assets/pathdeck.svg), so no image decoder is needed.
#[cfg(windows)]
const ICON_32: &[u8] = include_bytes!("../assets/icon-32.rgba");
const ICON_64: &[u8] = include_bytes!("../assets/icon-64.rgba");

fn main() {
    match std::env::args().nth(1).as_deref() {
        Some("--version" | "-V") => return println!("pathdeck {}", env!("CARGO_PKG_VERSION")),
        Some("--help" | "-h") => return println!("pathdeck [--gui | --version]\n  no args: tray icon\n  --gui:   main window"),
        _ => {}
    }
    fs::create_dir_all(dir()).expect("cannot create config dir");
    drop_imported();
    if std::env::args().nth(1).is_some_and(|a| a == "--gui") {
        let Some(_lock) = single_instance("window") else { return }; // already open
        return gui::run();
    }
    let Some(_lock) = single_instance("tray") else {
        // tray already running: starting pathdeck again just opens the window
        return open_window();
    };
    #[cfg(unix)]
    linux::run();
    #[cfg(windows)]
    windows::run();
}

/// Holds an exclusive lock on `<config>/<which>.lock` for as long as the returned file lives.
/// None if another pathdeck process holds it. The OS drops the lock when the process ends,
/// even after a crash. If the lock file can't be opened at all, run anyway.
fn single_instance(which: &str) -> Option<Option<fs::File>> {
    match fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir().join(format!("{which}.lock")))
    {
        Err(_) => Some(None),
        Ok(f) => f.try_lock().ok().map(|_| Some(f)),
    }
}

fn open_window() {
    if let Ok(mut child) = std::env::current_exe().and_then(|exe| std::process::Command::new(exe).arg("--gui").spawn()) {
        // reap it when it closes, so the long-running tray doesn't collect zombie processes
        std::thread::spawn(move || child.wait());
    }
}

fn dir() -> PathBuf {
    if let Some(d) = std::env::var_os("PATHDECK_DIR") {
        return d.into();
    }
    #[cfg(windows)]
    return PathBuf::from(std::env::var_os("APPDATA").expect("APPDATA not set")).join("pathdeck");
    #[cfg(unix)]
    return PathBuf::from(std::env::var_os("HOME").expect("HOME not set")).join(".config/pathdeck");
}

fn read(name: &str) -> Vec<String> {
    fs::read_to_string(dir().join(name))
        .unwrap_or_default()
        .lines()
        .map(str::trim_end) // tolerate CRLF if edited by hand on Windows
        .filter(|l| !l.is_empty())
        .map(String::from)
        .collect()
}

fn write(name: &str, lines: &[String]) {
    let (path, tmp) = (dir().join(name), dir().join(format!("{name}.tmp")));
    let body: String = lines.iter().map(|l| format!("{l}\n")).collect();
    if fs::write(&tmp, body).and_then(|_| fs::rename(&tmp, &path)).is_err() {
        eprintln!("pathdeck: cannot write {}", path.display());
    }
}

/// (name, dir) pairs from the paths file: "name some dir"
fn entries() -> Vec<(String, String)> {
    read("paths")
        .into_iter()
        .filter_map(|l| l.split_once(' ').map(|(n, d)| (n.into(), d.into())))
        .collect()
}

/// Program names a folder provides (lowercase): .exe/.bat/.cmd on Windows, executables on Linux.
fn programs(d: &str) -> HashSet<String> {
    let Ok(rd) = fs::read_dir(d) else { return HashSet::new() };
    rd.flatten()
        .filter(|e| e.file_type().is_ok_and(|t| !t.is_dir()))
        .filter(|e| {
            #[cfg(windows)]
            return e
                .path()
                .extension()
                .is_some_and(|x| ["exe", "bat", "cmd"].contains(&x.to_string_lossy().to_lowercase().as_str()));
            #[cfg(unix)]
            return e
                .metadata()
                .is_ok_and(|m| std::os::unix::fs::PermissionsExt::mode(&m.permissions()) & 0o111 != 0);
        })
        .map(|e| e.file_name().to_string_lossy().to_lowercase())
        .collect()
}

/// One of your folders.
#[derive(Clone, Debug)]
struct Card {
    name: String,
    dir: String,
    on: bool,
}

fn cards() -> Vec<Card> {
    let active = read("active");
    entries()
        .into_iter()
        .map(|(name, dir)| Card {
            on: active.contains(&name),
            name,
            dir,
        })
        .collect()
}

fn toggle(name: &str) {
    let mut active = read("active");
    if active.iter().any(|a| a == name) {
        active.retain(|a| a != name);
    } else {
        active.push(name.into());
    }
    write("active", &active);
}

/// Move card `from` so it lands before card `to` (`to` == len means last).
fn move_entry(from: usize, to: usize) {
    let mut paths = read("paths");
    if from >= paths.len() || to > paths.len() || to == from || to == from + 1 {
        return;
    }
    let line = paths.remove(from);
    paths.insert(if to > from { to - 1 } else { to }, line);
    write("paths", &paths);
}

/// Same folder? Case and trailing slashes ignored (Windows rules; harmless on Linux).
fn same_dir(a: &str, b: &str) -> bool {
    let norm = |s: &str| s.trim_end_matches(['\\', '/']).to_lowercase();
    norm(a) == norm(b)
}

/// The folder as the OS sees it (Windows entries may hold %VARS%).
fn real_dir(d: &str) -> String {
    #[cfg(windows)]
    return windows::expand(d);
    #[cfg(unix)]
    return d.to_string();
}

/// How PATH refers to a card's variable: %NAME% on Windows. (Linux PATH holds the folder itself.)
fn var_ref(name: &str) -> String {
    format!("%{name}%")
}

/// Turn any text into an environment variable name: "ffmpeg-svtav1hdr" -> FFMPEG_SVTAV1HDR.
fn var_name(s: &str) -> String {
    let mut v: String = s
        .trim()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_uppercase() } else { '_' })
        .collect();
    if v.is_empty() || v.starts_with(|c: char| c.is_ascii_digit()) {
        v.insert(0, '_');
    }
    v
}

/// Environment variables defined outside pathdeck: (name, value, where). Read-only.
/// Windows: System and User variables from the registry. Linux: this process's environment.
fn predefined_vars() -> Vec<(String, String, &'static str)> {
    let mine: Vec<String> = entries().into_iter().map(|(n, _)| n).collect();
    #[cfg(windows)]
    let all = windows::env_vars();
    #[cfg(unix)]
    let all: Vec<(String, String, &'static str)> = std::env::vars().map(|(n, v)| (n, v, "Session")).collect();
    let mut all: Vec<_> = all.into_iter().filter(|(n, _, _)| !mine.contains(n)).collect();
    all.sort_by_key(|(n, _, _)| n.to_uppercase());
    all
}

/// Is this variable name already used (by the system, the user, or another card)?
/// Windows names are case-insensitive.
fn var_taken(name: &str, except_card: Option<&str>) -> bool {
    let same = |a: &str| if cfg!(windows) { a.eq_ignore_ascii_case(name) } else { a == name };
    same("PATH")
        || predefined_vars().iter().any(|(n, _, _)| same(n))
        || entries().iter().any(|(n, _)| same(n) && Some(n.as_str()) != except_card)
}

/// A free variable name for a new card: FFMPEG, then FFMPEG_2, ...
fn new_var_name(base: &str) -> String {
    let base = var_name(base);
    let mut n = base.clone();
    for i in 2.. {
        if !var_taken(&n, None) {
            break;
        }
        n = format!("{base}_{i}");
    }
    n
}

/// PATH entries that are not your cards, per source, as stored. pathdeck never changes these.
/// Windows: System PATH, then User PATH. Linux: this process's PATH.
fn existing() -> Vec<(&'static str, Vec<String>)> {
    let mine: Vec<String> = entries().into_iter().flat_map(|(n, d)| [var_ref(&n), d]).collect();
    #[cfg(windows)]
    let raw = windows::current_path();
    #[cfg(unix)]
    let raw = vec![(
        "PATH",
        std::env::var("PATH")
            .unwrap_or_default()
            .split(':')
            .map(String::from)
            .collect::<Vec<_>>(),
    )];
    raw.into_iter()
        .map(|(src, v)| {
            (
                src,
                v.into_iter()
                    .filter(|p| !p.is_empty() && !mine.iter().any(|m| same_dir(m, p)))
                    .collect(),
            )
        })
        .collect()
}

/// Is `d` already on PATH (not as one of your cards)? Those are read-only, so it can't be added.
fn already_on_path(d: &str) -> bool {
    existing()
        .iter()
        .any(|(_, v)| v.iter().any(|e| same_dir(e, d) || same_dir(&real_dir(e), d)))
}

/// One folder in the order programs are looked up: one of your cards, or a read-only entry.
struct Row {
    dir: String,
    source: &'static str,
    card: Option<usize>,
}

/// Full search order. Windows: System PATH, your switched-on cards, rest of User PATH.
/// Linux: your switched-on cards, then the rest of PATH.
fn search_order(cards: &[Card]) -> Vec<Row> {
    let mine = cards.iter().enumerate().filter(|(_, c)| c.on).map(|(i, c)| Row {
        dir: c.dir.clone(),
        source: "pathdeck",
        card: Some(i),
    });
    let mut rows: Vec<Row> = Vec::new();
    for (k, (source, dirs)) in existing().into_iter().enumerate() {
        // your cards go first in the User PATH (Windows: after the whole System PATH)
        if k == usize::from(cfg!(windows)) {
            rows.extend(mine.clone());
        }
        rows.extend(dirs.into_iter().map(|dir| Row { dir, source, card: None }));
    }
    rows
}

/// For each folder in search order: its programs that an earlier folder already provides,
/// with the index of that earlier folder (which is the one that actually runs).
fn shadowed(progs: &[HashSet<String>]) -> Vec<Vec<(String, usize)>> {
    progs
        .iter()
        .enumerate()
        .map(|(i, mine)| {
            let mut hit: Vec<(String, usize)> = mine
                .iter()
                .filter_map(|p| progs[..i].iter().position(|earlier| earlier.contains(p)).map(|j| (p.clone(), j)))
                .collect();
            hit.sort();
            hit
        })
        .collect()
}

/// Older versions imported every existing PATH folder as a card and marked those "found" in
/// a "meta" file. They belong to the system, not to pathdeck: drop them from the cards (once)
/// so they show as read-only again. The folders stay on PATH where they already are.
fn drop_imported() {
    let meta = dir().join("meta");
    if !meta.exists() {
        return;
    }
    for l in read("meta") {
        if let Some(name) = l.strip_suffix(" found").and_then(|l| l.split(' ').next()) {
            remove(name);
        }
    }
    let _ = fs::remove_file(meta);
}

fn remove(name: &str) {
    let paths: Vec<String> = read("paths").into_iter().filter(|l| l.split(' ').next() != Some(name)).collect();
    write("paths", &paths);
    write("active", &read("active").into_iter().filter(|a| a != name).collect::<Vec<_>>());
}

/// Add "name path" to `file` ("paths" or "apps"), appending _2, _3… if the name is taken.
/// Returns the name used.
fn add_entry(file: &str, name: &str, path: &str) -> String {
    let taken: Vec<String> = read(file).iter().filter_map(|l| l.split(' ').next().map(String::from)).collect();
    let base = name.replace(' ', "_");
    let mut n = base.clone();
    for i in 2.. {
        if !taken.contains(&n) {
            break;
        }
        n = format!("{base}_{i}");
    }
    let mut lines = read(file);
    lines.push(format!("{n} {path}"));
    write(file, &lines);
    n
}

/// Name for a folder: its nearest part that is not generic ("bin", "local", ...),
/// else all parts joined: ~/builds/ffmpeg-hdr/bin -> ffmpeg-hdr, /usr/local/sbin -> usr-local-sbin.
fn guess_name(path: &str) -> String {
    const GENERIC: &[&str] = &["bin", "sbin", "cmd", "scripts", "tools", "usr", "local"];
    let parts: Vec<&str> = path.split(['/', '\\']).filter(|s| !s.is_empty() && !s.ends_with(':')).collect();
    let name = match parts.iter().rev().find(|s| !GENERIC.contains(&s.to_lowercase().as_str())) {
        Some(s) => s.to_string(),
        None if parts.is_empty() => "path".into(),
        None => parts.join("-"),
    };
    name.replace(' ', "-")
}

/// New PATH: drop every registered dir, then put active dirs first, in order.
#[cfg_attr(unix, allow(dead_code))]
fn rewrite_path(cur: &str, sep: char, registered: &[String], active: &[String]) -> String {
    let rest = cur
        .split(sep)
        .filter(|p| !p.is_empty() && !registered.iter().any(|r| same_dir(r, p)));
    let all: Vec<&str> = active.iter().map(String::as_str).chain(rest).collect();
    all.join(&sep.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rewrite() {
        let reg = vec![r"C:\ff-hdr\bin".to_string(), r"C:\ff\bin".to_string()];
        let cur = r"C:\ff\bin;C:\Tools;c:\FF-HDR\bin\;;%USERPROFILE%\bin";
        // nothing active: both stripped, everything else kept in order
        assert_eq!(rewrite_path(cur, ';', &reg, &[]), r"C:\Tools;%USERPROFILE%\bin");
        // flip to hdr: goes first
        assert_eq!(rewrite_path(cur, ';', &reg, &reg[..1]), r"C:\ff-hdr\bin;C:\Tools;%USERPROFILE%\bin");
        // idempotent
        let once = rewrite_path(cur, ';', &reg, &reg[1..]);
        assert_eq!(rewrite_path(&once, ';', &reg, &reg[1..]), once);
        assert_eq!(guess_name(r"C:\ffmpeg-svtav1hdr\bin\"), "ffmpeg-svtav1hdr");
        assert_eq!(guess_name("/usr/local/sbin"), "usr-local-sbin");
        assert_eq!(guess_name("/usr/bin"), "usr-bin");
        assert_eq!(guess_name(r"C:\Program Files\Git\cmd"), "Git");
        assert_eq!(guess_name(r"%SystemRoot%\system32"), "system32");
        assert_eq!(var_name("ffmpeg-svtav1hdr"), "FFMPEG_SVTAV1HDR");
        assert_eq!(var_name("v22.22.0"), "V22_22_0");
        assert_eq!(var_name("7zip"), "_7ZIP");
        // Windows PATH holds %VAR% references: flipping replaces one reference with another
        let refs = [var_ref("FF_HDR"), var_ref("FF")];
        let cur = r"%FF%;C:\Tools";
        assert_eq!(rewrite_path(cur, ';', &refs, &refs[..1]), r"%FF_HDR%;C:\Tools");
    }

    #[test]
    fn shadowing_and_order() {
        let set = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<HashSet<_>>();
        // search order: hdr ffmpeg, regular ffmpeg+ffprobe, python
        let s = shadowed(&[set(&["ffmpeg"]), set(&["ffmpeg", "ffprobe"]), set(&["python"])]);
        assert!(s[0].is_empty());
        assert_eq!(s[1], vec![("ffmpeg".to_string(), 0)]); // hdr wins ffmpeg, ffprobe still from here
        assert!(s[2].is_empty());

        let t = std::env::temp_dir().join(format!("pathdeck-test-{}", std::process::id()));
        unsafe { std::env::set_var("PATHDECK_DIR", &t) };
        fs::create_dir_all(dir()).unwrap();
        for n in ["a", "b", "c"] {
            add_entry("paths", n, &format!("/x/{n}"));
        }
        let names = || entries().into_iter().map(|(n, _)| n).collect::<Vec<_>>();
        move_entry(2, 0); // drag c to the top
        assert_eq!(names(), ["c", "a", "b"]);
        move_entry(0, 3); // drag c to the bottom
        assert_eq!(names(), ["a", "b", "c"]);
        move_entry(1, 2); // drop on itself: no-op
        assert_eq!(names(), ["a", "b", "c"]);
        toggle("c");
        toggle("a"); // activation order does not matter, card order does
        // search order comes from this process's PATH on Linux (from the registry on Windows)
        #[cfg(unix)]
        {
            unsafe { std::env::set_var("PATH", "/x/a/:/opt/tool/bin:/usr/bin") };
            let cs = cards();
            let rows: Vec<String> = search_order(&cs)
                .iter()
                .map(|r| r.card.map_or(r.dir.clone(), |i| cs[i].name.clone()))
                .collect();
            // your switched-on cards first (in card order), then what was already on PATH
            assert_eq!(rows, ["a", "c", "/opt/tool/bin", "/usr/bin"]);
            assert!(already_on_path("/usr/bin/") && !already_on_path("/x/a"));
        }
        toggle("c");
        assert_eq!(read("active"), ["a"]);

        // cards imported by older versions ("found" in meta) are dropped; your own stay
        write("meta", &["b user found".into(), "c user added".into()]);
        toggle("b");
        drop_imported();
        assert_eq!(names(), ["a", "c"]);
        assert_eq!(read("active"), ["a"]);
        assert!(!dir().join("meta").exists());
        fs::remove_dir_all(&t).unwrap();
    }
}
