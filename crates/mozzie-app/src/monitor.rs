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
        if !self.monitoring {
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
                self.monitoring = false;
                self.status = format!("FPS unavailable. {e}");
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
        self.auto_controls(ui);
        ui.space(8.);
        let values = self.run.samples.frame_times_ms();
        let metrics = mozzie_core::stats::summarize(&values);
        let show = |m: Option<f64>| m.map_or("—".into(), |n| format!("{n:.1}"));
        card(ui, |ui| {
            let width = ui.available_width();
            ui.horizontal(|ui| {
                ui.vertical(160., |ui| {
                    ui.secondary("Average FPS");
                    label(ui, show(metrics.map(|m| m.average_fps)), 52., JADE_LIGHT);
                    ui.label(&format!("1% low     {}", show(metrics.map(|m| m.low_1))));
                    ui.label(&format!("0.1% low  {}", show(metrics.map(|m| m.low_01))));
                });
                ui.vertical(width - 184., |ui| {
                    ui.horizontal(|ui| {
                        label(ui, "Frame time  ·  ms", 17., BLUE_SOFT);
                        label(ui, "—  1% low", 14., JADE_LIGHT);
                    });
                    let r = ui.allocate(vec2(ui.available_width(), 144.));
                    let mut p = ui.painter();
                    for i in 0..=4 {
                        let y = r.min.y + r.height() * i as f32 / 4.;
                        p.line(vec2(r.min.x, y), vec2(r.max.x, y), 1., BLUE_SOFT.fade(0.24));
                    }
                    if let Some(m) = metrics {
                        let max = values.iter().copied().fold(16.67, f64::max) * 1.1;
                        let y = |v: f64| r.max.y - r.height() * (v / max) as f32;
                        let mut elapsed = 0.;
                        let mut last = None;
                        for v in values.iter().rev() {
                            let pt = vec2(r.max.x - r.width() * (elapsed / 60000.) as f32, y(*v));
                            if let Some(prev) = last {
                                p.line(prev, pt, 1.6, BLUE_SOFT);
                            }
                            elapsed += v;
                            last = Some(pt);
                        }
                        let low = y(1000. / m.low_1);
                        p.line(vec2(r.min.x, low), vec2(r.max.x, low), 1.5, JADE_LIGHT);
                    }
                    ui.caption(if values.is_empty() {
                        "Waiting for frame data"
                    } else {
                        "Last 60 seconds"
                    });
                });
            });
        });
        ui.space(8.);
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
        let tiles = [
            ("CPU usage", self.cpu_use, "%"),
            ("GPU usage", self.gpu_use, "%"),
            ("GPU temp", temp.map(f64::from), "°C"),
            ("GPU clock", clock.map(f64::from), "MHz"),
        ];
        ui.grid(4, 12., |ui, i| {
            let (title, value, unit) = tiles[i];
            card(ui, |ui| {
                ui.secondary(title);
                label(
                    ui,
                    value.map_or("—".into(), |v| format!("{v:.0} {unit}")),
                    24.,
                    TEXT,
                );
            });
        });
        ui.space(8.);
        card(ui, |ui| {
            ui.subheading("Bottleneck diagnosis");
            ui.secondary(&mozzie_core::diagnosis::advice(None));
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
