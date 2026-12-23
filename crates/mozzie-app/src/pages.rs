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
fn fallback(profile: &Profile, missing: &n::MissingPlan) -> Option<Profile> {
    let mut remaining = profile.clone();
    remaining.power = None;
    let apply = "Apply other changes";
    let result = rfd::MessageDialog::new()
        .set_title("Power plan unavailable")
        .set_description(format!("{missing}\n\nApply the other changes for this boost only? Your saved profile will stay unchanged.\n\n{}",description(&remaining)))
        .set_buttons(rfd::MessageButtons::OkCancelCustom(apply.into(), "Cancel boost".into()))
        .show();
    let accepted = result == rfd::MessageDialogResult::Ok
        || result == rfd::MessageDialogResult::Custom(apply.into());
    (accepted && remaining != Profile::default()).then_some(remaining)
}

pub(super) fn apply_boost(
    journal: &mut Journal,
    profile: &Profile,
    game: &n::ForegroundGame,
    manual: bool,
) -> n::NativeResult<Option<usize>> {
    let mut approved = profile.clone();
    if manual {
        if let Some(plan) = approved.power {
            if plan.find(&n::installed_schemes()?).is_none() {
                let Some(rest) = fallback(&approved, &n::MissingPlan(plan)) else {
                    return Ok(None);
                };
                approved = rest;
            }
        }
        for change in description(&approved).lines() {
            if !confirm(
                "Apply manual change?",
                &format!(
                    "Apply {change} to {} (PID {})? Mozzie restores changes on exit.",
                    game.name, game.id.pid
                ),
            ) {
                return Ok(None);
            }
        }
    }
    match journal.apply_approved(&approved, game) {
        Ok(count) => Ok(Some(count)),
        Err(error) => {
            let Some(missing) = error.downcast_ref::<n::MissingPlan>() else {
                return Err(error);
            };
            let Some(rest) = fallback(&approved, missing) else {
                return Ok(None);
            };
            journal.apply_approved(&rest, game).map(Some)
        }
    }
}

impl App {
    fn create_ultimate(&mut self) -> n::NativeResult<()> {
        let elevate = !n::can_create_scheme()?;
        let access = if elevate {
            "Windows requires administrator rights. Allow a UAC prompt for this powercfg action only?"
        } else {
            "Run powercfg with your current permissions?"
        };
        if confirm("Create Ultimate Performance?", &format!("{access}\n\nMozzie will duplicate the Ultimate Performance template without activating it. Restore all, game exit or Mozzie exit removes the copy.")) {
            self.status = self.journal.create_ultimate_approved(elevate)?;
        }
        Ok(())
    }

    fn approve(&mut self) -> bool {
        let p = &self.library.boost;
        let Some(g) = &self.run.game else {
            return false;
        };
        if p.changes(g.id).is_empty() {
            self.status = "Select at least one profile change first.".into();
            return false;
        }
        match apply_boost(&mut self.journal, p, g, true) {
            Ok(None) => {
                self.status = "Boost cancelled. No changes applied.".into();
                false
            }
            Ok(Some(n)) => {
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
            ui.subheading("Power plan");
            ui.radio(&mut p.power, None, "Leave unchanged");
            match n::installed_schemes() {
                Ok(schemes) => {
                    for plan in Plan::ALL {
                        if plan.find(&schemes).is_some() {
                            ui.radio(&mut p.power, Some(plan), plan.name());
                        } else {
                            let title = format!("{} - Not available on this PC", plan.name());
                            ui.add_enabled(false, |ui| ui.radio(&mut p.power, Some(plan), &title));
                        }
                    }
                    if Plan::UltimatePerformance.find(&schemes).is_none()
                        && ui.button("Create Ultimate Performance").clicked()
                    {
                        if let Err(e) = self.create_ultimate() {
                            self.status = e.to_string();
                        }
                        ui.ctx.request_relayout();
                    }
                }
                Err(e) => {
                    ui.secondary(&format!("Power plans unavailable: {e}"));
                }
            }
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
                    .add_enabled(self.library.boost != Profile::default(), |ui| {
                        ui.prominent_button("Accept and enable auto boost")
                    })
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
    let power = n::active_scheme().ok().and_then(|guid| {
        n::installed_schemes()
            .ok()?
            .into_iter()
            .find(|s| s.guid == guid)
            .map(|s| s.name)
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
        ui.label(&format!("{name}: {value}"));
    }
}
