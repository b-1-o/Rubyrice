use std::fs;

#[derive(Clone, Debug, Default)]
pub struct Metrics {
    pub cpu_percent: Option<f64>,
    pub ram_used_gib: f64,
    pub ram_total_gib: f64,
    pub gpu_percent: Option<f64>,
    pub battery_percent: Option<u8>,
    pub battery_charging: bool,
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
        let (battery_percent, battery_charging) = read_battery();
        Metrics {
            cpu_percent,
            ram_used_gib,
            ram_total_gib,
            gpu_percent: read_gpu_busy(),
            battery_percent,
            battery_charging,
        }
    }
}

fn read_cpu(previous: Option<(u64, u64)>) -> (Option<f64>, Option<(u64, u64)>) {
    let Ok(contents) = fs::read_to_string("/proc/stat") else { return (None, previous); };
    parse_cpu_snapshot(&contents, previous)
}

fn parse_cpu_snapshot(
    contents: &str,
    previous: Option<(u64, u64)>,
) -> (Option<f64>, Option<(u64, u64)>) {
    let Some(line) = contents.lines().next() else { return (None, previous); };
    let values: Vec<u64> = line
        .split_whitespace()
        .skip(1)
        .filter_map(|value| value.parse().ok())
        .collect();
    if values.len() < 5 {
        return (None, previous);
    }

    // Linux guest and guest_nice counters are already included in user/nice.
    // Summing them again double-counts CPU time.
    let total: u64 = values.iter().take(8).sum();
    let idle = values[3] + values.get(4).copied().unwrap_or(0);
    let usage = previous.and_then(|(old_total, old_idle)| {
        let total_delta = total.checked_sub(old_total)?;
        let idle_delta = idle.checked_sub(old_idle)?;
        (total_delta > 0)
            .then(|| (1.0 - idle_delta as f64 / total_delta as f64).clamp(0.0, 1.0) * 100.0)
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

fn read_battery() -> (Option<u8>, bool) {
    let Ok(entries) = fs::read_dir("/sys/class/power_supply") else {
        return (None, false);
    };

    for entry in entries.flatten() {
        let path = entry.path();
        let kind = fs::read_to_string(path.join("type")).unwrap_or_default();
        if kind.trim() != "Battery" {
            continue;
        }

        let percent = fs::read_to_string(path.join("capacity"))
            .ok()
            .and_then(|value| value.trim().parse::<u8>().ok())
            .map(|value| value.min(100));
        let status = fs::read_to_string(path.join("status")).unwrap_or_default();
        let charging = status.trim() == "Charging";
        return (percent, charging);
    }

    (None, false)
}

#[cfg(test)]
mod tests {
    use super::parse_cpu_snapshot;

    #[test]
    fn cpu_usage_does_not_double_count_guest_counters() {
        let snapshot = "cpu 20 20 20 80 20 20 10 10 500 500\n";
        let (usage, counters) = parse_cpu_snapshot(snapshot, Some((100, 50)));

        assert_eq!(counters, Some((200, 100)));
        assert_eq!(usage, Some(50.0));
    }

    #[test]
    fn first_cpu_sample_has_no_percentage() {
        let snapshot = "cpu 10 10 10 50 10 10 5 5 900 900\n";
        let (usage, counters) = parse_cpu_snapshot(snapshot, None);

        assert_eq!(usage, None);
        assert!(counters.is_some());
    }
}
