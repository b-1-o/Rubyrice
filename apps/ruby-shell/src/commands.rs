use async_channel::{Receiver, bounded};
use std::{
    fs,
    io::{Read, Write},
    os::unix::{
        fs::PermissionsExt,
        net::{UnixListener, UnixStream},
    },
    path::PathBuf,
    thread,
};

#[derive(Clone, Copy, Debug)]
pub enum ShellCommand {
    ToggleControlCenter,
    ToggleLauncher,
    WorkspacePrevious,
    WorkspaceNext,
}

impl ShellCommand {
    fn parse(value: &str) -> Option<Self> {
        match value.trim() {
            "toggle-control-center" => Some(Self::ToggleControlCenter),
            "toggle-launcher" => Some(Self::ToggleLauncher),
            "workspace-prev" => Some(Self::WorkspacePrevious),
            "workspace-next" => Some(Self::WorkspaceNext),
            _ => None,
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::ToggleControlCenter => "toggle-control-center",
            Self::ToggleLauncher => "toggle-launcher",
            Self::WorkspacePrevious => "workspace-prev",
            Self::WorkspaceNext => "workspace-next",
        }
    }
}

fn socket_path() -> Result<PathBuf, String> {
    let runtime = std::env::var_os("XDG_RUNTIME_DIR")
        .ok_or_else(|| "XDG_RUNTIME_DIR is not set".to_string())?;
    Ok(PathBuf::from(runtime).join("rubyrice").join("shell.sock"))
}

/// Send a one-shot command to the user's running RubyShell instance.
/// The socket lives under the per-user runtime directory (0700 directory,
/// 0600 socket), so it is not exposed to other local accounts.
pub fn send(command: &str) -> Result<(), String> {
    let parsed = ShellCommand::parse(command)
        .ok_or_else(|| format!("Unknown RubyShell command: {command}"))?;
    let mut stream = UnixStream::connect(socket_path()?)
        .map_err(|error| format!("RubyShell is not running: {error}"))?;
    stream
        .write_all(parsed.as_str().as_bytes())
        .map_err(|error| format!("Cannot send RubyShell command: {error}"))?;
    stream
        .shutdown(std::net::Shutdown::Write)
        .map_err(|error| error.to_string())?;
    Ok(())
}

/// Start the local command endpoint and return an async receiver. The socket
/// worker blocks on I/O; the GTK main context wakes only when a command arrives.
pub fn start() -> Result<Receiver<ShellCommand>, String> {
    let path = socket_path()?;
    let parent = path
        .parent()
        .ok_or_else(|| "Invalid RubyShell socket path".to_string())?;
    fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    fs::set_permissions(parent, fs::Permissions::from_mode(0o700))
        .map_err(|error| error.to_string())?;

    if path.exists() {
        match UnixStream::connect(&path) {
            Ok(_) => return Err("Another RubyShell instance is already listening".into()),
            Err(_) => fs::remove_file(&path).map_err(|error| error.to_string())?,
        }
    }

    let listener = UnixListener::bind(&path).map_err(|error| error.to_string())?;
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600))
        .map_err(|error| error.to_string())?;

    let (sender, receiver) = bounded(16);
    thread::Builder::new()
        .name("ruby-shell-command-socket".into())
        .spawn(move || {
            for connection in listener.incoming() {
                let Ok(mut stream) = connection else {
                    continue;
                };
                let mut value = String::new();
                if stream.read_to_string(&mut value).is_err() {
                    continue;
                }
                if let Some(command) = ShellCommand::parse(&value)
                    && sender.send_blocking(command).is_err()
                {
                    break;
                }
            }
        })
        .map_err(|error| error.to_string())?;

    Ok(receiver)
}

#[cfg(test)]
mod tests {
    use super::ShellCommand;

    #[test]
    fn parses_control_center_command() {
        assert!(matches!(
            ShellCommand::parse("toggle-control-center"),
            Some(ShellCommand::ToggleControlCenter)
        ));
    }

    #[test]
    fn parses_launcher_command() {
        assert!(matches!(
            ShellCommand::parse("toggle-launcher"),
            Some(ShellCommand::ToggleLauncher)
        ));
    }

    #[test]
    fn parses_monitor_local_workspace_commands() {
        assert!(matches!(
            ShellCommand::parse("workspace-prev"),
            Some(ShellCommand::WorkspacePrevious)
        ));
        assert!(matches!(
            ShellCommand::parse("workspace-next"),
            Some(ShellCommand::WorkspaceNext)
        ));
    }

    #[test]
    fn rejects_unknown_commands() {
        assert!(ShellCommand::parse("reboot").is_none());
        assert!(ShellCommand::parse("arbitrary-shell-command").is_none());
    }
}
