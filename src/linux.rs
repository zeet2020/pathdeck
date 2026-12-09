use crate::*;
use ksni::blocking::TrayMethods;
use ksni::menu::*;
use std::{process::Command, thread, time::Duration};

fn open_window() {
    if let Ok(exe) = std::env::current_exe() {
        let _ = Command::new(exe).arg("--gui").spawn();
    }
}

struct Tray;

impl ksni::Tray for Tray {
    fn id(&self) -> String {
        "pathdeck".into()
    }
    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        // SNI wants ARGB, ours is RGBA
        let data = ICON_64.as_chunks::<4>().0.iter().flat_map(|p| [p[3], p[0], p[1], p[2]]).collect();
        vec![ksni::Icon {
            width: 64,
            height: 64,
            data,
        }]
    }
    fn title(&self) -> String {
        "pathdeck".into()
    }
    fn activate(&mut self, _x: i32, _y: i32) {
        open_window();
    }
    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        let active = read("active");
        let list = entries();
        let mut m: Vec<ksni::MenuItem<Self>> = list
            .iter()
            .map(|(n, d)| {
                let name = n.clone();
                CheckmarkItem {
                    label: format!("{n}    {d}"),
                    checked: active.contains(n),
                    activate: Box::new(move |_: &mut Self| {
                        let _ = toggle(&name);
                    }),
                    ..Default::default()
                }
                .into()
            })
            .collect();
        if list.is_empty() {
            m.push(
                StandardItem {
                    label: "(no paths yet)".into(),
                    enabled: false,
                    ..Default::default()
                }
                .into(),
            );
        }
        m.push(MenuItem::Separator);
        m.push(
            StandardItem {
                label: "Open window / add folder…".into(),
                activate: Box::new(|_: &mut Self| open_window()),
                ..Default::default()
            }
            .into(),
        );
        m.push(
            SubMenu {
                label: "Remove".into(),
                submenu: list
                    .iter()
                    .map(|(n, _)| {
                        let name = n.clone();
                        StandardItem {
                            label: n.clone(),
                            activate: Box::new(move |_: &mut Self| remove(&name)),
                            ..Default::default()
                        }
                        .into()
                    })
                    .collect(),
                ..Default::default()
            }
            .into(),
        );
        m.push(
            StandardItem {
                label: "Quit".into(),
                activate: Box::new(|_| std::process::exit(0)),
                ..Default::default()
            }
            .into(),
        );
        m
    }
}

pub fn run() {
    let handle = Tray.spawn().expect("no system tray (StatusNotifierWatcher) found");
    // ponytail: polls files every second; inotify if it ever matters
    let mut last = (Vec::new(), Vec::new());
    loop {
        let now = (read("paths"), read("active"));
        if now != last {
            last = now;
            handle.update(|_| {});
        }
        thread::sleep(Duration::from_secs(1));
    }
}
