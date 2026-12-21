use mpris::PlayerFinder;
use std::{
    sync::mpsc::{self, Receiver, Sender},
    thread,
    time::Duration,
};

#[derive(Clone, Debug, Default)]
pub struct MediaInfo {
    pub identity: String,
    pub title: String,
    pub artist: String,
    pub playing: bool,
    pub can_previous: bool,
    pub can_next: bool,
    pub can_pause: bool,
    pub can_play: bool,
    pub can_seek: bool,
    pub position_seconds: f64,
    pub length_seconds: f64,
}

#[derive(Clone, Copy, Debug)]
pub enum MediaCommand {
    PlayPause,
    Previous,
    Next,
    SeekBackward,
    SeekForward,
}

pub struct MediaBridge {
    pub updates: Receiver<Option<MediaInfo>>,
    pub commands: Sender<MediaCommand>,
}

fn read_snapshot(player: &mpris::Player) -> MediaInfo {
    let metadata = player.get_metadata().ok();
    let status = player.get_playback_status().map(|v| format!("{v:?}")).unwrap_or_default();

    MediaInfo {
        identity: player.identity().to_string(),
        title: metadata.as_ref().and_then(|v| v.title()).unwrap_or("").to_string(),
        artist: metadata.as_ref().and_then(|v| v.artists())
            .map(|v| v.join(", ")).unwrap_or_default(),
        playing: status == "Playing",
        can_previous: player.can_go_previous().unwrap_or(false),
        can_next: player.can_go_next().unwrap_or(false),
        can_pause: player.can_pause().unwrap_or(false),
        can_play: player.can_play().unwrap_or(false),
        can_seek: player.can_seek().unwrap_or(false),
        position_seconds: player.get_position().map(|v| v.as_secs_f64()).unwrap_or(0.0),
        length_seconds: metadata.as_ref().and_then(|v| v.length())
            .map(|v| v.as_secs_f64()).unwrap_or(0.0),
    }
}

fn run_command(command: MediaCommand) {
    let Ok(finder) = PlayerFinder::new() else { return; };
    let Ok(player) = finder.find_active() else { return; };
    match command {
        MediaCommand::PlayPause => { let _ = player.checked_play_pause(); }
        MediaCommand::Previous => { let _ = player.checked_previous(); }
        MediaCommand::Next => { let _ = player.checked_next(); }
        MediaCommand::SeekBackward => { let _ = player.checked_seek(-10_000_000); }
        MediaCommand::SeekForward => { let _ = player.checked_seek(10_000_000); }
    }
}

/// Player objects stay on their owning worker thread (the dbus library is
/// intentionally not Send/Sync). UI updates arrive only when MPRIS emits events.
pub fn start() -> MediaBridge {
    let (updates_tx, updates_rx) = mpsc::channel();
    let (commands_tx, commands_rx) = mpsc::channel();

    thread::Builder::new().name("ruby-mpris-events".into()).spawn(move || loop {
        let player = PlayerFinder::new().ok().and_then(|finder| finder.find_active().ok());
        let Some(player) = player else {
            let _ = updates_tx.send(None);
            thread::sleep(Duration::from_secs(2));
            continue;
        };

        let _ = updates_tx.send(Some(read_snapshot(&player)));
        match player.events() {
            Ok(mut events) => loop {
                match events.next() {
                    Some(Ok(_)) => { let _ = updates_tx.send(Some(read_snapshot(&player))); }
                    Some(Err(_)) | None => break,
                }
                if !player.is_running() { break; }
            },
            Err(_) => thread::sleep(Duration::from_secs(1)),
        }
        let _ = updates_tx.send(None);
        thread::sleep(Duration::from_millis(500));
    }).expect("failed to start MPRIS event worker");

    thread::Builder::new().name("ruby-mpris-commands".into()).spawn(move || {
        while let Ok(command) = commands_rx.recv() { run_command(command); }
    }).expect("failed to start MPRIS command worker");

    MediaBridge { updates: updates_rx, commands: commands_tx }
}
