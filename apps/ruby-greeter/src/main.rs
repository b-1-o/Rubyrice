mod auth;

use auth::AuthEvent;
use gtk::prelude::*;
use gtk::{
    Align, Application, ApplicationWindow, Box as GtkBox, Button, Entry, Image, Label,
    Orientation, Overlay, Picture,
};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use std::{
    cell::{Cell, RefCell},
    path::{Path, PathBuf},
    process::Command,
    rc::Rc,
    sync::mpsc::{self, Receiver, Sender, TryRecvError},
    time::Duration,
};

const APP_ID: &str = "dev.rubyrice.Greeter";
const DEFAULT_WALLPAPER: &str = "/usr/share/backgrounds/ruby-rice-login.jpg";
const CARD_WIDTH: i32 = 420;
const CARD_HEIGHT: i32 = 280;
const ACTION_WIDTH: i32 = 172;
const ACTION_HEIGHT: i32 = 58;

struct Form {
    username: Entry,
    response: Entry,
    prompt: Label,
    status: Label,
    submit: Button,
    busy: Rc<Cell<bool>>,
    current_reply: Rc<RefCell<Option<Sender<Option<String>>>>>,
}

fn wallpaper_path() -> PathBuf {
    std::env::var_os("RUBYRICE_WALLPAPER")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_WALLPAPER))
}

fn icon_button(icon: &str, tooltip: &str) -> Button {
    let image = Image::from_icon_name(icon);
    image.set_pixel_size(18);
    let button = Button::new();
    button.set_child(Some(&image));
    button.add_css_class("ruby-greeter-icon");
    button.set_tooltip_text(Some(tooltip));
    button
}

fn add_auth_form(
    app: &Application,
    events: Receiver<AuthEvent>,
    event_sender: Sender<AuthEvent>,
    real_mode: bool,
) -> (GtkBox, Form) {
    let card = GtkBox::new(Orientation::Vertical, 14);
    card.add_css_class("ruby-greeter-card");
    card.set_width_request(CARD_WIDTH);

    let username = Entry::new();
    username.set_placeholder_text(Some("Username"));
    username.add_css_class("ruby-greeter-input");
    if let Ok(default_user) = std::env::var("RUBYRICE_DEFAULT_USER") {
        username.set_text(&default_user);
    }
    card.append(&username);

    let prompt = Label::new(Some(if real_mode { "Password" } else { "Preview only" }));
    prompt.add_css_class("ruby-greeter-prompt");
    prompt.set_halign(Align::Start);
    card.append(&prompt);

    let response = Entry::new();
    response.set_visibility(false);
    response.set_placeholder_text(Some("Password"));
    response.add_css_class("ruby-greeter-input");
    response.set_sensitive(real_mode);
    card.append(&response);

    let status = Label::new(Some(if real_mode { "" } else { "Visual preview · sign-in disabled" }));
    status.add_css_class("ruby-greeter-status");
    status.set_halign(Align::Start);
    status.set_wrap(true);
    card.append(&status);

    let submit = icon_button("go-next-symbolic", "Sign in");
    submit.set_halign(Align::End);
    submit.set_sensitive(real_mode);
    card.append(&submit);

    let busy = Rc::new(Cell::new(false));
    let current_reply: Rc<RefCell<Option<Sender<Option<String>>>>> =
        Rc::new(RefCell::new(None));

    submit.connect_clicked({
        let username = username.clone();
        let response = response.clone();
        let status = status.clone();
        let submit = submit.clone();
        let busy = busy.clone();
        let current_reply = current_reply.clone();
        let event_sender = event_sender.clone();

        move |_| {
            if let Some(reply) = current_reply.borrow_mut().take() {
                let value = response.text().to_string();
                response.set_text("");
                response.set_sensitive(false);
                submit.set_sensitive(false);
                if reply.send(Some(value)).is_err() {
                    status.set_text("The authentication conversation ended.");
                    busy.set(false);
                    submit.set_sensitive(true);
                }
                return;
            }

            if busy.replace(true) {
                return;
            }

            let user = username.text().trim().to_string();
            if user.is_empty() {
                status.set_text("Enter a username.");
                busy.set(false);
                return;
            }

            status.set_text("Connecting…");
            username.set_sensitive(false);
            response.set_sensitive(false);
            submit.set_sensitive(false);
            auth::start(user, event_sender.clone());
        }
    });

    let form = Form {
        username,
        response,
        prompt,
        status,
        submit,
        busy,
        current_reply,
    };

    // GTK main-thread bridge for PAM prompts and results.
    let weak_prompt = form.prompt.downgrade();
    let weak_response = form.response.downgrade();
    let weak_status = form.status.downgrade();
    let weak_submit = form.submit.downgrade();
    let weak_username = form.username.downgrade();
    let busy = form.busy.clone();
    let current_reply = form.current_reply.clone();

    gtk::glib::timeout_add_local(Duration::from_millis(80), move || {
        while let Ok(event) = events.try_recv() {
            match event {
                AuthEvent::Prompt {
                    message,
                    secret,
                    answer,
                } => {
                    if let Some(label) = weak_prompt.upgrade() {
                        label.set_text(&message);
                    }
                    if let Some(entry) = weak_response.upgrade() {
                        entry.set_visibility(!secret);
                        entry.set_placeholder_text(Some(if secret { "Password" } else { "Response" }));
                        entry.set_text("");
                        entry.set_sensitive(true);
                        entry.grab_focus();
                    }
                    if let Some(button) = weak_submit.upgrade() {
                        button.set_sensitive(true);
                    }
                    *current_reply.borrow_mut() = Some(answer);
                }
                AuthEvent::Notice(message) => {
                    if let Some(label) = weak_status.upgrade() {
                        label.set_text(&message);
                    }
                }
                AuthEvent::Failed(message) => {
                    busy.set(false);
                    current_reply.borrow_mut().take();
                    if let Some(label) = weak_status.upgrade() {
                        label.set_text(&message);
                    }
                    if let Some(entry) = weak_response.upgrade() {
                        entry.set_text("");
                        entry.set_sensitive(true);
                    }
                    if let Some(entry) = weak_username.upgrade() {
                        entry.set_sensitive(true);
                    }
                    if let Some(button) = weak_submit.upgrade() {
                        button.set_sensitive(true);
                    }
                }
                AuthEvent::Started => {
                    if let Some(label) = weak_status.upgrade() {
                        label.set_text("Starting session…");
                    }
                    if let Some(button) = weak_submit.upgrade() {
                        button.set_sensitive(false);
                    }
                }
            }
        }
        gtk::glib::ControlFlow::Continue
    });

    (card, form)
}

fn add_firmware_actions(app: &Application, real_mode: bool) -> GtkBox {
    let actions = GtkBox::new(Orientation::Horizontal, 10);
    actions.add_css_class("ruby-greeter-actions");
    actions.set_halign(Align::Center);

    let firmware = icon_button("computer-symbolic", "UEFI");
    let reboot = icon_button("system-reboot-symbolic", "Restart");
    let shutdown = icon_button("system-shutdown-symbolic", "Power off");

    firmware.set_sensitive(real_mode);
    reboot.set_sensitive(real_mode);
    shutdown.set_sensitive(real_mode);

    firmware.connect_clicked(|_| {
        let _ = Command::new("systemctl")
            .args(["reboot", "--firmware-setup"])
            .spawn();
    });
    reboot.connect_clicked(|_| {
        let _ = Command::new("systemctl").arg("reboot").spawn();
    });
    shutdown.connect_clicked(|_| {
        let _ = Command::new("systemctl").arg("poweroff").spawn();
    });

    actions.append(&firmware);
    actions.append(&reboot);
    actions.append(&shutdown);
    actions
}

fn create_background_window(
    app: &Application,
    monitor: &gtk::gdk::Monitor,
    wallpaper: &Path,
) {
    let window = ApplicationWindow::builder()
        .application(app)
        .title("RubyGreeter wallpaper")
        .default_width(1280)
        .default_height(720)
        .decorated(false)
        .build();

    window.init_layer_shell();
    window.set_namespace(Some("ruby-greeter-wallpaper"));
    window.set_monitor(Some(monitor));
    window.set_layer(Layer::Background);
    for edge in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
        window.set_anchor(edge, true);
    }
    window.set_keyboard_mode(KeyboardMode::None);
    window.set_exclusive_zone(-1);

    let picture = if wallpaper.is_file() {
        Picture::for_filename(wallpaper)
    } else {
        Picture::new()
    };
    picture.set_content_fit(gtk::ContentFit::Cover);
    picture.set_can_shrink(true);
    picture.set_hexpand(true);
    picture.set_vexpand(true);
    window.set_child(Some(&picture));
    window.present();
}

fn create_real_greeter(app: &Application) {
    let Some(display) = gtk::gdk::Display::default() else {
        eprintln!("RubyGreeter: no Wayland display available");
        return;
    };

    let monitors = display.monitors();
    let count = monitors.n_items();
    if count == 0 {
        eprintln!("RubyGreeter: no monitor available");
        return;
    }

    let wallpaper = wallpaper_path();
    let mut primary = None;
    let mut card_monitor = None;

    for index in 0..count {
        let Some(object) = monitors.item(index) else { continue; };
        let Ok(monitor) = object.downcast::<gtk::gdk::Monitor>() else { continue; };
        if index == 0 {
            card_monitor = Some(monitor.clone());
        }
        create_background_window(app, &monitor, &wallpaper);
        primary = Some(monitor);
    }

    let Some(monitor) = card_monitor.or(primary) else { return; };
    let geometry = monitor.geometry();

    let (event_sender, event_receiver) = mpsc::channel();
    let (card, _form) = add_auth_form(app, event_receiver, event_sender, true);

    let card_window = ApplicationWindow::builder()
        .application(app)
        .title("RubyGreeter")
        .default_width(CARD_WIDTH)
        .default_height(CARD_HEIGHT)
        .decorated(false)
        .resizable(false)
        .build();

    card_window.init_layer_shell();
    card_window.set_namespace(Some("ruby-greeter-card"));
    card_window.set_monitor(Some(&monitor));
    card_window.set_layer(Layer::Top);
    card_window.set_anchor(Edge::Top, true);
    card_window.set_anchor(Edge::Left, true);
    card_window.set_margin(
        Edge::Left,
        ((geometry.width() - CARD_WIDTH) / 2).max(0),
    );
    card_window.set_margin(
        Edge::Top,
        ((geometry.height() - CARD_HEIGHT) / 2).max(0),
    );
    card_window.set_exclusive_zone(-1);
    card_window.set_keyboard_mode(KeyboardMode::Exclusive);
    card_window.add_css_class("ruby-greeter-window");
    card_window.set_child(Some(&card));
    card_window.present();

    let action_row = add_firmware_actions(app, true);
    let actions_window = ApplicationWindow::builder()
        .application(app)
        .title("RubyGreeter actions")
        .default_width(ACTION_WIDTH)
        .default_height(ACTION_HEIGHT)
        .decorated(false)
        .resizable(false)
        .build();

    actions_window.init_layer_shell();
    actions_window.set_namespace(Some("ruby-greeter-actions"));
    actions_window.set_monitor(Some(&monitor));
    actions_window.set_layer(Layer::Top);
    actions_window.set_anchor(Edge::Bottom, true);
    actions_window.set_anchor(Edge::Left, true);
    actions_window.set_margin(
        Edge::Left,
        ((geometry.width() - ACTION_WIDTH) / 2).max(0),
    );
    actions_window.set_margin(Edge::Bottom, 24);
    actions_window.set_exclusive_zone(-1);
    actions_window.set_keyboard_mode(KeyboardMode::None);
    actions_window.add_css_class("ruby-greeter-window");
    actions_window.set_child(Some(&action_row));
    actions_window.present();
}

fn create_preview(app: &Application) {
    let window = ApplicationWindow::builder()
        .application(app)
        .title("RubyGreeter preview")
        .default_width(1280)
        .default_height(800)
        .decorated(false)
        .build();

    let wallpaper = wallpaper_path();
    let picture = if wallpaper.is_file() {
        Picture::for_filename(&wallpaper)
    } else {
        Picture::new()
    };
    picture.set_content_fit(gtk::ContentFit::Cover);
    picture.set_hexpand(true);
    picture.set_vexpand(true);

    let overlay = Overlay::new();
    overlay.set_child(Some(&picture));

    let dim = GtkBox::new(Orientation::Vertical, 0);
    dim.add_css_class("ruby-greeter-scrim");
    overlay.add_overlay(&dim);

    let (event_sender, event_receiver) = mpsc::channel();
    let (card, _form) = add_auth_form(app, event_receiver, event_sender, false);
    card.set_halign(Align::Center);
    card.set_valign(Align::Center);
    overlay.add_overlay(&card);

    let actions = add_firmware_actions(app, false);
    actions.set_margin_bottom(24);
    actions.set_valign(Align::End);
    overlay.add_overlay(&actions);

    window.add_css_class("ruby-greeter-window");
    window.set_child(Some(&overlay));
    window.present();
}

fn activate(app: &Application) {
    if let Err(error) = ruby_ui::install_base_css() {
        eprintln!("RubyGreeter: {error}");
        return;
    }

    if std::env::var_os("GREETD_SOCK").is_some() {
        create_real_greeter(app);
    } else {
        create_preview(app);
    }
}

fn main() -> gtk::glib::ExitCode {
    let app = Application::builder().application_id(APP_ID).build();
    app.connect_activate(activate);
    app.run()
}
