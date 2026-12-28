//! Draws the program's windows with made-up data into .png files, without a display: `cargo run --example shots -- <folder> [scale]`.

slint::include_modules!();
#[path = "../src/pictures.rs"]
mod pictures;

use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Platform, PointerEventButton, WindowAdapter, WindowEvent};
use slint::{Color, ComponentHandle, LogicalPosition, ModelRc, PhysicalSize, Rgb8Pixel, SharedPixelBuffer, VecModel};
use std::{cell::RefCell, rc::Rc};

thread_local!(static LAST: RefCell<Option<Rc<MinimalSoftwareWindow>>> = const { RefCell::new(None) });

struct Offscreen;
impl Platform for Offscreen {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
        LAST.with(|l| *l.borrow_mut() = Some(window.clone()));
        Ok(window)
    }
}

struct Shot {
    window: Rc<MinimalSoftwareWindow>,
    folder: String,
    size: (u32, u32),
    scale: f32,
}

impl Shot {
    fn new(folder: &str, size: (u32, u32), scale: f32) -> Self {
        let window = LAST.with(|l| l.borrow().clone().unwrap());
        window.dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: scale });
        window.set_size(PhysicalSize::new((size.0 as f32 * scale) as u32, (size.1 as f32 * scale) as u32));
        window.dispatch_event(WindowEvent::WindowActiveChanged(true));
        Self { window, folder: folder.into(), size, scale }
    }
    fn save(&self, name: &str) {
        let (w, h) = ((self.size.0 as f32 * self.scale) as u32, (self.size.1 as f32 * self.scale) as u32);
        let mut buffer = SharedPixelBuffer::<Rgb8Pixel>::new(w, h);
        slint::platform::update_timers_and_animations();
        self.window.request_redraw();
        self.window.draw_if_needed(|r| {
            r.render(buffer.make_mut_slice(), w as usize);
        });
        let file = std::fs::File::create(format!("{}/{name}.png", self.folder)).unwrap();
        let mut png = png::Encoder::new(file, w, h);
        png.set_color(png::ColorType::Rgb);
        png.write_header().unwrap().write_image_data(buffer.as_bytes()).unwrap();
    }
    fn click(&self, x: f32, y: f32) {
        let position = LogicalPosition::new(x, y);
        self.window.dispatch_event(WindowEvent::PointerMoved { position });
        self.window.dispatch_event(WindowEvent::PointerPressed { position, button: PointerEventButton::Left });
        self.window.dispatch_event(WindowEvent::PointerReleased { position, button: PointerEventButton::Left });
    }
}

fn strip(c: [u32; 7]) -> Strip {
    let c = c.map(|v| Color::from_argb_encoded(0xff000000 | v));
    Strip { cockpit: c[0], text: c[1], panel: c[2], info: c[3], shield: c[4], analysis: c[5], hostile: c[6] }
}

fn model<T: Clone + 'static>(items: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(items))
}

fn main() {
    let folder = std::env::args().nth(1).expect("a folder");
    let scale: f32 = std::env::args().nth(2).and_then(|s| s.parse().ok()).unwrap_or(1.0);
    slint::platform::set_platform(Box::new(Offscreen)).unwrap();
    let mut pictures = pictures::Pictures::new(scale);

    let themes = [
        ("Stock Orange", strip([0xff7100, 0xff8c1e, 0xb35000, 0x4fb8e8, 0x3aa0ff, 0x27d3d3, 0xe02a1a])),
        ("Night Harbour", strip([0x2f86c8, 0x9fd6ff, 0x1c4d7a, 0x5fe0c0, 0x4aa8ff, 0x38d0b0, 0xe0402a])),
        ("Verdant", strip([0x5fb04a, 0xc8f0a0, 0x2f6a34, 0x7fd6e0, 0x58c8ff, 0x8fe060, 0xe8502a])),
        ("Violet Hour", strip([0x9a5fe0, 0xe0c8ff, 0x553088, 0x6fc8f0, 0x7a90ff, 0xc070f0, 0xf04848])),
        ("Glacier", strip([0x8fd8ea, 0xe8fbff, 0x3f8296, 0x9fe8c0, 0x60c0ff, 0x70e8e0, 0xe85038])),
    ];
    let pick = |i: usize, changed: bool| Choice { label: themes[i].0.into(), strip: themes[i].1.clone(), changed, ..Default::default() };
    let same = |i: usize| Choice { label: "Same".into(), strip: themes[i].1.clone(), follows: true, ..Default::default() };
    let ships = [
        ("krait_light", "Krait Phantom", "Long Way Home  LW-07", 1, 1, 1),
        ("python_nx", "Python Mk II", "Second Opinion  SO-22", 1, 0, 1),
        ("mediumsmuggler01", "Copperhead", "Nothing to Declare", 3, 3, 3),
        ("anacondamkii", "Anaconda Mk II", "", 0, 0, 0),
        ("cutter", "Imperial Cutter", "Marble Hall  MH-01", 4, 4, 2),
        ("explorer_nx", "Caspian Explorer", "Quiet Orbit", 1, 1, 1),
        ("mandalay", "Mandalay", "", 2, 2, 2),
        ("lakonminer", "Type-11 Prospector", "The Unreasonably Long Name of a Ship  LONG-1", 0, 0, 0),
        ("on-foot", "On foot", "", 2, 2, 2),
        ("lander01", "Nomad", "", 1, 1, 1),
        ("mev_rhino", "SRV Rhino", "", 1, 1, 1),
    ];
    let vehicles: Vec<Vehicle> = ships
        .iter()
        .enumerate()
        .map(|(i, &(m, name, own, p, c, a))| Vehicle {
            key: m.into(),
            picture: pictures.get(m),
            model: name.into(),
            name: own.split("  ").next().unwrap_or_default().into(),
            ident: own.split("  ").nth(1).unwrap_or_default().into(),
            aboard: i == 0,
            primary: pick(p, i == 4),
            combat: if c == p { same(p) } else { pick(c, i == 1) },
            analysis: if a == p { same(p) } else { pick(a, false) },
        })
        .collect();

    let main = MainWindow::new().unwrap();
    let shot = Shot::new(&folder, (1040, 720), scale);
    let accent = Color::from_rgb_u8(0x2f, 0x86, 0xc8);
    let ink = [0xff, 0xff, 0xff];
    main.global::<Look>().set_accent(accent);
    main.global::<Look>().set_on_accent(Color::from_rgb_u8(ink[0], ink[1], ink[2]));
    main.set_mark(pictures::mark([0x2f, 0x86, 0xc8], [0x14, 0x19, 0x1b], (30.0 * scale) as usize, false));
    main.set_status("Night Harbour is loaded for Long Way Home.".into());
    main.set_unsaved(2);
    let yard = main.global::<Yard>();
    yard.set_vehicles(model(vehicles));
    yard.set_items(model(
        std::iter::once(PickItem { label: "Same as primary".into(), plain: true, current: true, ..Default::default() })
            .chain(themes.iter().enumerate().map(|(i, t)| PickItem {
                label: t.0.into(),
                note: if i == 0 { "built in".into() } else { "".into() },
                strip: t.1.clone(),
                ..Default::default()
            }))
            .collect(),
    ));
    main.show().unwrap();
    shot.save("shipyard");
    shot.click(600.0, 200.0);
    shot.save("picker");
    shot.click(300.0, 690.0);
    main.set_own_version("1.0".into());
    main.set_update("1.1".into());
    main.set_news(true);
    shot.save("news");
    main.set_news(false);
    main.set_tab(1);
    let t = main.global::<Themes>();
    let head = |name: &str, note: &str, group, open| ThemeRow { head: true, open, group, name: name.into(), note: note.into(), ..Default::default() };
    let leaf = |i: usize, note: &str| ThemeRow { name: themes[i].0.into(), note: note.into(), strip: themes[i].1.clone(), ..Default::default() };
    t.set_groups(2);
    t.set_sync_note("Every install gets every theme, each in its newest version.".into());
    t.set_rows(model(vec![
        head("Steam", "4 themes", 0, true),
        leaf(1, "changed today at 14:02"),
        leaf(2, "changed 12 December"),
        leaf(3, "by CMDR Example, changed 3 November"),
        ThemeRow { name: "Half a file".into(), note: "This file is not a theme: it ends in the middle.".into(), broken: true, ..Default::default() },
        head("Epic", "2 themes", 1, true),
        leaf(1, "older than in Steam"),
        leaf(4, "changed 1 October"),
        head("Frontier", "none yet", 2, false),
    ]));
    main.set_status("Deleted Glacier from Steam.".into());
    main.set_status_action("Undo".into());
    shot.save("themes");
    t.set_naming(2);
    shot.save("rename");
    main.set_tab(2);
    main.set_status("".into());
    main.set_status_action("".into());
    shot.save("convert-empty");
    let c = main.global::<Convert>();
    c.set_found(model(vec![FoundTheme {
        name: "Night Harbour".into(),
        note: "By CMDR Example. ThemeSettings.json and XML colours were found.".into(),
        chosen: true,
    }]));
    c.set_source("Night Harbour.zip".into());
    c.set_name("Night Harbour".into());
    c.set_targets(model(vec!["All installs".into(), "Steam".into(), "Epic".into()]));
    c.set_done(true);
    c.set_strip(themes[1].1.clone());
    c.set_result("Converted Night Harbour and saved it to all installs.".into());
    let line = |kind, what: &str, note: &str| ReportLine { kind, what: what.into(), note: note.into() };
    c.set_report(model(vec![
        line(0, "212 colours and settings carried over", ""),
        line(1, "Shield rings", "their colour and brightness"),
        line(1, "Power distributor", "bars, pips and gradient"),
        line(0, "2 adjusted", ""),
        line(2, "Hostile targets", "were green; made red, as green means friendly here"),
        line(0, "9 left out", ""),
        line(3, "Cockpit lighting", "edup-next has no setting for it"),
    ]));
    shot.save("convert-done");
    shot.click(200.0, 166.0);
    shot.save("convert-targets");

    let settings = SettingsWindow::new().unwrap();
    let shot = Shot::new(&folder, (780, 506), scale);
    settings.global::<Look>().set_accent(accent);
    settings.set_start_with_computer(true);
    settings.set_minimise_to_tray(true);
    settings.set_updates(true);
    let place = |store: &str, path: &str, note: &str, bad| Folder { store: store.into(), path: path.into(), note: note.into(), bad, manual: false };
    settings.set_folders(model(vec![
        place("Frontier", "", "Not found on this computer.", false),
        place("Steam", "/home/player/.local/share/Steam/steamapps/common/Elite Dangerous", "Found automatically, with edup-next.", false),
        place("Epic", "/home/player/Games/Heroic/EliteDangerous", "edup-next is not in this folder, so themes cannot change here.", true),
    ]));
    settings.show().unwrap();
    shot.save("settings");

    let frontier = FrontierWindow::new().unwrap();
    let shot = Shot::new(&folder, (480, 300), scale);
    frontier.global::<Look>().set_accent(accent);
    frontier.set_detail("Log in to your Frontier account in the browser, and every ship you own is added to the list. Without it, ships are added as you fly them.\n\nThe login is kept in your system's password store. Your fleet is only read again when you press Refresh.".into());
    frontier.show().unwrap();
    shot.save("frontier");
    frontier.set_state(2);
    frontier.set_commander("Example".into());
    frontier.set_detail("38 ships loaded. Last refreshed today at 14:20.".into());
    shot.save("frontier-linked");
}
