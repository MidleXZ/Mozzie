#![windows_subsystem = "windows"]
#![forbid(unsafe_code)]
mod automatic;
mod monitor;
mod pages;
mod theme;
use eframe::egui::*;
use mozzie_core::{
    benchmark::{Baseline, Capture, Comparison},
    journal::Journal,
    profiles::{Library, Profile},
    stats::Window as Samples,
};
use mozzie_native as n;
use std::time::{Duration, Instant};
use theme::*;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_inner_size([1140., 780.])
            .with_min_inner_size([920., 660.]),
        ..Default::default()
    };
    eframe::run_native(
        "Mozzie",
        options,
        Box::new(|cc| {
            setup(&cc.egui_ctx);
            match App::new() {
                Ok(app) => Ok(Box::new(app)),
                Err(e) => {
                    rfd::MessageDialog::new()
                        .set_title("Mozzie could not open")
                        .set_description(e.to_string())
                        .show();
                    Err(e)
                }
            }
        }),
    )
}
#[derive(Default)]
struct Run {
    game: Option<n::ForegroundGame>,
    samples: Samples,
    chain: Option<u64>,
    loss: u64,
    capture: Option<Capture>,
    baseline: Option<Baseline>,
    result: Option<Comparison>,
    applied: bool,
}
struct App {
    journal: Journal,
    library: Library,
    detector: mozzie_core::detection::Detector,
    origin: Instant,
    next_poll: Instant,
    stopped: mozzie_core::detection::StopList,
    recent: Vec<n::ForegroundGame>,
    ignore_input: String,
    consenting: bool,
    elevated: bool,
    monitoring: bool,
    page: usize,
    status: String,
    run: Run,
    cpu: Option<n::CpuSample>,
    cpu_use: Option<f64>,
    sensor: Option<n::Sensor>,
    adapter: Option<n::Adapter>,
    last: Instant,
    motion: bool,
    changed: Instant,
    gpu_prev: Vec<n::GpuEngine>,
    gpu_use: Option<f64>,
}
impl App {
    fn new() -> n::NativeResult<Self> {
        let journal = Journal::open()?;
        let library = Library::load()?;
        Ok(Self {
            journal,
            library,
            detector: Default::default(),
            origin: Instant::now(),
            next_poll: Instant::now(),
            stopped: Default::default(),
            recent: vec![],
            ignore_input: String::new(),
            consenting: false,
            elevated: n::elevated().unwrap_or(false),
            monitoring: false,
            page: 0,
            status: String::new(),
            run: Run::default(),
            cpu: None,
            cpu_use: None,
            sensor: None,
            adapter: n::adapters().ok().and_then(|v| v.into_iter().next()),
            last: Instant::now() - Duration::from_secs(3),
            motion: true,
            changed: Instant::now() - Duration::from_secs(1),
            gpu_prev: vec![],
            gpu_use: None,
        })
    }
    fn restore(&mut self) {
        if let Some(g) = &self.run.game {
            self.stopped.stop(g.id);
        }
        self.undo();
    }
    fn undo(&mut self) {
        let game = self.run.game.take();
        self.run = Run {
            game,
            ..Default::default()
        };
        self.monitoring = false;
        self.gpu_prev.clear();
        self.status = match self.journal.restore_all() {
            Ok(()) => "Boost ended. All changes restored.".into(),
            Err(_) => "Some changes need your attention.".into(),
        };
    }
    fn content(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.y = 12.;
        if !self.status.is_empty() {
            ui.horizontal_wrapped(|ui| {
                if ui.small_button("Dismiss").clicked() {
                    self.status.clear();
                }
                label(ui, &self.status, 15., BLUE_SOFT);
            });
        }
        if matches!(self.page, 0 | 4) {
            self.recovery(ui);
        }
        match self.page {
            0 => self.dashboard(ui),
            1 => card(ui, |ui| self.games(ui)),
            2 => self.profiles(ui),
            3 => self.benchmark(ui),
            4 => card(ui, |ui| {
                label(
                    ui,
                    format!("{} changes recorded", self.journal.pending()),
                    21.,
                    TEXT,
                );
                label(
                    ui,
                    "Changes are restored in reverse order when the game or Mozzie exits.",
                    16.,
                    TEXT_MUTED,
                );
                if let Some(g) = &self.run.game {
                    label(
                        ui,
                        format!("Tracking {}   •   PID {}", g.name, g.id.pid),
                        16.,
                        TEXT,
                    );
                }
            }),
            _ => self.settings(ui),
        }
    }
    fn recovery(&mut self, ui: &mut Ui) {
        if self.journal.failures().is_empty() {
            return;
        }
        card(ui, |ui| {
            ui.horizontal(|ui| {
                label(ui, "!  Pending restores", 20., WARN);
                if ui.button("Retry all").clicked() {
                    self.restore();
                }
            });
            for f in self.journal.failures().to_vec() {
                ui.horizontal(|ui|{
 label(ui,&f.entry,16.,TEXT);
 if f.can_discard && ui.button(RichText::new("Discard").color(DANGER)).clicked() &&
 confirm("Discard this restore?",&format!("{}\n\nForget the saved value? This cannot be undone. A remaining monitor will be stopped first.",f.entry)){
 self.status=match self.journal.discard_failure(f.id){Ok(())=>"Entry discarded. Retry any older changes.".into(),Err(e)=>e.to_string()};
 }
 });
                label(ui, f.reason, 15., TEXT_MUTED);
            }
        });
    }
}
impl eframe::App for App {
    fn logic(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        let now = Instant::now();
        if now >= self.next_poll {
            self.next_poll = now + Duration::from_secs(2);
            self.detect();
        }
        ctx.request_repaint_after(self.next_poll.saturating_duration_since(Instant::now()));
        if self.last.elapsed() >= Duration::from_secs(1) {
            self.sample();
            self.last = Instant::now();
        }
        ctx.request_repaint_after(Duration::from_secs(1).saturating_sub(self.last.elapsed()));
    }
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let focused = ctx.input(|i| i.focused);
        let old = self.page;
        backdrop(ui);
        rail(ui, &mut self.page);
        if self.page != old {
            self.consenting = false;
            self.changed = Instant::now();
        }
        CentralPanel::default()
            .frame(Frame::new().inner_margin(16))
            .show(ui, |ui| {
                glass_panel(ui, 12, |ui| {
                    ui.horizontal(|ui| {
                        label(ui, PAGES[self.page], 30., TEXT);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.button("Restore all").clicked() {
                                self.restore();
                            }
                            if self.monitoring {
                                label(ui, "●  Monitoring", 15., JADE_LIGHT);
                            }
                        });
                    });
                });
                ui.add_space(8.);
                if self.motion && focused {
                    let t = (self.changed.elapsed().as_secs_f32() / 0.18).min(1.);
                    if t < 1. {
                        ui.set_opacity(0.94 + 0.06 * t * (2. - t));
                        ctx.request_repaint();
                    }
                }
                ScrollArea::vertical()
                    .id_salt(self.page)
                    .auto_shrink([false, false])
                    .show(ui, |ui| self.content(ui));
            });
    }
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        if let Err(e) = self.journal.restore_all() {
            rfd::MessageDialog::new()
                .set_title("Pending restores saved for next launch")
                .set_description(e.to_string())
                .show();
        }
    }
}
