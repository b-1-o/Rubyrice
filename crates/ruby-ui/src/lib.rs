//! Shared GTK styling for RubyShell and RubyGreeter.

use gtk::prelude::*;

/// Neutral, wallpaper-first surface styling. Compositor blur is configured
/// separately in Hyprland; GTK CSS only supplies translucency, edge and shape.
pub const BASE_CSS: &str = r#"
    window.ruby-shell-window,
    window.ruby-greeter-window {
        background-color: transparent;
        color: rgba(255, 255, 255, 0.94);
    }

    .ruby-glass {
        background-color: rgba(20, 20, 22, 0.34);
        border: 1px solid rgba(255, 255, 255, 0.16);
        border-radius: 20px;
        color: rgba(255, 255, 255, 0.94);
    }

    .ruby-muted {
        color: rgba(255, 255, 255, 0.68);
    }

    .ruby-icon-button {
        min-width: 42px;
        min-height: 42px;
        padding: 0;
        border-radius: 14px;
        color: rgba(255, 255, 255, 0.94);
        background-color: rgba(255, 255, 255, 0.075);
        border: 1px solid rgba(255, 255, 255, 0.13);
        box-shadow: none;
    }

    .ruby-icon-button:hover {
        background-color: rgba(255, 255, 255, 0.14);
        border-color: rgba(255, 255, 255, 0.22);
    }
"#;

/// Install shared CSS on the current GTK display.
pub fn install_base_css() -> Result<(), String> {
    let display = gtk::gdk::Display::default()
        .ok_or_else(|| "No GTK display is available".to_string())?;

    let provider = gtk::CssProvider::new();
    let shared_css = format!("{}\n{}", BASE_CSS, include_str!("../../../themes/ruby.css"));
    provider.load_from_data(&shared_css);

    gtk::style_context_add_provider_for_display(
        &display,
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );

    Ok(())
}
