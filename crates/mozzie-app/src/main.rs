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
    detection_started: Instant,
    detection_poll: Instant,
    stopped: bool,
    recent: Vec<n::ForegroundGame>,
    ignore_input: String,
    monitoring: bool,
    page: usize,
    collapsed: bool,
    status: String,
    run: Run,
    processes: Vec<n::ProcessInfo>,
    cpu: Option<n::CpuSample>,
    cpu_use: Option<f64>,
    sensor: Option<n::Sensor>,
    adapter: Option<n::Adapter>,
    last: Instant,
    motion: bool,

    audit: Vec<String>,
    gpu_prev: Vec<n::GpuEngine>,
    gpu_use: Option<f64>,
}
impl App {
    fn new() -> n::NativeResult<Self> {
        let journal = Journal::open()?;
        let exists = Library::path()?.exists();
        let mut library = Library::load()?;
        if !exists {
            library.ignore = mozzie_core::detection::BUILTIN
                .iter()
                .map(|s| s.to_string())
                .collect();
        }

        Ok(Self {
            journal,
            library,
            detector: Default::default(),
            detection_started: Instant::now(),
            detection_poll: Instant::now() - Duration::from_secs(3),
            stopped: false,
            recent: vec![],
            ignore_input: String::new(),
            monitoring: false,
            page: 0,
            collapsed: false,
            status: String::new(),
            run: Run::default(),
            processes: vec![],
            cpu: None,
            cpu_use: None,
            sensor: None,
            adapter: n::adapters().ok().and_then(|v| v.into_iter().next()),
            last: Instant::now() - Duration::from_secs(3),
            motion: true,

            audit: vec![],
            gpu_prev: vec![],
            gpu_use: None,
        })
    }
    fn profile(&self) -> Option<&Profile> {
        Some(&self.library.boost)
    }
    fn restore(&mut self) {
        self.stopped = true;
        self.monitoring = false;
        self.run.applied = false;
        self.run.samples = Samples::default();
        self.run.capture = None;
        self.run.chain = None;
        self.status = match self.journal.restore_all() {
            Ok(()) => "Restored all changes.".into(),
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
    fn update(&mut self, ctx: &mut Context, _: &FrameInfo) {
        if self.last.elapsed() >= Duration::from_secs(1) {
            self.sample();
            self.last = Instant::now();
        }
        ctx.request_repaint_after(Duration::from_secs(1).saturating_sub(self.last.elapsed()));
        ctx.theme.reduce_motion = !self.motion;
        if self.detection_poll.elapsed() >= Duration::from_secs(2) {
            self.detect();
            self.detection_poll = Instant::now();
        }
        backdrop(ctx);
        let screen = ctx.screen;
        let h = screen.height() - 40.;
        let open = ctx
            .animate_bool(
                Id::new("sidebar width"),
                !self.collapsed,
                Tuning::new(0.24, 1.0),
            )
            .clamp(0., 1.);
        let width = 62. + 128. * open;
        region(ctx, "sidebar toggle", rect(32., 30., width, 48.), |ui| {
            ui.horizontal(|ui| {
                let (icon, title) = if self.collapsed {
                    (Icon::ChevronRight, "Expand sidebar")
                } else {
                    (Icon::ChevronLeft, "Collapse sidebar")
                };
                let toggle = ui.icon_button(icon).on_hover_text(ui, title);
                ui.ctx.access_label(toggle.id, title);
                if toggle.clicked() {
                    self.collapsed = !self.collapsed;
                    ui.ctx.request_repaint();
                }
                if open > 0.85 {
                    ui.heading("Mozzie");
                }
            });
        });
        TabBar::new(&mut self.page, &PAGES).show_sidebar(
            ctx,
            Id::new("navigation"),
            vec2(20. + width / 2., 279.),
            open,
        );
        let left = width + 48.;
        region(
            ctx,
            "content",
            rect(left, 35., screen.width() - left - 32., h - 20.),
            |ui| {
                ui.horizontal(|ui| {
                    ui.heading(PAGES[self.page].1);
                    if ui.button("Restore all").clicked() {
                        self.restore();
                    }
                    if self.run.game.is_some() {
                        label(ui, "Monitoring", 15., JADE_LIGHT);
                    }
                });
                ui.space(12.);
                ScrollArea::new().id(PAGES[self.page].1).fade(4.,10.).show(ui,|ui|{
 if !self.status.is_empty(){card(ui,|ui|{ui.label(&self.status);if ui.button("Dismiss").clicked(){self.status.clear();}});}
 if matches!(self.page,0|4){self.recovery(ui);}
 match self.page{
 0=>self.dashboard(ui),1=>self.games(ui),2=>self.profiles(ui),3=>self.benchmark(ui),
 4=>card(ui,|ui|{
 ui.subheading(&format!("{} changes recorded",self.journal.pending()));
 ui.secondary("Changes are restored in reverse order when the game or Mozzie exits.");
 if let Some(g)=&self.run.game{ui.label(&format!("Monitoring {}   •   PID {}",g.name,g.id.pid));}
 }),
 _=>card(ui,|ui|{
 ui.toggle(&mut self.motion,"Interface motion");self.ignore_settings(ui);
 ui.subheading("Privacy");
 ui.secondary("Profiles and recovery data stay on this PC. No telemetry or automatic downloads.");
 ui.subheading("Monitoring");
 ui.secondary("ETW records successful Present calls. Frame intervals cover the last 60 seconds. Unavailable readings appear as a dash.");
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

#[cfg(test)]
#[test]
#[ignore = "Requires a GPU and an isolated APPDATA directory"]
fn render_glass_pages() -> n::NativeResult<()> {
    use rust_glass::headless::Headless;
    let root = std::path::PathBuf::from(std::env::var("APPDATA")?);
    assert!(root.ends_with("mozzie-render-test"));
    assert!(!root.join("Mozzie/journal.json").exists());
    let mut app = App::new()?;
    let mut renderer = Headless::new(1140, 780, 1.0)?;
    rust_glass::App::setup(&mut app, &mut renderer.ctx);
    for (page, (_, name)) in PAGES.iter().enumerate() {
        app.page = page;
        renderer.step(&mut app, 1.0 / 60.0, &[]);
        renderer.settle(&mut app, 0.4);
        let pixels = renderer.pixels();
        assert_eq!(pixels.len(), 1140 * 780 * 4);
        assert!(pixels.as_chunks::<4>().0.iter().any(|px| px[0] > 200));
        std::fs::write(root.join(format!("{name}.rgba")), pixels)?;
    }
    use rust_glass::input::Event;
    let click = |r: &mut Headless, app: &mut App, x, y| {
        r.step(
            app,
            0.016,
            &[Event::PointerMoved(vec2(x, y)), Event::PointerDown],
        );
        r.step(app, 0.016, &[Event::PointerUp]);
        r.settle(app, 0.6);
    };
    click(&mut renderer, &mut app, 50., 48.);
    assert!(app.collapsed);
    click(&mut renderer, &mut app, 52., 124.);
    assert_eq!(app.page, 0);
    std::fs::write(root.join("Collapsed.rgba"), renderer.pixels())?;
    renderer.step(&mut app, 0.016, &[Event::PointerDown]);
    for i in 1..=12 {
        renderer.step(
            &mut app,
            0.016,
            &[Event::PointerMoved(vec2(52., 124. + 10. * i as f32))],
        );
    }
    renderer.settle(&mut app, 0.3);
    renderer.step(&mut app, 0.016, &[Event::PointerUp]);
    assert_eq!(app.page, 2);
    click(&mut renderer, &mut app, 50., 48.);
    assert!(!app.collapsed);
    assert_eq!(app.page, 2);
    Ok(())
}
