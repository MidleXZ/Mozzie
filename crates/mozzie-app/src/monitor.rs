use super::*;
use mozzie_core::audit;

impl App {
    pub fn sample(&mut self) {
        let processes = n::processes().unwrap_or_default();
        if let Ok(now) = n::cpu_sample() {
            if let Some(prev) = &self.cpu {
                self.cpu_use = audit::cpu_percent(prev, &now);
                let names = [
                    "chrome.exe",
                    "firefox.exe",
                    "msedge.exe",
                    "Spotify.exe",
                    "Discord.exe",
                    "Teams.exe",
                    "obs64.exe",
                    "OneDrive.exe",
                    "Code.exe",
                ]
                .map(str::to_owned);
                self.audit = audit::candidates(
                    (prev, &self.processes),
                    (&now, &processes),
                    &names,
                    self.run.game.as_ref().map_or(0, |g| g.id.pid),
                    5.,
                    512 * 1024 * 1024,
                )
                .iter()
                .map(|c| c.process.name.clone())
                .collect();
                self.audit.sort();
                self.audit.dedup();
            }
            self.cpu = Some(now);
        }
        self.processes = processes;
        self.sensor = match self.adapter.as_ref().map(|a| a.vendor) {
            Some(0x1002) => n::amd_readings(0).ok(),
            Some(0x10de) => n::nvidia_readings(0).ok(),
            _ => None,
        };
        self.gpu_use = self
            .sensor
            .as_ref()
            .filter(|s| s.utilization >= 0)
            .map(|s| s.utilization as f64);
        if self.run.game.is_none() {
            return;
        }
        if self.gpu_use.is_none() {
            let pid = self.run.game.as_ref().map_or(0, |g| g.id.pid);
            let engines = n::gpu_engines(pid).unwrap_or_default();
            self.gpu_use = engines
                .iter()
                .filter_map(|v| {
                    let old = self.gpu_prev.iter().find(|p| p.name == v.name)?;
                    let dt = v.timestamp_100ns.checked_sub(old.timestamp_100ns)?;
                    if dt == 0 {
                        return None;
                    }
                    Some(
                        (100.0 * v.busy_100ns.checked_sub(old.busy_100ns)? as f64 / dt as f64)
                            .min(100.),
                    )
                })
                .reduce(f64::max);
            self.gpu_prev = engines;
        }
        let batch = match n::poll_frames() {
            Ok(b) => b,
            Err(e) => {
                self.restore();
                self.status = format!("Monitoring ended. {e}");
                return;
            }
        };
        self.run.loss = batch.dropped;
        if self.run.chain.is_none() {
            let mut counts = std::collections::HashMap::new();
            for frame in &batch.frames {
                *counts.entry(frame.swap_chain).or_insert(0usize) += 1;
            }
            self.run.chain = counts.into_iter().max_by_key(|p| p.1).map(|p| p.0);
        }
        if let Some(chain) = self.run.chain {
            self.run.samples.ingest(&batch, chain);
            if let Some(cpu) = &self.cpu {
                self.run.samples.expire(cpu.ticks);
            }
        }
        if let Some(c) = &mut self.run.capture {
            match c.ingest(&batch) {
                Ok(Some(m)) => {
                    self.run.capture = None;
                    if let Some(b) = self.run.baseline.take() {
                        self.run.result = Some(b.compare(m));
                        self.status = "Both captures complete.".into();
                    } else {
                        self.run.baseline = Some(Baseline::finish(m));
                        self.status =
                            "Baseline complete. Review the profile before the second run.".into();
                    }
                }
                Err(e) => {
                    self.run.capture = None;
                    self.status = e.into();
                }
                Ok(None) => {}
            }
        }
    }

    pub fn dashboard(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            if let Some(game) = &self.run.game {
                label(ui, &game.name, 18., TEXT);
                if ui.button("Stop and restore").clicked() {
                    self.restore();
                }
            } else {
                if primary(ui, "Select game") {
                    self.page = 1;
                }
                label(
                    ui,
                    "Choose a running game to begin monitoring.",
                    16.,
                    TEXT_MUTED,
                );
            }
        });
        let values = self.run.samples.frame_times_ms();
        let metrics = mozzie_core::stats::summarize(&values);
        let show = |m: Option<f64>| m.map_or("—".into(), |n| format!("{n:.1}"));
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(166.);
                    label(ui, "Average FPS", 16., TEXT_MUTED);
                    label(ui, show(metrics.map(|m| m.average_fps)), 52., JADE);
                    for (title, v) in [
                        ("1% low", metrics.map(|m| m.low_1)),
                        ("0.1% low", metrics.map(|m| m.low_01)),
                    ] {
                        ui.horizontal(|ui| {
                            label(ui, title, 15., TEXT_MUTED);
                            label(ui, show(v), 18., TEXT);
                        });
                    }
                });
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        label(ui, "Frame time  ·  ms", 17., BLUE_SOFT);
                        label(ui, "—  1% low", 14., JADE_LIGHT);
                    });
                    let (r, _) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 148.), Sense::hover());
                    let p = ui.painter();
                    for n in 0..=4 {
                        let y = r.top() + r.height() * n as f32 / 4.;
                        p.line_segment([pos2(r.left(), y), pos2(r.right(), y)], (1., BORDER));
                    }
                    if values.is_empty() {
                        p.text(
                            r.center(),
                            Align2::CENTER_CENTER,
                            if self.run.game.is_some() {
                                "Waiting for Present events"
                            } else {
                                "No frame data yet"
                            },
                            FontId::proportional(16.),
                            TEXT_MUTED,
                        );
                    } else {
                        let max = values.iter().copied().fold(16.67, f64::max) * 1.1;
                        let y = |v: f64| r.bottom() - r.height() * (v / max) as f32;
                        let mut elapsed = 0.;
                        let mut points = Vec::new();
                        for v in values.iter().rev() {
                            points.push(pos2(
                                r.right() - r.width() * (elapsed / 60000.) as f32,
                                y(*v),
                            ));
                            elapsed += v;
                        }
                        p.add(Shape::line(points, Stroke::new(1.6, BLUE)));
                        if let Some(m) = metrics {
                            let low = y(1000. / m.low_1);
                            p.line_segment(
                                [pos2(r.left(), low), pos2(r.right(), low)],
                                (1.5, JADE),
                            );
                        }
                    }
                    ui.horizontal(|ui| {
                        label(ui, "60 s ago", 13., TEXT_MUTED);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            label(ui, "Now", 13., TEXT_MUTED)
                        });
                    });
                });
            });
        });
        let temp = self
            .sensor
            .as_ref()
            .map(|s| s.temperature_c)
            .filter(|&v| v >= 0);
        let clock = self
            .sensor
            .as_ref()
            .map(|s| s.clock_mhz)
            .filter(|&v| v >= 0);
        ui.columns(4, |cols| {
            for (col, (title, value, unit)) in cols.iter_mut().zip([
                ("CPU usage", self.cpu_use, "%"),
                ("GPU usage", self.gpu_use, "%"),
                ("GPU temp", temp.map(f64::from), "°C"),
                ("GPU clock", clock.map(f64::from), "MHz"),
            ]) {
                card(col, |ui| {
                    label(ui, title, 15., TEXT_MUTED);
                    let val = value.map_or("—".into(), |v| format!("{v:.0} {unit}"));
                    if self.motion && ui.input(|i| i.focused) {
                        let a = ui.ctx().animate_value_with_time(
                            Id::unique(title),
                            value.unwrap_or_default() as f32,
                            0.18,
                        );
                        if (a - value.unwrap_or_default() as f32).abs() > 0.1 {
                            ui.set_opacity(0.85);
                        }
                    }
                    label(ui, val, 23., TEXT);
                });
            }
        });
        card(ui, |ui| {
            label(ui, "Bottleneck diagnosis", 19., TEXT);
            label(ui, mozzie_core::diagnosis::advice(None), 16., TEXT_MUTED);
            if self.run.loss > 0 {
                label(
                    ui,
                    format!("!  {} ETW events or buffers lost", self.run.loss),
                    15.,
                    WARN,
                );
            }
        });
    }
}
