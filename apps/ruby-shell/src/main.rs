mod commands;
mod hyprland;
mod media;
mod metrics;

use async_channel::{Sender, bounded};
use chrono::Local;
use gtk::prelude::*;
use gtk::{
    Align, Application, ApplicationWindow, Box as GtkBox, Button, Calendar, CenterBox,
    DrawingArea, EventControllerMotion, EventControllerScroll, Image, Label, Orientation, Picture,
    Popover, Scale, Stack,
};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use media::{MediaCommand, MediaInfo};
use std::{
    cell::{Cell, RefCell},
    collections::HashSet,
    process::{Command, Stdio},
    rc::Rc,
    thread,
    time::{Duration, Instant},
};

const APP_ID: &str = "dev.rubyrice.Shell";
const BAR_NAMESPACE: &str = "ruby-shell-bar";
const BAR_HEIGHT: i32 = 30;
const BAR_TOP_MARGIN: i32 = 0;
const BAR_SIDE_MARGIN: i32 = 0;

struct MediaUi {
    trigger: Button,
    title: Label,
    artist: Label,
    album: Label,
    artwork: Picture,
    artwork_uri: RefCell<Option<String>>,
    play_icon: DrawingArea,
    play_button: Button,
    previous: Button,
    next: Button,
    seek_back: Button,
    seek_forward: Button,
    progress: Scale,
    progress_updating: Rc<Cell<bool>>,
    position_label: Label,
    duration_label: Label,
}

struct BarWidgets {
    window: ApplicationWindow,
    connector: String,
    first_workspace: i64,
    cpu: MetricRing,
    ram: MetricRing,
    gpu: MetricRing,
    battery_icon: DrawingArea,
    battery_label: Label,
    clock: Label,
    workspace_buttons: Vec<WorkspaceDot>,
    popover: Popover,
    popup_stack: Stack,
    launcher_search: gtk::SearchEntry,
    media: MediaUi,
}

struct MetricRing {
    area: DrawingArea,
    value: Rc<Cell<f64>>,
}

impl MetricRing {
    fn set(&self, percent: Option<f64>, tooltip: String) {
        self.value.set(percent.unwrap_or(0.0).clamp(0.0, 100.0) / 100.0);
        self.area.set_tooltip_text(Some(&tooltip));
        self.area.queue_draw();
    }
}

fn draw_metric_ring(cr: &gtk::cairo::Context, icon: &str, level: f64, width: i32, height: i32) {
    use std::f64::consts::TAU;

    let cx = width as f64 / 2.0;
    let cy = height as f64 / 2.0;
    let radius = width.min(height) as f64 * 0.39;
    cr.set_line_width(1.25);
    cr.set_line_cap(gtk::cairo::LineCap::Round);
    cr.set_source_rgba(1.0, 1.0, 1.0, 0.18);
    cr.arc(cx, cy, radius, 0.0, TAU);
    cr.stroke().ok();

    if level > 0.001 {
        cr.set_source_rgba(0.94, 0.95, 0.97, 0.88);
        cr.arc(cx, cy, radius, -std::f64::consts::FRAC_PI_2,
               -std::f64::consts::FRAC_PI_2 + TAU * level.min(1.0));
        cr.stroke().ok();
    }

    let glyph_size = width.min(height) as f64 * 0.58;
    cr.save().ok();
    cr.translate((width as f64 - glyph_size) / 2.0, (height as f64 - glyph_size) / 2.0);
    cr.scale(glyph_size / 24.0, glyph_size / 24.0);
    draw_outline_icon(cr, icon, 24, 24);
    cr.restore().ok();
}

fn metric_ring(icon: &str) -> MetricRing {
    let area = DrawingArea::new();
    area.set_content_width(22);
    area.set_content_height(22);
    area.add_css_class("ruby-metric-ring");
    let value = Rc::new(Cell::new(0.0));
    let draw_value = value.clone();
    let icon = icon.to_string();
    area.set_draw_func(move |_, cr, width, height| {
        draw_metric_ring(cr, &icon, draw_value.get(), width, height);
    });
    MetricRing { area, value }
}

struct WorkspaceDot {
    button: Button,
    area: DrawingArea,
    width: Rc<Cell<f64>>,
    active: Rc<Cell<bool>>,
    occupied: Rc<Cell<bool>>,
    urgent: Rc<Cell<bool>>,
    hovered: Rc<Cell<bool>>,
    animation_id: Rc<Cell<u64>>,
}

fn draw_outline_icon(cr: &gtk::cairo::Context, icon: &str, width: i32, height: i32) {
    use std::f64::consts::{PI, TAU};

    let side = width.min(height).max(1) as f64;
    let scale = side / 24.0;
    cr.translate((width as f64 - side) / 2.0, (height as f64 - side) / 2.0);
    cr.scale(scale, scale);
    cr.set_source_rgba(0.93, 0.94, 0.96, 0.94);
    cr.set_line_width(1.65);
    cr.set_line_cap(gtk::cairo::LineCap::Round);
    cr.set_line_join(gtk::cairo::LineJoin::Round);

    match icon {
        "network-wireless-symbolic" | "wifi" => {
            cr.arc(12.0, 14.0, 8.0, PI * 1.18, PI * 1.82);
            cr.stroke().ok();
            cr.arc(12.0, 14.0, 5.0, PI * 1.19, PI * 1.81);
            cr.stroke().ok();
            cr.arc(12.0, 18.0, 1.15, 0.0, TAU);
            cr.fill().ok();
        }
        "bluetooth-symbolic" | "bluetooth" => {
            cr.move_to(12.0, 2.5);
            cr.line_to(12.0, 21.5);
            cr.move_to(12.0, 2.5);
            cr.line_to(19.0, 8.5);
            cr.line_to(5.0, 17.0);
            cr.move_to(12.0, 21.5);
            cr.line_to(19.0, 15.5);
            cr.line_to(5.0, 7.0);
            cr.stroke().ok();
        }
        "display-brightness-symbolic" | "brightness" => {
            cr.arc(12.0, 12.0, 4.2, 0.0, TAU);
            cr.stroke().ok();
            for angle in [0.0, PI / 4.0, PI / 2.0, 3.0 * PI / 4.0,
                          PI, 5.0 * PI / 4.0, 3.0 * PI / 2.0, 7.0 * PI / 4.0] {
                let inner = 7.3;
                let outer = 10.3;
                cr.move_to(12.0 + angle.cos() * inner, 12.0 + angle.sin() * inner);
                cr.line_to(12.0 + angle.cos() * outer, 12.0 + angle.sin() * outer);
            }
            cr.stroke().ok();
        }
        "audio-volume-high-symbolic" | "audio-volume-low-symbolic"
        | "audio-volume-muted-symbolic" | "sound" => {
            cr.move_to(3.5, 9.0);
            cr.line_to(7.0, 9.0);
            cr.line_to(12.0, 5.0);
            cr.line_to(12.0, 19.0);
            cr.line_to(7.0, 15.0);
            cr.line_to(3.5, 15.0);
            cr.close_path();
            cr.stroke().ok();
            if !icon.contains("muted") {
                cr.arc(12.0, 12.0, 5.5, -0.86, 0.86);
                cr.stroke().ok();
                cr.arc(12.0, 12.0, 8.3, -0.86, 0.86);
                cr.stroke().ok();
            } else {
                cr.move_to(16.0, 9.0);
                cr.line_to(21.0, 15.0);
                cr.move_to(21.0, 9.0);
                cr.line_to(16.0, 15.0);
                cr.stroke().ok();
            }
        }
        "preferences-system-notifications-symbolic" | "notifications" => {
            cr.move_to(5.0, 17.0);
            cr.curve_to(6.4, 15.8, 6.8, 14.2, 6.8, 11.0);
            cr.curve_to(6.8, 7.6, 8.8, 5.0, 12.0, 5.0);
            cr.curve_to(15.2, 5.0, 17.2, 7.6, 17.2, 11.0);
            cr.curve_to(17.2, 14.2, 17.6, 15.8, 19.0, 17.0);
            cr.close_path();
            cr.stroke().ok();
            cr.move_to(4.0, 18.0);
            cr.line_to(20.0, 18.0);
            cr.move_to(10.0, 20.0);
            cr.curve_to(10.8, 21.4, 13.2, 21.4, 14.0, 20.0);
            cr.stroke().ok();
        }
        "weather-few-clouds-symbolic" | "cloud" => {
            cr.move_to(5.0, 18.0);
            cr.curve_to(2.2, 17.5, 2.3, 13.2, 5.4, 12.4);
            cr.curve_to(5.7, 8.2, 11.2, 6.8, 13.6, 10.0);
            cr.curve_to(17.6, 8.8, 21.0, 11.4, 20.4, 15.0);
            cr.curve_to(20.1, 17.0, 18.7, 18.0, 16.5, 18.0);
            cr.close_path();
            cr.stroke().ok();
        }
        "x-office-calendar-symbolic" | "calendar" => {
            cr.move_to(5.0, 4.5);
            cr.line_to(19.0, 4.5);
            cr.curve_to(20.1, 4.5, 20.5, 5.0, 20.5, 6.1);
            cr.line_to(20.5, 18.7);
            cr.curve_to(20.5, 19.8, 20.0, 20.5, 19.0, 20.5);
            cr.line_to(5.0, 20.5);
            cr.curve_to(3.9, 20.5, 3.5, 19.8, 3.5, 18.7);
            cr.line_to(3.5, 6.1);
            cr.curve_to(3.5, 5.0, 4.0, 4.5, 5.0, 4.5);
            cr.stroke().ok();
            cr.move_to(8.0, 2.8);
            cr.line_to(8.0, 7.0);
            cr.move_to(16.0, 2.8);
            cr.line_to(16.0, 7.0);
            cr.move_to(4.0, 9.0);
            cr.line_to(20.0, 9.0);
            cr.move_to(8.0, 12.0);
            cr.line_to(8.0, 12.1);
            cr.move_to(12.0, 12.0);
            cr.line_to(12.0, 12.1);
            cr.move_to(16.0, 12.0);
            cr.line_to(16.0, 12.1);
            cr.move_to(8.0, 16.0);
            cr.line_to(8.0, 16.1);
            cr.move_to(12.0, 16.0);
            cr.line_to(12.0, 16.1);
            cr.move_to(16.0, 16.0);
            cr.line_to(16.0, 16.1);
            cr.stroke().ok();
        }
        "view-grid-symbolic" | "grid" => {
            for (x, y) in [(4.0, 4.0), (14.0, 4.0), (4.0, 14.0), (14.0, 14.0)] {
                cr.rectangle(x, y, 6.0, 6.0);
            }
            cr.stroke().ok();
        }
        "view-refresh-symbolic" | "refresh" => {
            cr.arc(12.0, 12.0, 8.0, -2.3, 0.35);
            cr.stroke().ok();
            cr.move_to(18.0, 3.7);
            cr.line_to(19.2, 8.0);
            cr.line_to(15.0, 7.0);
            cr.stroke().ok();
        }
        "media-playback-start-symbolic" | "play" => {
            cr.move_to(8.0, 5.0);
            cr.line_to(19.0, 12.0);
            cr.line_to(8.0, 19.0);
            cr.close_path();
            cr.stroke().ok();
        }
        "media-playback-pause-symbolic" | "pause" => {
            cr.move_to(8.0, 5.0);
            cr.line_to(8.0, 19.0);
            cr.move_to(16.0, 5.0);
            cr.line_to(16.0, 19.0);
            cr.stroke().ok();
        }
        "media-skip-backward-symbolic" | "previous" => {
            cr.move_to(6.0, 5.0);
            cr.line_to(6.0, 19.0);
            cr.move_to(18.0, 5.0);
            cr.line_to(9.0, 12.0);
            cr.line_to(18.0, 19.0);
            cr.close_path();
            cr.stroke().ok();
        }
        "media-skip-forward-symbolic" | "next" => {
            cr.move_to(18.0, 5.0);
            cr.line_to(18.0, 19.0);
            cr.move_to(6.0, 5.0);
            cr.line_to(15.0, 12.0);
            cr.line_to(6.0, 19.0);
            cr.close_path();
            cr.stroke().ok();
        }
        "media-seek-backward-symbolic" | "seek-back" => {
            cr.arc(12.0, 12.0, 7.0, 0.0, TAU);
            cr.stroke().ok();
            cr.move_to(12.0, 8.0);
            cr.line_to(9.0, 12.0);
            cr.line_to(12.0, 16.0);
            cr.move_to(16.0, 8.0);
            cr.line_to(13.0, 12.0);
            cr.line_to(16.0, 16.0);
            cr.stroke().ok();
        }
        "media-seek-forward-symbolic" | "seek-forward" => {
            cr.arc(12.0, 12.0, 7.0, 0.0, TAU);
            cr.stroke().ok();
            cr.move_to(8.0, 8.0);
            cr.line_to(11.0, 12.0);
            cr.line_to(8.0, 16.0);
            cr.move_to(12.0, 8.0);
            cr.line_to(15.0, 12.0);
            cr.line_to(12.0, 16.0);
            cr.stroke().ok();
        }
        "cpu" => {
            cr.rectangle(7.0, 7.0, 10.0, 10.0);
            for point in [9.0, 12.0, 15.0] {
                cr.move_to(point, 4.0);
                cr.line_to(point, 7.0);
                cr.move_to(point, 17.0);
                cr.line_to(point, 20.0);
                cr.move_to(4.0, point);
                cr.line_to(7.0, point);
                cr.move_to(17.0, point);
                cr.line_to(20.0, point);
            }
            cr.stroke().ok();
        }
        "ram" => {
            cr.rectangle(3.5, 8.0, 17.0, 8.0);
            cr.stroke().ok();
            for point in [7.0, 11.0, 15.0, 19.0] {
                cr.move_to(point, 10.0);
                cr.line_to(point, 14.0);
                cr.move_to(point, 16.0);
                cr.line_to(point, 19.0);
            }
            cr.stroke().ok();
        }
        "gpu" => {
            cr.rectangle(5.0, 5.0, 14.0, 14.0);
            cr.rectangle(9.0, 9.0, 6.0, 6.0);
            for point in [8.0, 12.0, 16.0] {
                cr.move_to(point, 2.5);
                cr.line_to(point, 5.0);
                cr.move_to(point, 19.0);
                cr.line_to(point, 21.5);
            }
            cr.stroke().ok();
        }
        "battery-full-symbolic" | "battery-good-symbolic" | "battery-medium-symbolic"
        | "battery-low-symbolic" | "battery-full-charging-symbolic" | "battery" => {
            cr.rectangle(3.0, 7.0, 17.0, 10.0);
            cr.stroke().ok();
            cr.rectangle(20.0, 10.0, 1.5, 4.0);
            cr.stroke().ok();
            cr.move_to(6.0, 10.0);
            cr.line_to(6.0, 14.0);
            cr.move_to(9.0, 10.0);
            cr.line_to(9.0, 14.0);
            cr.stroke().ok();
        }
        _ => {
            cr.arc(12.0, 12.0, 8.0, 0.0, TAU);
            cr.stroke().ok();
            cr.arc(12.0, 12.0, 1.1, 0.0, TAU);
            cr.fill().ok();
        }
    }
}

fn set_outline_icon(area: &DrawingArea, icon: &str) {
    let name = icon.to_string();
    area.set_draw_func(move |_, cr, width, height| draw_outline_icon(cr, &name, width, height));
    area.queue_draw();
}

fn outline_icon(icon: &str, size: i32) -> DrawingArea {
    let area = DrawingArea::new();
    area.set_content_width(size);
    area.set_content_height(size);
    set_outline_icon(&area, icon);
    area
}

fn icon_button(icon: &str, tooltip: &str) -> Button {
    let image = outline_icon(icon, 17);
    let button = Button::new();
    button.set_child(Some(&image));
    button.add_css_class("ruby-icon-button");
    button.set_tooltip_text(Some(tooltip));
    button
}

fn workspace_dot(id: i64) -> WorkspaceDot {
    let button = Button::new();
    button.add_css_class("ruby-workspace-dot");
    button.set_tooltip_text(Some(&format!("Workspace {id}")));

    let width = Rc::new(Cell::new(7.0));
    let active = Rc::new(Cell::new(false));
    let occupied = Rc::new(Cell::new(false));
    let urgent = Rc::new(Cell::new(false));
    let hovered = Rc::new(Cell::new(false));
    let animation_id = Rc::new(Cell::new(0_u64));

    let area = DrawingArea::new();
    area.set_content_width(7);
    area.set_content_height(22);
    {
        let width = width.clone();
        let active = active.clone();
        let occupied = occupied.clone();
        let urgent = urgent.clone();
        let hovered = hovered.clone();
        area.set_draw_func(move |_, cr, w, h| {
            let pill_width = width.get().min(w as f64).max(3.0);
            let pill_height = if active.get() { 6.0 } else { 5.0 };
            let x = (w as f64 - pill_width) / 2.0;
            let y = (h as f64 - pill_height) / 2.0;
            let radius = pill_height / 2.0;

            let color = if urgent.get() {
                (0.96, 0.43, 0.47, 0.98)
            } else if active.get() {
                (0.96, 0.96, 0.98, 0.98)
            } else if hovered.get() {
                (0.88, 0.89, 0.92, 0.78)
            } else if occupied.get() {
                (0.88, 0.89, 0.92, 0.48)
            } else {
                (0.88, 0.89, 0.92, 0.27)
            };

            cr.set_source_rgba(color.0, color.1, color.2, color.3);
            cr.new_sub_path();
            cr.arc(x + radius, y + radius, radius, std::f64::consts::PI, 3.0 * std::f64::consts::PI / 2.0);
            cr.arc(x + pill_width - radius, y + radius, radius, 3.0 * std::f64::consts::PI / 2.0, 0.0);
            cr.arc(x + pill_width - radius, y + pill_height - radius, radius, 0.0, std::f64::consts::PI / 2.0);
            cr.arc(x + radius, y + pill_height - radius, radius, std::f64::consts::PI / 2.0, std::f64::consts::PI);
            cr.close_path();
            cr.fill().ok();
        });
    }
    button.set_child(Some(&area));

    let motion = EventControllerMotion::new();
    {
        let hovered = hovered.clone();
        let area = area.clone();
        motion.connect_enter(move |_, _, _| {
            hovered.set(true);
            area.queue_draw();
        });
    }
    {
        let hovered = hovered.clone();
        let area = area.clone();
        motion.connect_leave(move |_| {
            hovered.set(false);
            area.queue_draw();
        });
    }
    button.add_controller(motion);

    WorkspaceDot { button, area, width, active, occupied, urgent, hovered, animation_id }
}

fn animate_workspace_dot(dot: &WorkspaceDot, target: f64) {
    let from = dot.width.get();
    if (from - target).abs() < 0.4 {
        return;
    }

    let generation = dot.animation_id.get().wrapping_add(1);
    dot.animation_id.set(generation);
    let width = dot.width.clone();
    let area = dot.area.clone();
    let animation_id = dot.animation_id.clone();
    let started = Instant::now();

    gtk::glib::timeout_add_local(Duration::from_millis(16), move || {
        if animation_id.get() != generation {
            return gtk::glib::ControlFlow::Break;
        }
        let progress = (started.elapsed().as_secs_f64() / 0.22).clamp(0.0, 1.0);
        let eased = 1.0 - (1.0 - progress).powi(3);
        let value = from + (target - from) * eased;
        width.set(value);
        area.set_content_width(value.ceil() as i32);
        area.queue_draw();

        if progress >= 1.0 {
            gtk::glib::ControlFlow::Break
        } else {
            gtk::glib::ControlFlow::Continue
        }
    });
}

fn run_command(program: &str, args: &[&str]) {
    match Command::new(program).args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() {
        Ok(_) => {}
        Err(error) => eprintln!("RubyShell: {program}: {error}"),
    }
}

fn command_output(program: &str, args: &[&str]) -> Option<String> {
    let output = Command::new(program).args(args).stdin(Stdio::null()).output().ok()?;
    output.status.success().then(|| String::from_utf8_lossy(&output.stdout).trim().to_string())
}

fn command_status(program: &str, args: &[&str]) -> bool {
    Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

fn page_title(text: &str) -> Label {
    let label = Label::new(Some(text));
    label.set_halign(Align::Start);
    label.add_css_class("ruby-popup-title");
    label
}

fn muted_label(text: &str) -> Label {
    let label = Label::new(Some(text));
    label.set_halign(Align::Start);
    label.add_css_class("ruby-muted");
    label
}

fn make_page() -> GtkBox {
    let page = GtkBox::new(Orientation::Vertical, 12);
    page.set_margin_top(16);
    page.set_margin_bottom(16);
    page.set_margin_start(18);
    page.set_margin_end(18);
    page
}

fn weather_city_path() -> Option<std::path::PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| std::path::PathBuf::from(home).join(".config")))?;
    Some(base.join("rubyrice").join("weather-city"))
}

fn load_weather_city() -> String {
    weather_city_path()
        .and_then(|path| std::fs::read_to_string(path).ok())
        .unwrap_or_default()
        .trim()
        .to_string()
}

fn save_weather_city(city: &str) -> Result<(), String> {
    let path = weather_city_path().ok_or("Cannot determine the config directory")?;
    let parent = path.parent().ok_or("Invalid weather config path")?;
    std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    std::fs::write(path, city.trim()).map_err(|error| error.to_string())
}

fn weather_code_text(code: i64) -> &'static str {
    match code {
        0 => "Clear",
        1 => "Mainly clear",
        2 => "Partly cloudy",
        3 => "Overcast",
        45 | 48 => "Fog",
        51 | 53 | 55 | 56 | 57 => "Drizzle",
        61 | 63 | 65 | 66 | 67 => "Rain",
        71 | 73 | 75 | 77 => "Snow",
        80 | 81 | 82 => "Rain showers",
        85 | 86 => "Snow showers",
        95 | 96 | 99 => "Thunderstorm",
        _ => "Weather unavailable",
    }
}

fn fetch_weather(city: &str) -> Result<String, String> {
    let geocoding = Command::new("curl")
        .args([
            "--fail", "--silent", "--show-error", "--max-time", "8", "--get",
            "https://geocoding-api.open-meteo.com/v1/search",
            "--data-urlencode", &format!("name={city}"),
            "--data-urlencode", "count=1",
            "--data-urlencode", "language=en",
            "--data-urlencode", "format=json",
        ])
        .stdin(Stdio::null())
        .output()
        .map_err(|error| format!("Cannot start curl: {error}"))?;

    if !geocoding.status.success() {
        return Err("Could not find this city. Check the name and connection.".into());
    }

    let location: serde_json::Value = serde_json::from_slice(&geocoding.stdout)
        .map_err(|_| "Invalid geocoding response".to_string())?;
    let result = location.get("results")
        .and_then(|value| value.as_array())
        .and_then(|value| value.first())
        .ok_or_else(|| "City not found. Try a nearby city name.".to_string())?;

    let latitude = result.get("latitude").and_then(|value| value.as_f64())
        .ok_or_else(|| "Latitude is missing from the location result".to_string())?;
    let longitude = result.get("longitude").and_then(|value| value.as_f64())
        .ok_or_else(|| "Longitude is missing from the location result".to_string())?;
    let place = result.get("name").and_then(|value| value.as_str()).unwrap_or(city);
    let region = result.get("admin1").and_then(|value| value.as_str()).unwrap_or("");

    let forecast = Command::new("curl")
        .args([
            "--fail", "--silent", "--show-error", "--max-time", "8", "--get",
            "https://api.open-meteo.com/v1/forecast",
            "--data-urlencode", &format!("latitude={latitude}"),
            "--data-urlencode", &format!("longitude={longitude}"),
            "--data-urlencode", "current=temperature_2m,apparent_temperature,relative_humidity_2m,weather_code,wind_speed_10m",
            "--data-urlencode", "daily=weather_code,temperature_2m_max,temperature_2m_min",
            "--data-urlencode", "forecast_days=5",
            "--data-urlencode", "temperature_unit=fahrenheit",
            "--data-urlencode", "wind_speed_unit=mph",
            "--data-urlencode", "timezone=auto",
        ])
        .stdin(Stdio::null())
        .output()
        .map_err(|error| format!("Cannot start curl: {error}"))?;

    if !forecast.status.success() {
        return Err("Forecast service is unavailable. Try again later.".into());
    }

    let data: serde_json::Value = serde_json::from_slice(&forecast.stdout)
        .map_err(|_| "Invalid forecast response".to_string())?;
    let current = data.get("current").ok_or("Current conditions unavailable")?;
    let temperature = current.get("temperature_2m").and_then(|value| value.as_f64())
        .ok_or("Temperature unavailable")?;
    let feels_like = current.get("apparent_temperature").and_then(|value| value.as_f64());
    let humidity = current.get("relative_humidity_2m").and_then(|value| value.as_i64());
    let wind = current.get("wind_speed_10m").and_then(|value| value.as_f64());
    let code = current.get("weather_code").and_then(|value| value.as_i64()).unwrap_or(-1);

    let mut summary = format!(
        "{place}{region_suffix}  ·  {temperature:.0}°F  ·  {}",
        weather_code_text(code),
        region_suffix = if region.is_empty() { String::new() } else { format!(", {region}") },
    );
    if let Some(value) = feels_like {
        summary.push_str(&format!("\nFeels like {value:.0}°F"));
    }
    if let Some(value) = humidity {
        summary.push_str(&format!("  ·  Humidity {value}%"));
    }
    if let Some(value) = wind {
        summary.push_str(&format!("  ·  Wind {value:.0} mph"));
    }

    if let Some(daily) = data.get("daily") {
        let dates = daily.get("time").and_then(|value| value.as_array());
        let codes = daily.get("weather_code").and_then(|value| value.as_array());
        let highs = daily.get("temperature_2m_max").and_then(|value| value.as_array());
        let lows = daily.get("temperature_2m_min").and_then(|value| value.as_array());
        if let (Some(dates), Some(codes), Some(highs), Some(lows)) = (dates, codes, highs, lows) {
            for index in 0..dates.len().min(5) {
                let date = dates[index].as_str().unwrap_or("");
                let day = date.rsplit('-').next().unwrap_or(date);
                let code = codes.get(index).and_then(|value| value.as_i64()).unwrap_or(-1);
                let high = highs.get(index).and_then(|value| value.as_f64()).unwrap_or(0.0);
                let low = lows.get(index).and_then(|value| value.as_f64()).unwrap_or(0.0);
                summary.push_str(&format!(
                    "\n{day}  ·  {}  ·  {:.0}° / {:.0}°",
                    weather_code_text(code), high, low
                ));
            }
        }
    }

    Ok(summary)
}

fn build_weather_page() -> GtkBox {
    let page = make_page();
    page.append(&page_title("Weather"));

    let row = GtkBox::new(Orientation::Horizontal, 8);
    let city = gtk::Entry::new();
    city.set_hexpand(true);
    city.set_placeholder_text(Some("City"));
    let saved_city = load_weather_city();
    if !saved_city.is_empty() {
        city.set_text(&saved_city);
    }

    let refresh = icon_button("view-refresh-symbolic", "Refresh forecast");
    row.append(&city);
    row.append(&refresh);
    page.append(&row);

    let result = muted_label("Enter a city and press refresh.");
    result.set_wrap(true);
    result.set_halign(Align::Fill);
    page.append(&result);

    let busy = Rc::new(Cell::new(false));
    refresh.connect_clicked({
        let city = city.clone();
        let result = result.clone();
        let refresh = refresh.clone();
        let busy = busy.clone();
        move |_| {
            if busy.replace(true) {
                return;
            }
            let location = city.text().trim().to_string();
            if location.is_empty() {
                result.set_text("Enter a city first.");
                busy.set(false);
                return;
            }
            if let Err(error) = save_weather_city(&location) {
                result.set_text(&format!("Cannot save city: {error}"));
            }
            result.set_text("Loading forecast…");
            refresh.set_sensitive(false);

            let (sender, receiver) = bounded(1);
            thread::spawn(move || {
                let response = fetch_weather(&location);
                let _ = sender.send_blocking(response);
            });

            let result_weak = result.downgrade();
            let refresh_weak = refresh.downgrade();
            let busy = busy.clone();
            gtk::glib::MainContext::default().spawn_local(async move {
                let response = receiver
                    .recv()
                    .await
                    .unwrap_or_else(|_| Err("Weather request ended unexpectedly.".into()));

                if let Some(label) = result_weak.upgrade() {
                    match response {
                        Ok(text) => label.set_text(&text),
                        Err(error) => label.set_text(&error),
                    }
                }
                if let Some(button) = refresh_weak.upgrade() {
                    button.set_sensitive(true);
                }
                busy.set(false);
            });
        }
    });

    page
}

fn build_calendar_page() -> GtkBox {
    let page = make_page();
    let calendar = Calendar::new();
    calendar.set_show_heading(true);
    calendar.set_show_day_names(true);
    calendar.set_show_week_numbers(false);
    page.append(&calendar);
    page
}

fn build_network_page() -> GtkBox {
    let page = make_page();
    page.append(&page_title("Wi-Fi"));

    let wifi_state = command_output("nmcli", &["radio", "wifi"]);
    let enabled = wifi_state.as_deref() == Some("enabled");
    let state = muted_label(if enabled {
        "Wi-Fi enabled"
    } else if wifi_state.is_some() {
        "Wi-Fi disabled"
    } else {
        "NetworkManager unavailable"
    });
    page.append(&state);

    let toggle = Button::with_label(if enabled { "Turn Wi-Fi off" } else { "Turn Wi-Fi on" });
    toggle.add_css_class("ruby-action-button");
    toggle.set_halign(Align::Fill);
    toggle.set_sensitive(wifi_state.is_some());
    toggle.connect_clicked({
        let state = state.clone();
        let toggle = toggle.clone();
        move |_| {
            let Some(current) = command_output("nmcli", &["radio", "wifi"]) else {
                state.set_text("NetworkManager unavailable");
                toggle.set_sensitive(false);
                return;
            };
            let target = if current == "enabled" { "off" } else { "on" };
            if !command_status("nmcli", &["radio", "wifi", target]) {
                state.set_text("Could not change Wi-Fi state");
                return;
            }
            let enabled = command_output("nmcli", &["radio", "wifi"])
                .is_some_and(|value| value == "enabled");
            state.set_text(if enabled { "Wi-Fi enabled" } else { "Wi-Fi disabled" });
            toggle.set_label(if enabled { "Turn Wi-Fi off" } else { "Turn Wi-Fi on" });
        }
    });
    page.append(&toggle);

    if let Some(active) = command_output("nmcli", &["-t", "-f", "active,ssid", "dev", "wifi"]) {
        if let Some(ssid) = active.lines().find_map(|line| {
            let (active, name) = line.split_once(':')?;
            (active == "yes").then_some(name)
        }) {
            page.append(&muted_label(&format!("Connected · {ssid}")));
        }
    }
    page
}

fn bluetooth_powered() -> Option<bool> {
    let output = command_output("bluetoothctl", &["show"])?;
    Some(output.lines().any(|line| line.trim() == "Powered: yes"))
}

fn build_bluetooth_page() -> GtkBox {
    let page = make_page();
    page.append(&page_title("Bluetooth"));

    let powered = bluetooth_powered();
    let state = muted_label(match powered {
        Some(true) => "Bluetooth enabled",
        Some(false) => "Bluetooth disabled",
        None => "Bluetooth adapter unavailable",
    });
    page.append(&state);

    let toggle = Button::with_label(if powered == Some(true) {
        "Turn Bluetooth off"
    } else {
        "Turn Bluetooth on"
    });
    toggle.add_css_class("ruby-action-button");
    toggle.set_sensitive(powered.is_some());
    toggle.connect_clicked({
        let state = state.clone();
        let toggle = toggle.clone();
        move |_| {
            let Some(current) = bluetooth_powered() else {
                state.set_text("Bluetooth adapter unavailable");
                toggle.set_sensitive(false);
                return;
            };
            let target = if current { "off" } else { "on" };
            if !command_status("bluetoothctl", &["power", target]) {
                state.set_text("Could not change Bluetooth state");
                return;
            }
            let enabled = bluetooth_powered().unwrap_or(current);
            state.set_text(if enabled { "Bluetooth enabled" } else { "Bluetooth disabled" });
            toggle.set_label(if enabled { "Turn Bluetooth off" } else { "Turn Bluetooth on" });
        }
    });
    page.append(&toggle);
    page
}

fn build_sound_page() -> GtkBox {
    let page = make_page();
    page.append(&page_title("Sound"));

    let current = command_output("wpctl", &["get-volume", "@DEFAULT_AUDIO_SINK@"])
        .and_then(|value| value.split_whitespace().nth(1)?.parse::<f64>().ok())
        .unwrap_or(0.5);

    let volume = Scale::with_range(Orientation::Horizontal, 0.0, 1.5, 0.01);
    volume.set_hexpand(true);
    volume.set_draw_value(false);
    volume.set_value(current);
    volume.set_sensitive(command_output("wpctl", &["get-volume", "@DEFAULT_AUDIO_SINK@"]).is_some());
    volume.connect_value_changed(|scale| {
        let value = format!("{:.2}", scale.value().clamp(0.0, 1.5));
        run_command("wpctl", &["set-volume", "@DEFAULT_AUDIO_SINK@", &value]);
    });
    page.append(&muted_label("Output volume"));
    page.append(&volume);

    let mute = Button::with_label("Mute / unmute");
    mute.add_css_class("ruby-action-button");
    mute.set_halign(Align::Fill);
    mute.set_sensitive(volume.is_sensitive());
    mute.connect_clicked(|_| {
        run_command("wpctl", &["set-mute", "@DEFAULT_AUDIO_SINK@", "toggle"]);
    });
    page.append(&mute);
    page
}

fn build_brightness_page() -> GtkBox {
    let page = make_page();
    page.append(&page_title("Brightness"));

    let current = command_output("brightnessctl", &["-m"])
        .and_then(|value| value.split(',').nth(3)?.trim_end_matches('%').parse::<f64>().ok())
        .unwrap_or(60.0);

    let brightness = Scale::with_range(Orientation::Horizontal, 1.0, 100.0, 1.0);
    brightness.set_hexpand(true);
    brightness.set_draw_value(false);
    brightness.set_value(current.clamp(1.0, 100.0));
    brightness.set_sensitive(command_output("brightnessctl", &["-m"]).is_some());
    brightness.connect_value_changed(|scale| {
        let value = format!("{:.0}%", scale.value().clamp(1.0, 100.0));
        run_command("brightnessctl", &["set", &value]);
    });
    page.append(&muted_label("Display backlight"));
    page.append(&brightness);
    page
}

fn build_notifications_page() -> GtkBox {
    let page = make_page();
    page.append(&page_title("Notifications"));
    page.append(&muted_label("Do Not Disturb"));

    let available = command_output("makoctl", &["mode"]).is_some();
    let toggle = Button::with_label("Toggle Do Not Disturb");
    toggle.add_css_class("ruby-action-button");
    toggle.set_sensitive(available);
    toggle.connect_clicked(|_| {
        run_command("makoctl", &["mode", "-t", "do-not-disturb"]);
    });
    page.append(&toggle);

    if !available {
        page.append(&muted_label("A notification service with a control interface is not installed."));
    }
    page
}

fn build_media_page(commands: Sender<MediaCommand>) -> (GtkBox, MediaUi) {
    let page = make_page();

    let title = page_title("Nothing is playing");
    title.set_wrap(true);
    let artist = muted_label("");
    artist.set_wrap(true);
    let album = muted_label("");
    album.set_wrap(true);
    album.set_visible(false);

    let artwork = Picture::new();
    artwork.set_size_request(60, 60);
    artwork.set_can_shrink(true);
    artwork.set_content_fit(gtk::ContentFit::Cover);
    artwork.set_visible(false);
    artwork.add_css_class("ruby-media-artwork");

    let heading = GtkBox::new(Orientation::Horizontal, 12);
    let metadata = GtkBox::new(Orientation::Vertical, 4);
    metadata.set_hexpand(true);
    metadata.append(&title);
    metadata.append(&artist);
    metadata.append(&album);
    heading.append(&artwork);
    heading.append(&metadata);
    page.append(&heading);

    let timeline = GtkBox::new(Orientation::Horizontal, 8);
    let position_label = Label::new(Some("0:00"));
    position_label.add_css_class("ruby-time");
    let duration_label = Label::new(Some("0:00"));
    duration_label.add_css_class("ruby-time");

    let progress = Scale::with_range(Orientation::Horizontal, 0.0, 1.0, 1.0);
    progress.set_hexpand(true);
    progress.set_draw_value(false);
    progress.set_sensitive(false);
    progress.add_css_class("ruby-media-progress");
    let progress_updating = Rc::new(Cell::new(false));
    let progress_guard = progress_updating.clone();
    let seek_commands = commands.clone();
    progress.connect_value_changed(move |scale| {
        if progress_guard.get() {
            return;
        }
        let _ = seek_commands.try_send(MediaCommand::SeekTo(scale.value()));
    });

    timeline.append(&position_label);
    timeline.append(&progress);
    timeline.append(&duration_label);
    page.append(&timeline);

    let controls = GtkBox::new(Orientation::Horizontal, 8);
    controls.set_halign(Align::Center);

    let previous = icon_button("media-skip-backward-symbolic", "Previous");
    let seek_back = icon_button("media-seek-backward-symbolic", "Back 10 seconds");
    let play_button = icon_button("media-playback-start-symbolic", "Play or pause");
    let seek_forward = icon_button("media-seek-forward-symbolic", "Forward 10 seconds");
    let next = icon_button("media-skip-forward-symbolic", "Next");
    let play_icon = outline_icon("media-playback-start-symbolic", 17);
    play_button.set_child(Some(&play_icon));

    previous.set_sensitive(false);
    seek_back.set_sensitive(false);
    play_button.set_sensitive(false);
    seek_forward.set_sensitive(false);
    next.set_sensitive(false);

    let cmd = commands.clone();
    previous.connect_clicked(move |_| { let _ = cmd.try_send(MediaCommand::Previous); });
    let cmd = commands.clone();
    seek_back.connect_clicked(move |_| { let _ = cmd.try_send(MediaCommand::SeekBackward); });
    let cmd = commands.clone();
    play_button.connect_clicked(move |_| { let _ = cmd.try_send(MediaCommand::PlayPause); });
    let cmd = commands.clone();
    seek_forward.connect_clicked(move |_| { let _ = cmd.try_send(MediaCommand::SeekForward); });
    next.connect_clicked(move |_| { let _ = commands.try_send(MediaCommand::Next); });

    for button in [&previous, &seek_back, &play_button, &seek_forward, &next] {
        controls.append(button);
    }
    page.append(&controls);

    let media_button = icon_button("media-playback-start-symbolic", "Now playing");
    media_button.set_visible(false);

    (
        page,
        MediaUi {
            trigger: media_button,
            title,
            artist,
            album,
            artwork,
            artwork_uri: RefCell::new(None),
            play_icon,
            play_button,
            previous,
            next,
            seek_back,
            seek_forward,
            progress,
            progress_updating,
            position_label,
            duration_label,
        },
    )
}

fn build_launcher_page(popover: &Popover) -> (GtkBox, gtk::SearchEntry) {
    let page = make_page();
    let search = gtk::SearchEntry::new();
    search.set_placeholder_text(Some("Search applications"));
    page.append(&search);

    let scroller = gtk::ScrolledWindow::new();
    scroller.set_min_content_height(300);
    scroller.set_max_content_height(420);
    scroller.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);

    let list = gtk::ListBox::new();
    list.set_selection_mode(gtk::SelectionMode::None);
    list.add_css_class("ruby-launcher-list");

    let mut apps = gtk::gio::AppInfo::all();
    apps.retain(|app| app.should_show());
    apps.sort_by_key(|app| app.display_name().to_lowercase());

    let mut rows: Vec<(gtk::ListBoxRow, String)> = Vec::new();
    for app in apps {
        let name = app.display_name().to_string();
        if name.trim().is_empty() {
            continue;
        }

        let row = gtk::ListBoxRow::new();
        let button = Button::with_label(&name);
        button.set_halign(Align::Fill);
        button.add_css_class("ruby-launcher-item");
        let launch_app = app.clone();
        let popup = popover.downgrade();
        button.connect_clicked(move |_| {
            if let Err(error) = launch_app.launch(
                &[],
                None::<&gtk::gio::AppLaunchContext>,
            ) {
                eprintln!("RubyShell: cannot launch application: {error}");
            }
            if let Some(popup) = popup.upgrade() {
                popup.popdown();
            }
        });
        row.set_child(Some(&button));
        list.append(&row);
        rows.push((row, name.to_lowercase()));
    }

    let filter_rows = rows;
    search.connect_search_changed(move |entry| {
        let query = entry.text().to_lowercase();
        for (row, name) in &filter_rows {
            row.set_visible(query.is_empty() || name.contains(&query));
        }
    });

    let activate_list = list.clone();
    search.connect_activate(move |_| {
        let mut child = activate_list.first_child();
        while let Some(widget) = child {
            child = widget.next_sibling();
            if !widget.is_visible() {
                continue;
            }
            let Ok(row) = widget.downcast::<gtk::ListBoxRow>() else {
                continue;
            };
            if let Some(button) = row.child().and_then(|child| child.downcast::<Button>().ok()) {
                button.emit_clicked();
                break;
            }
        }
    });

    scroller.set_child(Some(&list));
    page.append(&scroller);
    (page, search)
}

fn wifi_tile_status() -> String {
    let Some(power) = command_output("nmcli", &["radio", "wifi"]) else {
        return "NetworkManager unavailable".into();
    };
    if power != "enabled" {
        return "Off".into();
    }

    command_output("nmcli", &["-t", "-f", "active,ssid", "dev", "wifi"])
        .and_then(|output| output.lines().find_map(|line| {
            let (active, name) = line.split_once(':')?;
            (active == "yes" && !name.is_empty()).then_some(name.to_string())
        }))
        .map(|name| format!("Connected · {name}"))
        .unwrap_or_else(|| "On · Not connected".into())
}

fn bluetooth_tile_status() -> String {
    match bluetooth_powered() {
        Some(false) => "Off".into(),
        None => "Adapter unavailable".into(),
        Some(true) => command_output("bluetoothctl", &["devices", "Connected"])
            .and_then(|output| output.lines().next().map(str::to_string))
            .and_then(|line| {
                let name = line.split_whitespace().skip(2).collect::<Vec<_>>().join(" ");
                (!name.is_empty()).then_some(name)
            })
            .map(|name| format!("Connected · {name}"))
            .unwrap_or_else(|| "On · Not connected".into()),
    }
}

fn quick_status_tile(
    title: &str,
    status: &str,
    icon: &str,
    active: bool,
) -> (Button, Label) {
    let button = Button::new();
    button.add_css_class("ruby-quick-tile");
    if active {
        button.add_css_class("ruby-quick-tile-active");
    }

    let content = GtkBox::new(Orientation::Vertical, 8);
    let icon_row = GtkBox::new(Orientation::Horizontal, 8);
    let glyph = outline_icon(icon, 19);
    let heading = Label::new(Some(title));
    heading.set_halign(Align::Start);
    heading.add_css_class("ruby-tile-title");
    icon_row.append(&glyph);
    icon_row.append(&heading);

    let state = muted_label(status);
    state.add_css_class("ruby-tile-state");
    state.set_halign(Align::Start);
    state.set_ellipsize(gtk::pango::EllipsizeMode::End);

    content.append(&icon_row);
    content.append(&state);
    button.set_child(Some(&content));

    (button, state)
}

fn build_control_center_page() -> GtkBox {
    let page = make_page();
    page.set_spacing(14);
    page.append(&page_title("CONTROL CENTER"));

    let grid = gtk::Grid::new();
    grid.set_row_spacing(8);
    grid.set_column_spacing(8);
    grid.set_column_homogeneous(true);

    let wifi_power = command_output("nmcli", &["radio", "wifi"]);
    let wifi_enabled = wifi_power.as_deref() == Some("enabled");
    let (wifi, wifi_state) = quick_status_tile(
        "Wi-Fi",
        &wifi_tile_status(),
        "network-wireless-symbolic",
        wifi_enabled,
    );
    wifi.set_sensitive(wifi_power.is_some());
    {
        let state = wifi_state.clone();
        let tile = wifi.clone();
        wifi.connect_clicked(move |_| {
            let Some(current) = command_output("nmcli", &["radio", "wifi"]) else {
                state.set_text("NetworkManager unavailable");
                tile.set_sensitive(false);
                return;
            };
            let target = if current == "enabled" { "off" } else { "on" };
            if !command_status("nmcli", &["radio", "wifi", target]) {
                state.set_text("Could not change Wi-Fi state");
                return;
            }
            let enabled = command_output("nmcli", &["radio", "wifi"])
                .is_some_and(|value| value == "enabled");
            state.set_text(&wifi_tile_status());
            if enabled {
                tile.add_css_class("ruby-quick-tile-active");
            } else {
                tile.remove_css_class("ruby-quick-tile-active");
            }
        });
    }

    let bt_power = bluetooth_powered();
    let (bluetooth, bluetooth_state) = quick_status_tile(
        "Bluetooth",
        &bluetooth_tile_status(),
        "bluetooth-symbolic",
        bt_power == Some(true),
    );
    bluetooth.set_sensitive(bt_power.is_some());
    {
        let state = bluetooth_state.clone();
        let tile = bluetooth.clone();
        bluetooth.connect_clicked(move |_| {
            let Some(current) = bluetooth_powered() else {
                state.set_text("Bluetooth adapter unavailable");
                tile.set_sensitive(false);
                return;
            };
            let target = if current { "off" } else { "on" };
            if !command_status("bluetoothctl", &["power", target]) {
                state.set_text("Could not change Bluetooth state");
                return;
            }
            let enabled = bluetooth_powered().unwrap_or(current);
            state.set_text(&bluetooth_tile_status());
            if enabled {
                tile.add_css_class("ruby-quick-tile-active");
            } else {
                tile.remove_css_class("ruby-quick-tile-active");
            }
        });
    }

    grid.attach(&wifi, 0, 0, 1, 1);
    grid.attach(&bluetooth, 1, 0, 1, 1);
    page.append(&grid);

    let sound_section = GtkBox::new(Orientation::Vertical, 8);
    sound_section.add_css_class("ruby-control-section");
    let sound_header = GtkBox::new(Orientation::Horizontal, 8);
    let sound_icon = outline_icon("audio-volume-high-symbolic", 17);
    let sound_title = Label::new(Some("Sound"));
    sound_title.add_css_class("ruby-tile-title");
    sound_title.set_halign(Align::Start);
    sound_title.set_hexpand(true);
    let volume_value = Label::new(Some("—"));
    volume_value.add_css_class("ruby-muted");
    sound_header.append(&sound_icon);
    sound_header.append(&sound_title);
    sound_header.append(&volume_value);

    let current_volume = command_output("wpctl", &["get-volume", "@DEFAULT_AUDIO_SINK@"])
        .and_then(|value| value.split_whitespace().nth(1)?.parse::<f64>().ok());
    let volume = Scale::with_range(Orientation::Horizontal, 0.0, 1.5, 0.01);
    volume.set_hexpand(true);
    volume.set_draw_value(false);
    volume.set_value(current_volume.unwrap_or(0.5).clamp(0.0, 1.5));
    volume.set_sensitive(current_volume.is_some());
    volume_value.set_text(&current_volume
        .map(|value| format!("{:.0}%", value * 100.0))
        .unwrap_or_else(|| "Unavailable".into()));

    let value_label = volume_value.clone();
    volume.connect_value_changed(move |scale| {
        let value = scale.value().clamp(0.0, 1.5);
        value_label.set_text(&format!("{:.0}%", value * 100.0));
        let command_value = format!("{value:.2}");
        run_command("wpctl", &["set-volume", "@DEFAULT_AUDIO_SINK@", &command_value]);
    });

    let mute = icon_button("audio-volume-muted-symbolic", "Mute or unmute");
    mute.set_sensitive(volume.is_sensitive());
    mute.connect_clicked(|_| {
        run_command("wpctl", &["set-mute", "@DEFAULT_AUDIO_SINK@", "toggle"]);
    });

    let sound_controls = GtkBox::new(Orientation::Horizontal, 9);
    sound_controls.append(&volume);
    sound_controls.append(&mute);
    sound_section.append(&sound_header);
    sound_section.append(&sound_controls);
    sound_section.append(&muted_label("Default output"));
    page.append(&sound_section);

    page
}


fn build_popup(media_commands: Sender<MediaCommand>) -> (Popover, Stack, MediaUi, gtk::SearchEntry) {
    let popover = Popover::new();
    popover.set_autohide(true);
    popover.set_has_arrow(false);
    popover.set_position(gtk::PositionType::Bottom);
    popover.set_width_request(340);
    popover.add_css_class("ruby-popup");

    let root = GtkBox::new(Orientation::Vertical, 0);
    let navigation = GtkBox::new(Orientation::Horizontal, 3);
    navigation.set_halign(Align::Center);
    navigation.set_margin_top(9);
    navigation.set_margin_bottom(8);
    navigation.set_margin_start(8);
    navigation.set_margin_end(8);

    let stack = Stack::new();
    stack.set_transition_type(gtk::StackTransitionType::Crossfade);
    stack.set_transition_duration(100);

    let nav_items = [
        ("home", "view-grid-symbolic", "Control Center"),
        ("weather", "weather-few-clouds-symbolic", "Weather"),
        ("calendar", "x-office-calendar-symbolic", "Calendar"),
        ("network", "network-wireless-symbolic", "Wi-Fi"),
        ("bluetooth", "bluetooth-symbolic", "Bluetooth"),
        ("sound", "audio-volume-high-symbolic", "Sound"),
        ("brightness", "display-brightness-symbolic", "Brightness"),
        ("notifications", "preferences-system-notifications-symbolic", "Notifications"),
    ];

    for (name, icon, tooltip) in nav_items {
        let button = icon_button(icon, tooltip);
        let stack_weak = stack.downgrade();
        button.connect_clicked(move |_| {
            if let Some(stack) = stack_weak.upgrade() {
                stack.set_visible_child_name(name);
            }
        });
        navigation.append(&button);
    }

    stack.add_named(&build_control_center_page(), Some("home"));
    let (launcher_page, launcher_search) = build_launcher_page(&popover);
    stack.add_named(&launcher_page, Some("launcher"));
    stack.add_named(&build_weather_page(), Some("weather"));
    stack.add_named(&build_calendar_page(), Some("calendar"));
    stack.add_named(&build_network_page(), Some("network"));
    stack.add_named(&build_bluetooth_page(), Some("bluetooth"));
    stack.add_named(&build_sound_page(), Some("sound"));
    stack.add_named(&build_brightness_page(), Some("brightness"));
    stack.add_named(&build_notifications_page(), Some("notifications"));

    let (media_page, media_ui) = build_media_page(media_commands);
    stack.add_named(&media_page, Some("media"));

    root.append(&navigation);
    root.append(&stack);
    popover.set_child(Some(&root));

    (popover, stack, media_ui, launcher_search)
}

fn anchor_popover<A: IsA<gtk::Widget>, H: IsA<gtk::Widget>>(
    popover: &Popover,
    anchor: &A,
    host: &H,
) {
    if let Some(bounds) = anchor.compute_bounds(host) {
        let rect = gtk::gdk::Rectangle::new(
            bounds.x().round() as i32,
            bounds.y().round() as i32,
            bounds.width().round() as i32,
            bounds.height().round() as i32,
        );
        popover.set_pointing_to(Some(&rect));
    }
}

fn show_page<A: IsA<gtk::Widget>, H: IsA<gtk::Widget>>(
    popover: &Popover,
    stack: &Stack,
    page: &str,
    anchor: &A,
    host: &H,
) {
    stack.set_visible_child_name(page);
    anchor_popover(popover, anchor, host);
    if !popover.is_visible() {
        popover.popup();
    }
}

fn format_time(seconds: f64) -> String {
    let total = if seconds.is_finite() { seconds.max(0.0) as u64 } else { 0 };
    let minutes = total / 60;
    let seconds = total % 60;
    if minutes >= 60 {
        format!("{}:{:02}:{:02}", minutes / 60, minutes % 60, seconds)
    } else {
        format!("{}:{:02}", minutes, seconds)
    }
}

fn update_media(ui: &MediaUi, state: Option<&MediaInfo>) {
    let Some(info) = state else {
        ui.trigger.set_visible(false);
        ui.title.set_text("Nothing is playing");
        ui.artist.set_text("");
        ui.album.set_text("");
        ui.album.set_visible(false);
        ui.artwork.set_file(None::<&gtk::gio::File>);
        ui.artwork.set_visible(false);
        *ui.artwork_uri.borrow_mut() = None;
        ui.previous.set_sensitive(false);
        ui.next.set_sensitive(false);
        ui.seek_back.set_sensitive(false);
        ui.seek_forward.set_sensitive(false);
        ui.play_button.set_sensitive(false);
        set_outline_icon(&ui.play_icon, "media-playback-start-symbolic");
        ui.progress.set_sensitive(false);
        ui.progress_updating.set(true);
        ui.progress.set_range(0.0, 1.0);
        ui.progress.set_value(0.0);
        ui.progress_updating.set(false);
        ui.position_label.set_text("0:00");
        ui.duration_label.set_text("0:00");
        return;
    };

    let has_media = !info.title.trim().is_empty() || !info.identity.trim().is_empty();
    ui.trigger.set_visible(has_media);
    ui.title.set_text(if info.title.is_empty() { &info.identity } else { &info.title });
    ui.artist.set_text(if info.artist.is_empty() { &info.identity } else { &info.artist });
    ui.album.set_text(&info.album);
    ui.album.set_visible(!info.album.trim().is_empty());

    if ui.artwork_uri.borrow().as_deref() != info.art_url.as_deref() {
        *ui.artwork_uri.borrow_mut() = info.art_url.clone();
        let art_file = info.art_url.as_deref().and_then(|uri| {
            if uri.starts_with("file://") {
                let file = gtk::gio::File::for_uri(uri);
                file.path().is_some_and(|path| path.is_file()).then_some(file)
            } else {
                let path = std::path::Path::new(uri);
                path.is_file().then(|| gtk::gio::File::for_path(path))
            }
        });
        if let Some(file) = art_file {
            ui.artwork.set_file(Some(&file));
            ui.artwork.set_visible(true);
        } else {
            ui.artwork.set_file(None::<&gtk::gio::File>);
            ui.artwork.set_visible(false);
        }
    }

    ui.previous.set_sensitive(info.can_previous);
    ui.next.set_sensitive(info.can_next);
    ui.seek_back.set_sensitive(info.can_seek);
    ui.seek_forward.set_sensitive(info.can_seek);
    ui.play_button.set_sensitive(info.can_pause || info.can_play);
    set_outline_icon(
        &ui.play_icon,
        if info.playing {
            "media-playback-pause-symbolic"
        } else {
            "media-playback-start-symbolic"
        },
    );

    let length = info.length_seconds.max(1.0);
    ui.progress.set_sensitive(info.can_seek && info.length_seconds > 0.0);
    if !ui.progress.has_focus() {
        ui.progress_updating.set(true);
        ui.progress.set_range(0.0, length);
        ui.progress.set_value(info.position_seconds.clamp(0.0, length));
        ui.progress_updating.set(false);
    }
    ui.position_label.set_text(&format_time(info.position_seconds));
    ui.duration_label.set_text(&format_time(info.length_seconds));
}

fn update_workspaces(bar: &BarWidgets, state: &hyprland::HyprState) {
    let active = state.active_workspace(&bar.connector).unwrap_or(0);

    for (index, dot) in bar.workspace_buttons.iter().enumerate() {
        let id = bar.first_workspace + index as i64;
        let workspace = state.workspace(id, &bar.connector);
        let focused = active == id;
        let occupied = workspace.is_some_and(|entry| entry.windows > 0);
        let urgent = workspace.is_some_and(|entry| entry.urgent);

        dot.active.set(focused);
        dot.occupied.set(occupied);
        dot.urgent.set(urgent);
        dot.button.set_tooltip_text(Some(&format!("Workspace {id}")));
        animate_workspace_dot(dot, if focused { 22.4 } else { 7.0 });
        dot.area.queue_draw();
    }
}

fn create_bar(
    app: &Application,
    monitor: &gtk::gdk::Monitor,
    connector: String,
    media_commands: Sender<MediaCommand>,
) -> BarWidgets {
    let window = ApplicationWindow::builder()
        .application(app)
        .title("RubyShell")
        .default_width(1)
        .default_height(BAR_HEIGHT)
        .decorated(false)
        .build();

    window.init_layer_shell();
    window.set_namespace(Some(BAR_NAMESPACE));
    window.set_monitor(Some(monitor));
    window.set_layer(Layer::Top);
    window.set_anchor(Edge::Top, true);
    window.set_anchor(Edge::Left, true);
    window.set_anchor(Edge::Right, true);
    window.set_margin(Edge::Top, BAR_TOP_MARGIN);
    window.set_margin(Edge::Left, BAR_SIDE_MARGIN);
    window.set_margin(Edge::Right, BAR_SIDE_MARGIN);
    window.set_exclusive_zone(BAR_HEIGHT + BAR_TOP_MARGIN);
    window.set_keyboard_mode(KeyboardMode::None);
    window.add_css_class("ruby-shell-window");

    let layout = CenterBox::new();
    layout.add_css_class("ruby-glass");
    layout.add_css_class("ruby-bar");

    // Left: system metrics + the three workspaces belonging to this output.
    let start = GtkBox::new(Orientation::Horizontal, 12);
    start.set_margin_start(12);

    let cpu = metric_ring("cpu");
    let ram = metric_ring("ram");
    let gpu = metric_ring("gpu");
    start.set_spacing(10);
    start.append(&cpu.area);
    start.append(&ram.area);
    start.append(&gpu.area);

    let first_workspace = hyprland::first_workspace_for(&connector);
    let workspace_box = GtkBox::new(Orientation::Horizontal, 2);
    workspace_box.add_css_class("ruby-workspaces");
    let mut workspace_buttons = Vec::with_capacity(3);

    for index in 0..3 {
        let id = first_workspace + index;
        let dot = workspace_dot(id);
        let button = dot.button.clone();
        button.connect_clicked(move |_| {
            if let Err(error) = hyprland::dispatch_workspace(id) {
                eprintln!("RubyShell: cannot switch to workspace {id}: {error}");
            }
        });
        workspace_box.append(&dot.button);
        workspace_buttons.push(dot);
    }
    start.append(&workspace_box);

    // Center: compact time/date and the cloud/calendar control.
    let center = GtkBox::new(Orientation::Horizontal, 7);
    center.set_halign(Align::Center);
    let clock = Label::new(Some("—:— Mon 00"));
    clock.add_css_class("ruby-clock");

    let cloud = icon_button("weather-few-clouds-symbolic", "Weather · scroll to switch to calendar");
    center.append(&clock);
    center.append(&cloud);

    let (popover, stack, media_ui, launcher_search) = build_popup(media_commands);
    popover.set_parent(&layout);

    let cloud_popover = popover.clone();
    let cloud_stack = stack.clone();
    let cloud_host = layout.clone();
    cloud.connect_clicked(move |button| {
        show_page(&cloud_popover, &cloud_stack, "weather", button, &cloud_host);
    });

    let scroll = EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
    let scroll_popover = popover.downgrade();
    let scroll_stack = stack.downgrade();
    let scroll_anchor = cloud.clone();
    let scroll_host = layout.clone();
    scroll.connect_scroll(move |_, _, dy| {
        if dy.abs() > 0.0 {
            if let (Some(popover), Some(stack)) = (scroll_popover.upgrade(), scroll_stack.upgrade()) {
                let next = if stack.visible_child_name().as_deref() == Some("calendar") {
                    "weather"
                } else {
                    "calendar"
                };
                stack.set_visible_child_name(next);
                anchor_popover(&popover, &scroll_anchor, &scroll_host);
                if !popover.is_visible() {
                    popover.popup();
                }
            }
        }
        gtk::glib::Propagation::Stop
    });
    cloud.add_controller(scroll);

    // Right: system controls. The shared panel tracks the icon that opened it.
    let end = GtkBox::new(Orientation::Horizontal, 4);
    end.set_margin_end(12);

    let wifi = icon_button("network-wireless-symbolic", "Wi-Fi");
    wifi.connect_clicked({
        let popover = popover.clone();
        let stack = stack.clone();
        let host = layout.clone();
        move |button| show_page(&popover, &stack, "network", button, &host)
    });

    let bluetooth = icon_button("bluetooth-symbolic", "Bluetooth");
    bluetooth.connect_clicked({
        let popover = popover.clone();
        let stack = stack.clone();
        let host = layout.clone();
        move |button| show_page(&popover, &stack, "bluetooth", button, &host)
    });

    let brightness = icon_button("display-brightness-symbolic", "Brightness");
    brightness.connect_clicked({
        let popover = popover.clone();
        let stack = stack.clone();
        let host = layout.clone();
        move |button| show_page(&popover, &stack, "brightness", button, &host)
    });

    let battery = GtkBox::new(Orientation::Horizontal, 4);
    battery.add_css_class("ruby-battery");
    let battery_icon = outline_icon("battery-full-symbolic", 15);
    let battery_label = Label::new(Some("—"));
    battery_label.add_css_class("ruby-stat");
    battery.append(&battery_icon);
    battery.append(&battery_label);
    end.append(&battery);

    let volume = icon_button("audio-volume-high-symbolic", "Volume");
    volume.connect_clicked({
        let popover = popover.clone();
        let stack = stack.clone();
        let host = layout.clone();
        move |button| show_page(&popover, &stack, "sound", button, &host)
    });

    media_ui.trigger.connect_clicked({
        let popover = popover.clone();
        let stack = stack.clone();
        let host = layout.clone();
        move |button| show_page(&popover, &stack, "media", button, &host)
    });

    let notifications = icon_button("preferences-system-notifications-symbolic", "Notifications");
    notifications.connect_clicked({
        let popover = popover.clone();
        let stack = stack.clone();
        let host = layout.clone();
        move |button| show_page(&popover, &stack, "notifications", button, &host)
    });

    end.append(&wifi);
    end.append(&bluetooth);
    end.append(&brightness);
    end.append(&volume);
    end.append(&media_ui.trigger);
    end.append(&notifications);

    // The keyboard shortcut opens the same panel at the first right-side control.
    anchor_popover(&popover, &wifi, &layout);

    layout.set_start_widget(Some(&start));
    layout.set_center_widget(Some(&center));
    layout.set_end_widget(Some(&end));
    window.set_child(Some(&layout));
    window.present();

    BarWidgets {
        connector,
        first_workspace,
        cpu,
        ram,
        gpu,
        battery_icon,
        battery_label,
        clock,
        window,
        workspace_buttons,
        popover,
        popup_stack: stack,
        launcher_search,
        media: media_ui,
    }
}

fn main() -> gtk::glib::ExitCode {
    if let Some(command) = std::env::args().nth(1) {
        match commands::send(&command) {
            Ok(()) => std::process::exit(0),
            Err(error) => {
                eprintln!("RubyShell: {error}");
                std::process::exit(1);
            }
        }
    }

    let app = Application::builder().application_id(APP_ID).build();

    app.connect_activate(|app| {
        if let Err(error) = ruby_ui::install_base_css() {
            eprintln!("RubyShell: {error}");
            return;
        }

        let Some(display) = gtk::gdk::Display::default() else {
            eprintln!("RubyShell: no GTK display available");
            return;
        };

        let monitors = display.monitors();
        let monitor_count = monitors.n_items() as usize;
        if monitor_count == 0 {
            eprintln!("RubyShell: no monitor detected");
            return;
        }

        let shell_command_rx = match commands::start() {
            Ok(receiver) => receiver,
            Err(error) => {
                eprintln!("RubyShell command socket: {error}");
                return;
            }
        };

        let media_bridge = media::start();
        let media_updates = media_bridge.updates;
        let media_commands = media_bridge.commands;

        let mut bars = Vec::new();
        for index in 0..monitor_count {
            let Some(object) = monitors.item(index as u32) else { continue; };
            let Ok(monitor) = object.downcast::<gtk::gdk::Monitor>() else { continue; };
            let connector = monitor.connector()
                .map(|value| value.to_string())
                .unwrap_or_else(|| format!("monitor-{index}"));

            bars.push(create_bar(
                app,
                &monitor,
                connector,
                media_commands.clone(),
            ));
        }

        let bars = Rc::new(RefCell::new(bars));

        // GDK exposes monitors as a live GListModel. Its items-changed
        // notification covers both hotplug and removal; shared services stay
        // alive while only the affected output's bar is created or destroyed.
        let output_bars = bars.clone();
        let output_app = app.clone();
        let output_media_commands = media_commands.clone();
        monitors.connect_items_changed(move |model, _, _, _| {
            let mut live_connectors = HashSet::new();
            let mut additions = Vec::new();

            for index in 0..model.n_items() {
                let Some(object) = model.item(index) else {
                    continue;
                };
                let Ok(monitor) = object.downcast::<gtk::gdk::Monitor>() else {
                    continue;
                };
                let connector = monitor
                    .connector()
                    .map(|value| value.to_string())
                    .unwrap_or_else(|| format!("monitor-{index}"));
                live_connectors.insert(connector.clone());

                let already_present = output_bars
                    .borrow()
                    .iter()
                    .any(|bar| bar.connector == connector);
                if !already_present {
                    additions.push((monitor, connector));
                }
            }

            for (monitor, connector) in additions {
                let bar = create_bar(
                    &output_app,
                    &monitor,
                    connector,
                    output_media_commands.clone(),
                );
                if let Ok(state) = hyprland::query_state() {
                    update_workspaces(&bar, &state);
                }
                output_bars.borrow_mut().push(bar);
            }

            let mut removed = Vec::new();
            {
                let mut current = output_bars.borrow_mut();
                let mut retained = Vec::with_capacity(current.len());
                for bar in current.drain(..) {
                    if live_connectors.contains(&bar.connector) {
                        retained.push(bar);
                    } else {
                        removed.push(bar);
                    }
                }
                *current = retained;
            }

            for bar in removed {
                bar.popover.popdown();
                bar.window.close();
            }
        });

        if let Ok(initial_state) = hyprland::query_state() {
            for bar in bars.borrow().iter() {
                update_workspaces(bar, &initial_state);
            }
        } else {
            eprintln!("RubyShell: waiting for Hyprland IPC");
        }

        // Hyprland event socket wakes the UI bridge; the state query happens
        // only after a relevant event, not on a perpetual shell-out loop.
        let (event_tx, event_rx) = bounded(1);
        hyprland::spawn_event_listener(event_tx);

        let event_bars = bars.clone();
        gtk::glib::MainContext::default().spawn_local(async move {
            while event_rx.recv().await.is_ok() {
                if let Ok(state) = hyprland::query_state() {
                    for bar in event_bars.borrow().iter() {
                        update_workspaces(bar, &state);
                    }
                }
            }
        });

        // One shared low-frequency sampler feeds every output.
        let mut sampler = metrics::Sampler::default();
        let metric_bars = bars.clone();
        let clock_12h = std::env::var("RUBYRICE_CLOCK_FORMAT")
            .is_ok_and(|value| value.eq_ignore_ascii_case("12h"));

        gtk::glib::timeout_add_seconds_local(1, move || {
            let metrics = sampler.sample();
            let now = Local::now();
            let clock_text = if clock_12h {
                now.format("%-I:%M %a %d").to_string()
            } else {
                now.format("%H:%M %a %d").to_string()
            };

            for bar in metric_bars.borrow().iter() {
                bar.cpu.set(
                    metrics.cpu_percent,
                    metrics.cpu_percent
                        .map(|value| format!("CPU usage: {value:.0}%"))
                        .unwrap_or_else(|| "CPU usage unavailable".to_string()),
                );
                let ram_percent = (metrics.ram_total_gib > 0.0)
                    .then_some(metrics.ram_used_gib / metrics.ram_total_gib * 100.0);
                bar.ram.set(
                    ram_percent,
                    format!(
                        "Memory: {:.1} / {:.1} GiB",
                        metrics.ram_used_gib, metrics.ram_total_gib
                    ),
                );
                bar.gpu.set(
                    metrics.gpu_percent,
                    metrics.gpu_percent
                        .map(|value| format!("GPU usage: {value:.0}%"))
                        .unwrap_or_else(|| "GPU usage unavailable".to_string()),
                );
                bar.clock.set_text(&clock_text);

                match metrics.battery_percent {
                    Some(percent) => {
                        bar.battery_icon.set_tooltip_text(Some(if metrics.battery_charging {
                            "Battery charging"
                        } else {
                            "Battery"
                        }));
                        bar.battery_label.set_text(&format!("{percent}%"));
                        bar.battery_icon.set_visible(true);
                        bar.battery_label.set_visible(true);
                    }
                    None => {
                        bar.battery_icon.set_visible(false);
                        bar.battery_label.set_visible(false);
                    }
                }
            }
            gtk::glib::ControlFlow::Continue
        });

        // Hotkey commands are handled on GTK's main thread and routed to
        // the bar on Hyprland's currently focused monitor.
        let command_bars = bars.clone();
        gtk::glib::MainContext::default().spawn_local(async move {
            while let Ok(command) = shell_command_rx.recv().await {
                let current_state = hyprland::query_state().ok();
                let focused = current_state.as_ref()
                    .and_then(|state| state.focused_monitor().map(str::to_string));
                let bars = command_bars.borrow();
                let selected_index = focused.as_deref()
                    .and_then(|name| bars.iter().position(|bar| bar.connector == name))
                    .unwrap_or(0);
                let Some(bar) = bars.get(selected_index) else {
                    continue;
                };

                match command {
                    commands::ShellCommand::ToggleControlCenter => {
                        if bar.popover.is_visible()
                            && bar.popup_stack.visible_child_name().as_deref() == Some("home")
                        {
                            bar.popover.popdown();
                        } else {
                            bar.popup_stack.set_visible_child_name("home");
                            bar.popover.popup();
                        }
                    }
                    commands::ShellCommand::ToggleLauncher => {
                        if bar.popover.is_visible()
                            && bar.popup_stack.visible_child_name().as_deref() == Some("launcher")
                        {
                            bar.popover.popdown();
                        } else {
                            bar.launcher_search.set_text("");
                            bar.popup_stack.set_visible_child_name("launcher");
                            bar.popover.popup();
                            bar.launcher_search.grab_focus();
                        }
                    }
                    commands::ShellCommand::WorkspacePrevious
                    | commands::ShellCommand::WorkspaceNext => {
                        let Some(state) = current_state.as_ref() else {
                            continue;
                        };
                        let first = bar.first_workspace;
                        let active = state.active_workspace(&bar.connector).unwrap_or(first);
                        let direction = if matches!(
                            command,
                            commands::ShellCommand::WorkspacePrevious
                        ) {
                            -1
                        } else {
                            1
                        };
                        let target = hyprland::adjacent_workspace(first, active, direction);
                        if let Err(error) = hyprland::dispatch_workspace(target) {
                            eprintln!("RubyShell: workspace navigation failed: {error}");
                        }
                    }
                }
            }
        });

        // A tiny local channel bridge moves MPRIS event snapshots onto GTK's
        // main thread. MPRIS itself waits for D-Bus events on its worker.
        let media_bars = bars.clone();
        gtk::glib::MainContext::default().spawn_local(async move {
            while let Ok(update) = media_updates.recv().await {
                for bar in media_bars.borrow().iter() {
                    update_media(&bar.media, update.as_ref());
                }
            }
        });
    });

    app.run()
}
