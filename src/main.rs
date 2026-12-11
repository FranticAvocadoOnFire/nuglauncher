mod apps;
mod config;
mod sysinfo;

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
    time::Duration,
};

use gtk::{gdk, gio, glib, pango, prelude::*};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};

use apps::App;
use config::Config;

const APP_ID: &str = "dev.nuglauncher.Launcher";
const DEFAULT_CSS: &str = include_str!("../style.css");
const HINT: &str = "↑↓←→ navigate  ·  Enter launch  ·  Alt+1-5 favorites  ·  Ctrl+D / right-click pins";

/// Used on first run to pre-fill favorites: one app per group, first one installed wins.
const SEED_GROUPS: &[&[&str]] = &[
    &["firefox.desktop", "org.mozilla.firefox.desktop", "zen.desktop", "librewolf.desktop", "google-chrome.desktop", "chromium.desktop", "brave-browser.desktop"],
    &["org.greennugget.Terminal.desktop", "foot.desktop", "com.mitchellh.ghostty.desktop", "org.wezfurlong.wezterm.desktop", "Alacritty.desktop"],
    &["org.greennugget.Files.desktop", "org.gnome.Nautilus.desktop", "thunar.desktop", "org.kde.dolphin.desktop", "nemo.desktop", "pcmanfm.desktop"],
    &["code.desktop", "codium.desktop", "org.gnome.TextEditor.desktop", "neovide.desktop"],
    &["spotify.desktop", "discord.desktop", "org.telegram.desktop.desktop", "steam.desktop"],
];

fn main() -> glib::ExitCode {
    let app = gtk::Application::builder().application_id(APP_ID).build();
    app.connect_activate(on_activate);
    app.run()
}

fn on_activate(app: &gtk::Application) {
    // Running `nuglauncher` again while it's open acts as a toggle: close it.
    if app.active_window().is_some() {
        app.quit();
        return;
    }

    load_css();
    let cfg = Config::load();
    let launcher = Launcher::build(app, cfg);
    launcher.window.present();
    launcher.entry.grab_focus();
}

fn load_css() {
    let Some(display) = gdk::Display::default() else { return };

    let base = gtk::CssProvider::new();
    base.load_from_data(DEFAULT_CSS);
    gtk::style_context_add_provider_for_display(&display, &base, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);

    // Optional user overrides: ~/.config/nuglauncher/style.css
    let user_css = config::config_dir().join("style.css");
    if user_css.exists() {
        let user = gtk::CssProvider::new();
        user.load_from_path(&user_css);
        gtk::style_context_add_provider_for_display(&display, &user, gtk::STYLE_PROVIDER_PRIORITY_USER);
    }
}

// ---------------------------------------------------------------------------

struct Launcher {
    app: gtk::Application,
    cfg: Config,
    apps: Vec<App>,
    by_id: HashMap<String, usize>,

    window: gtk::ApplicationWindow,
    entry: gtk::Entry,
    grid: gtk::FlowBox,
    scroller: gtk::ScrolledWindow,
    empty_label: gtk::Label,
    fav_grid: gtk::Grid,
    hint: gtk::Label,

    /// One tile per app, same indexing as `apps`. Re-parented as the search changes.
    tiles: RefCell<Vec<gtk::FlowBoxChild>>,
    /// Indexes into `apps` in the order currently shown in the grid.
    visible: RefCell<Vec<usize>>,
    selected: Cell<usize>,
    favorites: RefCell<Vec<String>>,
}

impl Launcher {
    fn build(app: &gtk::Application, cfg: Config) -> Rc<Self> {
        let apps = apps::load();
        let by_id: HashMap<String, usize> =
            apps.iter().enumerate().map(|(i, a)| (a.id.clone(), i)).collect();
        let cols = cfg.columns as i32;

        // ---- window (layer-shell overlay covering the whole output) ----
        let window = gtk::ApplicationWindow::builder()
            .application(app)
            .title("nuglauncher")
            .decorated(false)
            .build();
        window.add_css_class("launcher-window");
        window.init_layer_shell();
        window.set_layer(Layer::Overlay);
        window.set_namespace("nuglauncher");
        window.set_keyboard_mode(KeyboardMode::Exclusive);
        window.set_exclusive_zone(-1);
        for edge in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
            window.set_anchor(edge, true);
        }

        // ---- main column: search + clock, favorites, all apps, footer ----
        let entry = gtk::Entry::builder()
            .placeholder_text("Search apps…")
            .primary_icon_name("system-search-symbolic")
            .hexpand(true)
            .build();
        entry.add_css_class("search");

        let header = gtk::Box::new(gtk::Orientation::Horizontal, 16);
        header.append(&entry);
        header.append(&build_clock(&cfg));

        let fav_grid = gtk::Grid::builder()
            .column_homogeneous(true)
            .column_spacing(4)
            .build();

        let grid = gtk::FlowBox::builder()
            .selection_mode(gtk::SelectionMode::Single)
            .homogeneous(true)
            .min_children_per_line(cfg.columns)
            .max_children_per_line(cfg.columns)
            .column_spacing(4)
            .row_spacing(4)
            .valign(gtk::Align::Start)
            .activate_on_single_click(false)
            .focusable(false)
            .build();

        let scroller = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .focusable(false)
            .vexpand(true)
            .child(&grid)
            .build();

        let empty_label = gtk::Label::new(Some("No apps found"));
        empty_label.add_css_class("empty");
        empty_label.set_halign(gtk::Align::Center);
        empty_label.set_valign(gtk::Align::Center);
        empty_label.set_can_target(false);
        empty_label.set_visible(false);

        let apps_overlay = gtk::Overlay::new();
        apps_overlay.set_vexpand(true);
        apps_overlay.set_child(Some(&scroller));
        apps_overlay.add_overlay(&empty_label);

        let hint = gtk::Label::new(Some(HINT));
        hint.add_css_class("hint");
        hint.set_halign(gtk::Align::Start);
        hint.set_hexpand(true);
        let wordmark = gtk::Label::new(Some("NUGLAUNCHER"));
        wordmark.add_css_class("wordmark");
        let footer = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        footer.append(&hint);
        footer.append(&wordmark);

        let main = gtk::Box::new(gtk::Orientation::Vertical, 14);
        main.add_css_class("main");
        main.set_hexpand(true);
        main.append(&header);
        main.append(&section_title("Favorites"));
        main.append(&fav_grid);
        main.append(&section_title("All Apps"));
        main.append(&apps_overlay);
        main.append(&footer);

        // ---- panel = sidebar + main ----
        let panel = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        panel.add_css_class("panel");
        panel.set_size_request(cfg.width, cfg.height);
        panel.set_overflow(gtk::Overflow::Hidden); // clip children to the rounded corners
        panel.set_halign(gtk::Align::Center);
        panel.set_valign(gtk::Align::Center);
        panel.set_hexpand(true);
        panel.set_vexpand(true);
        panel.append(&build_sidebar(&cfg, app));
        panel.append(&main);

        let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
        root.append(&panel);
        window.set_child(Some(&root));
        gtk::prelude::GtkWindowExt::set_focus(&window, Some(&entry));

        // Clicking the dimmed area outside the panel closes the launcher.
        {
            let app = app.clone();
            let root_w = root.clone().upcast::<gtk::Widget>();
            let click = gtk::GestureClick::new();
            click.connect_released(move |_, _, x, y| {
                if root_w.pick(x, y, gtk::PickFlags::DEFAULT).as_ref() == Some(&root_w) {
                    app.quit();
                }
            });
            root.add_controller(click);
        }

        // Favorites: saved file, or seeded on first run.
        let favorites = config::load_favorites().unwrap_or_else(|| {
            SEED_GROUPS
                .iter()
                .filter_map(|g| g.iter().find(|id| by_id.contains_key(**id)))
                .map(|id| id.to_string())
                .take(cols as usize)
                .collect()
        });

        let this = Rc::new(Self {
            app: app.clone(),
            cfg,
            apps,
            by_id,
            window,
            entry,
            grid,
            scroller,
            empty_label,
            fav_grid,
            hint,
            tiles: RefCell::new(Vec::new()),
            visible: RefCell::new(Vec::new()),
            selected: Cell::new(0),
            favorites: RefCell::new(favorites),
        });

        this.create_tiles();
        this.rebuild_favs();
        this.refresh("");
        this.wire_input();
        this
    }

    // ---- building blocks ----------------------------------------------------

    fn create_tiles(self: &Rc<Self>) {
        let mut tiles = Vec::with_capacity(self.apps.len());
        for (idx, app) in self.apps.iter().enumerate() {
            let tile = gtk::FlowBoxChild::new();
            tile.add_css_class("app-tile");
            tile.set_focusable(false);
            tile.set_child(Some(&tile_content(app)));
            if let Some(desc) = app.info.description() {
                tile.set_tooltip_text(Some(&desc));
            }
            let (l, r) = (self.clone(), self.clone());
            attach_clicks(&tile, move || l.launch(idx), move || r.toggle_fav(idx));
            tiles.push(tile);
        }
        *self.tiles.borrow_mut() = tiles;
    }

    fn rebuild_favs(self: &Rc<Self>) {
        while let Some(child) = self.fav_grid.first_child() {
            self.fav_grid.remove(&child);
        }
        let favs = self.favorites.borrow().clone();
        for slot in 0..self.cfg.columns as usize {
            let widget: gtk::Widget = match favs.get(slot).and_then(|id| self.by_id.get(id)) {
                Some(&idx) => {
                    let app = &self.apps[idx];
                    let tile = gtk::Box::new(gtk::Orientation::Vertical, 0);
                    tile.add_css_class("app-tile");
                    tile.add_css_class("fav-tile");
                    tile.append(&tile_content(app));
                    tile.set_tooltip_text(Some(&format!("{}  (Alt+{})", app.name, slot + 1)));
                    let (l, r) = (self.clone(), self.clone());
                    attach_clicks(&tile, move || l.launch(idx), move || r.toggle_fav(idx));
                    tile.upcast()
                }
                None => {
                    let slot_box = gtk::Box::new(gtk::Orientation::Vertical, 0);
                    slot_box.add_css_class("fav-slot");
                    slot_box.set_tooltip_text(Some("Right-click any app below to pin it here"));
                    slot_box.upcast()
                }
            };
            self.fav_grid.attach(&widget, slot as i32, 0, 1, 1);
        }
    }

    fn wire_input(self: &Rc<Self>) {
        let this = self.clone();
        self.entry.connect_changed(move |e| this.refresh(&e.text()));

        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let this = self.clone();
        keys.connect_key_pressed(move |_, key, _, mods| this.on_key(key, mods));
        self.window.add_controller(keys);
    }

    // ---- behaviour ------------------------------------------------------------

    fn refresh(&self, query: &str) {
        let q = query.trim().to_lowercase();
        let mut scored: Vec<(i32, usize)> = self
            .apps
            .iter()
            .enumerate()
            .filter_map(|(i, a)| apps::score(a, &q).map(|s| (s, i)))
            .collect();
        scored.sort_by(|a, b| {
            b.0.cmp(&a.0)
                .then_with(|| self.apps[a.1].name_lc.cmp(&self.apps[b.1].name_lc))
        });

        while let Some(child) = self.grid.first_child() {
            self.grid.remove(&child);
        }
        {
            let tiles = self.tiles.borrow();
            for &(_, i) in &scored {
                self.grid.append(&tiles[i]);
            }
        }

        let order: Vec<usize> = scored.into_iter().map(|(_, i)| i).collect();
        self.empty_label.set_visible(order.is_empty());
        self.visible.replace(order);
        self.grid.unselect_all();
        self.selected.set(0);
        self.scroller.vadjustment().set_value(0.0);
        self.select(0);
    }

    fn select(&self, pos: usize) {
        let visible = self.visible.borrow();
        if visible.is_empty() {
            return;
        }
        let pos = pos.min(visible.len() - 1);
        self.selected.set(pos);

        let tiles = self.tiles.borrow();
        let tile = &tiles[visible[pos]];
        self.grid.select_child(tile);

        // Keep the selected row inside the scrolled viewport.
        if pos == 0 {
            self.scroller.vadjustment().set_value(0.0);
        } else if let Some(b) = tile.compute_bounds(&self.grid) {
            let adj = self.scroller.vadjustment();
            let (top, bottom) = (b.y() as f64 - 4.0, (b.y() + b.height()) as f64 + 4.0);
            if top < adj.value() {
                adj.set_value(top);
            } else if bottom > adj.value() + adj.page_size() {
                adj.set_value(bottom - adj.page_size());
            }
        }
    }

    fn on_key(self: &Rc<Self>, key: gdk::Key, mods: gdk::ModifierType) -> glib::Propagation {
        let cols = self.cfg.columns as usize;
        let cur = self.selected.get();
        let query_empty = self.entry.text().is_empty();
        let ctrl = mods.contains(gdk::ModifierType::CONTROL_MASK);
        let alt = mods.contains(gdk::ModifierType::ALT_MASK);

        // Alt+1..9 launches the matching favorite.
        if alt {
            if let Some(d) = key.to_unicode().and_then(|c| c.to_digit(10)) {
                if d >= 1 {
                    self.launch_favorite(d as usize - 1);
                    return glib::Propagation::Stop;
                }
            }
        }

        if key == gdk::Key::Escape {
            self.app.quit();
        } else if key == gdk::Key::Return || key == gdk::Key::KP_Enter {
            self.launch_selected();
        } else if ctrl && (key == gdk::Key::d || key == gdk::Key::D) {
            // Ctrl+D pins/unpins the selected app (keyboard version of right-click).
            let idx = self.visible.borrow().get(cur).copied();
            if let Some(idx) = idx {
                self.toggle_fav(idx);
            }
        } else if key == gdk::Key::Down || (ctrl && key == gdk::Key::n) {
            self.select(cur + cols);
        } else if key == gdk::Key::Up || (ctrl && key == gdk::Key::p) {
            self.select(if cur >= cols { cur - cols } else { cur });
        } else if key == gdk::Key::Tab || (query_empty && key == gdk::Key::Right) {
            self.select(cur + 1);
        } else if key == gdk::Key::ISO_Left_Tab || (query_empty && key == gdk::Key::Left) {
            self.select(cur.saturating_sub(1));
        } else {
            // Everything else goes to the search box.
            return glib::Propagation::Proceed;
        }
        glib::Propagation::Stop
    }

    fn launch_selected(&self) {
        let idx = self.visible.borrow().get(self.selected.get()).copied();
        if let Some(idx) = idx {
            self.launch(idx);
        }
    }

    fn launch_favorite(&self, slot: usize) {
        let idx = self
            .favorites
            .borrow()
            .get(slot)
            .and_then(|id| self.by_id.get(id))
            .copied();
        if let Some(idx) = idx {
            self.launch(idx);
        }
    }

    fn launch(&self, idx: usize) {
        let app = &self.apps[idx];
        match apps::launch(app, &self.cfg.terminal) {
            Ok(()) => self.app.quit(),
            Err(e) => self.flash(&format!("Couldn't launch {}: {e}", app.name)),
        }
    }

    fn toggle_fav(self: &Rc<Self>, idx: usize) {
        let id = self.apps[idx].id.clone();
        let full = {
            let favs = self.favorites.borrow();
            !favs.contains(&id) && favs.len() >= self.cfg.columns as usize
        };
        if full {
            self.flash("Favorites are full — unpin one first (select it, then Ctrl+D)");
            return;
        }
        {
            let mut favs = self.favorites.borrow_mut();
            match favs.iter().position(|f| *f == id) {
                Some(p) => {
                    favs.remove(p);
                }
                None => favs.push(id),
            }
            config::save_favorites(&favs);
        }
        // Rebuild after this click handler returns, since it lives in a widget we're about to drop.
        let this = self.clone();
        glib::idle_add_local_once(move || this.rebuild_favs());
    }

    /// Show a message in the footer for a few seconds.
    fn flash(&self, msg: &str) {
        self.hint.set_text(msg);
        self.hint.add_css_class("error");
        let hint = self.hint.clone();
        glib::timeout_add_seconds_local_once(3, move || {
            hint.set_text(HINT);
            hint.remove_css_class("error");
        });
    }
}

// ---- free helper widgets ------------------------------------------------------

fn tile_content(app: &App) -> gtk::Box {
    let icon = match &app.icon {
        Some(i) => gtk::Image::from_gicon(i),
        None => gtk::Image::from_icon_name("application-x-executable"),
    };
    icon.set_pixel_size(44);
    icon.add_css_class("app-icon");

    let label = gtk::Label::new(Some(&app.name));
    label.add_css_class("app-name");
    label.set_ellipsize(pango::EllipsizeMode::End);
    label.set_max_width_chars(13);

    let b = gtk::Box::new(gtk::Orientation::Vertical, 8);
    b.set_halign(gtk::Align::Center);
    b.append(&icon);
    b.append(&label);
    b
}

fn section_title(text: &str) -> gtk::Label {
    let l = gtk::Label::new(Some(text));
    l.add_css_class("section-title");
    l.set_xalign(0.0);
    l.set_hexpand(true);
    l
}

/// Left click → `left`, right click → `right`.
fn attach_clicks<W: IsA<gtk::Widget>>(w: &W, left: impl Fn() + 'static, right: impl Fn() + 'static) {
    let g = gtk::GestureClick::new();
    g.set_button(0);
    g.connect_released(move |g, _, _, _| match g.current_button() {
        1 => left(),
        3 => right(),
        _ => {}
    });
    w.add_controller(g);
}

fn build_clock(cfg: &Config) -> gtk::Box {
    let time = gtk::Label::new(None);
    time.add_css_class("clock-time");
    time.set_xalign(1.0);
    let date = gtk::Label::new(None);
    date.add_css_class("clock-date");
    date.set_xalign(1.0);

    let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
    b.set_valign(gtk::Align::Center);
    b.append(&time);
    b.append(&date);

    let (tf, df) = (cfg.time_format.clone(), cfg.date_format.clone());
    let update = move || {
        if let Ok(now) = glib::DateTime::now_local() {
            if let Ok(t) = now.format(&tf) {
                time.set_text(t.trim());
            }
            if let Ok(d) = now.format(&df) {
                date.set_text(d.trim());
            }
        }
    };
    update();
    glib::timeout_add_seconds_local(1, move || {
        update();
        glib::ControlFlow::Continue
    });
    b
}

fn metric_header(key: &str, value: Option<&gtk::Label>) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    let k = gtk::Label::new(Some(key));
    k.add_css_class("metric-key");
    k.set_xalign(0.0);
    k.set_hexpand(true);
    row.append(&k);
    if let Some(v) = value {
        v.add_css_class("metric-value");
        row.append(v);
    }
    row
}

fn detail_label(text: &str) -> gtk::Label {
    let l = gtk::Label::new(Some(text));
    l.add_css_class("metric-detail");
    l.set_xalign(0.0);
    l.set_ellipsize(pango::EllipsizeMode::End);
    l.set_max_width_chars(24);
    l.set_tooltip_text(Some(text));
    l
}

fn meter() -> gtk::ProgressBar {
    let p = gtk::ProgressBar::new();
    p.add_css_class("meter");
    p
}

fn build_sidebar(cfg: &Config, app: &gtk::Application) -> gtk::Box {
    let side = gtk::Box::new(gtk::Orientation::Vertical, 0);
    side.add_css_class("sidebar");
    side.set_size_request(236, -1);

    // Avatar: ~/.face if present, otherwise the user's initial.
    let avatar = gtk::Box::new(gtk::Orientation::Vertical, 0);
    avatar.add_css_class("avatar");
    avatar.set_size_request(84, 84);
    avatar.set_halign(gtk::Align::Center);
    avatar.set_valign(gtk::Align::Start);
    avatar.set_vexpand(false); // children below expand; don't let that stretch the circle
    avatar.set_overflow(gtk::Overflow::Hidden);
    let user = glib::user_name().to_string_lossy().to_string();
    let face = glib::home_dir().join(".face");
    if face.exists() {
        let pic = gtk::Picture::for_filename(&face);
        pic.set_content_fit(gtk::ContentFit::Cover);
        pic.set_can_shrink(true);
        pic.set_hexpand(true);
        pic.set_vexpand(true);
        avatar.append(&pic);
    } else {
        let initial = user
            .chars()
            .next()
            .map(|c| c.to_uppercase().to_string())
            .unwrap_or_else(|| "?".into());
        let l = gtk::Label::new(Some(&initial));
        l.add_css_class("avatar-initial");
        l.set_hexpand(true);
        l.set_vexpand(true);
        avatar.append(&l);
    }
    side.append(&avatar);

    let name = gtk::Label::new(Some(&user));
    name.add_css_class("user-name");
    let host = gtk::Label::new(Some(&glib::host_name()));
    host.add_css_class("host-name");
    side.append(&name);
    side.append(&host);

    let sep = gtk::Separator::new(gtk::Orientation::Horizontal);
    sep.add_css_class("side-sep");
    side.append(&sep);

    let title = section_title("System Info");
    title.add_css_class("side-title");
    side.append(&title);

    // CPU
    let cpu_val = gtk::Label::new(Some("…"));
    let cpu_bar = meter();
    side.append(&metric_header("CPU", Some(&cpu_val)));
    side.append(&detail_label(&sysinfo::cpu_model()));
    side.append(&cpu_bar);

    // RAM
    let ram_val = gtk::Label::new(Some("…"));
    let ram_bar = meter();
    let ram_header = metric_header("RAM", Some(&ram_val));
    ram_header.add_css_class("metric-gap");
    side.append(&ram_header);
    side.append(&ram_bar);

    // GPU (lspci can be slow, so it's looked up off the main thread)
    let gpu = detail_label("…");
    let gpu_header = metric_header("GPU", None);
    gpu_header.add_css_class("metric-gap");
    side.append(&gpu_header);
    side.append(&gpu);
    {
        let gpu = gpu.clone();
        glib::spawn_future_local(async move {
            let name = gio::spawn_blocking(sysinfo::gpu_name)
                .await
                .unwrap_or_else(|_| "Unknown".into());
            gpu.set_text(&name);
            gpu.set_tooltip_text(Some(&name));
        });
    }

    // OS
    let os_header = metric_header("OS", None);
    os_header.add_css_class("metric-gap");
    side.append(&os_header);
    side.append(&detail_label(&sysinfo::os_name()));
    side.append(&detail_label(&format!("Linux {}", sysinfo::kernel())));

    // Live updates
    let mut cpu = sysinfo::CpuMeter::new();
    let refresh = move || {
        let usage = cpu.usage();
        cpu_val.set_text(&format!("{:.0}%", usage * 100.0));
        cpu_bar.set_fraction(usage);
        let (used, total) = sysinfo::memory();
        ram_val.set_text(&format!("{used:.1} / {total:.1} GiB"));
        ram_bar.set_fraction(if total > 0.0 { used / total } else { 0.0 });
        glib::ControlFlow::Continue
    };
    glib::timeout_add_local(Duration::from_millis(1500), refresh);

    let spacer = gtk::Box::new(gtk::Orientation::Vertical, 0);
    spacer.set_vexpand(true);
    side.append(&spacer);

    // Power buttons (logout / reboot / shutdown need a second click to confirm).
    let power = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    power.set_halign(gtk::Align::Center);
    for (icon, tip, cmd, confirm) in [
        ("system-lock-screen-symbolic", "Lock", &cfg.lock_cmd, false),
        ("system-log-out-symbolic", "Log out", &cfg.logout_cmd, true),
        ("system-reboot-symbolic", "Reboot", &cfg.reboot_cmd, true),
        ("system-shutdown-symbolic", "Shut down", &cfg.shutdown_cmd, true),
    ] {
        if !cmd.is_empty() {
            power.append(&power_button(icon, tip, cmd.clone(), confirm, app));
        }
    }
    side.append(&power);
    side
}

fn power_button(icon: &str, tip: &str, cmd: String, confirm: bool, app: &gtk::Application) -> gtk::Button {
    let btn = gtk::Button::from_icon_name(icon);
    btn.add_css_class("power");
    btn.set_focusable(false);
    btn.set_tooltip_text(Some(tip));

    let armed = Rc::new(Cell::new(false));
    let tip = tip.to_string();
    let app = app.clone();
    btn.connect_clicked(move |b| {
        if confirm && !armed.get() {
            armed.set(true);
            b.add_css_class("armed");
            b.set_tooltip_text(Some(&format!("Click again to confirm: {tip}")));
            let (armed, b, tip) = (armed.clone(), b.clone(), tip.clone());
            glib::timeout_add_seconds_local_once(3, move || {
                armed.set(false);
                b.remove_css_class("armed");
                b.set_tooltip_text(Some(&tip));
            });
            return;
        }
        match apps::run_shell(&cmd) {
            Ok(()) => app.quit(),
            Err(e) => eprintln!("nuglauncher: `{cmd}` failed: {e}"),
        }
    });
    btn
}
