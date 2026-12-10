use crate::*;
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use winreg::{RegKey, RegValue, enums::*};

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

fn utf16_to_string(bytes: &[u8]) -> String {
    let w: Vec<u16> = bytes.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    String::from_utf16_lossy(&w).trim_end_matches('\0').to_string()
}

fn string_to_utf16(s: &str) -> Vec<u8> {
    wide(s).into_iter().flat_map(u16::to_le_bytes).collect()
}

const SYS_ENV: &str = r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment";

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn reg_string(s: &str) -> RegValue<'static> {
    RegValue {
        bytes: string_to_utf16(s).into(),
        vtype: if s.contains('%') { REG_EXPAND_SZ } else { REG_SZ },
    }
}

/// Each card is a User variable (NAME = folder). Switched-on cards are referenced as %NAME% at
/// the front of the User PATH, in list order; everything else in PATH stays as it is.
/// pathdeck remembers which variables it made ("vars" file) and only ever deletes those.
/// The System PATH and System variables are never touched.
pub(crate) fn apply() -> std::io::Result<()> {
    let cs = cards();
    let key = RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags("Environment", KEY_READ | KEY_WRITE)?;
    let made = read("vars");
    // never overwrite a variable pathdeck did not create
    if let Some(c) = cs
        .iter()
        .find(|c| !made.iter().any(|m| m.eq_ignore_ascii_case(&c.name)) && key.get_raw_value(&c.name).is_ok())
    {
        return Err(std::io::Error::other(format!(
            "{} already exists as a User variable. Rename the card.",
            c.name
        )));
    }
    let mut changed = false;
    for gone in made.iter().filter(|m| !cs.iter().any(|c| c.name.eq_ignore_ascii_case(m))) {
        changed |= key.delete_value(gone).is_ok();
    }
    for c in &cs {
        if key.get_value::<String, _>(&c.name).ok().as_deref() != Some(c.dir.as_str()) {
            key.set_raw_value(&c.name, &reg_string(&c.dir))?;
            changed = true;
        }
    }
    write("vars", &cs.iter().map(|c| c.name.clone()).collect::<Vec<_>>());

    // PATH: drop our references (and plain folders from older versions), then ours first
    let (cur, vtype) = match key.get_raw_value("Path") {
        Ok(v) => (utf16_to_string(&v.bytes), v.vtype),
        Err(_) => (String::new(), REG_EXPAND_SZ),
    };
    let ours: Vec<String> = cs.iter().flat_map(|c| [var_ref(&c.name), c.dir.clone()]).collect();
    let on: Vec<String> = cs.iter().filter(|c| c.on).map(|c| var_ref(&c.name)).collect();
    let new = rewrite_path(&cur, ';', &ours, &on);
    if new != cur {
        // one-time safety copy of the User PATH as it was before pathdeck ever touched it
        let bak = dir().join("path-backup.txt");
        if !bak.exists() {
            fs::write(&bak, &cur)?;
        }
        // %VAR% references only expand in an expandable string
        let vtype = if new.contains('%') { REG_EXPAND_SZ } else { vtype };
        key.set_raw_value(
            "Path",
            &RegValue {
                bytes: string_to_utf16(&new).into(),
                vtype,
            },
        )?;
        changed = true;
    }
    if changed {
        let what = wide("Environment");
        unsafe {
            SendMessageTimeoutW(
                HWND_BROADCAST,
                WM_SETTINGCHANGE,
                0,
                what.as_ptr() as isize,
                SMTO_ABORTIFHUNG,
                3000,
                std::ptr::null_mut(),
            );
        }
    }
    Ok(())
}

/// System and User variables from the registry: (name, value as stored, "System"/"User").
pub(crate) fn env_vars() -> Vec<(String, String, &'static str)> {
    let mut out = Vec::new();
    for (root, sub, src) in [(HKEY_LOCAL_MACHINE, SYS_ENV, "System"), (HKEY_CURRENT_USER, "Environment", "User")] {
        let Ok(k) = RegKey::predef(root).open_subkey(sub) else { continue };
        for (name, v) in k.enum_values().flatten() {
            if matches!(v.vtype, REG_SZ | REG_EXPAND_SZ) {
                out.push((name, utf16_to_string(&v.bytes), src));
            }
        }
    }
    out
}

/// Expand %VARS% the way Windows does for REG_EXPAND_SZ.
pub(crate) fn expand(s: &str) -> String {
    use windows_sys::Win32::System::Environment::ExpandEnvironmentStringsW;
    let src = wide(s);
    let n = unsafe { ExpandEnvironmentStringsW(src.as_ptr(), std::ptr::null_mut(), 0) };
    let mut buf = vec![0u16; n as usize];
    let n = unsafe { ExpandEnvironmentStringsW(src.as_ptr(), buf.as_mut_ptr(), n) };
    if n == 0 {
        return s.to_string();
    }
    String::from_utf16_lossy(&buf[..n as usize - 1])
}

fn read_path(root: isize, sub: &str) -> String {
    RegKey::predef(root as _)
        .open_subkey(sub)
        .and_then(|k| k.get_raw_value("Path"))
        .map(|v| utf16_to_string(&v.bytes))
        .unwrap_or_default()
}

/// System and User PATH entries exactly as stored (%VARS% kept).
pub(crate) fn current_path() -> Vec<(&'static str, Vec<String>)> {
    let split = |s: String| s.split(';').filter(|p| !p.is_empty()).map(String::from).collect();
    vec![
        ("System", split(read_path(HKEY_LOCAL_MACHINE as _, SYS_ENV))),
        ("User", split(read_path(HKEY_CURRENT_USER as _, "Environment"))),
    ]
}

/// PATH as a freshly logged-in process would see it: system PATH, then user PATH.
fn fresh_path() -> String {
    // our variables were set after this process started, so resolve %NAME% ourselves first
    let mut user = read_path(HKEY_CURRENT_USER as _, "Environment");
    for c in cards() {
        user = user.replace(&var_ref(&c.name), &c.dir);
    }
    let parts = [expand(&read_path(HKEY_LOCAL_MACHINE as _, SYS_ENV)), expand(&user)];
    parts.iter().filter(|p| !p.is_empty()).cloned().collect::<Vec<_>>().join(";")
}

pub(crate) fn launch(name: &str) {
    let Some(exe) = read("apps")
        .into_iter()
        .find_map(|l| l.split_once(' ').filter(|(n, _)| *n == name).map(|(_, e)| e.to_string()))
    else {
        return;
    };
    let home = std::env::var_os("USERPROFILE").unwrap_or_default();
    if let Err(e) = std::process::Command::new(&exe).env("PATH", fresh_path()).current_dir(home).spawn() {
        error(&format!("Could not start {exe}: {e}"));
    }
}

pub(crate) fn autostart_on() -> bool {
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(RUN_KEY)
        .and_then(|k| k.get_value::<String, _>("pathdeck"))
        .is_ok()
}

pub(crate) fn set_autostart(on: bool) -> std::io::Result<()> {
    let (k, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(RUN_KEY)?;
    if on {
        k.set_value("pathdeck", &format!("\"{}\"", std::env::current_exe()?.display()))
    } else {
        k.delete_value("pathdeck")
    }
}

fn error(msg: &str) {
    rfd::MessageDialog::new()
        .set_title("pathdeck")
        .set_description(msg)
        .set_level(rfd::MessageLevel::Error)
        .show();
}

/// The tray only opens the window; folders are managed there.
fn build_menu() -> Menu {
    let menu = Menu::new();
    let _ = menu.append_items(&[
        &MenuItem::with_id("open", "Open pathdeck", true, None),
        &CheckMenuItem::with_id("auto", "Start with Windows", true, autostart_on(), None),
        &PredefinedMenuItem::separator(),
        &MenuItem::with_id("quit", "Quit", true, None),
    ]);
    menu
}

fn handle(id: &str) {
    match id {
        "open" => open_window(),
        "auto" => {
            if let Err(e) = set_autostart(!autostart_on()) {
                error(&format!("Could not change autostart: {e}"));
            }
        }
        "quit" => std::process::exit(0),
        _ => {}
    }
}

fn icon() -> Icon {
    Icon::from_rgba(ICON_32.to_vec(), 32, 32).expect("icon")
}

pub fn run() {
    if let Err(e) = apply() {
        error(&format!("Could not update PATH: {e}"));
    }
    let _tray = TrayIconBuilder::new()
        .with_menu(Box::new(build_menu()))
        .with_tooltip("pathdeck: click to open")
        .with_icon(icon())
        .build()
        .expect("cannot create tray icon");
    let mut msg: MSG = unsafe { std::mem::zeroed() };
    // plain Win32 message loop; menu clicks arrive on MenuEvent's channel
    while unsafe { GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) } > 0 {
        unsafe {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        while let Ok(ev) = TrayIconEvent::receiver().try_recv() {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = ev
            {
                open_window();
            }
        }
        while let Ok(ev) = MenuEvent::receiver().try_recv() {
            handle(&ev.id.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The whole idea relies on Windows expanding a User variable referenced from the User PATH
    /// when it builds a new logon environment. Check that for real (runs on the Windows CI runner).
    #[test]
    fn user_var_in_user_path_expands_for_new_processes() {
        use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
        use windows_sys::Win32::Security::TOKEN_QUERY;
        use windows_sys::Win32::System::Environment::{CreateEnvironmentBlock, DestroyEnvironmentBlock};
        use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

        let key = RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey_with_flags("Environment", KEY_READ | KEY_WRITE)
            .unwrap();
        let old = key.get_raw_value("Path").ok();
        let cur = old.as_ref().map(|v| utf16_to_string(&v.bytes)).unwrap_or_default();
        key.set_raw_value("PATHDECK_TEST_DIR", &reg_string(r"C:\pathdeck-test\bin"))
            .unwrap();
        let path = format!("%PATHDECK_TEST_DIR%;{cur}");
        key.set_raw_value(
            "Path",
            &RegValue {
                bytes: string_to_utf16(&path).into(),
                vtype: REG_EXPAND_SZ,
            },
        )
        .unwrap();

        // build the environment a newly logged-on process would get
        let mut block = std::ptr::null_mut();
        let found = unsafe {
            let mut token: HANDLE = std::ptr::null_mut();
            assert!(OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) != 0);
            assert!(CreateEnvironmentBlock(&mut block, token, 0) != 0);
            CloseHandle(token);
            // block: NAME=VALUE\0 ... \0\0 in UTF-16
            let mut p = block as *const u16;
            let mut path_value = String::new();
            loop {
                let len = (0..).take_while(|&i| *p.add(i) != 0).count();
                if len == 0 {
                    break;
                }
                let s = String::from_utf16_lossy(std::slice::from_raw_parts(p, len));
                if let Some(v) = s.strip_prefix("Path=").or_else(|| s.strip_prefix("PATH=")) {
                    path_value = v.to_string();
                }
                p = p.add(len + 1);
            }
            DestroyEnvironmentBlock(block);
            path_value
        };

        // restore before asserting, so a failure leaves the runner as it was
        match old {
            Some(v) => key.set_raw_value("Path", &v).unwrap(),
            None => key.delete_value("Path").unwrap(),
        }
        key.delete_value("PATHDECK_TEST_DIR").unwrap();
        assert!(found.to_lowercase().contains(r"c:\pathdeck-test\bin"), "Path was: {found}");
    }
}
