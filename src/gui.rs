//! Main window: your folders as cards (switch on/off, drag to reorder) and, optionally,
//! the read-only system paths around them in the order programs are looked up.
use crate::*;
use eframe::egui::{self, Color32, RichText, Stroke};
use std::collections::HashMap;
use std::time::{Duration, Instant};

#[cfg(windows)]
use crate::windows as win;

const ACCENT: Color32 = Color32::from_rgb(45, 180, 140);
const WARN: Color32 = Color32::from_rgb(230, 160, 40);
const ERR: Color32 = Color32::from_rgb(235, 90, 90);

/// Push the new state to PATH. Linux: pathdeck.sh picks it up at the next prompt.
fn after_change() -> Result<(), String> {
    #[cfg(windows)]
    return win::apply().map_err(|e| format!("Could not update PATH: {e}"));
    #[cfg(unix)]
    Ok(())
}

/// Rename a card, i.e. its variable. The name is made a valid variable name (A-Z, 0-9, _)
/// and must not clash with an existing variable or another card.
fn rename(old: &str, new: &str) -> Result<(), String> {
    if new.trim().is_empty() {
        return Ok(());
    }
    let new = var_name(new);
    if new == old {
        return Ok(());
    }
    if var_taken(&new, Some(old)) {
        return Err(format!("{new} is already a variable. Pick another name."));
    }
    // the name is the first word of each line in paths and active
    for file in ["paths", "active"] {
        let lines: Vec<String> = read(file)
            .into_iter()
            .map(|l| match l.split_once(' ') {
                Some((n, rest)) if n == old => format!("{new} {rest}"),
                None if l == old => new.clone(),
                _ => l,
            })
            .collect();
        write(file, &lines);
    }
    Ok(())
}

fn remove_entry(name: &str) -> Result<(), String> {
    // take it out of PATH while it is still listed, then forget it
    if read("active").iter().any(|a| a == name) {
        toggle(name);
        after_change()?;
    }
    remove(name);
    Ok(())
}

fn add_folder() -> Option<Result<String, String>> {
    let p = rfd::FileDialog::new()
        .set_title("Pick the folder that holds the program")
        .pick_folder()?;
    let p = p.display().to_string();
    if already_on_path(&p) {
        return Some(Err(format!("{p} is already on PATH. pathdeck does not change system paths.")));
    }
    let name = add_entry("paths", &new_var_name(&guess_name(&p)), &p);
    Some(Ok(format!(
        "Added {name} at the bottom. Switch it on and drag it where you want it."
    )))
}

struct State {
    status: Result<String, String>,
    renaming: Option<(String, String)>, // (old name, edit buffer)
    show_system: bool,
    // ponytail: programs per folder, rescanned every few seconds; big dirs like System32 make per-frame scans too slow
    progs: HashMap<String, HashSet<String>>,
    scanned: Instant,
}

impl State {
    fn programs(&mut self, d: &str) -> &HashSet<String> {
        self.progs.entry(d.to_string()).or_insert_with(|| programs(&real_dir(d)))
    }
}

pub fn run() {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("pathdeck")
            .with_icon(egui::IconData {
                rgba: ICON_64.to_vec(),
                width: 64,
                height: 64,
            })
            .with_inner_size([860.0, 700.0])
            .with_min_inner_size([580.0, 400.0]),
        ..Default::default()
    };
    let mut st = State {
        status: Ok(String::new()),
        renaming: None,
        show_system: false,
        progs: HashMap::new(),
        scanned: Instant::now(),
    };
    let _ = eframe::run_ui_native("pathdeck", options, move |ui, _| {
        ui.ctx().global_style_mut(|s| {
            s.spacing.item_spacing = egui::vec2(8.0, 8.0);
            s.spacing.button_padding = egui::vec2(12.0, 6.0);
        });
        // files may change from the tray or the shell: re-read every frame, repaint each second
        ui.ctx().request_repaint_after(Duration::from_secs(1));
        if st.scanned.elapsed() > Duration::from_secs(5) {
            st.progs.clear();
            st.scanned = Instant::now();
        }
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
        let bg = if resp.hovered() && !*on {
            ui.visuals().widgets.hovered.bg_fill
        } else {
            ui.visuals().widgets.inactive.bg_fill.lerp_to_gamma(ACCENT, t)
        };
        ui.painter().rect_filled(rect, r, bg);
        let x = egui::lerp((rect.left() + r)..=(rect.right() - r), t);
        ui.painter().circle_filled(egui::pos2(x, rect.center().y), r * 0.78, Color32::WHITE);
    }
    resp
}

/// Small up/down arrow button, drawn (the bundled font has no arrow glyphs). True when clicked.
fn arrow(ui: &mut egui::Ui, up: bool, enabled: bool) -> bool {
    let label = if up { "Move up" } else { "Move down" };
    let sense = if enabled { egui::Sense::click() } else { egui::Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(18.0, 15.0), sense);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, label));
    let color = match (enabled, resp.hovered()) {
        (false, _) => ui.visuals().weak_text_color().gamma_multiply(0.4),
        (true, true) => ACCENT,
        (true, false) => ui.visuals().text_color(),
    };
    let c = rect.center();
    let (tip, base) = if up { (-4.0, 3.0) } else { (4.0, -3.0) };
    let pts = vec![c + egui::vec2(0.0, tip), c + egui::vec2(5.0, base), c + egui::vec2(-5.0, base)];
    ui.painter().add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
    resp.on_hover_text(label).clicked()
}

/// Grip drawn as two columns of dots; drag it to move the card.
fn grip(ui: &mut egui::Ui) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(14.0, 30.0), egui::Sense::drag());
    let color = if resp.hovered() || resp.dragged() {
        ui.visuals().strong_text_color()
    } else {
        ui.visuals().weak_text_color()
    };
    for col in [-3.0, 3.0] {
        for row in [-8.0, 0.0, 8.0] {
            ui.painter().circle_filled(rect.center() + egui::vec2(col, row), 1.8, color);
        }
    }
    resp.on_hover_cursor(egui::CursorIcon::Grab)
        .on_hover_text("Drag to change priority")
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

/// "ffmpeg, ffprobe" from program file names: extensions dropped on Windows, capped.
fn short_list<'a>(names: impl IntoIterator<Item = &'a String>, cap: usize) -> String {
    let mut p: Vec<String> = names
        .into_iter()
        .map(|f| {
            if cfg!(windows) {
                f.rsplit_once('.').map_or(f.as_str(), |(s, _)| s)
            } else {
                f
            }
            .to_string()
        })
        .collect();
    p.sort();
    p.dedup();
    let more = p.len().saturating_sub(cap);
    p.truncate(cap);
    if more > 0 {
        p.push(format!("+{more} more"));
    }
    p.join(", ")
}

/// Everything a card needs to know about its place in the search order.
struct Ctx<'a> {
    cs: &'a [Card],
    rows: &'a [Row],
    hidden: &'a [Vec<(String, usize)>],
}

impl Ctx<'_> {
    /// Who a row is: your card's name, or "dir (System)" for a system path.
    fn who(&self, j: usize) -> String {
        let r = &self.rows[j];
        r.card
            .map_or_else(|| format!("{} ({})", r.dir, r.source), |i| self.cs[i].name.clone())
    }
}

fn window(ui: &mut egui::Ui, st: &mut State) {
    let mut result: Option<Result<String, String>> = None;
    let cs = cards();
    // search order and, for each row in it, which of its programs an earlier row wins
    let rows = search_order(&cs);
    let sets: Vec<HashSet<String>> = rows.iter().map(|r| st.programs(&r.dir).clone()).collect();
    let hidden = shadowed(&sets);
    let ctx = Ctx {
        cs: &cs,
        rows: &rows,
        hidden: &hidden,
    };

    ui.horizontal(|ui| {
        ui.label(RichText::new("pathdeck").size(26.0).strong().color(ACCENT));
        ui.label(RichText::new("PATH switcher").size(18.0).weak());
        ui.label(RichText::new(concat!("v", env!("CARGO_PKG_VERSION"))).small().weak());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label("Show system variables");
            switch(ui, &mut st.show_system, "Show system variables")
                .on_hover_text("List the environment variables that already exist (read-only)");
        });
    });
    let how = if cfg!(windows) {
        "Each folder is a variable; switched on, %NAME% goes at the front of your User PATH."
    } else {
        "Each folder is a variable; switched on, its folder goes at the front of PATH."
    };
    ui.label(
        RichText::new(format!(
            "{how} Switch any number on; higher cards win. Drag a card by its grip, or use the arrows, \
             to decide which ffmpeg runs. System variables and paths are never changed."
        ))
        .weak(),
    );
    ui.add_space(4.0);

    let footer = if cfg!(windows) { 120.0 } else { 60.0 };
    egui::ScrollArea::vertical()
        .max_height((ui.available_height() - footer).max(150.0))
        .auto_shrink([false, true])
        .show(ui, |ui| {
            if cs.is_empty() {
                ui.label(RichText::new("No folders yet. Add e.g. the bin folder of each ffmpeg build.").weak());
            }
            for i in 0..cs.len() {
                card(ui, st, &mut result, &ctx, i);
                ui.add_space(2.0);
            }
            let add = egui::Button::new(RichText::new("+ Add folder").strong().color(Color32::BLACK)).fill(ACCENT);
            if ui.add(add).clicked()
                && let Some(r) = add_folder()
            {
                result = Some(r);
            }
            if st.show_system {
                ui.add_space(14.0);
                system_vars(ui);
            }
        });

    if let Some(r) = result.take() {
        st.status = r;
    }
    match &st.status {
        Ok(s) if !s.is_empty() => {
            ui.label(RichText::new(s).color(ACCENT));
        }
        Err(e) => {
            ui.label(RichText::new(e).color(ERR));
        }
        _ => {}
    }
    footer_bar(ui, st);
}

/// Every environment variable that already exists, read-only, like the Windows dialog.
fn system_vars(ui: &mut egui::Ui) {
    let vars = predefined_vars();
    ui.label(RichText::new(format!("System variables ({})", vars.len())).size(16.0).strong());
    ui.label(RichText::new("Read-only: pathdeck never changes these.").weak().small());
    egui::Frame::new()
        .fill(ui.visuals().extreme_bg_color)
        .corner_radius(10)
        .inner_margin(egui::Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            egui::Grid::new("vars")
                .striped(true)
                .num_columns(3)
                .spacing([12.0, 3.0])
                .show(ui, |ui| {
                    for (name, value, source) in &vars {
                        // don't put tokens and passwords on screen
                        let upper = name.to_uppercase();
                        let secret = [
                            "TOKEN",
                            "SECRET",
                            "KEY",
                            "PASSWORD",
                            "PASS",
                            "AUTH",
                            "CREDENTIAL",
                            "COOKIE",
                            "SESSION",
                        ]
                        .iter()
                        .any(|s| upper.contains(s));
                        let value = if secret {
                            "****** (hidden, looks like a secret)"
                        } else {
                            value.as_str()
                        };
                        ui.label(RichText::new(name).monospace().size(12.0).strong());
                        ui.label(RichText::new(*source).small().weak());
                        // long values (PATH) wrap instead of widening the window
                        ui.add(egui::Label::new(RichText::new(value).monospace().size(12.0).weak()).wrap());
                        ui.end_row();
                    }
                });
        });
}

fn card(ui: &mut egui::Ui, st: &mut State, result: &mut Option<Result<String, String>>, ctx: &Ctx, i: usize) {
    let c = &ctx.cs[i];
    let mut on = c.on;
    let border = if on {
        ACCENT
    } else {
        ui.visuals().widgets.noninteractive.bg_stroke.color
    };
    let frame = egui::Frame::new()
        .fill(ui.visuals().faint_bg_color)
        .stroke(Stroke::new(if on { 1.5 } else { 1.0 }, border))
        .corner_radius(10)
        .inner_margin(egui::Margin::symmetric(10, 8));
    let mut dragging = false;
    let resp = frame
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let g = grip(ui);
                g.dnd_set_drag_payload(i);
                dragging = g.dragged();
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    let (up, down) = (arrow(ui, true, i > 0), arrow(ui, false, i + 1 < ctx.cs.len()));
                    if up || down {
                        move_entry(i, if up { i - 1 } else { i + 2 });
                        *result = Some(after_change().map(|_| String::new()));
                    }
                });
                let sw = switch(ui, &mut on, &c.name).on_hover_text(if on { "Click to disable" } else { "Click to activate" });
                if sw.changed() {
                    toggle(&c.name);
                    *result = Some(after_change().map(|_| format!("{} {}", c.name, if on { "on" } else { "off" })));
                }
                ui.add_space(4.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 3.0;
                    ui.horizontal(|ui| {
                        match &mut st.renaming {
                            Some((old, buf)) if *old == c.name => {
                                let r = ui.text_edit_singleline(buf);
                                if r.lost_focus() {
                                    let (old, buf) = st.renaming.take().unwrap();
                                    *result = Some(rename(&old, &buf).map(|_| String::new()));
                                } else {
                                    r.request_focus();
                                }
                            }
                            _ => {
                                let title = RichText::new(&c.name).size(16.0).strong().monospace();
                                ui.label(if on { title } else { title.color(ui.visuals().weak_text_color()) })
                                    .on_hover_text("Variable name. Rename to change it.");
                            }
                        }
                        if on {
                            pill(ui, "ACTIVE", ACCENT);
                        } else {
                            ui.label(RichText::new("disabled").small().weak());
                        }
                    });
                    let shown = if cfg!(windows) {
                        format!("= {}    (PATH uses {})", c.dir, var_ref(&c.name))
                    } else {
                        format!("= {}", c.dir)
                    };
                    ui.label(RichText::new(shown).monospace().size(12.0).weak());
                    card_programs(ui, st, ctx, i);
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Remove").clicked() {
                        *result = Some(remove_entry(&c.name).map(|_| format!("Removed {}", c.name)));
                    }
                    if ui.button("Rename").clicked() {
                        st.renaming = Some((c.name.clone(), c.name.clone()));
                    }
                });
            });
        })
        .response;

    if dragging {
        ui.painter().rect_filled(resp.rect, 10, Color32::from_black_alpha(90));
    }
    // drop target: show where the dragged card would land, move it on release
    if let (Some(pointer), Some(from)) = (ui.input(|inp| inp.pointer.interact_pos()), resp.dnd_hover_payload::<usize>()) {
        let above = pointer.y < resp.rect.center().y;
        let y = if above { resp.rect.top() - 4.0 } else { resp.rect.bottom() + 4.0 };
        if *from != i {
            ui.painter().hline(resp.rect.x_range(), y, Stroke::new(3.0, ACCENT));
        }
        if let Some(from) = resp.dnd_release_payload::<usize>() {
            move_entry(*from, if above { i } else { i + 1 });
            *result = Some(after_change().map(|_| String::new()));
        }
    }
}

/// Under a card: what it provides, and which of its programs an earlier PATH entry takes instead.
fn card_programs(ui: &mut egui::Ui, st: &mut State, ctx: &Ctx, i: usize) {
    let d = &ctx.cs[i].dir;
    if !std::path::Path::new(&real_dir(d)).is_dir() {
        ui.label(RichText::new("Folder missing").size(12.5).color(WARN));
        return;
    }
    let all = st.programs(d).clone();
    if all.is_empty() {
        ui.label(RichText::new("no programs").size(12.5).weak());
        return;
    }
    let Some(pos) = ctx.rows.iter().position(|r| r.card == Some(i)) else {
        ui.label(RichText::new(format!("has {}", short_list(&all, 6))).size(12.5).weak());
        return;
    };
    let lost = &ctx.hidden[pos];
    let used: Vec<&String> = all.iter().filter(|p| !lost.iter().any(|(l, _)| l == *p)).collect();
    if !used.is_empty() {
        ui.label(RichText::new(format!("uses: {}", short_list(used, 6))).size(12.5));
    }
    // group the lost programs by the entry that wins them
    let mut by: Vec<(usize, Vec<String>)> = Vec::new();
    for (p, j) in lost {
        match by.iter_mut().find(|(k, _)| k == j) {
            Some((_, v)) => v.push(p.clone()),
            None => by.push((*j, vec![p.clone()])),
        }
    }
    for (j, progs) in by {
        ui.label(
            RichText::new(format!("{}: taken by {} (higher up)", short_list(&progs, 6), ctx.who(j)))
                .size(12.5)
                .color(WARN),
        );
    }
}

fn footer_bar(ui: &mut egui::Ui, _st: &mut State) {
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
                        let apps: Vec<String> = read("apps")
                            .into_iter()
                            .filter(|l| l.split(' ').next() != Some(n.as_str()))
                            .collect();
                        write("apps", &apps);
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
                _st.status = win::set_autostart(auto).map(|_| String::new()).map_err(|e| e.to_string());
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
        RichText::new("Shells that source pathdeck.sh switch at their next prompt and show your active folders in the prompt.")
            .weak()
            .small(),
    );
}
