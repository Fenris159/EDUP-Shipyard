use super::*;
use std::collections::BTreeSet;

fn expand(home: &Path, value: &str) -> PathBuf {
    let value = value.trim().trim_matches(['"', '\'']);
    if let Some(rel) = value.strip_prefix("~/") {
        return home.join(rel);
    }
    PathBuf::from(
        value
            .replace("${HOME}", &home.to_string_lossy())
            .replace("$HOME", &home.to_string_lossy()),
    )
}

fn prefix(p: &Path) -> PathBuf {
    let p = if p.join("pfx/drive_c").is_dir() {
        p.join("pfx")
    } else {
        p.to_owned()
    };
    p.canonicalize().unwrap_or(p)
}

fn user(p: &Path) -> PathBuf {
    let users = p.join("drive_c/users");
    children(&users)
        .filter(|d| d.is_dir() && !d.ends_with("Public") && !d.ends_with("Default"))
        .min_by_key(|d| (!d.join(JOURNAL).is_dir(), !d.ends_with("steamuser")))
        .unwrap_or_else(|| users.join("steamuser"))
}

fn add_game(out: &mut Vec<Install>, store: Store, root: &Path, p: &Path) {
    if let Ok(folder) = check_game_folder(root) {
        let u = user(&prefix(p));
        add(
            out,
            store,
            Some(folder.canonicalize().unwrap_or(folder)),
            u.join("AppData/Local/edup-next"),
            u.join(JOURNAL),
        );
    }
}

fn windows_path(p: &Path, location: &str) -> PathBuf {
    let location = location.replace('\\', "/");
    if location.as_bytes().get(1..3) != Some(b":/") {
        return location.into();
    }
    let letter = location[..1].to_ascii_lowercase();
    let mut path = p.join(format!("dosdevices/{letter}:"));
    if letter == "c" && !path.exists() {
        path = p.join("drive_c");
    }
    for part in location[3..].split('/') {
        let next = path.join(part);
        path = if next.exists() {
            next
        } else {
            children(&path)
                .find(|d| d.file_name().is_some_and(|s| s.eq_ignore_ascii_case(part)))
                .unwrap_or(next)
        };
    }
    path
}

fn wine(out: &mut Vec<Install>, p: &Path) {
    let c = p.join("drive_c");
    if !c.is_dir() {
        return;
    }
    let local = user(p).join("AppData/Local");
    for path in manifests(&c.join("ProgramData")) {
        add_game(out, Store::Epic, &windows_path(p, &path), p);
    }
    for path in [
        "Program Files/Frontier",
        "Program Files (x86)/Frontier",
        "Frontier",
        "Games/Frontier",
    ] {
        add_game(out, Store::Frontier, &c.join(path), p);
    }
    add_game(
        out,
        Store::Frontier,
        &local.join("Frontier_Developments"),
        p,
    );
    for path in [
        "Program Files/Epic Games/EliteDangerous",
        "Program Files/Epic Games/Elite Dangerous",
    ] {
        add_game(out, Store::Epic, &c.join(path), p);
    }
    for path in ["Program Files (x86)/Steam", "Steam"] {
        add_game(out, Store::Steam, &steam_game(&c.join(path)), p);
    }
}

fn legendary_prefix(text: &str, app: &str) -> Option<String> {
    let mut section = "";
    let mut options = BTreeMap::new();
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') && line.ends_with(']') {
            section = &line[1..line.len() - 1];
        } else if let Some((key, value)) = line.split_once('=') {
            options.insert((section, key.trim()), value.trim());
        }
    }
    [
        (app, "wine_prefix"),
        (&format!("{app}.env"), "WINEPREFIX"),
        ("default.env", "WINEPREFIX"),
        ("default", "wine_prefix"),
    ]
    .iter()
    .find_map(|key| options.get(key).map(|s| s.to_string()))
}

fn valid_app(app: &str) -> bool {
    !matches!(app, "" | "." | "..") && !app.contains(['/', '\\', ':', '\0'])
}

pub(super) fn find(
    home: &Path,
    manual: &BTreeMap<Store, PathBuf>,
    env: impl Fn(&str) -> Option<PathBuf>,
) -> Vec<Install> {
    let mut out = Vec::new();
    let data = env("XDG_DATA_HOME").unwrap_or_else(|| home.join(".local/share"));
    let config = env("XDG_CONFIG_HOME").unwrap_or_else(|| home.join(".config"));
    let plain = env("WINEPREFIX").unwrap_or_else(|| home.join(".wine"));
    let mut prefixes = BTreeSet::from([prefix(&plain), prefix(&home.join(".wine"))]);
    let roots = [
        ".local/share/Steam",
        ".steam/steam",
        ".steam/root",
        ".var/app/com.valvesoftware.Steam/.local/share/Steam",
        ".var/app/com.valvesoftware.Steam/data/Steam",
        "snap/steam/common/.local/share/Steam",
        "snap/steam/common/.steam/steam",
    ];
    let mut steam = Vec::new();
    for lib in steam_libraries(roots.map(|s| home.join(s)).into()) {
        let p = lib.join("steamapps/compatdata/359320/pfx");
        if p.join("drive_c").is_dir() {
            steam.push(prefix(&p));
        }
        let root = steam_game(&lib);
        if check_game_folder(&root).is_ok() {
            let custom = ["SteamAppId", "SteamGameId", "STEAM_COMPAT_APP_ID"]
                .iter()
                .filter_map(|k| env(k))
                .collect::<Vec<_>>();
            let compat = (!custom.is_empty() && custom.iter().all(|s| s == Path::new("359320")))
                .then(|| env("STEAM_COMPAT_DATA_PATH"))
                .flatten();
            add_game(
                &mut out,
                Store::Steam,
                &root,
                compat.as_deref().unwrap_or(&p),
            );
        }
    }
    let heroic = [
        config.join("heroic"),
        home.join(".var/app/com.heroicgameslauncher.hgl/config/heroic"),
    ];
    for root in &heroic {
        for entry in children(&root.join("GamesConfig"))
            .filter(|p| p.extension().is_some_and(|e| e == "json"))
        {
            let obj = json(&entry);
            for v in obj
                .as_object()
                .into_iter()
                .flat_map(|m| m.values())
                .chain([&obj])
            {
                if let Some(s) = v["winePrefix"].as_str() {
                    prefixes.insert(prefix(&expand(home, s)));
                }
            }
        }
    }
    let legendary = env("LEGENDARY_CONFIG_PATH").unwrap_or_else(|| config.join("legendary"));
    for folder in heroic
        .iter()
        .map(|d| d.join("legendaryConfig/legendary"))
        .chain([legendary.clone()])
    {
        let ini = file(&folder.join("config.ini"));
        for (app, row) in json(&folder.join("installed.json"))
            .as_object()
            .into_iter()
            .flatten()
        {
            if !valid_app(app)
                || row["is_dlc"] == true
                || row["platform"].as_str().is_some_and(|s| s != "Windows")
            {
                continue;
            }
            let Some(path) = row["install_path"].as_str() else {
                continue;
            };
            let p = if folder == legendary {
                env("WINEPREFIX")
                    .or_else(|| legendary_prefix(&ini, app).map(|v| expand(home, &v)))
                    .unwrap_or_else(|| plain.clone())
            } else {
                let cfg = json(&folder.join(format!("../../GamesConfig/{app}.json")));
                let Some(s) = cfg[app]["winePrefix"].as_str() else {
                    continue;
                };
                expand(home, s)
            };
            add_game(&mut out, Store::Epic, &expand(home, path), &p);
        }
    }
    for d in ["Elite Dangerous", "EliteDangerous"] {
        let p = home.join("Games/Heroic/Prefixes/default").join(d);
        if p.is_dir() {
            for game in ["Elite Dangerous", "EliteDangerous"] {
                add_game(
                    &mut out,
                    Store::Epic,
                    &home.join("Games/Heroic").join(game),
                    &p,
                );
            }
        }
    }
    let preview = data.join("com.epicgames.eglv2");
    for row in epic_log(&preview).into_iter().flatten() {
        if let Some(id) = row["artifactId"].as_str().filter(|s| valid_app(s)) {
            add_game(
                &mut out,
                Store::Epic,
                &expand(home, row["dir"].as_str().unwrap()),
                &preview.join("compat/compatdata").join(id),
            );
        }
    }
    for root in [
        config.join("lutris"),
        data.join("lutris"),
        home.join(".var/app/net.lutris.Lutris/config/lutris"),
        home.join(".var/app/net.lutris.Lutris/data/lutris"),
    ] {
        for path in children(&root.join("games"))
            .filter(|p| matches!(p.extension().and_then(|e| e.to_str()), Some("yaml" | "yml")))
        {
            let text = file(&path);
            let field = |key: &str| {
                text.lines()
                    .find_map(|s| s.trim().strip_prefix(key))
                    .map(|s| expand(home, s))
            };
            if let Some(p) = field("prefix:") {
                let p = prefix(&p);
                if let Some(exe) = field("exe:")
                    && let Some(root) = windows_path(&p, &exe.to_string_lossy()).parent()
                {
                    let store = if root.to_string_lossy().to_ascii_lowercase().contains("epic") {
                        Store::Epic
                    } else {
                        Store::Frontier
                    };
                    add_game(&mut out, store, root, &p);
                }
                prefixes.insert(p);
            }
        }
    }
    for dir in [
        data.join("bottles/bottles"),
        home.join(".var/app/com.usebottles.bottles/data/bottles/bottles"),
    ] {
        prefixes.extend(children(&dir).map(|p| prefix(&p)));
    }
    for dir in children(&home.join("Games")).take(128) {
        prefixes.insert(prefix(&dir));
        prefixes.extend(children(&dir).take(128).map(|p| prefix(&p)));
    }
    for p in &prefixes {
        wine(&mut out, p);
    }
    for (store, p) in prefixes
        .iter()
        .map(|p| (Store::Frontier, p))
        .chain(steam.iter().map(|p| (Store::Steam, p)))
    {
        let u = user(p);
        let journal = u.join(JOURNAL);
        if journal.is_dir() && !out.iter().any(|i| i.journal_folder == journal) {
            add(
                &mut out,
                store,
                None,
                u.join("AppData/Local/edup-next"),
                journal,
            );
        }
    }
    overrides(&mut out, manual, |store, folder| {
        let p = folder.ancestors().find_map(|d| {
            if d.ends_with("drive_c") {
                d.parent().map(Path::to_owned)
            } else if store == Store::Steam && d.ends_with("steamapps") {
                Some(d.join("compatdata/359320/pfx"))
            } else {
                None
            }
        });
        let u = user(&prefix(p.as_deref().unwrap_or(&plain)));
        (u.join("AppData/Local/edup-next"), u.join(JOURNAL))
    });
    out
}
