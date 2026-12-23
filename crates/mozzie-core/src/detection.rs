use mozzie_native::ProcessId;
use std::time::Duration;

#[derive(Default)]
pub struct StopList(Vec<ProcessId>);

impl StopList {
    pub fn stop(&mut self, id: ProcessId) {
        if !self.contains(id) {
            self.0.push(id);
        }
    }
    pub fn contains(&self, id: ProcessId) -> bool {
        self.0.contains(&id)
    }
    pub fn retain_running(&mut self, mut running: impl FnMut(ProcessId) -> bool) {
        self.0.retain(|&id| running(id));
    }
}

#[derive(Default)]
pub struct Detector {
    candidate: Option<(ProcessId, Duration, Duration)>,
}
impl Detector {
    pub fn observe(&mut self, id: Option<ProcessId>, now: Duration) -> Option<ProcessId> {
        let Some(id) = id else {
            self.candidate = None;
            return None;
        };
        match self.candidate {
            Some((old, since, last))
                if old == id && now.saturating_sub(last) < Duration::from_secs(4) =>
            {
                self.candidate = Some((id, since, now));
                (now.saturating_sub(since) >= Duration::from_secs(5)).then_some(id)
            }
            _ => {
                self.candidate = Some((id, now, now));
                None
            }
        }
    }
}
pub const BUILTIN: &[&str] = &[
    "mozzie.exe",
    "explorer.exe",
    "chrome.exe",
    "msedge.exe",
    "firefox.exe",
    "brave.exe",
    "opera.exe",
    "vivaldi.exe",
    "iexplore.exe",
    "opera_gx.exe",
    "waterfox.exe",
    "librewolf.exe",
    "arc.exe",
    "zen.exe",
    "chromium.exe",
    "vlc.exe",
    "mpv.exe",
    "wmplayer.exe",
    "potplayer.exe",
    "potplayer64.exe",
    "potplayermini64.exe",
    "mpc-hc64.exe",
    "mpc-hc.exe",
    "mpc-be64.exe",
    "microsoft.media.player.exe",
    "mediaplayer.exe",
    "kodi.exe",
    "steamwebhelper.exe",
    "eadesktop.exe",
    "origin.exe",
    "galaxyclient.exe",
    "riotclientux.exe",
    "minecraftlauncher.exe",
    "upc.exe",
    "xboxpcapp.exe",
    "playnite.fullscreenapp.exe",
    "launcher.exe",
    "steam.exe",
    "epicgameslauncher.exe",
    "battle.net.exe",
    "ea.exe",
    "ubisoftconnect.exe",
    "applicationframehost.exe",
    "video.ui.exe",
];
pub fn ignored(name: &str, list: &[String]) -> bool {
    list.iter().any(|s| s.eq_ignore_ascii_case(name))
}
#[test]
fn timing_and_pid_reuse() {
    let mut d = Detector::default();
    let a = ProcessId { pid: 5, created: 1 };
    let b = ProcessId { pid: 5, created: 2 };
    assert!(d.observe(Some(a), Duration::from_secs(0)).is_none());
    assert!(d.observe(Some(a), Duration::from_secs(2)).is_none());
    assert!(d.observe(Some(a), Duration::from_secs(4)).is_none());
    assert_eq!(d.observe(Some(a), Duration::from_secs(5)), Some(a));
    assert!(d.observe(Some(b), Duration::from_secs(7)).is_none());
    assert!(d.observe(None, Duration::from_secs(8)).is_none());
    assert!(d.observe(Some(b), Duration::from_secs(12)).is_none());
    assert!(d.observe(Some(b), Duration::from_secs(14)).is_none());
    assert!(d.observe(Some(b), Duration::from_secs(16)).is_none());
    assert_eq!(d.observe(Some(b), Duration::from_secs(17)), Some(b));
}
#[test]
fn ignores_case() {
    assert!(ignored(
        "CHROME.EXE",
        &BUILTIN.iter().map(|s| s.to_string()).collect::<Vec<_>>()
    ));
}

#[test]
fn stopped_game_stays_off_until_exit_and_does_not_block_reused_pid() {
    let mut stopped = StopList::default();
    let old = ProcessId {
        pid: 123,
        created: 10,
    };
    stopped.stop(old);
    stopped.retain_running(|_| true);
    assert!(stopped.contains(old));
    assert!(!stopped.contains(ProcessId { created: 11, ..old }));
    stopped.retain_running(|_| false);
    assert!(!stopped.contains(old));
}

#[test]
fn missed_polls_restart_fullscreen_wait() {
    let mut detector = Detector::default();
    let id = ProcessId { pid: 1, created: 1 };
    assert_eq!(detector.observe(Some(id), Duration::ZERO), None);
    assert_eq!(detector.observe(Some(id), Duration::from_secs(60)), None);
}
