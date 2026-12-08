mod clipboard;
mod i18n;
mod model;
mod paths;
mod qr;
mod server;
mod settings;
mod window;

use gtk::prelude::*;

const ICON_RESOURCE_PATH: &str = "/io/github/nebugodanesser/Transmitter/icons";
const CSS_RESOURCE_PATH: &str = "/io/github/nebugodanesser/Transmitter/css/style.css";

fn main() -> glib::ExitCode {
    let args: Vec<String> = std::env::args().collect();

    if let Err(error) = adw::init() {
        eprintln!("transmitter: cannot initialise libadwaita: {error}");
        return glib::ExitCode::FAILURE;
    }
    if let Err(error) = gio::resources_register_include!("transmitter.gresource") {
        eprintln!("transmitter: cannot register resources: {error}");
        return glib::ExitCode::FAILURE;
    }

    glib::set_application_name("Transmitter");
    glib::set_prgname(Some("transmitter"));
    gtk::Window::set_default_icon_name(window::APP_ID);

    let app = adw::Application::builder()
        .application_id(window::APP_ID)
        .flags(gio::ApplicationFlags::HANDLES_OPEN)
        .build();

    app.connect_startup(|_| {
        let Some(display) = gtk::gdk::Display::default() else {
            eprintln!("transmitter: no display available");
            return;
        };

        let icon_theme = gtk::IconTheme::for_display(&display);
        icon_theme.add_resource_path(ICON_RESOURCE_PATH);

        let provider = gtk::CssProvider::new();
        provider.load_from_resource(CSS_RESOURCE_PATH);
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    });

    app.connect_activate(|app| {
        window::show_main_window(app);
    });

    app.connect_open(|app, files, _hint| {
        window::open_files(app, files);
    });

    app.run_with_args(&args)
}
