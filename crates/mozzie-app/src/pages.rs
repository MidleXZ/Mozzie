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
impl App {
    fn approve(&mut self) -> bool {
        let p = &self.library.boost;
        let Some(g) = &self.run.game else {
            return false;
        };
        if p.changes(g.id).is_empty() {
            self.status = "Select at least one profile change first.".into();
            return false;
        }
        for change in description(p).lines() {
            if !confirm(
                "Apply manual change?",
                &format!(
                    "Apply {change} to {} (PID {})? Mozzie restores changes on exit.",
                    g.name, g.id.pid
                ),
            ) {
                return false;
            }
        }
        match self.journal.apply_approved(p, g) {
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
        let mut next = self.library.clone();
        let p = &mut next.boost;
        card(ui, |ui| {
            label(
                ui,
                if self.consenting {
                    "Automatic boost consent"
                } else {
                    "Global boost profile"
                },
                21.,
                TEXT,
            );
            ui.label("Choose the changes to apply to every detected game. Unchecked settings stay unchanged.");
            let mut plans = vec![
                (Plan::Balanced, "Balanced"),
                (Plan::HighPerformance, "High performance"),
            ];
            if p.power == Some(Plan::UltimatePerformance)
                || n::installed_schemes().is_ok_and(|v| {
                    v.iter()
                        .any(|g| g == n::PowerPlan::UltimatePerformance.guid())
                })
            {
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
        if next.boost != self.library.boost
            && (self.consenting
                || confirm(
                    "Save this profile edit?",
                    &format!(
                        "Current profile:\n{}\n\nNew profile:\n{}\n\nAutomatic boost will require fresh consent.",
                        description(&self.library.boost),description(&next.boost)
                    ),
                ))
        {
            next.accepted = None;
            next.auto_boost = false;
            if self.save_settings(next) {
                if self.run.applied {
                    self.undo();
                }
                self.status =
                    "Profile saved. Review settings before enabling automatic boost.".into();
            }
        }
        if self.consenting || !self.library.consent_valid() {
            card(ui, |ui| {
                label(ui, "Review automatic changes", 19., TEXT);
                ui.label("Current Windows values are shown below. The settings above apply until the game exits or you stop boost.");
                current_values(ui, self.run.game.as_ref().map(|g| g.id));
                if ui
                    .add_enabled(
                        self.library.boost != Profile::default(),
                        Button::new("Accept and enable auto boost"),
                    )
                    .clicked()
                {
                    let mut next = self.library.clone();
                    next.accepted = Some(next.boost.clone());
                    next.auto_boost = true;
                    if self.save_settings(next) {
                        self.consenting = false;
                        self.status = "Automatic boost enabled.".into();
                        self.page = 0;
                    }
                }
                if self.consenting && ui.button("Keep auto boost off").clicked() {
                    self.consenting = false;
                    self.page = 0;
                }
            });
        }
        if !self.consenting
            && self.run.game.is_some()
            && !self.run.applied
            && self.run.capture.is_none()
            && self.run.baseline.is_none()
            && ui.button("Apply profile manually").clicked()
        {
            self.approve();
        }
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
                if primary(ui, "Open dashboard") {
                    self.page = 0;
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
    if lines.is_empty() {
        return "Leave all settings unchanged".into();
    }
    lines.join("\n")
}

fn current_values(ui: &mut Ui, id: Option<n::ProcessId>) {
    let power = n::active_scheme().ok().map(|guid| {
        [
            n::PowerPlan::Balanced,
            n::PowerPlan::HighPerformance,
            n::PowerPlan::UltimatePerformance,
        ]
        .into_iter()
        .find(|plan| plan.guid().eq_ignore_ascii_case(&guid))
        .map_or(guid, |plan| format!("{plan:?}"))
    });
    let priority = id.and_then(|id| n::priority(id).ok()).map(|v| match v {
        0x20 => "Normal",
        0x8000 => "Above normal",
        0x80 => "High",
        0x40 => "Idle",
        0x4000 => "Below normal",
        0x100 => "Realtime (unsupported)",
        _ => "Unknown",
    });
    let affinity = id
        .and_then(|id| n::affinity(id).ok())
        .map(|mask| format!("{} logical processors (mask {mask:#X})", mask.count_ones()));
    let mode = n::game_mode().ok().map(|v| match v {
        1 => "On",
        0 => "Off",
        _ => "System default",
    });
    let timer = n::timer_active()
        .ok()
        .map(|on| if on { "Requested" } else { "Off" });
    let missing = if id.is_none() {
        "Available when a game is detected"
    } else {
        "Unavailable"
    };
    for (name, value) in [
        ("Power plan", power.as_deref().unwrap_or("Unavailable")),
        ("Process priority", priority.unwrap_or(missing)),
        (
            "Physical cores / affinity",
            affinity.as_deref().unwrap_or(missing),
        ),
        ("Game Mode", mode.unwrap_or("Unavailable")),
        ("Mozzie 1 ms timer", timer.unwrap_or("Unavailable")),
    ] {
        ui.label(format!("{name}: {value}"));
    }
}
