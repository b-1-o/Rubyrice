use gtk::prelude::*;
use gtk::{
    Align, Application, ApplicationWindow, Box as GtkBox, Button, Entry, Image, Label,
    Orientation,
};

const APP_ID: &str = "dev.rubyrice.GreeterPreview";

fn icon_button(icon_name: &str) -> Button {
    let button = Button::new();
    let icon = Image::from_icon_name(icon_name);
    icon.set_pixel_size(19);
    button.set_child(Some(&icon));
    button.add_css_class("ruby-icon-button");

    // Preview-only: actions stay disabled until greetd IPC and the
    // firmware/reboot/power action policy are implemented and tested.
    button.set_sensitive(false);
    button
}

fn activate(app: &Application) {
    if let Err(error) = ruby_ui::install_base_css() {
        eprintln!("RubyGreeter preview: {error}");
        return;
    }

    let card = GtkBox::new(Orientation::Vertical, 16);
    card.add_css_class("ruby-glass");
    card.add_css_class("ruby-greeter-card");
    card.set_width_request(360);
    card.set_margin_top(24);
    card.set_margin_bottom(24);
    card.set_margin_start(24);
    card.set_margin_end(24);

    let user = Label::new(Some("ruby"));
    user.add_css_class("ruby-user");
    card.append(&user);

    let password = Entry::new();
    password.set_visibility(false);
    password.set_placeholder_text(Some("Password"));
    password.set_hexpand(true);
    password.add_css_class("ruby-password");

    let login_row = GtkBox::new(Orientation::Horizontal, 8);
    login_row.set_hexpand(true);
    login_row.append(&password);

    let submit = Button::new();
    let submit_icon = Image::from_icon_name("go-next-symbolic");
    submit_icon.set_pixel_size(19);
    submit.set_child(Some(&submit_icon));
    submit.add_css_class("ruby-icon-button");
    submit.set_sensitive(false);
    login_row.append(&submit);
    card.append(&login_row);

    let spacer = GtkBox::new(Orientation::Vertical, 0);
    spacer.set_vexpand(true);
    card.append(&spacer);

    let actions = GtkBox::new(Orientation::Horizontal, 10);
    actions.set_halign(Align::Center);
    actions.add_css_class("ruby-greeter-actions");
    actions.append(&icon_button("computer-symbolic"));
    actions.append(&icon_button("system-reboot-symbolic"));
    actions.append(&icon_button("system-shutdown-symbolic"));
    card.append(&actions);

    let window = ApplicationWindow::builder()
        .application(app)
        .title("RubyGreeter — preview only")
        .default_width(430)
        .default_height(360)
        .decorated(false)
        .resizable(false)
        .build();

    window.add_css_class("ruby-greeter-window");
    window.set_child(Some(&card));
    window.present();

    eprintln!(
        "RubyGreeter is a visual preview only. It shows the current desktop wallpaper through a translucent GTK surface; authentication and power actions are not connected."
    );
}

fn main() -> gtk::glib::ExitCode {
    let app = Application::builder().application_id(APP_ID).build();
    app.connect_activate(activate);
    app.run()
}
