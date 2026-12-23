use super::*;
use mozzie_core::detection::ignored;

impl App {
    pub fn detect(&mut self) {
        self.stopped
            .retain_running(|id| n::same_process(id).unwrap_or(true));
        if let Some(game) = &self.run.game {
            match n::same_process(game.id) {
                Ok(false) => {
                    let name = game.name.clone();
                    let applied = self.run.applied;
                    self.undo();
                    self.run.game = None;
                    if self.journal.failures().is_empty() {
                        self.status = if applied {
                            format!("Boost ended for {name}. Changes restored.")
                        } else {
                            format!("{name} exited.")
                        };
                    }
                }
                Err(e) => {
                    self.status = e.to_string();
                    return;
                }
                Ok(true) => {}
            }
        }
        if self.run.game.is_none() {
            let candidate = n::foreground_game()
                .ok()
                .filter(|game| game.id.pid != 0)
                .filter(|p| !ignored(&p.name, &self.library.ignore));
            if self
                .detector
                .observe(candidate.as_ref().map(|p| p.id), self.origin.elapsed())
                .is_none()
            {
                return;
            }
            self.detector = Default::default();
            if let Some(game) = candidate {
                self.recent
                    .retain(|p| !p.name.eq_ignore_ascii_case(&game.name));
                self.recent.insert(0, game.clone());
                self.run.game = Some(game);
            }
        }
        let (Some(game), Some(profile)) = (&self.run.game, self.library.automatic_profile()) else {
            return;
        };
        if self.stopped.contains(game.id)
            || self.run.applied
            || !self.journal.failures().is_empty()
            || self.run.capture.is_some()
            || self.run.baseline.is_some()
        {
            return;
        }
        match self.journal.apply_approved(profile, game) {
            Ok(count) => {
                self.run.applied = true;
                self.status = format!("Boost started for {} ({count} changes).", game.name);
            }
            Err(e) => {
                self.stopped.stop(game.id);
                self.status = format!("Boost failed. {e}");
            }
        }
    }

    pub fn save_settings(&mut self, next: Library) -> bool {
        if let Err(e) = next.save() {
            self.status = format!("Settings were not saved. {e}");
            return false;
        }
        self.library = next;
        true
    }

    pub fn auto_controls(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            let mut on = self.library.auto_boost;
            if ui.toggle_value(&mut on, "Auto boost").changed() {
                if on && !self.library.consent_valid() {
                    self.consenting = true;
                    self.page = 2;
                } else {
                    let mut next = self.library.clone();
                    next.auto_boost = on;
                    if !on {
                        // A disk error must never prevent a requested stop.
                        self.library.auto_boost = false;
                        if self.run.applied {
                            self.undo();
                        }
                    }
                    self.save_settings(next);
                }
            }
            let Some(game) = self.run.game.clone() else {
                ui.label(if self.library.auto_boost {
                    "Waiting for a fullscreen game"
                } else {
                    "Off | Waiting for a fullscreen game"
                });
                return;
            };
            let state = if self.run.applied {
                "Boosting"
            } else if self.stopped.contains(game.id) || self.library.automatic_profile().is_none() {
                "Off"
            } else {
                "Waiting"
            };
            label(
                ui,
                format!("Detected: {}  |  {state}", game.name),
                18.,
                TEXT,
            );
            if self.run.applied && ui.button("Stop boost").clicked() {
                self.restore();
            }
            if ui.button("Not a game").clicked() {
                self.ignore_game(&game.name);
                return;
            }
            if self.elevated && !self.monitoring && ui.button("Start frame monitoring").clicked() {
                match self.journal.start_monitor(&game) {
                    Ok(_) => self.monitoring = true,
                    Err(e) => self.status = format!("FPS unavailable. {e}"),
                }
            }
        });
    }

    fn ignore_game(&mut self, name: &str) {
        let mut next = self.library.clone();
        if !ignored(name, &next.ignore) {
            next.ignore.push(name.into());
        }
        let current = self
            .run
            .game
            .as_ref()
            .is_some_and(|g| g.name.eq_ignore_ascii_case(name));
        if current {
            self.restore();
            self.run.game = None;
        }
        self.detector = Default::default();
        if self.save_settings(next) {
            self.recent.retain(|p| !p.name.eq_ignore_ascii_case(name));
        }
    }

    pub fn games(&mut self, ui: &mut Ui) {
        if let Some(game) = self.run.game.clone() {
            ui.horizontal(|ui| {
                label(ui, format!("Current game: {}", game.name), 20., TEXT);
                if ui.button("Not a game").clicked() {
                    self.ignore_game(&game.name);
                }
            });
        } else {
            ui.label("Waiting for a game to stay fullscreen for five seconds.");
        }
        ui.heading("Recent games this session");
        for game in self.recent.clone() {
            if self.run.game.as_ref().is_some_and(|g| g.id == game.id) {
                continue;
            }
            ui.horizontal(|ui| {
                ui.label(&game.name);
                if ui.button("Not a game").clicked() {
                    self.ignore_game(&game.name);
                }
            });
        }
    }

    pub fn ignore_settings(&mut self, ui: &mut Ui) {
        ui.label("Frame monitoring needs administrator access to ETW. Detection and boost work without it. FPS stays blank until monitoring starts.");
        ui.heading("Ignored applications");
        ui.horizontal(|ui| {
            ui.add(TextEdit::singleline(&mut self.ignore_input).hint_text("application.exe"));
            let name = self.ignore_input.trim().to_owned();
            if ui
                .add_enabled(
                    name.len() > 4
                        && name.to_ascii_lowercase().ends_with(".exe")
                        && !name.contains(['/', '\\', ':']),
                    Button::new("Add"),
                )
                .clicked()
            {
                self.ignore_game(&name);
                self.ignore_input.clear();
            }
        });
        for name in self.library.ignore.clone() {
            ui.horizontal(|ui| {
                if ui.button("Remove").clicked() {
                    let mut next = self.library.clone();
                    next.ignore.retain(|s| !s.eq_ignore_ascii_case(&name));
                    self.save_settings(next);
                }
                ui.label(name);
            });
        }
    }
}

#[cfg(test)]
#[test]
#[ignore = "Opens a fullscreen fixture and requests a journaled timer period"]
fn fullscreen_exit_restores() -> n::NativeResult<()> {
    let root = std::path::PathBuf::from(std::env::var("APPDATA")?);
    assert!(root.ends_with("mozzie-auto-test"));
    assert!(!root.join("Mozzie/journal.json").exists());
    assert!(!root.join("Mozzie/profiles.toml").exists());
    let mut app = App::new()?;
    app.library.boost.timer_1ms = true;
    app.library.accepted = Some(app.library.boost.clone());
    app.library.auto_boost = false;
    let mut child =
        std::process::Command::new(std::env::var("MOZZIE_FULLSCREEN_FIXTURE")?).spawn()?;
    let id = n::identify(child.id())?;
    let started = Instant::now();
    loop {
        if n::foreground_game()?.id == id {
            app.detect();
        } else {
            app.detector = Default::default();
        }
        if app.run.game.is_some() {
            break;
        }
        if started.elapsed() > Duration::from_secs(42) {
            let _ = child.wait();
            return Err("Fixture was not detected".into());
        }
        std::thread::sleep(Duration::from_secs(2));
    }
    assert!(started.elapsed() >= Duration::from_secs(5));
    assert_eq!(app.run.game.as_ref().unwrap().id, id);
    assert!(!app.run.applied);
    assert!(!n::timer_active()?);
    app.library.auto_boost = true;
    app.detect();
    assert!(app.run.applied);
    assert!(n::timer_active()?);
    assert!(app.journal.pending() > 0);
    let boosted = Instant::now();
    while n::foreground_game()?.id == id && boosted.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(100));
    }
    assert_ne!(n::foreground_game()?.id, id);
    app.detect();
    assert!(app.run.applied && n::timer_active()?);
    assert!(child.wait()?.success());
    app.detect();
    assert!(!n::timer_active()?);
    assert_eq!(app.journal.pending(), 0);
    assert!(app.run.game.is_none());
    Ok(())
}
