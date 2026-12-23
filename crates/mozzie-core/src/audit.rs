use mozzie_native::{CpuSample, ProcessInfo};
use std::collections::HashMap;

pub fn cpu_percent(before: &CpuSample, after: &CpuSample) -> Option<f64> {
    let total = capacity(before, after)?;
    let idle = after.idle.checked_sub(before.idle)?;
    Some(100.0 * total.checked_sub(idle)? as f64 / total as f64)
}
fn capacity(a: &CpuSample, b: &CpuSample) -> Option<u64> {
    let total = b
        .kernel
        .checked_sub(a.kernel)?
        .checked_add(b.user.checked_sub(a.user)?)?;
    (total > 0).then_some(total)
}

pub struct Candidate<'a> {
    pub process: &'a ProcessInfo,
    pub cpu_percent: Option<f64>,
}

/// Only consider names explicitly identified as optional applications.
pub fn candidates<'a>(
    before: (&CpuSample, &[ProcessInfo]),
    after: (&CpuSample, &'a [ProcessInfo]),
    optional: &[String],
    game_pid: u32,
    cpu_limit: f64,
    ram_limit: u64,
) -> Vec<Candidate<'a>> {
    let total = capacity(before.0, after.0);
    let old: HashMap<_, _> = before
        .1
        .iter()
        .map(|p| ((p.id.pid, p.id.created), p.cpu_ticks))
        .collect();
    after
        .1
        .iter()
        .filter_map(|p| {
            if p.id.pid == game_pid
                || p.id.pid == std::process::id()
                || !optional.iter().any(|n| n.eq_ignore_ascii_case(&p.name))
            {
                return None;
            }
            let cpu = total.and_then(|n| {
                Some(
                    100.0
                        * p.cpu_ticks
                            .checked_sub(*old.get(&(p.id.pid, p.id.created))?)?
                            as f64
                        / n as f64,
                )
            });
            (cpu.is_some_and(|v| v > cpu_limit) || p.working_set > ram_limit).then_some(Candidate {
                process: p,
                cpu_percent: cpu,
            })
        })
        .collect()
}
