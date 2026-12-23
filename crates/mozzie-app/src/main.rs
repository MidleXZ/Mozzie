#![windows_subsystem = "windows"]
#![forbid(unsafe_code)]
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
    game: Option<n::ProcessInfo>,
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
    selected: usize,
    page: usize,
    status: String,
    run: Run,
    processes: Vec<n::ProcessInfo>,
    cpu: Option<n::CpuSample>,
    cpu_use: Option<f64>,
    sensor: Option<n::Sensor>,
    adapter: Option<n::Adapter>,
    last: Instant,
    motion: bool,
    changed: Instant,
    audit: Vec<String>,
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
            selected: 0,
            page: 0,
            status: String::new(),
            run: Run::default(),
            processes: vec![],
            cpu: None,
            cpu_use: None,
            sensor: None,
            adapter: n::adapters().ok().and_then(|v| v.into_iter().next()),
            last: Instant::now() - Duration::from_secs(3),
            motion: true,
            changed: Instant::now() - Duration::from_secs(1),
            audit: vec![],
            gpu_prev: vec![],
            gpu_use: None,
        })
    }
    fn profile(&self) -> Option<&Profile> {
        self.library.games.get(self.selected)
    }
    fn restore(&mut self) {
        self.run = Run::default();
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
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let focused = ctx.input(|i| i.focused);
        if self.last.elapsed() >= Duration::from_secs(1) {
            self.sample();
            self.last = Instant::now();
        }
        ctx.request_repaint_after(Duration::from_secs(1).saturating_sub(self.last.elapsed()));
        let old = self.page;
        rail(ui, &mut self.page);
        if self.page != old {
            self.changed = Instant::now();
        }
        CentralPanel::default().frame(Frame::new().fill(BG_DEEP).inner_margin(24)).show(ui,|ui|{
 ui.horizontal(|ui|{
 label(ui,PAGES[self.page],30.,TEXT);
 ui.with_layout(Layout::right_to_left(Align::Center),|ui|{
 if ui.button("Restore all").clicked(){self.restore();}
 if self.run.game.is_some(){label(ui,"●  Monitoring",15.,JADE_LIGHT);}
 });
 });
 ui.add_space(12.);
 if self.motion && focused{
 let t=(self.changed.elapsed().as_secs_f32()/0.18).min(1.);
 if t<1.{ui.set_opacity(0.65+0.35*t*(2.-t));ctx.request_repaint();}
 }
 ScrollArea::vertical().id_salt(self.page).auto_shrink([false,false]).show(ui,|ui|{
 ui.spacing_mut().item_spacing.y=12.;
 if !self.status.is_empty(){ui.horizontal_wrapped(|ui|{if ui.small_button("Dismiss").clicked(){self.status.clear();}label(ui,&self.status,15.,BLUE_SOFT);});}
 if matches!(self.page,0|4){self.recovery(ui);}
 match self.page{
 0=>self.dashboard(ui),1=>self.games(ui),2=>self.profiles(ui),3=>self.benchmark(ui),
 4=>card(ui,|ui|{
 label(ui,format!("{} changes recorded",self.journal.pending()),21.,TEXT);
 label(ui,"Changes are restored in reverse order when the game or Mozzie exits.",16.,TEXT_MUTED);
 if let Some(g)=&self.run.game{label(ui,format!("Monitoring {}   •   PID {}",g.name,g.id.pid),16.,TEXT);}
 }),
 _=>card(ui,|ui|{
 ui.checkbox(&mut self.motion,"Animate tabs and readings");
 label(ui,"Privacy",20.,TEXT);
 label(ui,"Profiles and recovery data stay on this PC. No telemetry or automatic downloads.",16.,TEXT_MUTED);
 label(ui,"Monitoring",20.,TEXT);
 label(ui,"ETW records successful Present calls. Frame intervals cover the last 60 seconds. Unavailable readings appear as a dash.",16.,TEXT_MUTED);
 if let Some(a)=&self.adapter{label(ui,&a.name,16.,BLUE_SOFT);}
 })
 }
 });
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
