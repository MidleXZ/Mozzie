#![windows_subsystem = "windows"]
#![forbid(unsafe_code)]
mod automatic;
mod monitor;
mod pages;
mod theme;
use mozzie_core::{
    benchmark::{Baseline, Capture, Comparison},
    journal::Journal,
    profiles::{Library, Profile},
    stats::Window as Samples,
};
use mozzie_native as n;
use rust_glass::prelude::*;
use std::time::{Duration, Instant};
use theme::*;

fn main() {
    let result = App::new().map_err(|e| e.to_string()).and_then(|app| {
        run(
            Options {
                title: "Mozzie".into(),
                size: (1140., 780.),
                min_size: (920., 660.),
                low_power: true,
                ..Default::default()
            },
            app,
        )
    });
    if let Err(e) = result {
        rfd::MessageDialog::new()
            .set_title("Mozzie could not open")
            .set_description(e)
            .show();
    }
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
 if f.can_discard && ui.button("Discard").clicked() &&
 confirm("Discard this restore?",&format!("{}\n\nForget the saved value? This cannot be undone. A remaining monitor will be stopped first.",f.entry)){
 self.status=match self.journal.discard_failure(f.id){Ok(())=>"Entry discarded. Retry any older changes.".into(),Err(e)=>e.to_string()};
 }
 });
                label(ui, f.reason, 15., TEXT_MUTED);
            }
        });
    }
}

impl rust_glass::App for App {
    fn setup(&mut self, ctx: &mut Context) {
        ctx.theme.dark = true;
        ctx.theme.body_size = 16.;
        ctx.theme.accent = Color::hex(0x2f7bff);
        ctx.theme.glass_tint = 0.32;
    }
    fn background_tick(&mut self) -> Option<Instant> {
        let now = Instant::now();
        if now >= self.next_poll {
            self.next_poll = now + Duration::from_secs(2);
            self.detect();
        }

        if self.last.elapsed() >= Duration::from_secs(1) {
            self.sample();
            self.last = Instant::now();
        }
        Some(self.next_poll.min(self.last + Duration::from_secs(1)))
    }
    fn update(&mut self, ctx: &mut Context, _: &FrameInfo) {
        if let Some(next) = self.background_tick() {
            ctx.request_repaint_after(next.saturating_duration_since(Instant::now()));
        }
        ctx.theme.reduce_motion = !self.motion;
        backdrop(ctx);
        let screen = ctx.screen;
        let h = screen.height() - 40.;
        Panel::new("navigation", rect(20., 20., 206., h))
            .padding(16.)
            .show(ctx, |ui| {
                ui.heading("Mozzie");
                ui.space(20.);
                if nav_list(ui, &mut self.page, &PAGES) {
                    self.consenting = false;
                }
                ui.space(24.);
                ui.separator();
                ui.space(12.);
                if ui.button("Restore all").clicked() {
                    self.restore();
                }
                if let Some(game) = &self.run.game {
                    label(
                        ui,
                        if self.monitoring {
                            "Monitoring"
                        } else {
                            "Detected"
                        },
                        15.,
                        JADE_LIGHT,
                    );
                    ui.label(&game.name);
                }
            });
        region(
            ctx,
            "content",
            rect(254., 35., screen.width() - 286., h - 20.),
            |ui| {
                ui.heading(PAGES[self.page].1);
                ui.space(12.);
                ScrollArea::new().id(PAGES[self.page].1).fade(4.,10.).show(ui,|ui|{
 if !self.status.is_empty(){card(ui,|ui|{ui.label(&self.status);if ui.button("Dismiss").clicked(){self.status.clear();}});}
 if matches!(self.page,0|4){self.recovery(ui);}
 match self.page{
 0=>self.dashboard(ui),1=>self.games(ui),2=>self.profiles(ui),3=>self.benchmark(ui),
 4=>card(ui,|ui|{
 ui.subheading(&format!("{} changes recorded",self.journal.pending()));
 ui.secondary("Changes are restored in reverse order when the game or Mozzie exits.");
 if let Some(g)=&self.run.game{ui.label(&format!("Tracking {}   •   PID {}",g.name,g.id.pid));}
 }),
 _=>card(ui,|ui|{
 ui.toggle(&mut self.motion,"Interface motion");
 ui.subheading("Privacy");
 ui.secondary("Profiles and recovery data stay on this PC. No telemetry or automatic downloads.");
 ui.subheading("Monitoring");
 ui.secondary("ETW records successful Present calls. Frame intervals cover the last 60 seconds. Unavailable readings appear as a dash.");
 self.ignore_settings(ui);
 if let Some(a)=&self.adapter{label(ui,&a.name,16.,BLUE_SOFT);}
 })
 }
 });
            },
        );
    }
    fn close_requested(&mut self, _: &mut Context) -> bool {
        if let Err(e) = self.journal.restore_all() {
            rfd::MessageDialog::new()
                .set_title("Pending restores saved for next launch")
                .set_description(e.to_string())
                .show();
        }
        true
    }
}
