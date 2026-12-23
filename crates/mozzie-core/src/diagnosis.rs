#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bound {
    Cpu,
    Gpu,
    Inconclusive,
}

#[derive(Clone, Copy, Debug)]
pub struct FrameWork {
    pub cpu_ms: f64,
    pub gpu_busy_ms: f64,
    pub gpu_percent: f64,
}

/// Inputs must describe the same work interval. Present duration includes waits
/// and must never be substituted for CPU work.
pub fn classify(sample: FrameWork) -> Bound {
    let FrameWork {
        cpu_ms,
        gpu_busy_ms,
        gpu_percent,
    } = sample;
    if !cpu_ms.is_finite()
        || !gpu_busy_ms.is_finite()
        || cpu_ms <= 0.0
        || gpu_busy_ms <= 0.0
        || !(0.0..=100.0).contains(&gpu_percent)
    {
        return Bound::Inconclusive;
    }
    if gpu_busy_ms >= cpu_ms * 1.15 && gpu_percent >= 95.0 {
        Bound::Gpu
    } else if cpu_ms >= gpu_busy_ms * 1.15 && gpu_percent < 90.0 {
        Bound::Cpu
    } else {
        Bound::Inconclusive
    }
}

pub fn advice(sample: Option<FrameWork>) -> String {
    match sample {
        Some(s) if classify(s)==Bound::Gpu=>format!("Likely GPU-bound at {:.0}% GPU utilization. Lower render scale or enable DLSS, FSR or XeSS if supported.",s.gpu_percent),
        Some(s) if classify(s)==Bound::Cpu=>"Likely CPU-bound. Reduce crowd density, simulation detail or view distance.".into(),
        _=>"No clear bottleneck. Check frame caps and V-Sync, then compare the same scene with matched CPU and GPU timings.".into()
    }
}

#[test]
fn synthetic_workloads() {
    let test = |cpu_ms, gpu_busy_ms, gpu_percent| {
        classify(FrameWork {
            cpu_ms,
            gpu_busy_ms,
            gpu_percent,
        })
    };
    assert_eq!(test(6., 15., 99.), Bound::Gpu);
    assert_eq!(test(16., 8., 65.), Bound::Cpu);
    assert_eq!(test(10., 10., 98.), Bound::Inconclusive);
    assert_eq!(test(15., 5., 99.), Bound::Inconclusive);
    assert_eq!(test(f64::NAN, 5., 99.), Bound::Inconclusive);
}

#[test]
fn advice_handles_missing_and_measured_inputs() {
    assert!(advice(None).contains("No clear"));
    assert!(advice(Some(FrameWork {
        cpu_ms: 4.,
        gpu_busy_ms: 10.,
        gpu_percent: 99.
    }))
    .contains("99%"));
}
