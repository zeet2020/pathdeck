//! Main window: every registered folder with its state, tick to switch.
use crate::*;
use eframe::egui::{self, Color32, RichText, Stroke};

#[cfg(windows)]
use crate::windows as win;

/// Push the new state to PATH. Linux: pathdeck.sh picks it up at the next prompt.
fn after_change() -> Result<(), String> {
    #[cfg(windows)]
    return win::apply().map_err(|e| format!("Could not update PATH: {e}"));
    #[cfg(unix)]
    Ok(())
}

fn rename(old: &str, new: &str) -> Result<(), String> {
    let new = new.trim().replace(' ', "-");
    if new.is_empty() || new == old {
        return Ok(());
    }
    if entries().iter().any(|(n, _)| *n == new) {
        return Err(format!("Name '{new}' is already used"));
    }
    let paths: Vec<String> = entries()
        .into_iter()
        .map(|(n, d)| format!("{} {d}", if n == old { &new } else { &n }))
        .collect();
    write("paths", &paths);
    write(
        "active",
        &read("active")
            .into_iter()
            .map(|a| if a == old { new.clone() } else { a })
            .collect::<Vec<_>>(),
    );
    Ok(())
}

fn remove_entry(name: &str) -> Result<(), String> {
    // take it out of PATH while it is still registered, then forget it
    if read("active").iter().any(|a| a == name) {
        toggle(name);
        after_change()?;
    }
    remove(name);
    Ok(())
}

struct State {
    status: Result<String, String>,
    renaming: Option<(String, String)>, // (old name, edit buffer)
}

const ACCENT: Color32 = Color32::from_rgb(45, 180, 140);
const WARN: Color32 = Color32::from_rgb(230, 160, 40);
const ERR: Color32 = Color32::from_rgb(235, 90, 90);

pub fn run() {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("pathdeck")
            .with_icon(egui::IconData {
                rgba: ICON_64.to_vec(),
                width: 64,
                height: 64,
            })
            .with_inner_size([780.0, 560.0])
            .with_min_inner_size([560.0, 360.0]),
        ..Default::default()
    };
    let mut st = State {
        status: Ok(String::new()),
        renaming: None,
    };
    let _ = eframe::run_ui_native("pathdeck", options, move |ui, _| {
        ui.ctx().global_style_mut(|s| {
            s.spacing.item_spacing = egui::vec2(8.0, 8.0);
            s.spacing.button_padding = egui::vec2(12.0, 6.0);
        });
        // files may change from the tray or the shell: re-read every frame, repaint each second
        ui.ctx().request_repaint_after(std::time::Duration::from_secs(1));
        egui::CentralPanel::default()
            .frame(egui::Frame::central_panel(ui.style()).inner_margin(20))
            .show(ui, |ui| window(ui, &mut st));
    });
}

/// iOS-style on/off switch; reports as a switch to screen readers.
fn switch(ui: &mut egui::Ui, on: &mut bool, label: &str) -> egui::Response {
    let size = egui::vec2(2.0, 1.0) * ui.spacing().interact_size.y * 1.2;
    let (rect, mut resp) = ui.allocate_exact_size(size, egui::Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let (enabled, state) = (ui.is_enabled(), *on);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Switch, enabled, state, label));
    if ui.is_rect_visible(rect) {
        let t = ui.ctx().animate_bool_responsive(resp.id, *on);
        let r = rect.height() / 2.0;
        let off_bg = ui.visuals().widgets.inactive.bg_fill;
        let bg = if resp.hovered() && !*on {
            ui.visuals().widgets.hovered.bg_fill
        } else {
            off_bg.lerp_to_gamma(ACCENT, t)
        };
        ui.painter().rect_filled(rect, r, bg);
        let x = egui::lerp((rect.left() + r)..=(rect.right() - r), t);
        ui.painter().circle_filled(egui::pos2(x, rect.center().y), r * 0.78, Color32::WHITE);
    }
    resp.on_hover_text(if *on { "Click to disable" } else { "Click to activate" })
}

fn pill(ui: &mut egui::Ui, text: &str, bg: Color32) {
    ui.label(
        RichText::new(format!(" {text} "))
            .small()
            .strong()
            .color(Color32::BLACK)
            .background_color(bg),
    );
}

/// "ffmpeg, ffprobe" from a folder, extensions dropped, capped.
fn program_list(d: &str) -> String {
    let mut p: Vec<String> = programs(d)
        .into_iter()
        .map(|f| {
            f.rsplit_once('.')
                .filter(|_| cfg!(windows))
                .map_or(f.clone(), |(s, _)| s.to_string())
        })
        .collect();
    p.sort();
    let more = p.len().saturating_sub(6);
    p.truncate(6);
    if more > 0 {
        p.push(format!("+{more} more"));
    }
    p.join(", ")
}

fn window(ui: &mut egui::Ui, st: &mut State) {
    let mut result: Option<Result<String, String>> = None;
    let active = read("active");
    let list = entries();

    // header
    ui.horizontal(|ui| {
        ui.label(RichText::new("pathdeck").size(26.0).strong().color(ACCENT));
        ui.label(RichText::new("PATH switcher").size(18.0).weak());
        ui.label(RichText::new(concat!("v", env!("CARGO_PKG_VERSION"))).small().weak());
        #[cfg(windows)]
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let sys = win::system_mode();
            let clicked_sys = ui
                .selectable_label(sys, "System PATH (admin)")
                .on_hover_text("Wins over everything, asks for admin rights")
                .clicked()
                && !sys;
            let clicked_user = ui.selectable_label(!sys, "User PATH").clicked() && sys;
            ui.label(RichText::new("Apply to").weak());
            if clicked_sys || clicked_user {
                let old = read("scope");
                write("scope", &[if sys { "user" } else { "system" }.to_string()]);
                result = Some(after_change().map(|_| "Switched PATH scope".into()).inspect_err(|_| {
                    write("scope", &old); // UAC refused: go back
                    let _ = after_change();
                }));
            }
        });
    });
    let now: Vec<String> = active.iter().filter(|a| list.iter().any(|(n, _)| n == *a)).cloned().collect();
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Active now:").strong());
        if now.is_empty() {
            ui.label(RichText::new("nothing").weak());
        }
        for n in &now {
            pill(ui, n, ACCENT);
        }
    });
    ui.label(
        RichText::new(
            "Turning a folder on switches off any other folder that has a program with the same name, e.g. another ffmpeg build.",
        )
        .weak(),
    );
    ui.add_space(4.0);

    // cards
    let footer = if cfg!(windows) { 150.0 } else { 90.0 };
    egui::ScrollArea::vertical()
        .max_height((ui.available_height() - footer).max(120.0))
        .auto_shrink([false, true])
        .show(ui, |ui| {
            if list.is_empty() {
                egui::Frame::group(ui.style()).inner_margin(24).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.vertical_centered(|ui| {
                        ui.label(RichText::new("No folders yet").size(16.0).strong());
                        ui.label(RichText::new("Click \"Add folder\" and pick e.g. the bin folder of an ffmpeg build.").weak());
                    });
                });
            }
            for (name, d) in &list {
                let mut on = active.contains(name);
                let missing = !std::path::Path::new(d).is_dir();
                let border = if on {
                    ACCENT
                } else {
                    ui.visuals().widgets.noninteractive.bg_stroke.color
                };
                egui::Frame::new()
                    .fill(ui.visuals().faint_bg_color)
                    .stroke(Stroke::new(if on { 1.5 } else { 1.0 }, border))
                    .corner_radius(10)
                    .inner_margin(egui::Margin::symmetric(14, 10))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            if switch(ui, &mut on, name).changed() {
                                let off = toggle(name);
                                let also = if off.is_empty() {
                                    String::new()
                                } else {
                                    format!(", switched off {}", off.join(", "))
                                };
                                result = Some(after_change().map(|_| format!("{name} {}{also}", if on { "on" } else { "off" })));
                            }
                            ui.add_space(6.0);
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 3.0;
                                ui.horizontal(|ui| {
                                    match &mut st.renaming {
                                        Some((old, buf)) if old == name => {
                                            let r = ui.text_edit_singleline(buf);
                                            if r.lost_focus() {
                                                let (old, buf) = st.renaming.take().unwrap();
                                                result = Some(rename(&old, &buf).and_then(|_| after_change()).map(|_| String::new()));
                                            } else {
                                                r.request_focus();
                                            }
                                        }
                                        _ => {
                                            let title = RichText::new(name).size(16.0).strong();
                                            ui.label(if on { title } else { title.color(ui.visuals().weak_text_color()) });
                                        }
                                    }
                                    if on {
                                        pill(ui, "ACTIVE", ACCENT);
                                    } else {
                                        ui.label(RichText::new("disabled").small().weak());
                                    }
                                });
                                ui.label(RichText::new(d).monospace().size(12.0).weak());
                                if missing {
                                    ui.label(RichText::new("Folder missing").size(12.5).color(WARN));
                                } else {
                                    let progs = program_list(d);
                                    ui.label(RichText::new(if progs.is_empty() { "no programs found".into() } else { progs }).size(12.5));
                                }
                            });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.button("Remove").clicked() {
                                    result = Some(remove_entry(name).and_then(|_| after_change()).map(|_| format!("Removed {name}")));
                                }
                                if ui.button("Rename").clicked() {
                                    st.renaming = Some((name.clone(), name.clone()));
                                }
                            });
                        });
                    });
                ui.add_space(2.0);
            }
        });

    // footer
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        let add = egui::Button::new(RichText::new("+ Add folder").strong().color(Color32::BLACK)).fill(ACCENT);
        if ui.add(add).clicked()
            && let Some(p) = rfd::FileDialog::new()
                .set_title("Pick the folder that holds the program")
                .pick_folder()
        {
            let p = p.display().to_string();
            add_entry("paths", &guess_name(&p), &p);
            result = Some(Ok("Added. Use Rename to give it a clearer name.".into()));
        }
        if ui.add_enabled(!now.is_empty(), egui::Button::new("Disable all")).clicked() {
            write("active", &[]);
            result = Some(after_change().map(|_| "All disabled".into()));
        }
        if let Some(r) = result.take() {
            st.status = r;
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| match &st.status {
            Ok(s) => {
                ui.label(RichText::new(s).color(ACCENT));
            }
            Err(e) => {
                ui.label(RichText::new(e).color(ERR));
            }
        });
    });

    #[cfg(windows)]
    {
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Launch with this PATH").strong());
            for l in read("apps") {
                let Some((n, exe)) = l.split_once(' ') else { continue };
                let n = n.to_string();
                let r = ui.button(&n).on_hover_text(format!("{exe}\nRight-click to remove"));
                if r.clicked() {
                    win::launch(&n);
                }
                r.context_menu(|ui| {
                    if ui.button("Remove from list").clicked() {
                        write(
                            "apps",
                            &read("apps")
                                .into_iter()
                                .filter(|l| l.split(' ').next() != Some(n.as_str()))
                                .collect::<Vec<_>>(),
                        );
                        ui.close();
                    }
                });
            }
            if ui.button("+ app").clicked()
                && let Some(p) = rfd::FileDialog::new().add_filter("Programs", &["exe", "bat", "cmd"]).pick_file()
            {
                let name = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or("app".into());
                add_entry("apps", &name, &p.display().to_string());
            }
        });
        ui.horizontal(|ui| {
            let mut auto = win::autostart_on();
            if ui.checkbox(&mut auto, "Start tray with Windows").changed() {
                st.status = win::set_autostart(auto).map(|_| String::new()).map_err(|e| e.to_string());
            }
            ui.label(
                RichText::new("New terminals get the new PATH right away; PowerShell with pathdeck.ps1 updates open ones too.")
                    .weak()
                    .small(),
            );
        });
    }
    #[cfg(unix)]
    ui.label(
        RichText::new("Shells that source pathdeck.sh switch at their next prompt and show the active set in the prompt.")
            .weak()
            .small(),
    );
}
