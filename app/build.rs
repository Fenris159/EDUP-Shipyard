use std::{env, fs, path::Path};

fn main() {
    let config = slint_build::CompilerConfiguration::new().with_style("fluent-dark".into());
    slint_build::compile_with_config("ui/main.slint", config).unwrap();

    if env::var("CARGO_CFG_TARGET_OS").unwrap() == "windows" {
        println!("cargo:rerun-if-changed=assets/icon/shipyard.ico");
        winresource::WindowsResource::new()
            .set_icon("assets/icon/shipyard.ico")
            // What the task manager and the list of startup apps show.
            .set("ProductName", "EDUP-Shipyard")
            .set("FileDescription", "EDUP-Shipyard")
            .compile()
            .unwrap();
    }

    // The table of ship pictures: every file of the folder, by the name the journal has for the ship.
    println!("cargo:rerun-if-changed=assets/ships");
    let folder = Path::new(&env::var("CARGO_MANIFEST_DIR").unwrap()).join("assets/ships");
    let mut names: Vec<String> =
        fs::read_dir(&folder).unwrap().filter_map(|e| e.unwrap().file_name().to_str()?.strip_suffix(".png").map(str::to_owned)).collect();
    names.sort();
    let mut table = String::from("static PICTURES: &[(&str, &[u8])] = &[\n");
    for name in names {
        table += &format!("    ({name:?}, include_bytes!({:?})),\n", folder.join(format!("{name}.png")));
    }
    table += "];\n";
    fs::write(Path::new(&env::var("OUT_DIR").unwrap()).join("pictures.rs"), table).unwrap();
}
