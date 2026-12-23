use super::*;
use mozzie_core::profiles::{Level, Plan};
fn choose<T: Copy + PartialEq>(
    ui: &mut Ui,
    title: &str,
    field: &mut Option<T>,
    options: &[(T, &str)],
) {
    let mut labels = vec!["Leave unchanged"];
    labels.extend(options.iter().map(|(_, name)| *name));
    let mut index = options
        .iter()
        .position(|(v, _)| Some(*v) == *field)
        .map_or(0, |i| i + 1);
    ui.horizontal(|ui| {
        ui.vertical(155., |ui| {
            ui.label(title);
        });
        if ComboBox::new(&mut index, &labels).width(240.).show(ui) {
            *field = index.checked_sub(1).map(|i| options[i].0);
        }
    });
}
impl App {
    pub fn games(&mut self, ui: &mut Ui) {
        if let Some(g) = self.run.game.clone() {
            ui.heading(&format!("Current game: {}", g.name));
        }
        for game in self.recent.clone() {
            ui.horizontal(|ui| {
                ui.label(&game.name);
                if ui.button("Not a game").clicked() {
                    self.ignore_game(&game.name);
                }
            });
        }
        if self.recent.is_empty() {
            ui.secondary("Waiting for a fullscreen game.");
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
        match self.journal.apply_approved(&self.library.boost, g) {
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
        let previous = self.library.boost.clone();
        let p = &mut self.library.boost;
        card(ui, |ui| {
            label(ui, "Global boost profile", 21., TEXT);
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
        if self.library.boost != previous {
            if confirm(
                "Change global boost profile?",
                &description(&self.library.boost),
            ) {
                self.library.accepted = None;
                self.library.auto_boost = false;
                self.restore();
                if let Err(e) = self.library.save() {
                    self.status = e.to_string();
                }
            } else {
                self.library.boost = previous;
            }
        }
        self.consent(ui);
    }
    pub fn benchmark(&mut self, ui: &mut Ui) {
        card(ui, |ui| {
            label(ui, "Compare two 60-second runs", 21., TEXT);
            label(ui,"Repeat the same scene and camera path. Start with the profile off, then approve the changes for the second capture.",16.,TEXT_MUTED);
            if let Some(c) = &self.run.result {
                ui.grid(2, 12., |col, i| {
                    let (title, m) = [("Before", c.before), ("After", c.after)][i];
                    card(col, |ui| {
                        label(ui, title, 18., BLUE_SOFT);
                        label(ui, format!("{:.1} FPS", m.average_fps), 30., TEXT);
                        label(ui, format!("1% low   {:.1} FPS", m.low_1), 16., TEXT_MUTED);
                    });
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
