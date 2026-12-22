use async_channel::{Receiver, Sender, unbounded};
use mpris::PlayerFinder;
use std::{
    thread,
    time::Duration,
};

#[derive(Clone, Debug, Default)]
pub struct MediaInfo {
    pub identity: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub art_url: Option<String>,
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
    SeekTo(f64),
}

pub struct MediaBridge {
    pub updates: Receiver<Option<MediaInfo>>,
    pub commands: Sender<MediaCommand>,
}

fn read_snapshot(player: &mpris::Player, progress: &mpris::Progress) -> MediaInfo {
    let metadata = progress.metadata();

    MediaInfo {
        identity: player.identity().to_string(),
        title: metadata.title().unwrap_or("").to_string(),
        artist: metadata.artists().map(|items| items.join(", ")).unwrap_or_default(),
        album: metadata.album_name().unwrap_or("").to_string(),
        art_url: metadata.art_url().map(str::to_string),
        playing: format!("{:?}", progress.playback_status()) == "Playing",
        can_previous: player.can_go_previous().unwrap_or(false),
        can_next: player.can_go_next().unwrap_or(false),
        can_pause: player.can_pause().unwrap_or(false),
        can_play: player.can_play().unwrap_or(false),
        can_seek: player.can_seek().unwrap_or(false),
        position_seconds: progress.position().as_secs_f64(),
        length_seconds: progress.length().map(|value| value.as_secs_f64()).unwrap_or(0.0),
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
        MediaCommand::SeekTo(seconds) => {
            if !seconds.is_finite() { return; }
            let Ok(metadata) = player.get_metadata() else { return; };
            let Some(track_id) = metadata.track_id() else { return; };
            let target = Duration::from_secs_f64(seconds.max(0.0));
            let _ = player.checked_set_position(track_id, &target);
        }
    }
}

/// Player and progress tracker stay on their owning worker thread because
/// the D-Bus player handle is intentionally not Send/Sync. track_progress()
/// waits for D-Bus events and produces a lightweight one-second progress tick.
pub fn start() -> MediaBridge {
    let (updates_tx, updates_rx) = unbounded();
    let (commands_tx, commands_rx) = unbounded();

    thread::Builder::new()
        .name("ruby-mpris-events".into())
        .spawn(move || loop {
            let player = PlayerFinder::new().ok().and_then(|finder| finder.find_active().ok());
            let Some(player) = player else {
                if updates_tx.send_blocking(None).is_err() { return; }
                thread::sleep(Duration::from_secs(2));
                continue;
            };

            let mut progress = match player.track_progress(1_000) {
                Ok(progress) => progress,
                Err(_) => {
                    thread::sleep(Duration::from_secs(1));
                    continue;
                }
            };

            loop {
                let tick = progress.tick();
                let snapshot = read_snapshot(&player, tick.progress);
                if updates_tx.send_blocking(Some(snapshot)).is_err() { return; }

                if tick.player_quit || !player.is_running() {
                    break;
                }
            }

            if updates_tx.send_blocking(None).is_err() { return; }
            thread::sleep(Duration::from_millis(400));
        })
        .expect("failed to start MPRIS event worker");

    thread::Builder::new()
        .name("ruby-mpris-commands".into())
        .spawn(move || {
            while let Ok(command) = commands_rx.recv_blocking() {
                run_command(command);
            }
        })
        .expect("failed to start MPRIS command worker");

    MediaBridge {
        updates: updates_rx,
        commands: commands_tx,
    }
}
