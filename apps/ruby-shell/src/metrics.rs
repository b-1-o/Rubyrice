use serde_json::Value;
use std::{
    fs,
    io::BufReader,
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex},
    thread::{self, JoinHandle},
};

#[derive(Clone, Debug, Default)]
pub struct Metrics {
    pub cpu_percent: Option<f64>,
    pub ram_used_gib: f64,
    pub ram_total_gib: f64,
    pub gpu_percent: Option<f64>,
    pub battery_percent: Option<u8>,
    pub battery_charging: bool,
}

pub struct Sampler {
    previous_cpu: Option<(u64, u64)>,
    intel_gpu: Option<IntelGpuSampler>,
}

impl Default for Sampler {
    fn default() -> Self {
        Self {
            previous_cpu: None,
            intel_gpu: IntelGpuSampler::start(),
        }
    }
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
            gpu_percent: read_gpu_busy().or_else(|| {
                self.intel_gpu.as_ref().and_then(IntelGpuSampler::latest)
            }),
            battery_percent,
            battery_charging,
        }
    }
}

struct IntelGpuSampler {
    latest: Arc<Mutex<Option<f64>>>,
    child: Arc<Mutex<Child>>,
    worker: Option<JoinHandle<()>>,
}

impl IntelGpuSampler {
    fn start() -> Option<Self> {
        if !has_intel_gpu() {
            return None;
        }

        // One long-running optional process; never use sudo or change perf permissions.
        let mut process = Command::new("intel_gpu_top")
            .args(["-J", "-s", "1000", "-o", "-"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let stdout = process.stdout.take()?;
        let child = Arc::new(Mutex::new(process));
        let latest = Arc::new(Mutex::new(None));
        let reader_latest = Arc::clone(&latest);
        let reader_child = Arc::clone(&child);

        let worker = match thread::Builder::new()
            .name("ruby-shell-intel-gpu".into())
            .spawn(move || {
                let reader = BufReader::new(stdout);
                let samples = serde_json::Deserializer::from_reader(reader)
                    .into_iter::<Value>();

                for sample in samples {
                    let Ok(sample) = sample else { break };
                    if let Some(percent) = parse_intel_gpu_sample(&sample) {
                        if let Ok(mut current) = reader_latest.lock() {
                            *current = Some(percent);
                        }
                    }
                }

                if let Ok(mut current) = reader_latest.lock() {
                    *current = None;
                }
                // Reap a process that exits because perf counters are unavailable.
                if let Ok(mut process) = reader_child.lock() {
                    let _ = process.wait();
                }
            }) {
            Ok(worker) => worker,
            Err(_) => {
                if let Ok(mut process) = child.lock() {
                    let _ = process.kill();
                    let _ = process.wait();
                }
                return None;
            }
        };

        Some(Self {
            latest,
            child,
            worker: Some(worker),
        })
    }

    fn latest(&self) -> Option<f64> {
        self.latest.lock().ok().and_then(|value| *value)
    }
}

impl Drop for IntelGpuSampler {
    fn drop(&mut self) {
        // Closing stdout by terminating the child releases the reader thread.
        if let Ok(mut process) = self.child.lock() {
            let _ = process.kill();
            let _ = process.wait();
        }
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn has_intel_gpu() -> bool {
    let Ok(entries) = fs::read_dir("/sys/class/drm") else {
        return false;
    };
    entries.flatten().any(|entry| {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        name.starts_with("card")
            && !name.contains('-')
            && fs::read_to_string(entry.path().join("device/vendor"))
                .is_ok_and(|vendor| vendor.trim() == "0x8086")
    })
}

fn parse_intel_gpu_sample(value: &Value) -> Option<f64> {
    if let Some(samples) = value.as_array() {
        return samples.iter().filter_map(parse_intel_gpu_sample).reduce(f64::max);
    }
    let engines = value.get("engines")?.as_object()?;
    engines
        .values()
        .filter_map(|engine| engine.get("busy").and_then(Value::as_f64))
        .reduce(f64::max)
        .map(|busy| busy.clamp(0.0, 100.0))
}

fn read_cpu(previous: Option<(u64, u64)>) -> (Option<f64>, Option<(u64, u64)>) {
    let Ok(contents) = fs::read_to_string("/proc/stat") else {
        return (None, previous);
    };
    parse_cpu_snapshot(&contents, previous)
}

fn parse_cpu_snapshot(
    contents: &str,
    previous: Option<(u64, u64)>,
) -> (Option<f64>, Option<(u64, u64)>) {
    let Some(line) = contents.lines().next() else {
        return (None, previous);
    };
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
    let Ok(contents) = fs::read_to_string("/proc/meminfo") else {
        return (0.0, 0.0);
    };
    let mut total = 0_u64;
    let mut available = 0_u64;
    for line in contents.lines() {
        let mut fields = line.split_whitespace();
        match fields.next() {
            Some("MemTotal:") => total = fields.next().and_then(|v| v.parse().ok()).unwrap_or(0),
            Some("MemAvailable:") => {
                available = fields.next().and_then(|v| v.parse().ok()).unwrap_or(0)
            }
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
        if !name.starts_with("card") || name.contains('-') {
            continue;
        }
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
        return (percent, status.trim() == "Charging");
    }

    (None, false)
}

#[cfg(test)]
mod tests {
    use super::{parse_cpu_snapshot, parse_intel_gpu_sample};
    use serde_json::json;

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

    #[test]
    fn intel_gpu_sample_uses_peak_engine_busy() {
        let sample = json!({
            "engines": {
                "Render/3D/0": { "busy": 42.5 },
                "Video/0": { "busy": 10.0 },
                "Blitter/0": { "busy": 0.0 }
            }
        });
        assert_eq!(parse_intel_gpu_sample(&sample), Some(42.5));
    }

    #[test]
    fn intel_gpu_sample_accepts_array_output() {
        let sample = json!([
            { "engines": { "Render/3D/0": { "busy": 10.0 } } },
            { "engines": { "Render/3D/0": { "busy": 35.0 } } }
        ]);
        assert_eq!(parse_intel_gpu_sample(&sample), Some(35.0));
    }
}
