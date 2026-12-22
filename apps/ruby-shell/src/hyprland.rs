use async_channel::{Sender, TrySendError};
use serde_json::Value;
use std::{
    env,
    io::{BufRead, BufReader, Read, Write},
    os::unix::net::UnixStream,
    path::PathBuf,
    thread,
    time::Duration,
};

#[derive(Clone, Debug, Default)]
pub struct MonitorState {
    pub name: String,
    pub active_workspace: i64,
    pub focused: bool,
}

#[derive(Clone, Debug, Default)]
pub struct WorkspaceState {
    pub id: i64,
    pub monitor: String,
    pub windows: usize,
    pub urgent: bool,
}

#[derive(Clone, Debug, Default)]
pub struct HyprState {
    pub monitors: Vec<MonitorState>,
    pub workspaces: Vec<WorkspaceState>,
}

impl HyprState {
    pub fn active_workspace(&self, monitor: &str) -> Option<i64> {
        self.monitors.iter().find(|item| item.name == monitor).map(|item| item.active_workspace)
    }

    pub fn workspace(&self, id: i64, monitor: &str) -> Option<&WorkspaceState> {
        self.workspaces.iter().find(|item| item.id == id && item.monitor == monitor)
    }

    pub fn focused_monitor(&self) -> Option<&str> {
        self.monitors.iter().find(|item| item.focused).map(|item| item.name.as_str())
            .or_else(|| self.monitors.first().map(|item| item.name.as_str()))
    }
}

fn instance_dir() -> Result<PathBuf, String> {
    let runtime = env::var_os("XDG_RUNTIME_DIR").ok_or("XDG_RUNTIME_DIR is not set")?;
    let signature = env::var("HYPRLAND_INSTANCE_SIGNATURE")
        .map_err(|_| "HYPRLAND_INSTANCE_SIGNATURE is not set".to_string())?;
    Ok(PathBuf::from(runtime).join("hypr").join(signature))
}

fn request(command: &str) -> Result<String, String> {
    let path = instance_dir()?.join(".socket.sock");
    let mut stream = UnixStream::connect(&path).map_err(|e| format!("Hyprland IPC connect: {e}"))?;
    stream.set_read_timeout(Some(Duration::from_secs(2))).map_err(|e| e.to_string())?;
    stream.write_all(command.as_bytes()).map_err(|e| format!("Hyprland IPC write: {e}"))?;
    stream.shutdown(std::net::Shutdown::Write).map_err(|e| e.to_string())?;
    let mut response = String::new();
    stream.read_to_string(&mut response).map_err(|e| format!("Hyprland IPC read: {e}"))?;
    Ok(response)
}

pub fn query_state() -> Result<HyprState, String> {
    let monitors_json: Value = serde_json::from_str(&request("j/monitors")?)
        .map_err(|e| format!("Invalid monitor response: {e}"))?;
    let workspaces_json: Value = serde_json::from_str(&request("j/workspaces")?)
        .map_err(|e| format!("Invalid workspace response: {e}"))?;

    let monitors = monitors_json.as_array().into_iter().flatten().filter_map(|value| {
        Some(MonitorState {
            name: value.get("name")?.as_str()?.to_string(),
            active_workspace: value.get("activeWorkspace")
                .and_then(|w| w.get("id")).and_then(Value::as_i64).unwrap_or(0),
            focused: value.get("focused").and_then(Value::as_bool).unwrap_or(false),
        })
    }).collect();

    let workspaces = workspaces_json.as_array().into_iter().flatten().filter_map(|value| {
        Some(WorkspaceState {
            id: value.get("id")?.as_i64()?,
            monitor: value.get("monitor")?.as_str()?.to_string(),
            windows: value.get("windows").and_then(Value::as_u64).unwrap_or(0) as usize,
            urgent: value.get("urgent").and_then(Value::as_bool).unwrap_or(false),
        })
    }).collect();

    Ok(HyprState { monitors, workspaces })
}

pub fn dispatch_workspace(id: i64) -> Result<(), String> {
    if id <= 0 {
        return Err(format!("Refusing invalid workspace ID: {id}"));
    }
    request(&format!("dispatch workspace {id}")).map(|_| ())
}

pub fn adjacent_workspace(first: i64, active: i64, direction: i8) -> i64 {
    let current_index = if (first..first.saturating_add(3)).contains(&active) {
        active - first
    } else {
        0
    };
    let next_index = if direction < 0 {
        (current_index + 2) % 3
    } else {
        (current_index + 1) % 3
    };
    first + next_index
}

/// Current RubyRice mapping: internal laptop panels use workspaces 4-6;
/// external displays use 1-3. The connector rule also works when only the
/// laptop panel is connected.
pub fn first_workspace_for(connector: &str) -> i64 {
    let name = connector.to_ascii_lowercase();
    if name.starts_with("edp") || name.starts_with("lvds") { 4 } else { 1 }
}

#[cfg(test)]
mod tests {
    use super::{adjacent_workspace, first_workspace_for};

    #[test]
    fn internal_panel_uses_four_to_six() {
        assert_eq!(first_workspace_for("eDP-1"), 4);
    }

    #[test]
    fn external_panel_uses_one_to_three() {
        assert_eq!(first_workspace_for("HDMI-A-1"), 1);
    }

    #[test]
    fn matching_is_case_insensitive() {
        assert_eq!(first_workspace_for("EDP-1"), 4);
    }

    #[test]
    fn workspace_navigation_wraps_inside_each_monitor_range() {
        assert_eq!(adjacent_workspace(4, 4, -1), 6);
        assert_eq!(adjacent_workspace(4, 6, 1), 4);
        assert_eq!(adjacent_workspace(1, 2, 1), 3);
        assert_eq!(adjacent_workspace(1, 2, -1), 1);
    }

    #[test]
    fn workspace_navigation_recovers_from_an_unexpected_active_id() {
        assert_eq!(adjacent_workspace(4, 99, 1), 5);
        assert_eq!(adjacent_workspace(4, -1, -1), 6);
    }
}

pub fn spawn_event_listener(sender: Sender<()>) {
    thread::Builder::new().name("ruby-hyprland-events".into()).spawn(move || loop {
        let path = match instance_dir() {
            Ok(dir) => dir.join(".socket2.sock"),
            Err(_) => {
                thread::sleep(Duration::from_secs(2));
                continue;
            }
        };

        match UnixStream::connect(path) {
            Ok(stream) => {
                let reader = BufReader::new(stream);
                for line in reader.lines() {
                    match line {
                        Ok(event) => {
                            if event.starts_with("workspace>>")
                                || event.starts_with("focusedmon>>")
                                || event.starts_with("createworkspace>>")
                                || event.starts_with("destroyworkspace>>")
                                || event.starts_with("moveworkspace>>")
                                || event.starts_with("monitoradded>>")
                                || event.starts_with("monitorremoved>>")
                                || event.starts_with("renameworkspace>>")
                            {
                                match sender.try_send(()) {
                                    Ok(()) | Err(TrySendError::Full(())) => {}
                                    Err(TrySendError::Closed(())) => return,
                                }
                            }
                        }
                        Err(_) => break,
                    }
                }
            }
            Err(_) => thread::sleep(Duration::from_secs(2)),
        }
        thread::sleep(Duration::from_millis(500));
    }).expect("failed to start Hyprland event listener");
}
