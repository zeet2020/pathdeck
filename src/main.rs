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
    if std::env::args().nth(1).is_some_and(|a| a == "--gui") {
        return gui::run();
    }
    #[cfg(unix)]
    linux::run();
    #[cfg(windows)]
    windows::run();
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

/// Switch a folder on/off. Switching on disables other active folders that provide a
/// program of the same name (e.g. two ffmpeg builds), so it acts like a switch.
/// Returns the names it disabled that way.
fn toggle(name: &str) -> Vec<String> {
    let mut active = read("active");
    if active.iter().any(|a| a == name) {
        active.retain(|a| a != name);
        write("active", &active);
        return vec![];
    }
    let list = entries();
    let dir_of = |n: &str| list.iter().find(|(m, _)| m == n).map(|(_, d)| d.clone()).unwrap_or_default();
    let mine = programs(&dir_of(name));
    let (clash, keep): (Vec<String>, Vec<String>) = active.into_iter().partition(|a| !mine.is_disjoint(&programs(&dir_of(a))));
    let mut active = keep;
    active.push(name.into());
    write("active", &active);
    clash
}

fn remove(name: &str) {
    let paths: Vec<_> = read("paths").into_iter().filter(|l| l.split(' ').next() != Some(name)).collect();
    write("paths", &paths);
    write("active", &read("active").into_iter().filter(|a| a != name).collect::<Vec<_>>());
}

/// Add "name path" to `file` ("paths" or "apps"), appending -2, -3… if the name is taken.
fn add_entry(file: &str, name: &str, path: &str) {
    let taken: Vec<String> = read(file).iter().filter_map(|l| l.split(' ').next().map(String::from)).collect();
    let base = name.replace(' ', "-");
    let mut n = base.clone();
    for i in 2.. {
        if !taken.contains(&n) {
            break;
        }
        n = format!("{base}-{i}");
    }
    let mut lines = read(file);
    lines.push(format!("{n} {path}"));
    write(file, &lines);
}

/// Name for a picked folder: its own name, or the parent's if it is just "bin".
fn guess_name(path: &str) -> String {
    path.rsplit(['/', '\\'])
        .find(|s| !s.is_empty() && !s.eq_ignore_ascii_case("bin"))
        .unwrap_or("path")
        .to_string()
}

/// New PATH: drop every registered dir, then put active dirs first, in order.
/// Windows-style compare (case-insensitive, trailing slash ignored); harmless on Linux.
#[cfg_attr(unix, allow(dead_code))]
fn rewrite_path(cur: &str, sep: char, registered: &[String], active: &[String]) -> String {
    let norm = |s: &str| s.trim_end_matches(['\\', '/']).to_lowercase();
    let reg: Vec<String> = registered.iter().map(|r| norm(r)).collect();
    let rest = cur.split(sep).filter(|p| !p.is_empty() && !reg.contains(&norm(p)));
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
    }

    #[test]
    fn switch_disables_same_program() {
        let t = std::env::temp_dir().join(format!("pathdeck-test-{}", std::process::id()));
        let mk = |sub: &str, files: &[&str]| {
            let d = t.join(sub);
            fs::create_dir_all(&d).unwrap();
            for f in files {
                let p = d.join(f);
                fs::write(&p, "").unwrap();
                #[cfg(unix)]
                fs::set_permissions(&p, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
            }
            d.display().to_string()
        };
        let exe = if cfg!(windows) { ".exe" } else { "" };
        let (hdr, av1, py) = (
            mk("hdr", &[&format!("ffmpeg{exe}")]),
            mk("av1", &[&format!("ffmpeg{exe}"), &format!("ffprobe{exe}")]),
            mk("py", &[&format!("python{exe}")]),
        );
        unsafe { std::env::set_var("PATHDECK_DIR", t.join("conf")) };
        fs::create_dir_all(dir()).unwrap();
        for (n, d) in [("hdr", &hdr), ("av1", &av1), ("py", &py)] {
            add_entry("paths", n, d);
        }
        assert!(toggle("py").is_empty());
        assert!(toggle("hdr").is_empty());
        assert_eq!(toggle("av1"), vec!["hdr"]); // flip: hdr off, av1 on, python untouched
        assert_eq!(read("active"), vec!["py", "av1"]);
        assert_eq!(toggle("hdr"), vec!["av1"]);
        assert!(toggle("hdr").is_empty()); // switching off disables nothing else
        assert_eq!(read("active"), vec!["py"]);
        fs::remove_dir_all(&t).unwrap();
    }
}
