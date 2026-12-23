//! Read-only system queries and journal-gated tuning operations.
mod session;
pub use session::*;

#[cxx::bridge(namespace = "mozzie")]
mod ffi {
    #[derive(Debug, Clone, PartialEq, Eq, Copy)]
    struct ProcessId {
        pid: u32,
        created: u64,
    }
    #[derive(Debug, Clone, PartialEq, Eq)]
    struct Scheme {
        guid: String,
        name: String,
    }
    #[derive(Debug, Clone, PartialEq, Eq)]
    struct ForegroundGame {
        id: ProcessId,
        name: String,
    }
    #[derive(Debug, Clone, PartialEq, Eq)]
    struct ProcessInfo {
        id: ProcessId,
        name: String,
        cpu_ticks: u64,
        working_set: u64,
    }
    #[derive(Debug, Clone, PartialEq, Eq)]
    struct CpuSample {
        idle: u64,
        kernel: u64,
        user: u64,
        frequency: u64,
        ticks: u64,
    }
    #[derive(Debug, Clone, PartialEq, Eq)]
    struct Adapter {
        name: String,
        luid: u64,
        vendor: u32,
        device: u32,
        dedicated_bytes: u64,
    }
    #[derive(Debug, Clone, PartialEq, Eq)]
    struct Sensor {
        utilization: i32,
        temperature_c: i32,
        clock_mhz: i32,
    }
    #[derive(Debug, Clone, PartialEq, Eq)]
    struct GpuEngine {
        name: String,
        busy_100ns: u64,
        timestamp_100ns: u64,
    }
    #[derive(Debug, Clone, PartialEq, Eq)]
    struct Present {
        swap_chain: u64,
        start_ticks: u64,
        end_ticks: u64,
        thread: u32,
    }
    #[derive(Debug, Clone, PartialEq, Eq)]
    struct FrameBatch {
        frames: Vec<Present>,
        dropped: u64,
        frequency: u64,
    }

    // SAFETY: Borrowed strings are copied before return. No callback enters Rust.
    // cxx catches native exceptions and exposes them as errors.
    unsafe extern "C++" {
        include!("native.h");
        fn bridge_version() -> Result<u32>;
        fn processes() -> Result<Vec<ProcessInfo>>;
        fn identify(pid: u32) -> Result<ProcessId>;
        fn elevated() -> Result<bool>;
        fn foreground_game() -> Result<ForegroundGame>;
        fn same_process(id: ProcessId) -> Result<bool>;
        fn request_window_close(id: ProcessId) -> Result<()>;
        fn cpu_sample() -> Result<CpuSample>;
        fn adapters() -> Result<Vec<Adapter>>;
        fn nvidia_readings(index: u32) -> Result<Sensor>;
        fn amd_readings(index: u32) -> Result<Sensor>;
        fn gpu_engines(pid: u32) -> Result<Vec<GpuEngine>>;
        fn active_scheme() -> Result<String>;
        fn installed_schemes() -> Result<Vec<Scheme>>;
        fn can_create_scheme() -> Result<bool>;
        fn fresh_guid() -> Result<String>;
        fn duplicate_ultimate(destination: &str, elevate: bool) -> Result<()>;
        fn delete_created_scheme(destination: &str) -> Result<()>;
        fn priority(id: ProcessId) -> Result<u32>;
        fn affinity(id: ProcessId) -> Result<u64>;
        fn physical_mask(id: ProcessId) -> Result<u64>;
        fn game_mode() -> Result<i32>;
        fn timer_active() -> Result<bool>;
        fn trace_name() -> Result<String>;
        fn trace_active(name: &str) -> Result<bool>;
        fn poll_frames() -> Result<FrameBatch>;
        fn change_scheme(old: &str, next: &str) -> Result<()>;
        fn change_priority(id: ProcessId, old: u32, next: u32) -> Result<()>;
        fn change_affinity(id: ProcessId, old: u64, next: u64) -> Result<()>;
        fn change_game_mode(old: i32, next: i32) -> Result<()>;
        fn change_timer(old: bool, next: bool) -> Result<()>;
        fn start_trace(id: ProcessId, name: &str) -> Result<()>;
        fn stop_trace(name: &str) -> Result<()>;
    }
}

pub use ffi::{
    active_scheme, adapters, affinity, amd_readings, bridge_version, can_create_scheme, cpu_sample,
    elevated, foreground_game, game_mode, gpu_engines, identify, installed_schemes,
    nvidia_readings, physical_mask, poll_frames, priority, processes, request_window_close,
    same_process, timer_active, Adapter, CpuSample, ForegroundGame, FrameBatch, GpuEngine, Present,
    ProcessId, ProcessInfo, Scheme, Sensor,
};

#[cfg(test)]
mod tests;
