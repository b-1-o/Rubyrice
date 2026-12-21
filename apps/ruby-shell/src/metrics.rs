use std::fs;

#[derive(Clone, Debug, Default)]
pub struct Metrics {
    pub cpu_percent: Option<f64>,
    pub ram_used_gib: f64,
    pub ram_total_gib: f64,
    pub gpu_percent: Option<f64>,
}

#[derive(Default)]
pub struct Sampler {
    previous_cpu: Option<(u64, u64)>,
}

impl Sampler {
    pub fn sample(&mut self) -> Metrics {
        let (cpu_percent, current_cpu) = read_cpu(self.previous_cpu);
        self.previous_cpu = current_cpu;
        let (ram_used_gib, ram_total_gib) = read_memory();
        Metrics { cpu_percent, ram_used_gib, ram_total_gib, gpu_percent: read_gpu_busy() }
    }
}

fn read_cpu(previous: Option<(u64, u64)>) -> (Option<f64>, Option<(u64, u64)>) {
    let Ok(contents) = fs::read_to_string("/proc/stat") else { return (None, previous); };
    let Some(line) = contents.lines().next() else { return (None, previous); };
    let values: Vec<u64> = line.split_whitespace().skip(1).filter_map(|v| v.parse().ok()).collect();
    if values.len() < 5 { return (None, previous); }
    let total: u64 = values.iter().sum();
    let idle = values[3] + values.get(4).copied().unwrap_or(0);
    let usage = previous.and_then(|(old_total, old_idle)| {
        let total_delta = total.checked_sub(old_total)?;
        let idle_delta = idle.checked_sub(old_idle)?;
        (total_delta > 0).then(|| (1.0 - idle_delta as f64 / total_delta as f64).clamp(0.0, 1.0) * 100.0)
    });
    (usage, Some((total, idle)))
}

fn read_memory() -> (f64, f64) {
    let Ok(contents) = fs::read_to_string("/proc/meminfo") else { return (0.0, 0.0); };
    let mut total = 0_u64;
    let mut available = 0_u64;
    for line in contents.lines() {
        let mut fields = line.split_whitespace();
        match fields.next() {
            Some("MemTotal:") => total = fields.next().and_then(|v| v.parse().ok()).unwrap_or(0),
            Some("MemAvailable:") => available = fields.next().and_then(|v| v.parse().ok()).unwrap_or(0),
            _ => {}
        }
    }
    let to_gib = |value: u64| value as f64 / 1_048_576.0;
    (to_gib(total.saturating_sub(available)), to_gib(total))
}

fn read_gpu_busy() -> Option<f64> {
    let entries = fs::read_dir("/sys/class/drm").ok()?;
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if !name.starts_with("card") || name.contains('-') { continue; }
        if let Ok(value) = fs::read_to_string(entry.path().join("device/gpu_busy_percent")) {
            if let Ok(percent) = value.trim().parse::<f64>() {
                return Some(percent.clamp(0.0, 100.0));
            }
        }
    }
    None
}
