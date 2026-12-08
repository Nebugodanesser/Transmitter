use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::time::Duration;

use adw::prelude::*;

use crate::i18n::I18n;
use crate::model::{self, AddResult, Model, ReceivedKind, SharedModel};
use crate::paths;
use crate::qr::{self, QrMatrix};
use crate::server::{self, ServerEvent, ServerHandle};
use crate::settings::{Appearance, Language, Settings};

pub const APP_ID: &str = "io.github.nebugodanesser.Transmitter";

thread_local! {
    static MAIN_WINDOW: RefCell<Option<Rc<MainWindow>>> = const { RefCell::new(None) };
}

pub struct MainWindow {
    window: adw::ApplicationWindow,
    toast_overlay: adw::ToastOverlay,
    header_title: adw::WindowTitle,
    add_button: gtk::Button,
    add_popover: gtk::PopoverMenu,
    menu_button: gtk::MenuButton,

    qr_button: gtk::Button,
    qr_title: gtk::Label,
    qr_hint: gtk::Label,
    qr_caption: gtk::Label,
    address_label: gtk::Label,
    copy_link_button: gtk::Button,
    open_page_button: gtk::Button,

    shared_title: gtk::Label,
    shared_count: gtk::Label,
    shared_list: gtk::ListBox,
    shared_empty: gtk::Box,
    shared_empty_title: gtk::Label,
    shared_empty_hint: gtk::Label,
    shared_empty_files: gtk::Button,
    shared_empty_text: gtk::Button,

    received_title: gtk::Label,
    received_count: gtk::Label,
    received_list: gtk::ListBox,
    received_empty: gtk::Box,
    received_empty_title: gtk::Label,
    received_empty_hint: gtk::Label,
    open_downloads_button: gtk::Button,

    settings_window: adw::Window,
    settings_group: adw::PreferencesGroup,
    appearance_row: adw::ComboRow,
    language_row: adw::ComboRow,
    network_row: adw::ComboRow,
    network_names: RefCell<Vec<String>>,
    connection_group: adw::PreferencesGroup,
    address_row: adw::ActionRow,
    port_row: adw::ActionRow,
    page_row: adw::ActionRow,
    address_copy_button: gtk::Button,
    page_open_button: gtk::Button,
    downloads_group: adw::PreferencesGroup,
    downloads_row: adw::ActionRow,
    downloads_button: gtk::Button,

    text_window: adw::Window,
    text_hint: gtk::Label,
    text_view: gtk::TextView,
    text_error: gtk::Label,
    text_cancel: gtk::Button,
    text_confirm: gtk::Button,

    qr_window: gtk::Window,

    model: SharedModel,
    server: Option<ServerHandle>,
    settings: RefCell<Settings>,
    i18n: RefCell<I18n>,
    updating: Cell<bool>,
    self_weak: RefCell<Weak<MainWindow>>,
}

impl MainWindow {
    fn new(app: &adw::Application) -> Rc<Self> {
        let settings = Settings::load();
        let i18n = I18n::load(settings.language);

        let downloads_dir =
            paths::ensure_downloads_dir().unwrap_or_else(|_| paths::downloads_dir());
        let model = Model::shared(model::random_token(), downloads_dir);
        let network_interface = settings.network_interface.clone();
        let (server, server_error) = match ServerHandle::start(model.clone(), &network_interface) {
            Ok(handle) => (Some(handle), None),
            Err(error) => (None, Some(error.to_string())),
        };
        let base_url = model::lock(&model).base_url.clone();

        let window = adw::ApplicationWindow::builder()
            .application(app)
            .title(i18n.t("window_title"))
            .default_width(560)
            .default_height(780)
            .icon_name(APP_ID)
            .build();
        window.set_size_request(460, -1);

        let header = adw::HeaderBar::new();
        let header_title = adw::WindowTitle::new(&i18n.t("app_name"), &i18n.t("app_subtitle"));
        header.set_title_widget(Some(&header_title));

        let add_button = gtk::Button::builder()
            .icon_name("list-add-symbolic")
            .tooltip_text(i18n.t("add"))
            .valign(gtk::Align::Center)
            .build();
        add_button.add_css_class("suggested-action");
        add_button.add_css_class("header-add-button");
        header.pack_end(&add_button);
        let add_popover = gtk::PopoverMenu::from_model(None::<&gio::Menu>);
        add_popover.set_parent(&add_button);
        add_popover.set_position(gtk::PositionType::Bottom);
        add_popover.set_has_arrow(false);

        let menu_button = gtk::MenuButton::builder()
            .icon_name("open-menu-symbolic")
            .tooltip_text(i18n.t("menu"))
            .build();
        header.pack_end(&menu_button);

        // ----- QR hero ----------------------------------------------------
        let matrix = QrMatrix::new(&base_url).ok();
        let qr_button = gtk::Button::builder()
            .tooltip_text(i18n.t("qr_enlarge"))
            .valign(gtk::Align::Center)
            .css_classes(["flat", "qr-card"])
            .build();
        if let Some(matrix) = matrix.clone() {
            qr_button.set_child(Some(&qr::drawing_area(matrix, 208)));
        } else {
            qr_button.set_child(Some(&gtk::Image::from_icon_name("network-error-symbolic")));
        }

        let qr_caption = gtk::Label::new(Some(&i18n.t("qr_enlarge")));
        qr_caption.add_css_class("caption");
        qr_caption.add_css_class("dim-label");
        let qr_side = gtk::Box::new(gtk::Orientation::Vertical, 6);
        qr_side.set_valign(gtk::Align::Center);
        qr_side.append(&qr_button);
        qr_side.append(&qr_caption);

        let qr_title = gtk::Label::new(Some(&i18n.t("qr_title")));
        qr_title.add_css_class("qr-title");
        qr_title.set_xalign(0.0);
        let qr_hint = gtk::Label::new(Some(&i18n.t("qr_hint")));
        qr_hint.add_css_class("qr-hint");
        qr_hint.add_css_class("dim-label");
        qr_hint.set_wrap(true);
        qr_hint.set_xalign(0.0);
        qr_hint.set_max_width_chars(30);

        let address_label = gtk::Label::new(Some(if base_url.is_empty() {
            "—"
        } else {
            &base_url
        }));
        address_label.add_css_class("address-pill");
        address_label.set_xalign(0.0);
        address_label.set_selectable(true);
        address_label.set_wrap(true);
        address_label.set_wrap_mode(gtk::pango::WrapMode::Char);
        address_label.set_lines(2);
        address_label.set_hexpand(true);

        let copy_link_button = gtk::Button::builder()
            .icon_name("edit-copy-symbolic")
            .tooltip_text(i18n.t("copy_link"))
            .css_classes(["flat", "circular"])
            .valign(gtk::Align::Center)
            .build();
        let address_box = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        address_box.append(&address_label);
        address_box.append(&copy_link_button);

        let open_page_button = gtk::Button::with_label(&i18n.t("server_open"));
        open_page_button.add_css_class("pill");
        open_page_button.set_halign(gtk::Align::Start);
        open_page_button.set_sensitive(server.is_some());

        let info = gtk::Box::new(gtk::Orientation::Vertical, 9);
        info.set_hexpand(true);
        info.set_valign(gtk::Align::Center);
        info.append(&qr_title);
        info.append(&qr_hint);
        info.append(&address_box);
        info.append(&open_page_button);

        let hero = gtk::Box::new(gtk::Orientation::Horizontal, 18);
        hero.add_css_class("qr-hero");
        hero.append(&qr_side);
        hero.append(&info);

        // ----- shared section ---------------------------------------------
        let shared_title = gtk::Label::new(Some(&i18n.t("shared_title")));
        shared_title.add_css_class("section-title");
        shared_title.add_css_class("dim-label");
        shared_title.set_xalign(0.0);
        let shared_count = gtk::Label::new(None);
        shared_count.add_css_class("section-count");
        shared_count.add_css_class("dim-label");

        let shared_list = gtk::ListBox::new();
        shared_list.add_css_class("boxed-list");
        shared_list.set_selection_mode(gtk::SelectionMode::None);

        let shared_empty_title = gtk::Label::new(Some(&i18n.t("shared_empty_title")));
        shared_empty_title.add_css_class("empty-title");
        let shared_empty_hint = gtk::Label::new(Some(&i18n.t("shared_empty_hint")));
        shared_empty_hint.add_css_class("empty-hint");
        shared_empty_hint.add_css_class("dim-label");
        shared_empty_hint.set_wrap(true);
        shared_empty_hint.set_justify(gtk::Justification::Center);
        shared_empty_hint.set_max_width_chars(38);
        let shared_empty_files = gtk::Button::with_label(&i18n.t("add_first_file"));
        shared_empty_files.add_css_class("pill");
        let shared_empty_text = gtk::Button::with_label(&i18n.t("add_first_text"));
        shared_empty_text.add_css_class("pill");
        let shared_empty_buttons = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        shared_empty_buttons.set_halign(gtk::Align::Center);
        shared_empty_buttons.append(&shared_empty_files);
        shared_empty_buttons.append(&shared_empty_text);
        let shared_empty = gtk::Box::new(gtk::Orientation::Vertical, 8);
        shared_empty.add_css_class("empty-card");
        shared_empty.append(&shared_empty_title);
        shared_empty.append(&shared_empty_hint);
        shared_empty.append(&shared_empty_buttons);

        let shared_header = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        shared_header.append(&shared_title);
        shared_header.append(&shared_count);
        let shared_spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        shared_spacer.set_hexpand(true);
        shared_header.append(&shared_spacer);

        let shared_section = gtk::Box::new(gtk::Orientation::Vertical, 10);
        shared_section.append(&shared_header);
        shared_section.append(&shared_list);
        shared_section.append(&shared_empty);

        // ----- received section -------------------------------------------
        let received_title = gtk::Label::new(Some(&i18n.t("received_title")));
        received_title.add_css_class("section-title");
        received_title.add_css_class("dim-label");
        received_title.set_xalign(0.0);
        let received_count = gtk::Label::new(None);
        received_count.add_css_class("section-count");
        received_count.add_css_class("dim-label");

        let received_list = gtk::ListBox::new();
        received_list.add_css_class("boxed-list");
        received_list.set_selection_mode(gtk::SelectionMode::None);

        let received_empty_title = gtk::Label::new(Some(&i18n.t("received_empty_title")));
        received_empty_title.add_css_class("empty-title");
        let received_empty_hint = gtk::Label::new(None);
        received_empty_hint.add_css_class("empty-hint");
        received_empty_hint.add_css_class("dim-label");
        received_empty_hint.set_wrap(true);
        received_empty_hint.set_justify(gtk::Justification::Center);
        received_empty_hint.set_max_width_chars(40);
        let received_empty = gtk::Box::new(gtk::Orientation::Vertical, 8);
        received_empty.add_css_class("empty-card");
        received_empty.append(&received_empty_title);
        received_empty.append(&received_empty_hint);

        let open_downloads_button = gtk::Button::builder()
            .icon_name("folder-open-symbolic")
            .tooltip_text(i18n.t("open_downloads"))
            .css_classes(["flat", "circular"])
            .valign(gtk::Align::Center)
            .build();

        let received_header = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        received_header.append(&received_title);
        received_header.append(&received_count);
        let received_spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        received_spacer.set_hexpand(true);
        received_header.append(&received_spacer);
        received_header.append(&open_downloads_button);

        let received_section = gtk::Box::new(gtk::Orientation::Vertical, 10);
        received_section.append(&received_header);
        received_section.append(&received_list);
        received_section.append(&received_empty);

        // ----- assembled page ---------------------------------------------
        let content = gtk::Box::new(gtk::Orientation::Vertical, 20);
        content.set_margin_top(18);
        content.set_margin_bottom(22);
        content.set_margin_start(18);
        content.set_margin_end(18);
        content.append(&hero);
        content.append(&shared_section);
        content.append(&received_section);

        let scrolled = gtk::ScrolledWindow::new();
        scrolled.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        scrolled.set_vexpand(true);
        scrolled.set_child(Some(&content));

        let toast_overlay = adw::ToastOverlay::new();
        toast_overlay.set_child(Some(&scrolled));
        toast_overlay.set_vexpand(true);

        let toolbar = gtk::Box::new(gtk::Orientation::Vertical, 0);
        toolbar.append(&header);
        toolbar.append(&toast_overlay);
        window.set_content(Some(&toolbar));

        // ----- settings window ---------------------------------------------
        let settings_window = adw::Window::builder()
            .application(app)
            .transient_for(&window)
            .title(i18n.t("settings"))
            .default_width(480)
            .default_height(720)
            .modal(true)
            .build();
        // Keep the window alive between visits. Closing a GtkWindow otherwise
        // destroys it, and presenting the same destroyed window again leaves a
        // modal, dimmed parent with no usable dialog.
        settings_window.set_hide_on_close(true);
        let settings_header = adw::HeaderBar::new();
        let settings_toolbar = gtk::Box::new(gtk::Orientation::Vertical, 0);
        settings_toolbar.append(&settings_header);
        let settings_page = adw::PreferencesPage::new();
        // AdwPreferencesPage is scrollable. Without vexpand it is allocated only
        // its natural height, which is a few pixels shorter than its own
        // content, so a tiny scrollbar appears even in a taller window.
        settings_page.set_vexpand(true);

        let settings_group = adw::PreferencesGroup::new();
        settings_group.set_title(&gtk::glib::markup_escape_text(&i18n.t("group_interface")));
        let appearance_row = adw::ComboRow::new();
        appearance_row.add_prefix(&gtk::Image::from_icon_name(
            "applications-graphics-symbolic",
        ));
        let language_row = adw::ComboRow::new();
        language_row.add_prefix(&gtk::Image::from_icon_name(
            "preferences-desktop-locale-symbolic",
        ));
        settings_group.add(&appearance_row);
        settings_group.add(&language_row);
        settings_page.add(&settings_group);

        let connection_group = adw::PreferencesGroup::new();
        connection_group.set_title(&gtk::glib::markup_escape_text(&i18n.t("group_connection")));

        let network_row = adw::ComboRow::new();
        network_row.add_prefix(&gtk::Image::from_icon_name("network-wired-symbolic"));
        let mut network_labels = vec![i18n.t("network_automatic")];
        let mut network_names = vec!["auto".to_string()];
        for candidate in paths::lan_candidates() {
            network_labels.push(candidate.label());
            network_names.push(candidate.name);
        }
        let network_selected = network_names
            .iter()
            .position(|name| *name == settings.network_interface)
            .unwrap_or(0) as u32;
        apply_combo(
            &network_row,
            &network_labels
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>(),
            network_selected,
        );

        let address_row = adw::ActionRow::new();
        address_row.set_title(&i18n.t("server_address"));
        address_row.set_subtitle(if base_url.is_empty() {
            "—"
        } else {
            &base_url
        });

        address_row.set_activatable(false);
        let address_copy_button = gtk::Button::builder()
            .icon_name("edit-copy-symbolic")
            .tooltip_text(i18n.t("copy_link"))
            .css_classes(["flat", "circular"])
            .valign(gtk::Align::Center)
            .build();
        address_row.add_suffix(&address_copy_button);

        let port_row = adw::ActionRow::new();
        port_row.set_title(&i18n.t("port"));
        port_row.set_subtitle(
            &server
                .as_ref()
                .map(|handle| handle.port.to_string())
                .unwrap_or_else(|| "—".to_string()),
        );
        port_row.set_activatable(false);

        let page_row = adw::ActionRow::new();
        page_row.set_title(&i18n.t("server_page"));
        page_row.set_subtitle(&i18n.t("server_hint"));
        page_row.set_subtitle_lines(3);
        page_row.set_activatable(false);
        let page_open_button = gtk::Button::builder()
            .icon_name("web-browser-symbolic")
            .tooltip_text(i18n.t("server_open"))
            .css_classes(["flat", "circular"])
            .valign(gtk::Align::Center)
            .build();
        page_open_button.set_sensitive(server.is_some());
        page_row.add_suffix(&page_open_button);

        connection_group.add(&network_row);
        connection_group.add(&address_row);
        connection_group.add(&port_row);
        connection_group.add(&page_row);
        settings_page.add(&connection_group);

        let downloads_group = adw::PreferencesGroup::new();
        downloads_group.set_title(&gtk::glib::markup_escape_text(&i18n.t("downloads_folder")));
        let downloads_row = adw::ActionRow::new();
        downloads_row.set_title(&i18n.t("downloads_folder"));
        downloads_row.set_subtitle(&paths::display_path(&paths::downloads_dir()));
        downloads_row.set_activatable(false);
        let downloads_button = gtk::Button::builder()
            .icon_name("folder-open-symbolic")
            .tooltip_text(i18n.t("open_downloads"))
            .css_classes(["flat", "circular"])
            .valign(gtk::Align::Center)
            .build();
        downloads_row.add_suffix(&downloads_button);
        downloads_group.add(&downloads_row);
        settings_page.add(&downloads_group);

        settings_toolbar.append(&settings_page);
        settings_window.set_content(Some(&settings_toolbar));

        // Size the window to the page contents instead of guessing a height.
        // Otherwise the internal AdwPreferencesPage scrolled window is a few
        // pixels shorter than its content and shows a distracting scrollbar.
        let (_, natural_height, _, _) = settings_toolbar.measure(gtk::Orientation::Vertical, 480);
        settings_window.set_default_size(480, (natural_height + 32).clamp(560, 900));

        // ----- add text window ---------------------------------------------
        let text_window = adw::Window::builder()
            .application(app)
            .transient_for(&window)
            .title(i18n.t("add_text_title"))
            .default_width(430)
            .default_height(340)
            .modal(true)
            .build();
        // Hide instead of destroying, so opening "Add text" again works.
        text_window.set_hide_on_close(true);
        let text_header = adw::HeaderBar::new();
        text_header.set_show_start_title_buttons(false);
        text_header.set_show_end_title_buttons(false);
        let text_cancel = gtk::Button::with_label(&i18n.t("cancel"));
        text_header.pack_start(&text_cancel);
        let text_confirm = gtk::Button::with_label(&i18n.t("add"));
        text_confirm.add_css_class("suggested-action");
        text_header.pack_end(&text_confirm);

        let text_toolbar = gtk::Box::new(gtk::Orientation::Vertical, 0);
        text_toolbar.append(&text_header);
        let text_hint = gtk::Label::new(Some(&i18n.t("add_text_hint")));
        text_hint.add_css_class("dim-label");
        text_hint.set_wrap(true);
        text_hint.set_xalign(0.0);
        let text_view = gtk::TextView::new();
        text_view.set_wrap_mode(gtk::WrapMode::WordChar);
        text_view.set_top_margin(10);
        text_view.set_bottom_margin(10);
        text_view.set_left_margin(10);
        text_view.set_right_margin(10);
        text_view.add_css_class("card");
        let text_scrolled = gtk::ScrolledWindow::new();
        text_scrolled.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        text_scrolled.set_min_content_height(170);
        text_scrolled.set_vexpand(true);
        text_scrolled.set_child(Some(&text_view));
        let text_error = gtk::Label::new(None);
        text_error.add_css_class("error");
        text_error.set_xalign(0.0);
        text_error.set_wrap(true);
        text_error.set_visible(false);
        let text_content = gtk::Box::new(gtk::Orientation::Vertical, 10);
        text_content.set_margin_top(16);
        text_content.set_margin_bottom(16);
        text_content.set_margin_start(18);
        text_content.set_margin_end(18);
        text_content.append(&text_hint);
        text_content.append(&text_scrolled);
        text_content.append(&text_error);
        text_toolbar.append(&text_content);
        text_window.set_content(Some(&text_toolbar));
        text_window.set_default_widget(Some(&text_confirm));

        // ----- fullscreen QR window ---------------------------------------
        let qr_window = gtk::Window::builder()
            .application(app)
            .title(i18n.t("qr_window_title"))
            .default_width(720)
            .default_height(720)
            .build();
        qr_window.add_css_class("qr-fullscreen");
        qr_window.set_hide_on_close(true);
        let fullscreen_drawing = match matrix {
            Some(matrix) => qr::drawing_area(matrix, 560),
            None => gtk::DrawingArea::new(),
        };
        fullscreen_drawing.add_css_class("qr-fullscreen-drawing");
        fullscreen_drawing.set_hexpand(true);
        fullscreen_drawing.set_vexpand(true);
        qr_window.set_child(Some(&fullscreen_drawing));
        let key_controller = gtk::EventControllerKey::new();
        let qr_window_for_key = qr_window.clone();
        key_controller.connect_key_pressed(move |_, key, _, _| {
            if key == gtk::gdk::Key::Escape {
                qr_window_for_key.hide();
                return gtk::glib::Propagation::Stop;
            }
            gtk::glib::Propagation::Proceed
        });
        qr_window.add_controller(key_controller);
        let click_controller = gtk::GestureClick::new();
        let qr_window_for_click = qr_window.clone();
        click_controller.connect_released(move |_, _, _, _| {
            qr_window_for_click.hide();
        });
        qr_window.add_controller(click_controller);

        let this = Rc::new(Self {
            window,
            toast_overlay,
            header_title,
            add_button,
            add_popover,
            menu_button,
            qr_button,
            qr_title,
            qr_hint,
            qr_caption,
            address_label,
            copy_link_button,
            open_page_button,
            shared_title,
            shared_count,
            shared_list,
            shared_empty,
            shared_empty_title,
            shared_empty_hint,
            shared_empty_files,
            shared_empty_text,
            received_title,
            received_count,
            received_list,
            received_empty,
            received_empty_title,
            received_empty_hint,
            open_downloads_button,
            settings_window,
            settings_group,
            appearance_row,
            language_row,
            network_row,
            network_names: RefCell::new(network_names),
            connection_group,
            address_row,
            port_row,
            page_row,
            address_copy_button,
            page_open_button,
            downloads_group,
            downloads_row,
            downloads_button,
            text_window,
            text_hint,
            text_view,
            text_error,
            text_cancel,
            text_confirm,
            qr_window,
            model,
            server,
            settings: RefCell::new(settings),
            i18n: RefCell::new(i18n),
            updating: Cell::new(false),
            self_weak: RefCell::new(Weak::new()),
        });
        *this.self_weak.borrow_mut() = Rc::downgrade(&this);

        this.register_actions(app);
        this.wire_actions();
        this.wire_settings();
        this.wire_drop();
        this.wire_window();
        this.apply_appearance();
        this.retranslate();
        this.rebuild_shared();
        this.rebuild_received();
        this.start_event_poll();

        if let Some(error) = server_error {
            let weak = this.weak();
            gtk::glib::idle_add_local_once(move || {
                if let Some(this) = weak.upgrade() {
                    let text = this.i18n.borrow().tf("server_error", &[("error", error)]);
                    this.toast(&text, 10);
                }
            });
        }

        this
    }

    fn weak(&self) -> Weak<MainWindow> {
        self.self_weak.borrow().clone()
    }

    fn present(&self) {
        self.window.present();
    }

    fn register_actions(&self, app: &adw::Application) {
        let add_files = gio::SimpleAction::new("add-files", None);
        let weak = self.weak();
        add_files.connect_activate(move |_, _| {
            if let Some(this) = weak.upgrade() {
                this.choose_files();
            }
        });
        self.window.add_action(&add_files);
        app.set_accels_for_action("win.add-files", &["<Control>o"]);

        let add_text = gio::SimpleAction::new("add-text", None);
        let weak = self.weak();
        add_text.connect_activate(move |_, _| {
            if let Some(this) = weak.upgrade() {
                this.open_text_dialog();
            }
        });
        self.window.add_action(&add_text);
        app.set_accels_for_action("win.add-text", &["<Control>t"]);

        let settings = gio::SimpleAction::new("settings", None);
        let weak = self.weak();
        settings.connect_activate(move |_, _| {
            if let Some(this) = weak.upgrade() {
                this.refresh_network_row();
                this.settings_window.present();
            }
        });
        self.window.add_action(&settings);
        app.set_accels_for_action("win.settings", &["<Control>comma"]);

        let about = gio::SimpleAction::new("about", None);
        let weak = self.weak();
        about.connect_activate(move |_, _| {
            if let Some(this) = weak.upgrade() {
                this.show_about();
            }
        });
        self.window.add_action(&about);

        let quit = gio::SimpleAction::new("quit", None);
        let weak = self.weak();
        quit.connect_activate(move |_, _| {
            if let Some(this) = weak.upgrade() {
                this.window.close();
            }
        });
        self.window.add_action(&quit);
        app.set_accels_for_action("win.quit", &["<Control>q"]);

        let copy_link = gio::SimpleAction::new("copy-link", None);
        let weak = self.weak();
        copy_link.connect_activate(move |_, _| {
            if let Some(this) = weak.upgrade() {
                this.copy_link();
            }
        });
        self.window.add_action(&copy_link);
    }

    fn wire_actions(&self) {
        let weak = self.weak();

        let popover = self.add_popover.clone();
        self.add_button.connect_clicked(move |_| {
            popover.popup();
        });

        let this = weak.clone();
        self.qr_button.connect_clicked(move |_| {
            if let Some(this) = this.upgrade() {
                this.qr_window.present();
                this.qr_window.fullscreen();
            }
        });

        let this = weak.clone();
        self.copy_link_button.connect_clicked(move |_| {
            if let Some(this) = this.upgrade() {
                this.copy_link();
            }
        });

        let this = weak.clone();
        self.address_copy_button.connect_clicked(move |_| {
            if let Some(this) = this.upgrade() {
                this.copy_link();
            }
        });

        let this = weak.clone();
        self.open_page_button.connect_clicked(move |_| {
            if let Some(this) = this.upgrade() {
                this.open_page();
            }
        });

        let this = weak.clone();
        self.page_open_button.connect_clicked(move |_| {
            if let Some(this) = this.upgrade() {
                this.open_page();
            }
        });

        let this = weak.clone();
        self.shared_empty_files.connect_clicked(move |_| {
            if let Some(this) = this.upgrade() {
                this.choose_files();
            }
        });

        let this = weak.clone();
        self.shared_empty_text.connect_clicked(move |_| {
            if let Some(this) = this.upgrade() {
                this.open_text_dialog();
            }
        });

        let this = weak.clone();
        self.open_downloads_button.connect_clicked(move |_| {
            if let Some(this) = this.upgrade() {
                this.open_downloads();
            }
        });

        let this = weak.clone();
        self.downloads_button.connect_clicked(move |_| {
            if let Some(this) = this.upgrade() {
                this.open_downloads();
            }
        });

        let this = weak.clone();
        self.text_cancel.connect_clicked(move |_| {
            if let Some(this) = this.upgrade() {
                this.text_window.close();
            }
        });

        let this = weak.clone();
        self.text_confirm.connect_clicked(move |_| {
            if let Some(this) = this.upgrade() {
                this.submit_text();
            }
        });
    }

    fn wire_settings(&self) {
        let weak = self.weak();

        let this = weak.clone();
        self.appearance_row.connect_selected_notify(move |row| {
            if let Some(this) = this.upgrade() {
                if this.updating.get() {
                    return;
                }
                this.settings.borrow_mut().appearance = match row.selected() {
                    1 => Appearance::Light,
                    2 => Appearance::Dark,
                    _ => Appearance::System,
                };
                this.apply_appearance();
                this.save_settings();
            }
        });

        let this = weak.clone();
        self.network_row.connect_selected_notify(move |row| {
            let Some(this) = this.upgrade() else {
                return;
            };
            if this.updating.get() {
                return;
            }
            let index = row.selected() as usize;
            let name = this
                .network_names
                .borrow()
                .get(index)
                .cloned()
                .unwrap_or_else(|| "auto".to_string());
            if this.settings.borrow().network_interface == name {
                return;
            }
            this.settings.borrow_mut().network_interface = name;
            this.save_settings();
            this.apply_network_interface();
        });

        let this = weak.clone();
        self.language_row.connect_selected_notify(move |row| {
            let Some(this) = this.upgrade() else {
                return;
            };
            if this.updating.get() {
                return;
            }
            let language = I18n::language_from_index(row.selected());
            gtk::glib::idle_add_local_once(move || this.change_language(language));
        });
    }

    fn wire_drop(&self) {
        let weak = self.weak();
        let target = gtk::DropTarget::new(
            gtk::gdk::FileList::static_type(),
            gtk::gdk::DragAction::COPY,
        );
        target.connect_drop(move |_, value, _, _| {
            let Some(this) = weak.upgrade() else {
                return false;
            };
            let Ok(files) = value.get::<gtk::gdk::FileList>() else {
                return false;
            };
            let paths: Vec<PathBuf> = files
                .files()
                .iter()
                .filter_map(|file| file.path())
                .collect();
            if paths.is_empty() {
                return false;
            }
            this.add_paths(&paths);
            true
        });
        self.window.add_controller(target);
    }

    fn wire_window(&self) {
        let weak = self.weak();
        self.window.connect_close_request(move |window| {
            let Some(this) = weak.upgrade() else {
                return gtk::glib::Propagation::Proceed;
            };
            if let Some(server) = &this.server {
                server.stop();
            }
            forget_main_window(&this);
            if let Some(app) = window.application() {
                gtk::glib::idle_add_local_once(move || app.quit());
            }
            gtk::glib::Propagation::Proceed
        });
    }

    fn start_event_poll(&self) {
        if let Some(server) = &self.server {
            server.set_clipboard_consumer();
        }
        let weak = self.weak();
        gtk::glib::timeout_add_local(Duration::from_millis(150), move || {
            let Some(this) = weak.upgrade() else {
                return gtk::glib::ControlFlow::Break;
            };
            if let Some(server) = &this.server {
                let events = server.drain_events();
                if !events.is_empty() {
                    this.handle_events(events);
                }
            }
            gtk::glib::ControlFlow::Continue
        });
    }

    /// Put text received from the phone on the system clipboard.
    ///
    /// On Wayland, mutter ignores selection changes from unfocused clients,
    /// which is the normal state while the user operates the phone. GTK would
    /// silently keep the old clipboard in that case, so `wl-copy` performs the
    /// update instead. When `wl-clipboard` is unavailable we fall back to GTK,
    /// which still works on X11 and when the window is focused.
    fn set_clipboard_text(&self, text: String, ack: Arc<crate::server::ClipboardAck>) {
        if crate::clipboard::uses_wayland() {
            let fallback = text.clone();
            std::thread::spawn(move || {
                if crate::clipboard::copy_with_wl_copy(&text) {
                    ack.complete();
                    return;
                }
                let context = gtk::glib::MainContext::default();
                context.invoke(move || {
                    if let Some(display) = gtk::gdk::Display::default() {
                        display.clipboard().set_text(&fallback);
                    }
                    gtk::glib::timeout_add_local_once(Duration::from_millis(150), move || {
                        ack.complete();
                    });
                });
            });
        } else {
            self.window.clipboard().set_text(&text);
            ack.complete();
        }
    }

    fn handle_events(&self, events: Vec<ServerEvent>) {
        let mut received_changed = false;
        for event in events {
            match event {
                ServerEvent::FileReceived { name, .. } => {
                    received_changed = true;
                    let text = self.i18n.borrow().tf("received_saved", &[("name", name)]);
                    self.toast(&text, 5);
                }
                ServerEvent::TextReceived { text, ack } => {
                    received_changed = true;
                    self.set_clipboard_text(text, ack);
                    let message = self.i18n.borrow().t("received_text_set");
                    self.toast(&message, 4);
                }
                ServerEvent::UploadError(error) => {
                    let text = self.i18n.borrow().tf("upload_failed", &[("error", error)]);
                    self.toast(&text, 8);
                }
                ServerEvent::TextError(error) => {
                    let text = self.i18n.borrow().tf("text_failed", &[("error", error)]);
                    self.toast(&text, 8);
                }
            }
        }
        if received_changed {
            self.rebuild_received();
        }
    }

    // ------------------------------------------------------------------
    // Appearance, language and settings
    // ------------------------------------------------------------------

    fn apply_appearance(&self) {
        let scheme = match self.settings.borrow().appearance {
            Appearance::System => adw::ColorScheme::Default,
            Appearance::Light => adw::ColorScheme::ForceLight,
            Appearance::Dark => adw::ColorScheme::ForceDark,
        };
        adw::StyleManager::default().set_color_scheme(scheme);
    }

    fn save_settings(&self) {
        if let Err(error) = self.settings.borrow().save() {
            let text = self
                .i18n
                .borrow()
                .tf("settings_error", &[("error", error.to_string())]);
            self.toast(&text, 6);
        }
    }

    /// Rebuild the interface list when the settings window opens. Interfaces
    /// can appear or disappear while the application is running (Wi-Fi,
    /// Ethernet, USB tethering, VPN).
    fn refresh_network_row(&self) {
        let i18n = self.i18n.borrow();
        let mut labels = vec![i18n.t("network_automatic")];
        let mut names = vec!["auto".to_string()];
        for candidate in paths::lan_candidates() {
            labels.push(candidate.label());
            names.push(candidate.name);
        }
        let selected = self.settings.borrow().network_interface.clone();
        let index = names.iter().position(|name| *name == selected).unwrap_or(0) as u32;
        let automatic = index == 0;
        *self.network_names.borrow_mut() = names;
        apply_combo(
            &self.network_row,
            &labels.iter().map(String::as_str).collect::<Vec<_>>(),
            index,
        );
        // Re-evaluate the automatic choice when the list is refreshed: Wi-Fi
        // may have appeared or disappeared while the application was running.
        if automatic {
            self.apply_network_interface();
        }
    }

    /// Point the QR code and the displayed link at another interface without
    /// restarting the server. The HTTP server listens on 0.0.0.0, so only the
    /// advertised address changes.
    fn apply_network_interface(&self) {
        let Some(server) = &self.server else {
            return;
        };
        let interface = self.settings.borrow().network_interface.clone();
        let ip = paths::lan_ipv4_for(&interface);
        let port = server.port;
        let token = model::lock(&self.model).token.clone();
        let url = format!("http://{ip}:{port}/t/{token}/");
        model::lock(&self.model).set_base_url(url.clone());
        self.refresh_qr(&url);
        self.address_label.set_text(&url);
        self.address_row.set_subtitle(&url);
    }

    fn refresh_qr(&self, url: &str) {
        match QrMatrix::new(url) {
            Ok(matrix) => {
                self.qr_button
                    .set_child(Some(&qr::drawing_area(matrix.clone(), 208)));
                let fullscreen = qr::drawing_area(matrix, 560);
                fullscreen.add_css_class("qr-fullscreen-drawing");
                fullscreen.set_hexpand(true);
                fullscreen.set_vexpand(true);
                self.qr_window.set_child(Some(&fullscreen));
            }
            Err(_) => {
                self.qr_button
                    .set_child(Some(&gtk::Image::from_icon_name("network-error-symbolic")));
                self.qr_window.set_child(Some(&gtk::DrawingArea::new()));
            }
        }
    }

    fn change_language(&self, language: Language) {
        self.settings.borrow_mut().language = language;
        self.save_settings();
        *self.i18n.borrow_mut() = I18n::load(language);
        self.retranslate();
        self.rebuild_shared();
        self.rebuild_received();
    }

    fn rebuild_menu(&self) {
        let i18n = self.i18n.borrow();

        let add = gio::Menu::new();
        add.append(Some(&i18n.t("add_files")), Some("win.add-files"));
        add.append(Some(&i18n.t("add_text")), Some("win.add-text"));
        self.add_popover.set_menu_model(Some(&add));

        let settings = gio::Menu::new();
        settings.append(Some(&i18n.t("settings")), Some("win.settings"));

        let about = gio::Menu::new();
        about.append(Some(&i18n.t("about")), Some("win.about"));

        let quit = gio::Menu::new();
        quit.append(Some(&i18n.t("quit")), Some("win.quit"));

        let menu = gio::Menu::new();
        menu.append_section(None, &settings);
        menu.append_section(None, &about);
        menu.append_section(None, &quit);
        self.menu_button.set_menu_model(Some(&menu));
    }

    fn retranslate(&self) {
        self.updating.set(true);
        let i18n = self.i18n.borrow();
        let base_url = model::lock(&self.model).base_url.clone();

        self.window.set_title(Some(&i18n.t("window_title")));
        self.header_title.set_title(&i18n.t("app_name"));
        self.header_title.set_subtitle(&i18n.t("app_subtitle"));
        self.add_button.set_tooltip_text(Some(&i18n.t("add")));
        self.menu_button.set_tooltip_text(Some(&i18n.t("menu")));
        self.rebuild_menu();

        self.qr_title.set_text(&i18n.t("qr_title"));
        self.qr_hint.set_text(&i18n.t("qr_hint"));
        self.qr_caption.set_text(&i18n.t("qr_enlarge"));
        self.qr_button.set_tooltip_text(Some(&i18n.t("qr_enlarge")));
        self.address_label.set_text(if base_url.is_empty() {
            "—"
        } else {
            &base_url
        });
        self.copy_link_button
            .set_tooltip_text(Some(&i18n.t("copy_link")));
        self.open_page_button.set_label(&i18n.t("server_open"));

        self.shared_title.set_text(&i18n.t("shared_title"));
        self.shared_empty_title
            .set_text(&i18n.t("shared_empty_title"));
        self.shared_empty_hint
            .set_text(&i18n.t("shared_empty_hint"));
        self.shared_empty_files.set_label(&i18n.t("add_first_file"));
        self.shared_empty_text.set_label(&i18n.t("add_first_text"));

        self.received_title.set_text(&i18n.t("received_title"));
        self.received_empty_title
            .set_text(&i18n.t("received_empty_title"));
        let downloads_path = paths::display_path(&paths::downloads_dir());
        self.received_empty_hint
            .set_text(&i18n.tf("received_empty_hint", &[("path", downloads_path)]));
        self.open_downloads_button
            .set_tooltip_text(Some(&i18n.t("open_downloads")));

        self.settings_window.set_title(Some(&i18n.t("settings")));
        self.settings_group
            .set_title(&gtk::glib::markup_escape_text(&i18n.t("group_interface")));
        self.appearance_row.set_title(&i18n.t("appearance"));
        self.language_row.set_title(&i18n.t("language"));
        self.connection_group
            .set_title(&gtk::glib::markup_escape_text(&i18n.t("group_connection")));
        self.address_row.set_title(&i18n.t("server_address"));
        self.address_row.set_subtitle(if base_url.is_empty() {
            "—"
        } else {
            &base_url
        });
        self.port_row.set_title(&i18n.t("port"));
        self.page_row.set_title(&i18n.t("server_page"));
        self.page_row.set_subtitle(&i18n.t("server_hint"));
        self.address_copy_button
            .set_tooltip_text(Some(&i18n.t("copy_link")));
        self.page_open_button
            .set_tooltip_text(Some(&i18n.t("server_open")));
        self.downloads_group
            .set_title(&gtk::glib::markup_escape_text(&i18n.t("downloads_folder")));
        self.downloads_row.set_title(&i18n.t("downloads_folder"));
        self.downloads_row
            .set_subtitle(&paths::display_path(&paths::downloads_dir()));
        self.downloads_button
            .set_tooltip_text(Some(&i18n.t("open_downloads")));

        self.text_window.set_title(Some(&i18n.t("add_text_title")));
        self.text_hint.set_text(&i18n.t("add_text_hint"));
        self.text_cancel.set_label(&i18n.t("cancel"));
        self.text_confirm.set_label(&i18n.t("add"));
        self.text_error.set_visible(false);

        let appearance_labels = [
            i18n.t("appearance_system"),
            i18n.t("appearance_light"),
            i18n.t("appearance_dark"),
        ];
        let language_labels = [
            i18n.t("language_system"),
            i18n.t("language_english"),
            i18n.t("language_russian"),
            i18n.t("language_chinese"),
            i18n.t("language_spanish"),
            i18n.t("language_french"),
            i18n.t("language_german"),
        ];

        apply_combo(
            &self.appearance_row,
            &appearance_labels
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>(),
            match self.settings.borrow().appearance {
                Appearance::System => 0,
                Appearance::Light => 1,
                Appearance::Dark => 2,
            },
        );
        apply_combo(
            &self.language_row,
            &language_labels
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>(),
            I18n::language_index(self.settings.borrow().language),
        );
        self.network_row.set_title(&i18n.t("network_interface"));

        drop(i18n);
        self.refresh_network_row();
        self.updating.set(false);
    }

    // ------------------------------------------------------------------
    // Shared items
    // ------------------------------------------------------------------

    fn add_paths(&self, paths: &[PathBuf]) {
        let mut added = 0usize;
        let mut duplicate = 0usize;
        let mut missing: Vec<String> = Vec::new();
        let mut single_name: Option<String> = None;

        {
            let mut model = model::lock(&self.model);
            for path in paths {
                match model.add_file(path) {
                    AddResult::Added(id) => {
                        added += 1;
                        if single_name.is_none() {
                            single_name = model
                                .find_item(id)
                                .map(|item| item.display_name(&self.i18n.borrow().t("text_kind")));
                        }
                    }
                    AddResult::Duplicate => duplicate += 1,
                    AddResult::Missing => missing.push(path.display().to_string()),
                }
            }
        }

        self.rebuild_shared();

        if added == 0 {
            if let Some(path) = missing.first() {
                let text = self
                    .i18n
                    .borrow()
                    .tf("file_missing", &[("path", path.clone())]);
                self.toast(&text, 7);
            } else if duplicate > 0 {
                let text = self.i18n.borrow().t("files_none");
                self.toast(&text, 4);
            }
            return;
        }

        if added == 1 && paths.len() == 1 {
            let text = self.i18n.borrow().tf(
                "item_added",
                &[(
                    "name",
                    single_name.unwrap_or_else(|| self.i18n.borrow().t("text_kind")),
                )],
            );
            self.toast(&text, 3);
        } else {
            let text = self
                .i18n
                .borrow()
                .tf("files_added", &[("count", added.to_string())]);
            self.toast(&text, 3);
        }

        if let Some(path) = missing.first() {
            let text = self
                .i18n
                .borrow()
                .tf("file_missing", &[("path", path.clone())]);
            self.toast(&text, 6);
        }
    }

    fn rebuild_shared(&self) {
        while let Some(child) = self.shared_list.first_child() {
            self.shared_list.remove(&child);
        }
        let items = {
            let model = model::lock(&self.model);
            model.items.clone()
        };
        let empty = items.is_empty();
        self.shared_list.set_visible(!empty);
        self.shared_empty.set_visible(empty);
        self.shared_count.set_text(&items.len().to_string());
        self.shared_count.set_visible(!empty);

        for item in &items {
            self.shared_list.append(&self.build_shared_row(item));
        }
    }

    fn build_shared_row(&self, item: &model::ShareItem) -> gtk::ListBoxRow {
        let i18n = self.i18n.borrow();
        let name = item.display_name(&i18n.t("text_kind"));
        let kind = if item.is_file() {
            i18n.t("file_kind")
        } else {
            i18n.t("text_kind")
        };
        let size = item
            .size()
            .map(server::format_size)
            .unwrap_or_else(|| i18n.t("unknown_size"));

        let row = gtk::ListBoxRow::new();
        row.set_activatable(false);
        row.set_selectable(false);

        let content = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        content.add_css_class("item-row");

        let icon = gtk::Image::from_icon_name(if item.is_file() {
            "text-x-generic-symbolic"
        } else {
            "insert-text-symbolic"
        });
        let icon_box = gtk::CenterBox::new();
        icon_box.set_size_request(34, 34);
        icon_box.set_halign(gtk::Align::Center);
        icon_box.set_valign(gtk::Align::Center);
        icon_box.add_css_class("item-icon");
        icon_box.set_center_widget(Some(&icon));

        let text_box = gtk::Box::new(gtk::Orientation::Vertical, 2);
        text_box.set_hexpand(true);
        text_box.set_valign(gtk::Align::Center);
        let name_label = gtk::Label::new(Some(&name));
        name_label.add_css_class("item-name");
        name_label.set_xalign(0.0);
        name_label.set_ellipsize(gtk::pango::EllipsizeMode::End);
        let meta_label = gtk::Label::new(Some(&format!("{kind} · {size}")));
        meta_label.add_css_class("item-meta");
        meta_label.add_css_class("dim-label");
        meta_label.set_xalign(0.0);
        text_box.append(&name_label);
        text_box.append(&meta_label);

        let remove_button = gtk::Button::builder()
            .icon_name("user-trash-symbolic")
            .tooltip_text(i18n.t("remove"))
            .css_classes(["flat", "circular"])
            .valign(gtk::Align::Center)
            .build();
        let weak = self.weak();
        let id = item.id;
        let name_for_dialog = name.clone();
        remove_button.connect_clicked(move |_| {
            if let Some(this) = weak.upgrade() {
                this.confirm_remove(id, &name_for_dialog);
            }
        });

        content.append(&icon_box);
        content.append(&text_box);
        content.append(&remove_button);
        row.set_child(Some(&content));
        row
    }

    fn confirm_remove(&self, id: u64, name: &str) {
        let i18n = self.i18n.borrow();
        let title = i18n.tf("remove_item_title", &[("name", name.to_string())]);
        let dialog = gtk::MessageDialog::builder()
            .transient_for(&self.window)
            .modal(true)
            .message_type(gtk::MessageType::Question)
            .buttons(gtk::ButtonsType::None)
            .text(&title)
            .secondary_text(i18n.t("remove_item_body"))
            .build();
        dialog.add_button(&i18n.t("cancel"), gtk::ResponseType::Cancel);
        let remove_button = dialog.add_button(&i18n.t("remove_confirm"), gtk::ResponseType::Accept);
        remove_button.add_css_class("destructive-action");
        drop(i18n);

        let weak = self.weak();
        dialog.connect_response(move |dialog, response| {
            dialog.close();
            if response == gtk::ResponseType::Accept {
                if let Some(this) = weak.upgrade() {
                    model::lock(&this.model).remove_item(id);
                    this.rebuild_shared();
                    let text = this.i18n.borrow().t("item_removed");
                    this.toast(&text, 3);
                }
            }
        });
        dialog.present();
    }

    // ------------------------------------------------------------------
    // Received items
    // ------------------------------------------------------------------

    fn rebuild_received(&self) {
        while let Some(child) = self.received_list.first_child() {
            self.received_list.remove(&child);
        }
        let items = {
            let model = model::lock(&self.model);
            model.received.clone()
        };
        let empty = items.is_empty();
        self.received_list.set_visible(!empty);
        self.received_empty.set_visible(empty);
        self.received_count.set_text(&items.len().to_string());
        self.received_count.set_visible(!empty);

        for item in &items {
            self.received_list.append(&self.build_received_row(item));
        }
    }

    fn build_received_row(&self, item: &model::ReceivedItem) -> gtk::ListBoxRow {
        let i18n = self.i18n.borrow();
        let name = item.display_name(&i18n.t("received_text"));
        let kind = if item.is_file() {
            i18n.t("received_file")
        } else {
            i18n.t("received_text")
        };
        let size = item
            .size()
            .map(server::format_size)
            .unwrap_or_else(|| i18n.t("unknown_size"));

        let row = gtk::ListBoxRow::new();
        row.set_activatable(false);
        row.set_selectable(false);

        let content = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        content.add_css_class("received-row");

        let icon = gtk::Image::from_icon_name(if item.is_file() {
            "folder-download-symbolic"
        } else {
            "edit-paste-symbolic"
        });
        let icon_box = gtk::CenterBox::new();
        icon_box.set_size_request(34, 34);
        icon_box.add_css_class("received-icon");
        icon_box.set_halign(gtk::Align::Center);
        icon_box.set_valign(gtk::Align::Center);
        icon_box.set_center_widget(Some(&icon));

        let text_box = gtk::Box::new(gtk::Orientation::Vertical, 2);
        text_box.set_hexpand(true);
        text_box.set_valign(gtk::Align::Center);
        let name_label = gtk::Label::new(Some(&name));
        name_label.add_css_class("item-name");
        name_label.set_xalign(0.0);
        name_label.set_ellipsize(gtk::pango::EllipsizeMode::End);
        let meta_label = gtk::Label::new(Some(&format!("{kind} · {size}")));
        meta_label.add_css_class("item-meta");
        meta_label.add_css_class("dim-label");
        meta_label.set_xalign(0.0);
        text_box.append(&name_label);
        text_box.append(&meta_label);

        let action = gtk::Button::builder()
            .css_classes(["flat", "circular"])
            .valign(gtk::Align::Center)
            .build();
        match &item.kind {
            ReceivedKind::File { path, .. } => {
                action.set_icon_name("document-open-symbolic");
                action.set_tooltip_text(Some(&i18n.t("open")));
                let path = path.clone();
                action.connect_clicked(move |_| {
                    let uri = gio::File::for_path(&path).uri();
                    let _ =
                        gio::AppInfo::launch_default_for_uri(&uri, None::<&gio::AppLaunchContext>);
                });
            }
            ReceivedKind::Text { text } => {
                action.set_icon_name("edit-copy-symbolic");
                action.set_tooltip_text(Some(&i18n.t("copy")));
                let weak = self.weak();
                let text = text.clone();
                action.connect_clicked(move |_| {
                    if let Some(this) = weak.upgrade() {
                        this.window.clipboard().set_text(&text);
                        let message = this.i18n.borrow().t("copied");
                        this.toast(&message, 3);
                    }
                });
            }
        }

        content.append(&icon_box);
        content.append(&text_box);
        content.append(&action);
        row.set_child(Some(&content));
        row
    }

    // ------------------------------------------------------------------
    // Adding files and text
    // ------------------------------------------------------------------

    fn choose_files(&self) {
        let i18n = self.i18n.borrow();
        let dialog = gtk::FileChooserDialog::new(
            Some(&i18n.t("add_files_title")),
            Some(&self.window),
            gtk::FileChooserAction::Open,
            &[
                (&i18n.t("cancel"), gtk::ResponseType::Cancel),
                (&i18n.t("add"), gtk::ResponseType::Accept),
            ],
        );
        dialog.set_modal(true);
        dialog.set_select_multiple(true);
        let filter = gtk::FileFilter::new();
        filter.set_name(Some(&i18n.t("all_files")));
        filter.add_pattern("*");
        dialog.add_filter(&filter);
        drop(i18n);

        let weak = self.weak();
        dialog.connect_response(move |dialog, response| {
            let paths: Vec<PathBuf> = if response == gtk::ResponseType::Accept {
                let model = dialog.files();
                let mut paths = Vec::new();
                for index in 0..model.n_items() {
                    if let Some(file) = model
                        .item(index)
                        .and_then(|object| object.downcast::<gio::File>().ok())
                    {
                        if let Some(path) = file.path() {
                            paths.push(path);
                        }
                    }
                }
                paths
            } else {
                Vec::new()
            };
            dialog.close();
            if paths.is_empty() {
                return;
            }
            if let Some(this) = weak.upgrade() {
                this.add_paths(&paths);
            }
        });
        dialog.present();
    }

    fn open_text_dialog(&self) {
        self.text_view.buffer().set_text("");
        self.text_error.set_visible(false);
        self.text_window.present();
        self.text_view.grab_focus();
    }

    fn submit_text(&self) {
        let buffer = self.text_view.buffer();
        let text = buffer
            .text(&buffer.start_iter(), &buffer.end_iter(), true)
            .to_string();
        if text.trim().is_empty() {
            self.text_error
                .set_text(&self.i18n.borrow().t("add_text_empty"));
            self.text_error.set_visible(true);
            return;
        }
        let added = model::lock(&self.model).add_text(&text);
        match added {
            AddResult::Added(_) => {
                self.rebuild_shared();
                self.text_window.close();
                let message = self.i18n.borrow().t("text_added");
                self.toast(&message, 3);
            }
            AddResult::Duplicate => {
                self.text_error
                    .set_text(&self.i18n.borrow().t("files_none"));
                self.text_error.set_visible(true);
            }
            AddResult::Missing => {
                self.text_error
                    .set_text(&self.i18n.borrow().t("add_text_empty"));
                self.text_error.set_visible(true);
            }
        }
    }

    // ------------------------------------------------------------------
    // Link, folders and about
    // ------------------------------------------------------------------

    fn copy_link(&self) {
        let url = model::lock(&self.model).base_url.clone();
        if url.is_empty() {
            return;
        }
        self.window.clipboard().set_text(&url);
        let text = self.i18n.borrow().t("link_copied");
        self.toast(&text, 3);
    }

    fn open_page(&self) {
        let url = model::lock(&self.model).base_url.clone();
        if url.is_empty() {
            return;
        }
        let _ = gio::AppInfo::launch_default_for_uri(&url, None::<&gio::AppLaunchContext>);
    }

    fn open_downloads(&self) {
        let dir = match paths::ensure_downloads_dir() {
            Ok(dir) => dir,
            Err(error) => {
                let text = self
                    .i18n
                    .borrow()
                    .tf("upload_failed", &[("error", error.to_string())]);
                self.toast(&text, 6);
                return;
            }
        };
        let uri = gio::File::for_path(&dir).uri();
        if gio::AppInfo::launch_default_for_uri(&uri, None::<&gio::AppLaunchContext>).is_err() {
            let text = self.i18n.borrow().t("open_downloads");
            self.toast(&text, 5);
        }
    }

    fn show_about(&self) {
        let i18n = self.i18n.borrow();
        let about = gtk::AboutDialog::builder()
            .program_name(i18n.t("app_name"))
            .logo_icon_name(APP_ID)
            .version(env!("CARGO_PKG_VERSION"))
            .comments(i18n.t("about_comments"))
            .license_type(gtk::License::MitX11)
            .modal(true)
            .transient_for(&self.window)
            .build();
        about.present();
    }

    fn toast(&self, text: &str, seconds: u32) {
        let toast = adw::Toast::new(text);
        toast.set_timeout(seconds);
        self.toast_overlay.add_toast(toast);
    }
}

// ----------------------------------------------------------------------
// Helpers
// ----------------------------------------------------------------------

fn apply_combo(row: &adw::ComboRow, labels: &[&str], selected: u32) {
    let model = gtk::StringList::new(labels);
    row.set_model(Some(&model));
    row.set_selected(selected);
}

fn forget_main_window(window: &Rc<MainWindow>) {
    MAIN_WINDOW.with(|slot| {
        let is_current = slot
            .borrow()
            .as_ref()
            .is_some_and(|current| Rc::ptr_eq(current, window));
        if is_current {
            *slot.borrow_mut() = None;
        }
    });
}

pub fn show_main_window(app: &adw::Application) -> Rc<MainWindow> {
    if let Some(window) = MAIN_WINDOW.with(|slot| slot.borrow().clone()) {
        window.present();
        return window;
    }

    let window = MainWindow::new(app);
    MAIN_WINDOW.with(|slot| *slot.borrow_mut() = Some(window.clone()));
    window.present();
    window
}

pub fn open_files(app: &adw::Application, files: &[gio::File]) {
    let window = show_main_window(app);
    let paths: Vec<PathBuf> = files.iter().filter_map(|file| file.path()).collect();
    if !paths.is_empty() {
        window.add_paths(&paths);
    }
    window.present();
}
