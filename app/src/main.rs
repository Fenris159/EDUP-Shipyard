//! EDUP-Shipyard: gives Elite Dangerous the HUD theme of the ship the player is in.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod config;
mod engine;
mod pictures;
mod system;
mod ui;

use system::Message;

fn main() {
    let mut tray = false;
    let mut message = Message::Show;
    for argument in std::env::args().skip(1) {
        match argument.as_str() {
            "--autostart" => tray = true,
            "--version" => return println!("EDUP-Shipyard {}", env!("CARGO_PKG_VERSION")),
            link if system::is_link(link) => message = Message::Link(link.into()),
            other => {
                eprintln!("EDUP-Shipyard does not know {other:?}. It takes --autostart and --version.");
                std::process::exit(2);
            }
        }
    }
    match system::first(&message, ui::heard) {
        Ok(false) => return,
        Ok(true) => {}
        Err(error) => eprintln!("EDUP-Shipyard cannot tell whether it runs already: {error}"),
    }
    if let Err(error) = ui::run(tray && config::Config::open(&config::folder()).start_in_tray) {
        eprintln!("EDUP-Shipyard cannot show its window: {error}");
        std::process::exit(1);
    }
}
