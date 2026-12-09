use crate::*;
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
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

/// System mode: active folders go into the machine PATH (wins over everything).
pub(crate) fn system_mode() -> bool {
    read("scope").first().is_some_and(|s| s == "system")
}

/// Rewrite one Path value. Writes only if it changes, so the HKLM key is only
/// opened for writing (needs admin) when there is really something to do.
/// Keeps the value's type (REG_EXPAND_SZ stays expandable, so %VARS% keep working).
fn apply_key(root: isize, sub: &str, backup: &str, registered: &[String], active: &[String]) -> std::io::Result<bool> {
    let root = RegKey::predef(root as _);
    let (cur, vtype) = match root.open_subkey(sub)?.get_raw_value("Path") {
        Ok(v) => (utf16_to_string(&v.bytes), v.vtype),
        Err(_) => (String::new(), REG_EXPAND_SZ),
    };
    let new = rewrite_path(&cur, ';', registered, active);
    if new == cur {
        return Ok(false);
    }
    let key = root.open_subkey_with_flags(sub, KEY_READ | KEY_WRITE)?;
    // one-time safety copy of the PATH as it was before pathdeck ever touched it
    let bak = dir().join(backup);
    if !bak.exists() {
        fs::write(&bak, &cur)?;
    }
    key.set_raw_value(
        "Path",
        &RegValue {
            bytes: string_to_utf16(&new).into(),
            vtype,
        },
    )?;
    Ok(true)
}

/// Active folders go into the chosen PATH (user or system) and are stripped from the other,
/// then Windows is told the environment changed.
pub(crate) fn apply() -> std::io::Result<()> {
    let list = entries();
    let registered: Vec<String> = list.iter().map(|(_, d)| d.clone()).collect();
    let active: Vec<String> = read("active")
        .iter()
        .filter_map(|a| list.iter().find(|(n, _)| n == a).map(|(_, d)| d.clone()))
        .collect();
    let (user_active, sys_active): (&[String], &[String]) = if system_mode() { (&[], &active) } else { (&active, &[]) };
    let mut changed = apply_key(HKEY_CURRENT_USER as _, "Environment", "path-backup.txt", &registered, user_active)?;
    match apply_key(HKEY_LOCAL_MACHINE as _, SYS_ENV, "path-backup-system.txt", &registered, sys_active) {
        Ok(c) => changed |= c,
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
            // not elevated: let an elevated copy of ourselves do it (one UAC prompt)
            run_elevated_apply()?;
            return Ok(()); // the elevated copy broadcasts
        }
        Err(e) => return Err(e),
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

/// Start `pathdeck.exe --apply <config dir>` as admin and wait for it.
/// The dir is passed so an admin from another account still reads this user's config.
fn run_elevated_apply() -> std::io::Result<()> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{GetExitCodeProcess, INFINITE, WaitForSingleObject};
    use windows_sys::Win32::UI::Shell::*;
    let exe = wide(&std::env::current_exe()?.display().to_string());
    let args = wide(&format!("--apply \"{}\"", dir().display()));
    let verb = wide("runas");
    let mut info: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
    info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
    info.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC;
    info.lpVerb = verb.as_ptr();
    info.lpFile = exe.as_ptr();
    info.lpParameters = args.as_ptr();
    info.nShow = SW_HIDE;
    if unsafe { ShellExecuteExW(&mut info) } == 0 {
        return Err(std::io::Error::other("admin rights refused, system PATH not changed"));
    }
    let mut code = 1u32;
    unsafe {
        WaitForSingleObject(info.hProcess, INFINITE);
        GetExitCodeProcess(info.hProcess, &mut code);
        CloseHandle(info.hProcess);
    }
    if code != 0 {
        return Err(std::io::Error::other("elevated update failed, system PATH not changed"));
    }
    Ok(())
}

/// Expand %VARS% the way Windows does for REG_EXPAND_SZ.
fn expand(s: &str) -> String {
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

/// PATH as a freshly logged-in process would see it: system PATH, then user PATH.
fn fresh_path() -> String {
    let get = |root: isize, sub: &str| {
        RegKey::predef(root as _)
            .open_subkey(sub)
            .and_then(|k| k.get_raw_value("Path"))
            .map(|v| expand(&utf16_to_string(&v.bytes)))
            .unwrap_or_default()
    };
    let parts = [get(HKEY_LOCAL_MACHINE as _, SYS_ENV), get(HKEY_CURRENT_USER as _, "Environment")];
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

fn is_active(name: &str) -> bool {
    read("active").iter().any(|a| a == name)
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

fn build_menu() -> Menu {
    let menu = Menu::new();
    let list = entries();
    let active = read("active");
    for (n, d) in &list {
        let _ = menu.append(&CheckMenuItem::with_id(
            format!("t:{n}"),
            format!("{n}    {d}"),
            true,
            active.contains(n),
            None,
        ));
    }
    if list.is_empty() {
        let _ = menu.append(&MenuItem::new("(no paths yet)", false, None));
    }
    let rm = Submenu::new("Remove", !list.is_empty());
    for (n, _) in &list {
        let _ = rm.append(&MenuItem::with_id(format!("r:{n}"), n, true, None));
    }
    let apps: Vec<(String, String)> = read("apps")
        .iter()
        .filter_map(|l| l.split_once(' ').map(|(n, e)| (n.into(), e.into())))
        .collect();
    let launch = Submenu::new("Launch with this PATH", true);
    for (n, e) in &apps {
        let _ = launch.append(&MenuItem::with_id(format!("l:{n}"), format!("{n}    {e}"), true, None));
    }
    let rm_app = Submenu::new("Remove app", !apps.is_empty());
    for (n, _) in &apps {
        let _ = rm_app.append(&MenuItem::with_id(format!("lr:{n}"), n, true, None));
    }
    let _ = launch.append_items(&[
        &PredefinedMenuItem::separator(),
        &MenuItem::with_id("la", "Add app…", true, None),
        &rm_app,
    ]);
    let _ = menu.append_items(&[
        &PredefinedMenuItem::separator(),
        &MenuItem::with_id("open", "Open window…", true, None),
        &launch,
        &PredefinedMenuItem::separator(),
        &MenuItem::with_id("add", "Add path…", true, None),
        &rm,
        &CheckMenuItem::with_id("sys", "System PATH (admin)", true, system_mode(), None),
        &CheckMenuItem::with_id("auto", "Start with Windows", true, autostart_on(), None),
        &PredefinedMenuItem::separator(),
        &MenuItem::with_id("quit", "Quit", true, None),
    ]);
    menu
}

fn open_window() {
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::process::Command::new(exe).arg("--gui").spawn();
    }
}

fn handle(id: &str) {
    if id == "open" {
        return open_window();
    }
    if let Some(name) = id.strip_prefix("l:") {
        return launch(name);
    } else if let Some(name) = id.strip_prefix("lr:") {
        return write(
            "apps",
            &read("apps")
                .into_iter()
                .filter(|l| l.split(' ').next() != Some(name))
                .collect::<Vec<_>>(),
        );
    } else if id == "la" {
        if let Some(p) = rfd::FileDialog::new()
            .set_title("Pick an app to launch")
            .add_filter("Programs", &["exe", "bat", "cmd"])
            .pick_file()
        {
            let name = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or("app".into());
            add_entry("apps", &name, &p.display().to_string());
        }
        return;
    }
    if let Some(name) = id.strip_prefix("t:") {
        let _ = toggle(name);
    } else if let Some(name) = id.strip_prefix("r:") {
        // take it out of PATH while it is still registered, then forget it
        if is_active(name) {
            let _ = toggle(name);
            if let Err(e) = apply() {
                return error(&format!("Could not update PATH: {e}"));
            }
        }
        remove(name);
    } else if id == "add" {
        if let Some(p) = rfd::FileDialog::new()
            .set_title("Pick the folder that holds the .exe")
            .pick_folder()
        {
            let p = p.display().to_string();
            add_entry("paths", &guess_name(&p), &p);
        }
    } else if id == "auto" {
        if let Err(e) = set_autostart(!autostart_on()) {
            error(&format!("Could not change autostart: {e}"));
        }
    } else if id == "sys" {
        let old = read("scope");
        write("scope", &[if system_mode() { "user" } else { "system" }.to_string()]);
        if let Err(e) = apply() {
            write("scope", &old); // UAC refused: go back so folders stay where they were
            let _ = apply();
            return error(&format!(
                "Could not switch to {}: {e}",
                if old.first().is_some_and(|s| s == "system") {
                    "user PATH"
                } else {
                    "system PATH"
                }
            ));
        }
        return;
    } else if id == "quit" {
        std::process::exit(0);
    }
    if let Err(e) = apply() {
        error(&format!("Could not update PATH: {e}"));
    }
}

fn icon() -> Icon {
    Icon::from_rgba(ICON_32.to_vec(), 32, 32).expect("icon")
}

pub fn run() {
    // elevated helper started by run_elevated_apply: apply and exit, no tray
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).is_some_and(|a| a == "--apply") {
        if let Some(d) = args.get(2) {
            unsafe { std::env::set_var("PATHDECK_DIR", d) }; // single-threaded at this point
        }
        std::process::exit(if apply().is_ok() { 0 } else { 1 });
    }
    if let Err(e) = apply() {
        error(&format!("Could not update PATH: {e}"));
    }
    let tray = TrayIconBuilder::new()
        .with_menu(Box::new(build_menu()))
        .with_tooltip("pathdeck: switch PATH folders")
        .with_icon(icon())
        .build()
        .expect("cannot create tray icon");
    // wake once a second so changes made in the window show up in the menu
    unsafe { SetTimer(std::ptr::null_mut(), 0, 1000, None) };
    let state = || (read("paths"), read("active"), read("apps"), read("scope"));
    let mut last = state();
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
        let now = state();
        if now != last {
            last = now;
            tray.set_menu(Some(Box::new(build_menu())));
        }
    }
}
