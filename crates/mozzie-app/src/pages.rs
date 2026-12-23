use super::*;
use mozzie_core::profiles::{Level, Plan};
fn choose<T: Copy + PartialEq>(
    ui: &mut Ui,
    title: &str,
    field: &mut Option<T>,
    options: &[(T, &str)],
) {
    ui.horizontal(|ui| {
        ui.add_sized([148., 32.], Label::new(title));
        ComboBox::from_id_salt(title)
            .width(235.)
            .selected_text(
                options
                    .iter()
                    .find(|(v, _)| Some(*v) == *field)
                    .map_or("Leave unchanged", |v| v.1),
            )
            .show_ui(ui, |ui| {
                ui.selectable_value(field, None, "Leave unchanged");
                for &(v, t) in options {
                    ui.selectable_value(field, Some(v), t);
                }
            });
    });
}
fn name(p: &Profile) -> String {
    p.executable
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}
impl App {
    pub fn games(&mut self, ui: &mut Ui) {
        if let Some(path) = primary(ui, "+  Add game")
            .then(|| {
                rfd::FileDialog::new()
                    .add_filter("Windows application", &["exe"])
                    .pick_file()
            })
            .flatten()
        {
            self.library.games.push(Profile {
                executable: path,
                ..Default::default()
            });
            if let Err(e) = self.library.save() {
                self.library.games.pop();
                self.status = e.to_string();
            } else {
                self.selected = self.library.games.len() - 1;
                self.status = "Game added.".into();
            }
        }
        if self.library.games.is_empty() {
            card(ui, |ui| {
                label(ui, "Your library is empty", 22., TEXT);
                label(ui,"Add a game executable. Mozzie will look for its name among running applications.",16.,TEXT_MUTED);
            });
        }
        for (i, p) in self.library.games.iter().enumerate() {
            card(ui, |ui| {
                label(ui, name(p), 20., TEXT);
                label(ui, p.executable.display().to_string(), 14., TEXT_MUTED);
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add_enabled(self.run.game.is_none(), Button::new("Edit profile"))
                        .clicked()
                    {
                        self.selected = i;
                        self.page = 2;
                    }
                    let mut found = false;
                    for game in self.processes.iter().filter(|g| p.matches(&g.name)) {
                        found = true;
                        if ui
                            .add_enabled(
                                self.run.game.is_none(),
                                Button::new(format!("Monitor PID {}", game.id.pid)),
                            )
                            .clicked()
                        {
                            match self.journal.start_monitor(game) {
                                Ok(true) => {
                                    self.selected = i;
                                    self.run = Run {
                                        game: Some(game.clone()),
                                        ..Default::default()
                                    };
                                    self.page = 0;
                                    self.status.clear();
                                    for app in self.processes.iter().filter(|app|
                                        app.id != game.id && app.id.pid != std::process::id() &&
                                        self.audit.contains(&app.name) && p.close_suggestions.contains(&app.name)) {
                                        if confirm("Close a background window?", &format!("Ask {} (PID {}) to close its main window? Save your work first.",app.name,app.id.pid)) {
                                            if let Err(e)=n::request_window_close(app.id){self.status=e.to_string();}
                                        }
                                    }
                                }
                                Ok(false) => self.status = "Trace already active.".into(),
                                Err(e) => self.status = e.to_string(),
                            }
                        }
                    }
                    if !found {
                        label(ui, "Not running", 15., TEXT_MUTED);
                    }
                });
            });
        }
    }
    fn approve(&mut self) -> bool {
        let (Some(p), Some(g)) = (self.profile(), &self.run.game) else {
            return false;
        };
        if p.changes(g.id).is_empty() {
            self.status = "Select at least one profile change first.".into();
            return false;
        }
        let summary=format!("Apply to {} (PID {})?\n\n{}\n\nMozzie will record previous values and restore them when monitoring ends.",g.name,g.id.pid,description(p));
        if !confirm("Apply profile", &summary) {
            return false;
        }
        match self
            .journal
            .apply_approved(&self.library.games[self.selected], g)
        {
            Ok(n) => {
                self.run.applied = true;
                self.status = format!("Applied {n} changes.");
                true
            }
            Err(e) => {
                self.status = e.to_string();
                false
            }
        }
    }
    pub fn profiles(&mut self, ui: &mut Ui) {
        if self.library.games.is_empty() {
            if primary(ui, "Choose a game") {
                self.page = 1;
            }
            return;
        }
        if self.run.game.is_none() {
            ComboBox::from_id_salt("profile")
                .selected_text(name(&self.library.games[self.selected]))
                .show_ui(ui, |ui| {
                    for (i, g) in self.library.games.iter().enumerate() {
                        ui.selectable_value(&mut self.selected, i, name(g));
                    }
                });
        }
        let p = &mut self.library.games[self.selected];
        card(ui, |ui| {
            label(ui, name(p), 21., TEXT);
            let mut plans = vec![
                (Plan::Balanced, "Balanced"),
                (Plan::HighPerformance, "High performance"),
            ];
            if n::installed_schemes().is_ok_and(|v| {
                v.iter()
                    .any(|g| g == n::PowerPlan::UltimatePerformance.guid())
            }) {
                plans.push((Plan::UltimatePerformance, "Ultimate performance"));
            }
            choose(ui, "Power plan", &mut p.power, &plans);
            choose(
                ui,
                "Process priority",
                &mut p.priority,
                &[
                    (Level::Normal, "Normal"),
                    (Level::AboveNormal, "Above normal"),
                    (Level::High, "High"),
                ],
            );
            choose(
                ui,
                "Game Mode",
                &mut p.game_mode,
                &[(true, "On"), (false, "Off")],
            );
            ui.checkbox(
                &mut p.physical_cores,
                "Use one logical processor per physical core",
            );
            ui.checkbox(&mut p.timer_1ms, "Request 1 ms timer resolution");
        });
        card(ui, |ui| {
            label(ui, "Background apps", 19., TEXT);
            label(
                ui,
                "Optional apps above 5% CPU or 512 MB RAM. Selected apps require confirmation.",
                15.,
                TEXT_MUTED,
            );
            let mut apps = self.audit.clone();
            apps.extend(p.close_suggestions.clone());
            apps.sort();
            apps.dedup();
            if apps.is_empty() {
                label(ui, "No matching apps detected.", 15., TEXT_MUTED);
            }
            for app in apps {
                let mut checked = p.close_suggestions.contains(&app);
                if ui
                    .checkbox(&mut checked, format!("Close {app} when the game starts"))
                    .changed()
                {
                    p.close_suggestions.retain(|s| s != &app);
                    if checked {
                        p.close_suggestions.push(app);
                    }
                }
            }
        });
        ui.horizontal(|ui| {
            if primary(ui, "Save profile") {
                self.status = match self.library.save() {
                    Ok(()) => "Profile saved.".into(),
                    Err(e) => e.to_string(),
                };
            }
            if ui
                .add_enabled(
                    self.run.game.is_some()
                        && !self.run.applied
                        && self.run.capture.is_none()
                        && self.run.baseline.is_none(),
                    Button::new("Apply profile"),
                )
                .clicked()
            {
                self.approve();
            }
        });
    }
    pub fn benchmark(&mut self, ui: &mut Ui) {
        card(ui, |ui| {
            label(ui, "Compare two 60-second runs", 21., TEXT);
            label(ui,"Repeat the same scene and camera path. Start with the profile off, then approve the changes for the second capture.",16.,TEXT_MUTED);
            if let Some(c) = &self.run.result {
                ui.columns(2, |cols| {
                    for (col, (title, m)) in cols
                        .iter_mut()
                        .zip([("Before", c.before), ("After", c.after)])
                    {
                        card(col, |ui| {
                            label(ui, title, 18., BLUE_SOFT);
                            label(ui, format!("{:.1} FPS", m.average_fps), 30., TEXT);
                            label(ui, format!("1% low   {:.1} FPS", m.low_1), 16., TEXT_MUTED);
                        });
                    }
                });
                label(
                    ui,
                    format!(
                        "Average  {:+.1} FPS     •     1% low  {:+.1} FPS",
                        c.average_delta, c.low_delta
                    ),
                    18.,
                    TEXT,
                );
                label(ui, mozzie_core::benchmark::LABEL, 14., TEXT_MUTED);
            } else if self.run.capture.is_some() {
                label(
                    ui,
                    "Recording • Waiting for 60 seconds of frame data",
                    16.,
                    JADE_LIGHT,
                );
                if ui.button("Cancel and restore").clicked() {
                    self.restore();
                }
            } else if let Some(chain) = self.run.chain {
                let after = self.run.baseline.is_some();
                if self.run.applied && !after {
                    label(
                        ui,
                        "Stop and restore, then monitor again to start a baseline.",
                        16.,
                        WARN,
                    );
                } else if primary(
                    ui,
                    if after {
                        "Review profile and capture after"
                    } else {
                        "Capture baseline"
                    },
                ) && (!after || self.run.applied || self.approve())
                {
                    match n::cpu_sample() {
                        Ok(now) => {
                            self.run.capture =
                                Some(Capture::new(chain, now.frequency, now.ticks, self.run.loss))
                        }
                        Err(e) => self.status = e.to_string(),
                    }
                }
            } else {
                label(
                    ui,
                    "Monitor a game and wait for frame data first.",
                    16.,
                    TEXT_MUTED,
                );
                if primary(ui, "Open games") {
                    self.page = 1;
                }
            }
        });
    }
}
fn description(p: &Profile) -> String {
    let mut lines = Vec::new();
    if let Some(v) = p.power {
        lines.push(match v {
            Plan::Balanced => "Balanced power",
            Plan::HighPerformance => "High performance power",
            Plan::UltimatePerformance => "Ultimate performance power",
        });
    }
    if let Some(v) = p.priority {
        lines.push(match v {
            Level::Normal => "Normal priority",
            Level::AboveNormal => "Above normal priority",
            Level::High => "High priority",
        });
    }
    if let Some(v) = p.game_mode {
        lines.push(if v { "Game Mode on" } else { "Game Mode off" });
    }
    if p.physical_cores {
        lines.push("Physical cores only");
    }
    if p.timer_1ms {
        lines.push("1 ms timer request");
    }
    lines.join("\n")
}
