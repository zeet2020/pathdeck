use crate::*;
use ksni::blocking::TrayMethods;
use ksni::menu::*;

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
        // the tray only opens the window; folders are managed there
        vec![
            StandardItem {
                label: "Open pathdeck".into(),
                activate: Box::new(|_: &mut Self| open_window()),
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
            StandardItem {
                label: "Quit".into(),
                activate: Box::new(|_| std::process::exit(0)),
                ..Default::default()
            }
            .into(),
        ]
    }
}

pub fn run() {
    let _handle = Tray.spawn().expect("no system tray (StatusNotifierWatcher) found");
    loop {
        std::thread::park();
    }
}
