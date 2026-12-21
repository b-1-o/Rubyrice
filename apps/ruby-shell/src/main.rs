use gtk::prelude::*;
use gtk::{Application, ApplicationWindow, Box as GtkBox, CenterBox, Label, Orientation};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};

const APP_ID: &str = "dev.rubyrice.Shell";
const BAR_NAMESPACE: &str = "ruby-shell-bar";
const BAR_HEIGHT: i32 = 42;
const TOP_MARGIN: i32 = 8;
const SIDE_MARGIN: i32 = 12;

fn make_group(spacing: i32) -> GtkBox {
    GtkBox::new(Orientation::Horizontal, spacing)
}

fn create_bar(app: &Application, monitor: &gtk::gdk::Monitor, index: u32) {
    let window = ApplicationWindow::builder()
        .application(app)
        .title("RubyShell")
        .default_width(1)
        .default_height(BAR_HEIGHT)
        .build();

    // Layer Shell must be initialized before the GTK window is realized.
    window.init_layer_shell();
    window.set_namespace(Some(BAR_NAMESPACE));
    window.set_monitor(Some(monitor));
    window.set_layer(Layer::Top);

    window.set_anchor(Edge::Top, true);
    window.set_anchor(Edge::Left, true);
    window.set_anchor(Edge::Right, true);

    window.set_margin(Edge::Top, TOP_MARGIN);
    window.set_margin(Edge::Left, SIDE_MARGIN);
    window.set_margin(Edge::Right, SIDE_MARGIN);
    window.set_exclusive_zone(BAR_HEIGHT + TOP_MARGIN);
    window.set_keyboard_mode(KeyboardMode::None);

    let layout = CenterBox::new();
    layout.add_css_class("ruby-glass");
    layout.add_css_class("ruby-bar");
    layout.set_margin_start(2);
    layout.set_margin_end(2);

    let start = make_group(16);
    start.set_margin_start(16);
    for text in ["CPU  —", "RAM  —"] {
        let label = Label::new(Some(text));
        label.add_css_class("ruby-muted");
        start.append(&label);
    }

    let workspaces = Label::new(Some("●   ○   ○"));
    workspaces.add_css_class("ruby-workspaces");
    workspaces.set_tooltip_text(Some("Workspace indicator prototype"));

    let end = make_group(14);
    end.set_margin_end(16);
    let monitor_label = Label::new(Some(&format!("DISPLAY {}", index + 1)));
    monitor_label.add_css_class("ruby-muted");
    let clock = Label::new(Some("—:—"));
    clock.add_css_class("ruby-clock");
    end.append(&monitor_label);
    end.append(&clock);

    layout.set_start_widget(Some(&start));
    layout.set_center_widget(Some(&workspaces));
    layout.set_end_widget(Some(&end));

    window.add_css_class("ruby-shell-window");
    window.set_child(Some(&layout));
    window.present();
}

fn activate(app: &Application) {
    if let Err(error) = ruby_ui::install_base_css() {
        eprintln!("RubyShell: {error}");
        return;
    }

    let Some(display) = gtk::gdk::Display::default() else {
        eprintln!("RubyShell: no Wayland/GTK display found");
        return;
    };

    let monitors = display.monitors();
    let count = monitors.n_items();

    if count == 0 {
        eprintln!("RubyShell: no monitors detected");
        return;
    }

    for index in 0..count {
        let Some(object) = monitors.item(index) else {
            continue;
        };

        let Ok(monitor) = object.downcast::<gtk::gdk::Monitor>() else {
            eprintln!("RubyShell: could not read monitor {index}");
            continue;
        };

        create_bar(app, &monitor, index);
    }
}

fn main() -> gtk::glib::ExitCode {
    let app = Application::builder().application_id(APP_ID).build();
    app.connect_activate(activate);
    app.run()
}
