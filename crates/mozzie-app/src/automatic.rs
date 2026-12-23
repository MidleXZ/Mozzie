use super::*;
impl App {
    pub fn detect(&mut self) {
        if let Some(game) = self.run.game.clone() {
            match n::same_process(game.id) {
                Ok(false) => {
                    self.restore();
                    self.run = Run::default();
                    self.stopped = false;
                    self.detector = Default::default();
                    self.status = format!("Boost ended: {} exited.", game.name);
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
                .filter(|p| !mozzie_core::detection::ignored(&p.name, &self.library.ignore));
            let ready = self.detector.observe(
                candidate.as_ref().map(|p| p.id),
                self.detection_started.elapsed(),
            );
            if ready.is_some() {
                if let Some(game) = candidate {
                    self.recent.retain(|p| p.id != game.id);
                    self.recent.push(game.clone());
                    self.run = Run {
                        game: Some(game.clone()),
                        ..Default::default()
                    };
                    self.stopped = false;
                }
            }
        }
        if self.library.automatic_profile().is_some()
            && !self.stopped
            && !self.run.applied
            && self.journal.failures().is_empty()
        {
            if let Some(game) = self.run.game.clone() {
                match self.journal.apply_approved(&self.library.boost, &game) {
                    Ok(count) => {
                        self.run.applied = true;
                        self.status = format!("Boost started for {} ({count} changes).", game.name);
                    }
                    Err(e) => {
                        self.stopped = true;
                        self.status = format!("Boost failed: {e}");
                    }
                }
            }
        }
    }
    pub fn auto_controls(&mut self, ui: &mut Ui) {
        let mut on = self.library.auto_boost;
        if ui.toggle(&mut on, "Auto boost").changed() {
            if !on {
                self.library.auto_boost = false;
                self.restore();
            } else if self.library.accepted.as_ref() == Some(&self.library.boost) {
                self.library.auto_boost = true;
            } else {
                self.page = 2;
                self.status = "Choose your settings, then accept automatic boost.".into();
            }
            if let Err(e) = self.library.save() {
                self.library.auto_boost = false;
                self.status = e.to_string();
            }
        }
        if let Some(g) = self.run.game.clone() {
            ui.horizontal(|ui| {
                ui.label(&format!(
                    "Detected: {} ? {}",
                    g.name,
                    if self.run.applied {
                        "Boosting"
                    } else if self.library.auto_boost && !self.stopped {
                        "Waiting"
                    } else {
                        "Off"
                    }
                ));
                if !self.monitoring
                    && n::elevated().unwrap_or(false)
                    && ui.button("Start frame monitoring").clicked()
                {
                    match self.journal.start_monitor(&g) {
                        Ok(_) => self.monitoring = true,
                        Err(e) => self.status = format!("FPS unavailable: {e}"),
                    }
                }
                if ui.button("Stop boost").clicked() {
                    self.restore();
                }
                if ui.button("Not a game").clicked() {
                    self.ignore_game(&g.name);
                }
            });
        } else {
            ui.secondary("Waiting for a fullscreen game (5 seconds).");
        }
    }
    pub fn ignore_game(&mut self, name: &str) {
        if !mozzie_core::detection::ignored(name, &self.library.ignore) {
            self.library.ignore.push(name.into());
        }
        if self
            .run
            .game
            .as_ref()
            .is_some_and(|g| g.name.eq_ignore_ascii_case(name))
        {
            self.restore();
        }
        if let Err(e) = self.library.save() {
            self.status = e.to_string();
        }
    }
    pub fn ignore_settings(&mut self, ui: &mut Ui) {
        ui.subheading("Ignored applications");
        ui.text_edit(&mut self.ignore_input, "application.exe");
        if ui.button("Add executable name").clicked() {
            let name = self.ignore_input.trim().to_owned();
            if name.to_ascii_lowercase().ends_with(".exe") && !name.contains(['/', '\\']) {
                self.ignore_game(&name);
                self.ignore_input.clear();
            }
        }
        for name in self.library.ignore.clone() {
            ui.horizontal(|ui| {
                ui.label(&name);
                if ui.button("Remove").clicked() {
                    self.library.ignore.retain(|s| s != &name);
                    if let Err(e) = self.library.save() {
                        self.status = e.to_string();
                    }
                }
            });
        }
        ui.secondary("Detection works without admin. Frame monitoring requires ETW permissions, normally administrator or Performance Log Users access. When unavailable, boost still works and FPS stays blank.");
    }
    pub fn consent(&mut self, ui: &mut Ui) {
        ui.subheading("Automatic boost consent");
        ui.secondary("Only the enabled settings below will apply automatically to detected games.");
        let id = self.run.game.as_ref().map(|g| g.id);
        let current_priority = id
            .map(n::priority)
            .map(|v| format!("{v:?}"))
            .unwrap_or("Available when a game is detected".into());
        let current_affinity = id
            .map(n::affinity)
            .map(|v| format!("{v:?}"))
            .unwrap_or("Available when a game is detected".into());
        for line in [
            format!(
                "Power plan: {:?} ? {:?}",
                n::active_scheme(),
                self.library.boost.power
            ),
            format!(
                "Priority: {} ? {:?}",
                current_priority, self.library.boost.priority
            ),
            format!(
                "Physical cores: {} ? {}",
                current_affinity, self.library.boost.physical_cores
            ),
            format!(
                "Game Mode: {:?} ? {:?}",
                n::game_mode(),
                self.library.boost.game_mode
            ),
            format!(
                "1 ms timer: {:?} ? {}",
                n::timer_active(),
                self.library.boost.timer_1ms
            ),
        ] {
            ui.label(&line);
        }
        if ui
            .prominent_button("Accept and enable auto boost")
            .clicked()
        {
            self.library.accepted = Some(self.library.boost.clone());
            self.library.auto_boost = true;
            if let Err(e) = self.library.save() {
                self.library.auto_boost = false;
                self.library.accepted = None;
                self.status = e.to_string();
            } else {
                self.status = "Automatic boost consent saved.".into();
                self.page = 0;
            }
        }
    }
}

#[cfg(test)]
#[test]
#[ignore = "Opens a fullscreen fixture and requests a journaled timer period"]
fn fullscreen_exit_restores() -> n::NativeResult<()> {
    let root = std::path::PathBuf::from(std::env::var("APPDATA")?);
    assert!(root.ends_with("mozzie-auto-test"));
    let mut app = App::new()?;
    app.library.boost.timer_1ms = true;
    app.library.accepted = Some(app.library.boost.clone());
    app.library.auto_boost = true;
    let mut child =
        std::process::Command::new(std::env::var("MOZZIE_FULLSCREEN_FIXTURE")?).spawn()?;
    let id = n::identify(child.id())?;
    let started = Instant::now();
    loop {
        app.processes = n::processes()?;
        app.detect();
        if app.run.applied {
            break;
        }
        if started.elapsed() > Duration::from_secs(9) {
            let _ = child.wait();
            return Err("Fixture was not detected".into());
        }
        std::thread::sleep(Duration::from_secs(2));
    }
    assert!(started.elapsed() >= Duration::from_secs(5));
    assert_eq!(app.run.game.as_ref().unwrap().id, id);
    assert!(n::timer_active()?);
    assert!(app.journal.pending() > 0);
    child.wait()?;
    app.detect();
    assert!(!n::timer_active()?);
    assert_eq!(app.journal.pending(), 0);
    assert!(app.run.game.is_none());
    Ok(())
}
