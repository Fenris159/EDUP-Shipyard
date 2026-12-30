use shipyard_game::{Fleet, KINDS, Ship, Source, Vehicle, model_name};

fn ship(id: u64, model: &str, name: &str) -> Ship {
    Ship {
        fid: "pilot".into(),
        id,
        model: model.into(),
        name: name.into(),
        ident: "tag".into(),
        source: Source::Journal,
    }
}

#[test]
fn rename_reuse_same_model_and_commander_isolation() {
    let tmp = tempfile::tempdir().unwrap();
    let mut fleet = Fleet::<u32>::open(tmp.path()).unwrap();
    let a = ship(1, "krait_light", "Amber");
    let b = ship(2, "krait_light", "Amber");
    fleet.see(a.clone(), &1);
    fleet.see(b.clone(), &2);
    fleet.set_slots("pilot", &a.vehicle(), 4);
    fleet.set_slots("other", &a.vehicle(), 9);
    fleet.see(ship(1, "krait_light", "Green"), &3);
    assert_eq!(fleet.slots("pilot", &a.vehicle()), Some(&4));
    assert_eq!(fleet.slots("pilot", &b.vehicle()), Some(&2));
    assert_eq!(fleet.list("pilot")[0].ship.as_ref().unwrap().id, 2);
    let replacement = ship(1, "viper", "Green");
    fleet.see(replacement.clone(), &8);
    assert_eq!(fleet.slots("pilot", &replacement.vehicle()), Some(&8));
    assert_eq!(fleet.slots("pilot", &a.vehicle()), None);
    assert_eq!(fleet.slots("other", &a.vehicle()), Some(&9));
    assert!(fleet.gone("pilot", 1));
    assert_eq!(fleet.list("pilot").len(), 1);
}

#[test]
fn merged_sales_removals_and_kinds_survive_reopen() {
    let tmp = tempfile::tempdir().unwrap();
    let mut fleet = Fleet::<String>::open(tmp.path()).unwrap();
    let local = ship(1, "adder", "Z");
    let shared = ship(2, "krait_light", "A");
    let sold = ship(3, "viper", "X");
    fleet.see(local.clone(), &"local".into());
    fleet.see(shared.clone(), &"original".into());
    fleet.merge_frontier("pilot", &[shared.clone(), sold.clone()], &"online".into());
    fleet.see(sold.clone(), &"journal".into());
    fleet.merge_frontier(
        "pilot",
        &[ship(2, "Krait Phantom", "new")],
        &"refresh".into(),
    );
    assert_eq!(fleet.slots("pilot", &sold.vehicle()), None);
    assert_eq!(fleet.slots("pilot", &shared.vehicle()).unwrap(), "original");
    assert!(fleet.remove("pilot", &shared.vehicle()));
    for kind in KINDS.iter().rev() {
        fleet.ensure("pilot", &Vehicle::Kind(kind.to_string()), &"loaded".into());
    }
    fleet.save().unwrap();
    let mut fleet = Fleet::<String>::open(tmp.path()).unwrap();
    fleet.see(shared.clone(), &"again".into());
    assert_eq!(fleet.removed("pilot").count(), 1);
    let entries = fleet.list("pilot");
    assert_eq!(entries.len(), 7);
    assert_eq!(entries[0].vehicle, local.vehicle());
    for (entry, kind) in entries[1..].iter().zip(KINDS) {
        assert_eq!(entry.vehicle, Vehicle::Kind(kind.into()));
        assert_eq!(entry.slots, "loaded");
    }
    assert!(fleet.ensure("pilot", &shared.vehicle(), &"aboard".into()));
    assert_eq!(fleet.slots("pilot", &shared.vehicle()).unwrap(), "original");
    fleet.set_slots("pilot", &shared.vehicle(), "restored".into());
    assert_eq!(fleet.list("pilot").len(), 8);
    assert_eq!(model_name("KRAIT_LIGHT"), "Krait Phantom");
    assert_eq!(model_name("AnacondaMkII"), "Anaconda Mk II");
    assert_eq!(model_name("mediumsmuggler01"), "Copperhead");
    assert_eq!(model_name("future_ship"), "Future Ship");
    fleet.save().unwrap();
    std::fs::write(tmp.path().join("fleet.json"), "{").unwrap();
    assert!(Fleet::<String>::open(tmp.path()).is_err());
    assert_eq!(std::fs::read(tmp.path().join("fleet.json")).unwrap(), b"{");
}

#[test]
fn every_kind_is_listed_but_none_comes_back_or_changes() {
    let tmp = tempfile::tempdir().unwrap();
    let mut fleet = Fleet::<u32>::open(tmp.path()).unwrap();
    let [foot, nomad] = [KINDS[0], KINDS[1]].map(|k| Vehicle::Kind(k.into()));
    fleet.set_slots("pilot", &foot, 5);
    fleet.set_slots("pilot", &nomad, 6);
    fleet.remove("pilot", &nomad);
    assert!(fleet.add_kinds("pilot", &0));
    assert!(!fleet.add_kinds("pilot", &1));
    let rows: Vec<_> = fleet.list("pilot").iter().map(|e| e.slots).collect();
    assert_eq!(rows, [5, 0, 0, 0, 0]);
    assert_eq!(fleet.slots("pilot", &nomad), None);
}

#[test]
fn frontier_without_names_keeps_the_ones_already_known() {
    let tmp = tempfile::tempdir().unwrap();
    let mut fleet = Fleet::<String>::open(tmp.path()).unwrap();
    let mine = ship(2, "krait_light", "Amber");
    fleet.see(mine.clone(), &"a".into());
    let mut bare = mine.clone();
    bare.name.clear();
    bare.ident.clear();
    fleet.merge_frontier("pilot", &[bare.clone()], &"b".into());
    let kept = fleet.list("pilot")[0].ship.clone().unwrap();
    assert_eq!((kept.name, kept.ident), (mine.name, mine.ident));
    // The number belongs to another ship now.
    bare.model = "viper".into();
    fleet.merge_frontier("pilot", &[bare], &"b".into());
    assert_eq!(fleet.list("pilot")[0].ship.as_ref().unwrap().name, "");
}

#[test]
fn a_swap_that_names_no_ship_leaves_the_name() {
    let tmp = tempfile::tempdir().unwrap();
    let mut fleet = Fleet::<u32>::open(tmp.path()).unwrap();
    fleet.see(ship(1, "cutter", "Amber"), &1);
    let mut swap = ship(1, "cutter", "");
    swap.ident.clear();
    assert!(!fleet.see(swap, &1));
    assert_eq!(fleet.list("pilot")[0].ship.as_ref().unwrap().name, "Amber");
    assert!(fleet.see(ship(1, "cutter", ""), &1));
    assert_eq!(fleet.list("pilot")[0].ship.as_ref().unwrap().name, "");
}
