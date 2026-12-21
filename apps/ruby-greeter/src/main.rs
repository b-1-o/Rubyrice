use std::path::Path;

use gtk::prelude::*;
use gtk::{
    Align, Application, ApplicationWindow, Box as GtkBox, Button, Entry, Image, Label,
    Orientation, Overlay, Picture,
};

const APP_ID: &str = "dev.rubyrice.GreeterPreview";
const DEFAULT_WALLPAPER: &str = "/usr/share/backgrounds/ruby-rice-login.jpg";

fn icon_button(icon_name: &str) -> Button {
    let button = Button::new();
    let icon = Image::from_icon_name(icon_name);
    icon.set_pixel_size(19);
    button.set_child(Some(&icon));
    button.add_css_class("ruby-icon-button");

    // This binary is preview-only; actions remain disabled until the
    // greetd IPC state machine and power-action policy are implemented.
    button.set_sensitive(false);
    button
}

fn activate(app: &Application) {
    if let Err(error) = ruby_ui::install_base_css() {
        eprintln!("RubyGreeter preview: {error}");
        return;
    }

    let wallpaper = std::env::var("RUBYRICE_WALLPAPER")
        .unwrap_or_else(|_| DEFAULT_WALLPAPER.to_string());

    let picture = if Path::new(&wallpaper).is_file() {
        Picture::for_filename(Path::new(&wallpaper))
    } else {
        eprintln!("RubyGreeter preview: wallpaper not found at {wallpaper}");
        Picture::new()
    };
    picture.set_content_fit(gtk::ContentFit::Cover);
    picture.set_can_shrink(true);
    picture.set_hexpand(true);
    picture.set_vexpand(true);

    let overlay = Overlay::new();
    overlay.set_child(Some(&picture));

    let scrim = GtkBox::new(Orientation::Vertical, 0);
    scrim.add_css_class("ruby-greeter-scrim");
    overlay.add_overlay(&scrim);

    let card = GtkBox::new(Orientation::Vertical, 16);
    card.add_css_class("ruby-glass");
    card.add_css_class("ruby-greeter-card");
    card.set_width_request(350);
    card.set_halign(Align::Center);
    card.set_valign(Align::Center);

    let user = Label::new(Some("ruby"));
    user.add_css_class("ruby-user");
    card.append(&user);

    let password = Entry::new();
    password.set_visibility(false);
    password.set_placeholder_text(Some("Password"));
    password.set_hexpand(true);
    password.add_css_class("ruby-password");
    card.append(&password);

    let submit = Button::new();
    let submit_icon = Image::from_icon_name("go-next-symbolic");
    submit_icon.set_pixel_size(19);
    submit.set_child(Some(&submit_icon));
    submit.add_css_class("ruby-icon-button");
    submit.set_halign(Align::End);
    submit.set_sensitive(false);
    card.append(&submit);

    overlay.add_overlay(&card);

    let actions = GtkBox::new(Orientation::Horizontal, 10);
    actions.set_halign(Align::Center);
    actions.set_valign(Align::End);
    actions.set_margin_bottom(28);
    actions.add_css_class("ruby-greeter-actions");
    actions.append(&icon_button("computer-symbolic"));
    actions.append(&icon_button("system-reboot-symbolic"));
    actions.append(&icon_button("system-shutdown-symbolic"));
    overlay.add_overlay(&actions);

    let window = ApplicationWindow::builder()
        .application(app)
        .title("RubyGreeter — preview only")
        .default_width(1280)
        .default_height(760)
        .decorated(false)
        .resizable(true)
        .build();

    window.add_css_class("ruby-greeter-window");
    window.set_child(Some(&overlay));
    window.present();

    eprintln!(
        "RubyGreeter is a visual preview only. Authentication and power actions are not connected."
    );
}

fn main() -> gtk::glib::ExitCode {
    let app = Application::builder().application_id(APP_ID).build();
    app.connect_activate(activate);
    app.run()
}
