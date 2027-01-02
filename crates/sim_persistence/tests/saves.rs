//! Une partie reprise se termine exactement comme une partie continue.
#![allow(clippy::unwrap_used)]

use sim_content::Catalog;
use sim_engine::{
    Alarm, Command, Engine, Event, Lot, Market, PriceStep, Prices, Random, Side, SimDuration, SimTime,
    Source, Subject, SystemId, Trade,
};
use sim_industry::{Battery, Circuit, CoolingStep, HeatLink, MachineId, Maintenance, Recipe, Status};
use sim_localization::Translations;
use sim_persistence::{Error, LOCALES, load, save, write_file};
use sim_resources::{InventoryId, Line, ResourceId};
use sim_units::{Energy, Power};

const SECOND: u64 = 1_000_000_000;
const CONTENT: &str = r#"
schema_version = 1
[[resources]]
id = "shop:wood"
unit = "piece"
[[resources]]
id = "shop:product"
unit = "piece"
[[recipes]]
id = "shop:make"
duration_seconds = 10
power_w = 1000
inputs = [{ resource = "shop:wood", quantity = 2 }]
outputs = [{ resource = "shop:product", quantity = 1 }]
"#;

type Log = Vec<(SimTime, Event)>;

fn catalog(extra: &str) -> Catalog {
    Catalog::load([("shop.toml", CONTENT), ("extra.toml", extra)]).unwrap()
}

fn base() -> Catalog {
    catalog("schema_version = 1")
}

struct Shop {
    engine: Engine,
    yard: InventoryId,
    shelf: InventoryId,
    machine: MachineId,
}

fn shop() -> Shop {
    let catalog = base();
    let mut engine = Engine::new(SimDuration::from_secs(1).unwrap());
    let stores = engine.stores_mut();
    let (yard, shelf) = (stores.add_inventory().unwrap(), stores.add_inventory().unwrap());
    let id = |key| catalog.resource_id(key).unwrap();
    stores.open(yard, id("shop:wood"), u64::MAX, 100).unwrap();
    stores.open(shelf, id("shop:product"), 50, 0).unwrap();
    let recipe = catalog.recipe("shop:make").unwrap().clone();
    let machine = engine.add_machine(recipe, yard, shelf);
    Shop {
        engine,
        yard,
        shelf,
        machine,
    }
}

/// Un monde qui utilise tout ce qui peut être en attente.
fn busy() -> Shop {
    let mut shop = shop();
    let catalog = base();
    let (wood, product) = (
        catalog.resource_id("shop:wood").unwrap(),
        catalog.resource_id("shop:product").unwrap(),
    );
    let engine = &mut shop.engine;
    let stores = engine.stores_mut();
    let truck = stores.add_inventory().unwrap();
    stores.open(truck, wood, 1_000, 200).unwrap();
    stores.open(truck, product, 500, 0).unwrap();
    stores.set_unit_space(truck, product, 4).unwrap();
    stores.limit_space(truck, 400).unwrap();
    stores.reserve(&[Line::new(truck, wood, 3)], &[]).unwrap();
    // La seconde machine manque de puissance jusqu'à l'arrêt de la première.
    let recipe = catalog.recipe("shop:make").unwrap().clone();
    let second_machine = engine.add_machine(recipe, shop.yard, shop.shelf);
    engine.set_cycles(second_machine, Some(4)).unwrap();
    engine.set_priority(second_machine, 2).unwrap();
    engine.set_keep_inputs(second_machine, true).unwrap();
    engine.set_power_limit(Power::from_watts(1_500));
    engine.set_energy_budget(Some(Energy::from_joules(450_000)));
    // Un robot dont la batterie se vide, puis se recharge plus lentement qu'il ne travaille.
    let battery = engine.add_battery(Battery {
        capacity: Energy::from_joules(41_000),
        charge: Energy::from_joules(33_000),
        recharge: Power::from_watts(300).unwrap(),
    });
    let recipe = catalog.recipe("shop:make").unwrap().clone();
    let robot = engine.add_machine(recipe, truck, truck);
    engine.set_battery(robot, Some(battery)).unwrap();
    // Il s'use, puis attend un entretien demandé trop tôt pour que les pièces soient là.
    engine.stores_mut().open(shop.yard, product, 500, 0).unwrap();
    let source = engine
        .add_source(Source {
            random: Random::named(3, "truck"),
            shortest: SimDuration::from_secs(9).unwrap(),
            longest: SimDuration::from_secs(31).unwrap(),
            to: truck,
            lots: vec![
                Lot {
                    resource: wood,
                    least: 2,
                    most: 9,
                    weight: 3,
                },
                Lot {
                    resource: product,
                    least: 0,
                    most: 4,
                    weight: 1,
                },
            ],
        })
        .unwrap();
    let parts = engine.stores_mut().add_inventory().unwrap();
    engine.stores_mut().open(parts, wood, 50, 0).unwrap();
    engine.stores_mut().open(parts, product, 50, 0).unwrap();
    let mut slower = catalog.recipe("shop:make").unwrap().clone();
    slower.duration = SimDuration::from_secs(13).unwrap();
    let mut longer = catalog.recipe("shop:make").unwrap().clone();
    longer.duration = SimDuration::from_secs(17).unwrap();
    let maintenance = Maintenance {
        limit: std::num::NonZeroU64::new(4).unwrap(),
        wear: 1,
        recipe: catalog.recipe("shop:make").unwrap().clone(),
        repair: Some(longer),
        from: parts,
        to: parts,
    };
    engine.set_maintenance(robot, Some(maintenance)).unwrap();
    engine
        .register(SystemId(7), SimDuration::from_secs(60).unwrap())
        .unwrap();
    engine
        .register(SystemId(8), SimDuration::from_nanos(u64::MAX).unwrap())
        .unwrap();
    for (second, command) in [
        (170, Command::SetEnabled(SystemId(7), false)),
        (175, Command::SetRecharge(battery, Power::from_watts(70).unwrap())),
        (
            22,
            Command::SetRecipe {
                machine: robot,
                recipe: slower.clone(),
                from: truck,
                to: shop.yard,
            },
        ),
        (
            213,
            Command::SetRecipe {
                machine: robot,
                recipe: slower,
                from: truck,
                to: truck,
            },
        ),
        (60, Command::Maintain(robot)),
        (250, Command::SetSource(source, false)),
        (350, Command::SetSource(source, true)),
        (80, Command::Transfer(Line::new(truck, wood, 6), parts)),
        (160, Command::Maintain(robot)),
        (240, Command::Maintain(robot)),
        (180, Command::SetPriority(second_machine, 3)),
        (185, Command::SetKeepInputs(shop.machine, true)),
        (
            187,
            Command::TransferAll(vec![
                (Line::new(shop.yard, wood, 2), truck),
                (Line::new(truck, wood, 1), shop.yard),
            ]),
        ),
        (
            190,
            Command::SetCycles {
                machine: second_machine,
                cycles: Some(6),
            },
        ),
        (200, Command::SetMachine(shop.machine, false)),
        (
            230,
            Command::SetCycles {
                machine: shop.machine,
                cycles: None,
            },
        ),
        (210, Command::Transfer(Line::new(shop.shelf, product, 3), truck)),
        (211, Command::Transfer(Line::new(shop.shelf, product, 3), truck)),
    ] {
        engine.submit(SimTime(second * SECOND), command).unwrap();
    }
    let moved = engine.schedule(SimTime(160 * SECOND)).unwrap();
    engine.schedule(SimTime(165 * SECOND)).unwrap();
    assert!(engine.cancel(moved));
    shop
}

fn run(engine: &mut Engine, seconds: u64) -> Log {
    let mut log = Vec::new();
    engine
        .run_until(SimTime(seconds * SECOND), |at, event| log.push((at, event)))
        .unwrap();
    log
}

fn reload(engine: &Engine) -> Engine {
    load(&save(engine, &base(), "").unwrap(), &base()).unwrap().engine
}

#[test]
fn a_cycle_saved_at_155_s_ends_once_at_160_s() {
    let mut witness = shop();
    run(&mut witness.engine, 155);
    let mut resumed = reload(&witness.engine);
    assert_eq!(resumed, witness.engine);
    assert_eq!(resumed.energy_used(), Energy::from_joules(155_000));
    assert_eq!(
        resumed.machine(witness.machine),
        Some(Status::Running {
            since: SimTime(150 * SECOND),
            until: SimTime(160 * SECOND)
        })
    );
    let log = run(&mut resumed, 500);
    let ends: Vec<_> = log
        .iter()
        .filter(|(_, event)| matches!(event, Event::Finished(_)))
        .map(|(at, _)| at.0 / SECOND)
        .collect();
    assert_eq!(ends[..2], [160, 170]);
    assert_eq!(ends.len(), 35);
    assert_eq!(log, run(&mut witness.engine, 500));
    assert_eq!(resumed, witness.engine);
}

#[test]
fn a_busy_world_resumes_identically_at_every_date() {
    let mut witness = busy();
    for second in (0..=500).step_by(5) {
        let mut resumed = reload(&witness.engine);
        assert_eq!(resumed, witness.engine, "{second} s");
        let log = run(&mut witness.engine, second + 5);
        assert_eq!(run(&mut resumed, second + 5), log, "{second} s");
        assert_eq!(resumed, witness.engine, "{second} s");
    }
}

#[test]
fn pause_speed_and_time_remainder_are_kept() {
    let mut engine = shop().engine;
    let speed = |value| std::num::NonZeroU32::new(value).unwrap();
    engine.set_speed(speed(1), speed(3));
    engine
        .drive(std::time::Duration::from_nanos(5), |_, _| {})
        .unwrap();
    let mut resumed = reload(&engine);
    resumed
        .drive(std::time::Duration::from_nanos(1), |_, _| {})
        .unwrap();
    assert_eq!(resumed.now(), SimTime(2));
    engine.pause();
    assert!(reload(&engine).is_paused());
}

#[test]
fn a_world_at_the_horizon_can_be_saved() {
    let mut engine = Engine::new(SimDuration::from_secs(1).unwrap());
    engine
        .register(SystemId(1), SimDuration::from_nanos(u64::MAX / 2).unwrap())
        .unwrap();
    engine.run_until(SimTime(u64::MAX), |_, _| {}).unwrap();
    assert_eq!(reload(&engine), engine);
}

#[test]
fn the_application_state_is_returned_unchanged() {
    let note = "day = 3\n[end]\n\"quotes\" '''and''' \\ accents é";
    let text = save(&shop().engine, &base(), note).unwrap();
    assert_eq!(load(&text, &base()).unwrap().application, note);
}

#[test]
fn resources_follow_their_key_when_the_catalogue_grows() {
    let mut witness = busy();
    run(&mut witness.engine, 155);
    let text = save(&witness.engine, &base(), "").unwrap();
    let larger = catalog("schema_version = 1\n[[resources]]\nid = \"shop:axle\"\nunit = \"piece\"");
    let wood = larger.resource_id("shop:wood").unwrap();
    assert_ne!(Some(wood), base().resource_id("shop:wood"));
    let mut resumed = load(&text, &larger).unwrap().engine;
    run(&mut resumed, 500);
    run(&mut witness.engine, 500);
    assert_eq!(
        resumed.stores().balance(witness.yard, wood),
        witness
            .engine
            .stores()
            .balance(witness.yard, base().resource_id("shop:wood").unwrap())
    );
    // Revenir à l'ancien catalogue redonne exactement le témoin.
    let text = save(&resumed, &larger, "").unwrap();
    assert_eq!(load(&text, &base()).unwrap().engine, witness.engine);
}

#[test]
fn a_missing_or_changed_resource_is_named() {
    let text = save(&shop().engine, &base(), "").unwrap();
    let load_with = |content: &str| load(&text, &Catalog::load([("shop.toml", content)]).unwrap());
    let renamed = CONTENT.replace("shop:wood", "shop:timber");
    assert_eq!(
        load_with(&renamed),
        Err(Error::UnknownResource("shop:wood".to_owned()))
    );
    let weighed = CONTENT.replacen("unit = \"piece\"", "unit = \"piece\"\nquantum_mg = 5", 1);
    assert_eq!(
        load_with(&weighed),
        Err(Error::ChangedResource("shop:wood".to_owned()))
    );
    let mut engine = shop().engine;
    let place = engine.stores_mut().add_inventory().unwrap();
    engine.stores_mut().open(place, ResourceId(99), 1, 0).unwrap();
    assert_eq!(
        save(&engine, &base(), ""),
        Err(Error::UnnamedResource(ResourceId(99)))
    );
}

#[test]
fn a_truncated_save_is_always_refused() {
    let mut world = busy();
    run(&mut world.engine, 155);
    let text = save(&world.engine, &base(), "").unwrap();
    for length in 0..text.trim_end().len() {
        assert!(
            matches!(load(&text[..length], &base()), Err(Error::Invalid(_))),
            "{length}"
        );
    }
}

#[test]
fn another_version_is_refused_before_its_content() {
    for version in [0, 16] {
        let text = format!("schema_version = {version}\nsomething = \"new\"");
        assert_eq!(load(&text, &base()), Err(Error::Version(version)));
    }
}

#[test]
fn a_save_of_version_1_still_loads() {
    let mut engine = shop().engine;
    run(&mut engine, 155);
    let text = save(&engine, &base(), "").unwrap();
    let old = text
        .replace("schema_version = 15", "schema_version = 1")
        .replace("priority = 0\n", "")
        .replace("keep_inputs = false\n", "")
        .replace("spaces = []\n", "")
        .replace("batteries = []\n", "")
        .replace("circuits = []\n", "")
        .replace("maintenance = false\n", "")
        .replace("\nsources = []\n", "\n")
        .replace("\nmarkets = []\n", "\n");
    assert!(!old.contains("markets"), "{old}");
    assert!(!old.contains("\nsources"), "{old}");
    assert!(!old.contains("maintenance"), "{old}");
    assert!(!old.contains("batter") && !old.contains("circuit"), "{old}");
    assert!(!old.contains("keep_inputs"), "{old}");
    assert!(!old.contains("spaces") && !old.contains("priority"), "{old}");
    assert_ne!(old.len(), text.len());
    assert_eq!(load(&old, &base()).unwrap().engine, engine);
}

/// Chaque modification casse une règle différente.
#[test]
fn an_inconsistent_save_is_refused() {
    let mut world = busy();
    run(&mut world.engine, 155);
    let text = save(&world.engine, &base(), "").unwrap();
    let changes = [
        ("now = 155000000000", "now = 165000000000"),
        ("now = 155000000000", "now = 145000000000"),
        ("denominator = 1", "denominator = 0"),
        ("remainder = 0", "remainder = 1"),
        ("next_sequence = ", "next_sequence = 0 # "),
        ("next_appointment = 2", "next_appointment = 1"),
        ("appointments = [1]", "appointments = [5]"),
        ("Update = 7\n", "Update = 9\n"),
        ("Update = 7\n", "Update = 8\n"),
        ("Update = 7\n", "Meet = 0\n"),
        ("id = 8\n", "id = 7\n"),
        ("next_reservation = ", "next_reservation = 0 # "),
        ("\ncharge = ", "\ncharge = 99"),
        ("capacity = 50\n", "capacity = 1\n"),
        ("key = \"shop:wood\"", "key = \"shop:product\""),
        ("complete = true", "complete = false"),
        ("capacity = 400\n", "capacity = 9\n"),
        ("total = 70\n", "total = 1\n"),
        ("shortest = 9000000000", "shortest = 99000000000"),
        ("\nnext = ", "\nnext = 1 # "),
        ("weight = 3", "weight = 4294967296"),
        ("limit = 4\n", "limit = 0\n"),
        ("recharge = 300000", "recharge = 300000\ncolour = 1"),
        ("battery = 0\n", "battery = 1\n"),
        ("unit_space = 4", "unit_space = 4\ncolour = 1"),
        ("paused = false", "paused = false\ncolour = 1"),
    ];
    for (old, new) in changes {
        assert!(text.contains(old), "{old} is not in\n{text}");
        let broken = text.replacen(old, new, 1);
        assert!(
            matches!(load(&broken, &base()), Err(Error::Invalid(_))),
            "{old} -> {new}"
        );
    }
}

/// La batterie doit contenir ce que le cycle en cours va encore prendre.
#[test]
fn a_battery_must_match_its_running_cycle() {
    let mut world = shop();
    let battery = world.engine.add_battery(Battery {
        capacity: Energy::from_joules(10_000),
        charge: Energy::from_joules(10_000),
        recharge: Power::default(),
    });
    world.engine.set_battery(world.machine, Some(battery)).unwrap();
    run(&mut world.engine, 4);
    assert_eq!(reload(&world.engine), world.engine);
    let text = save(&world.engine, &base(), "").unwrap();
    for (old, new, reason) in [
        (
            "\ncharge = 10000000000000000",
            "\ncharge = 9999999999999999",
            "too low",
        ),
        (
            "since = 0\ncapacity",
            "since = 10000000001\ncapacity",
            "match the date",
        ),
        (
            "since = 0\ncapacity",
            "since = 5000000000\ncapacity",
            "match the date",
        ),
        (
            "reservation = 0\nbattery = 0",
            "reservation = 0\nbattery = 7",
            "unknown battery",
        ),
        (
            "energy_done = 0\n",
            "energy_done = 0\nrecharged = 3\n",
            "match the date",
        ),
        ("maintenance = false", "maintenance = true", "without maintenance"),
    ] {
        assert!(text.contains(old), "{old:?} is not in\n{text}");
        let Err(Error::Invalid(detail)) = load(&text.replace(old, new), &base()) else {
            panic!("{new} was accepted");
        };
        assert!(detail.contains(reason), "{detail}");
    }
}

#[test]
fn a_failed_write_keeps_the_previous_file() {
    let folder = std::env::temp_dir().join(format!("simwright-save-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("game.toml");
    write_file(&path, "first").unwrap();
    write_file(&path, "second").unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "second");
    assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 1);
    // Un dossier à la place du fichier provisoire empêche l'écriture.
    std::fs::create_dir(folder.join("game.toml.tmp")).unwrap();
    assert!(write_file(&path, "third").is_err());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "second");
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn every_error_has_a_text_in_every_language() {
    let texts = Translations::new("en", LOCALES.iter().copied()).unwrap();
    assert_eq!(texts.problems(), []);
    for error in [
        Error::Version(2),
        Error::Invalid(String::new()),
        Error::UnknownResource(String::new()),
        Error::ChangedResource(String::new()),
        Error::UnnamedResource(ResourceId(1)),
        Error::Write(String::new()),
    ] {
        assert_ne!(texts.text("fr", error.key(), &[]), error.key());
        assert!(error.to_string().starts_with(error.key()));
    }
    let files = std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/locales")).unwrap();
    assert_eq!(files.count(), LOCALES.len());
}

/// Une partie enregistrée à tout moment reprend avec la même chaleur et les mêmes dates.
#[test]
fn a_heat_circuit_is_saved_at_any_moment() {
    let mut world = shop();
    let step = |from, power| CoolingStep {
        from: Energy::from_joules(from),
        power: Power::from_watts(power).unwrap(),
    };
    let circuit = world
        .engine
        .add_circuit(Circuit {
            heat: Energy::from_joules(5),
            load: Power::from_watts(7).unwrap(),
            cooling: vec![step(3, 11), step(900, 400)],
            alert: Some(Energy::from_joules(1_000)),
        })
        .unwrap();
    let link = HeatLink {
        circuit,
        limit: Some(Energy::from_joules(950)),
    };
    world.engine.set_circuit(world.machine, Some(link)).unwrap();
    for (second, cooling) in [(33, vec![step(0, 9), step(800, 300)]), (70, Vec::new())] {
        let command = Command::SetCooling { circuit, cooling };
        world.engine.submit(SimTime(second * SECOND), command).unwrap();
    }
    let command = Command::SetHeatLoad(circuit, Power::from_watts(20).unwrap());
    world.engine.submit(SimTime(50 * SECOND), command).unwrap();
    let mut resumed = world.engine.clone();
    let (mut expected, mut found) = (Vec::new(), Vec::new());
    for half in 1..=180 {
        let date = SimTime(half * SECOND / 2);
        let engine = &mut world.engine;
        engine
            .run_until(date, |at, event| expected.push((at, event)))
            .unwrap();
        resumed
            .run_until(date, |at, event| found.push((at, event)))
            .unwrap();
        resumed = reload(&resumed);
        assert_eq!(resumed, *engine, "{half}");
    }
    assert_eq!(found, expected);
    let seen = |wanted| expected.iter().any(|(_, event)| *event == wanted);
    assert!(seen(Event::Overheated(circuit)) && seen(Event::Cooled(circuit)));
}

#[test]
fn a_heat_circuit_must_match_its_machines() {
    let mut world = shop();
    let step = |from, power| CoolingStep {
        from: Energy::from_picojoules(from),
        power: Power::from_milliwatts(power),
    };
    let circuit = world
        .engine
        .add_circuit(Circuit {
            heat: Energy::default(),
            load: Power::default(),
            cooling: vec![step(0, 3), step(77, 4)],
            alert: Some(Energy::from_joules(1)),
        })
        .unwrap();
    let link = HeatLink { circuit, limit: None };
    world.engine.set_circuit(world.machine, Some(link)).unwrap();
    run(&mut world.engine, 4);
    let text = save(&world.engine, &base(), "").unwrap();
    let since = {
        let from = text.find("[[engine.factory.circuits]]").unwrap();
        let line = text[from..].lines().nth(1).unwrap();
        assert!(line.starts_with("since = "), "{text}");
        format!("[[engine.factory.circuits]]\n{line}")
    };
    let moved = |date: u64| format!("[[engine.factory.circuits]]\nsince = {date}");
    for (old, new, reason) in [
        (since.clone(), moved(5 * SECOND), "match the date"),
        ("from = 77".into(), "from = 0".into(), "not in order"),
        (
            "reservation = 0\ncircuit = 0".into(),
            "reservation = 0\ncircuit = 7".into(),
            "unknown heat circuit",
        ),
        (
            "circuit]\ncircuit = 0".into(),
            "circuit]\ncircuit = 7".into(),
            "unknown heat circuit",
        ),
    ] {
        assert!(text.contains(&old), "{old:?} is not in\n{text}");
        let Err(Error::Invalid(detail)) = load(&text.replace(&old, &new), &base()) else {
            panic!("{new} was accepted");
        };
        assert!(detail.contains(reason), "{detail}");
    }
}

#[test]
fn a_shared_recharge_is_saved_at_any_moment() {
    let mut world = shop();
    let engine = &mut world.engine;
    engine.set_power_limit(Power::from_watts(1_300));
    engine.set_energy_budget(Some(Energy::from_joules(90_000)));
    let battery = engine.add_battery(Battery {
        capacity: Energy::from_joules(9_000),
        charge: Energy::from_joules(100),
        recharge: Power::from_milliwatts(777_777),
    });
    engine.set_recharge_priority(battery, Some(2)).unwrap();
    for (second, command) in [
        (21, Command::SetPowerLimit { limit: None }),
        (
            30,
            Command::SetPowerLimit {
                limit: Power::from_watts(600),
            },
        ),
        (
            44,
            Command::SetRechargePriority {
                battery,
                priority: None,
            },
        ),
        (
            47,
            Command::SetRechargePriority {
                battery,
                priority: Some(0),
            },
        ),
    ] {
        engine.submit(SimTime(second * SECOND), command).unwrap();
    }
    let mut resumed = engine.clone();
    let mut middle = None;
    for half in 1..=120 {
        let date = SimTime(half * SECOND / 2);
        engine.run_until(date, |_, _| {}).unwrap();
        resumed.run_until(date, |_, _| {}).unwrap();
        resumed = reload(&resumed);
        assert_eq!(resumed, *engine, "{half}");
        if half == 7 {
            middle = Some(save(engine, &base(), "").unwrap());
        }
    }
    let text = middle.unwrap();
    let line = |name: &str| text.lines().find(|line| line.starts_with(name)).unwrap();
    for (old, new) in [
        (line("received = "), "received = 777778"),
        (line("received = "), ""),
        (line("taken = "), ""),
        ("priority = 2", ""),
    ] {
        assert!(text.contains(old), "{old}\n{text}");
        let Err(Error::Invalid(detail)) = load(&text.replace(old, new), &base()) else {
            panic!("{old} -> {new} was accepted");
        };
        assert!(detail.contains("common supply"), "{detail}");
    }
}

#[test]
fn a_market_is_saved_with_its_pending_trades() {
    let mut world = shop();
    let catalog = base();
    let [wood, product] = ["shop:wood", "shop:product"].map(|key| catalog.resource_id(key).unwrap());
    let engine = &mut world.engine;
    let stores = engine.stores_mut();
    let [dock, ship] = [(50, 7, 900), (80, 60, 5)].map(|(capacity, goods, money)| {
        let id = stores.add_inventory().unwrap();
        stores.open(id, wood, capacity, goods).unwrap();
        stores.open(id, product, 2_000, money).unwrap();
        id
    });
    let steps = |prices: [(u64, u64); 2]| prices.map(|(from, price)| PriceStep { from, price }).to_vec();
    let market = engine
        .add_market(Market {
            place: dock,
            resource: wood,
            till: dock,
            money: product,
            lot: 3.try_into().unwrap(),
            prices: Prices {
                buys: steps([(0, 77), (20, 41)]),
                sells: steps([(0, 90), (20, 55)]),
            },
        })
        .unwrap();
    for (second, side, amount, limit) in [
        (2, Side::Sell, 25, None),
        (4, Side::Buy, 9, Some(60)),
        (6, Side::Sell, 90, Some(1)),
    ] {
        let trade = Trade {
            market,
            side,
            amount,
            limit,
            goods: ship,
            purse: ship,
            whole: false,
        };
        engine
            .submit(SimTime(second * SECOND), Command::Trade(trade))
            .unwrap();
    }
    let prices = Prices {
        buys: Vec::new(),
        sells: steps([(0, 8), (5, 2)]),
    };
    let command = Command::SetPrices { market, prices };
    engine.submit(SimTime(5 * SECOND), command).unwrap();
    let text = save(engine, &base(), "").unwrap();
    let mut resumed = engine.clone();
    for second in 1..=8 {
        let date = SimTime(second * SECOND);
        let (mut expected, mut found) = (Log::new(), Log::new());
        engine
            .run_until(date, |at, event| expected.push((at, event)))
            .unwrap();
        resumed
            .run_until(date, |at, event| found.push((at, event)))
            .unwrap();
        assert_eq!(found, expected);
        resumed = reload(&resumed);
        assert_eq!(resumed, *engine, "{second}");
    }
    for (old, new) in [
        ("price = 77", "price = 7"),
        ("price = 55", "price = 95"),
        ("lot = 3", "lot = 0"),
    ] {
        assert!(text.contains(old), "{old}\n{text}");
        assert!(
            matches!(load(&text.replace(old, new), &base()), Err(Error::Invalid(_))),
            "{old} -> {new} was accepted"
        );
    }
}

#[test]
fn messages_on_their_way_are_saved() {
    let mut world = shop();
    let wood = base().resource_id("shop:wood").unwrap();
    let product = base().resource_id("shop:product").unwrap();
    let engine = &mut world.engine;
    let step = |price| vec![PriceStep { from: 0, price }];
    let market = engine
        .add_market(Market {
            place: world.yard,
            resource: wood,
            till: world.shelf,
            money: product,
            lot: 1.try_into().unwrap(),
            prices: Prices {
                buys: step(3),
                sells: step(4),
            },
        })
        .unwrap();
    let (player, rival) = (engine.add_observer(), engine.add_observer());
    let stock = Subject::Stock {
        place: world.yard,
        resource: wood,
    };
    for (second, observer, subject, travel) in [
        (1, player, Subject::Market(market), 40),
        (2, rival, stock, 3),
        (11, player, Subject::Market(market), 5),
        (25, rival, Subject::Machine(world.machine), 0),
        (30, rival, stock, 30),
    ] {
        let command = Command::Observe {
            observer,
            subject,
            delay: SimDuration::from_secs(travel),
        };
        engine.submit(SimTime(second * SECOND), command).unwrap();
    }
    let mut resumed = engine.clone();
    let mut middle = None;
    for second in 1..=70 {
        let date = SimTime(second * SECOND);
        let (mut expected, mut found) = (Log::new(), Log::new());
        engine
            .run_until(date, |at, event| expected.push((at, event)))
            .unwrap();
        resumed
            .run_until(date, |at, event| found.push((at, event)))
            .unwrap();
        assert_eq!(found, expected);
        resumed = reload(&resumed);
        assert_eq!(resumed, *engine, "{second}");
        if second == 20 {
            middle = Some((save(engine, &base(), "").unwrap(), engine.clone()));
        }
    }
    let (text, engine) = middle.unwrap();
    for (old, new) in [
        ("observers = 2", "observers = 1"),
        ("next_number = 3", "next_number = 2"),
        ("received = 41000000000", "received = 19000000000"),
        ("sent = 11000000000", "sent = 17000000000"),
        ("buys = 3", "buys = 5"),
    ] {
        assert!(text.contains(old), "{old}\n{text}");
        assert!(
            matches!(load(&text.replace(old, new), &base()), Err(Error::Invalid(_))),
            "{old} -> {new} was accepted"
        );
    }
    // Un autre catalogue change les numéros : chaque sujet suit sa ressource.
    let larger = catalog("schema_version = 1\n[[resources]]\nid = \"shop:axle\"\nunit = \"piece\"");
    let moved = load(&text, &larger).unwrap().engine;
    let wood = larger.resource_id("shop:wood").unwrap();
    let subject = Subject::Stock {
        place: world.yard,
        resource: wood,
    };
    let facts = |engine: &Engine, subject| engine.known(rival, subject).map(|known| known.facts);
    assert!(facts(&engine, stock).is_some());
    assert_eq!(facts(&moved, subject), facts(&engine, stock));
}

#[test]
fn watched_levels_are_saved() {
    let mut world = shop();
    let wood = base().resource_id("shop:wood").unwrap();
    let engine = &mut world.engine;
    let battery = engine.add_battery(Battery {
        capacity: Energy::from_joules(40_000),
        charge: Energy::from_joules(40_000),
        recharge: Power::from_watts(300).unwrap(),
    });
    engine.set_battery(world.machine, Some(battery)).unwrap();
    let stock = |below| Alarm::Stock {
        place: world.yard,
        resource: wood,
        below,
    };
    let alarm = engine.add_alarm(stock(97)).unwrap();
    let below = Energy::from_joules(24_000);
    let charge = engine.add_alarm(Alarm::Battery { battery, below }).unwrap();
    for (second, command) in [
        (25, Command::SetAlarm(alarm, stock(93))),
        (
            31,
            Command::SetCapacity {
                place: world.yard,
                resource: wood,
                capacity: 200,
            },
        ),
        (
            32,
            Command::LimitSpace {
                place: world.yard,
                capacity: 150,
            },
        ),
        (
            33,
            Command::SetBattery {
                machine: world.machine,
                battery: None,
            },
        ),
        (
            34,
            Command::SetBatteryCapacity(battery, Energy::from_joules(30_000)),
        ),
    ] {
        engine.submit(SimTime(second * SECOND), command).unwrap();
    }
    let mut resumed = reload(engine);
    let (mut middle, mut signals) = (None, 0);
    for second in 1..=80 {
        let date = SimTime(second * SECOND);
        let (mut expected, mut found) = (Log::new(), Log::new());
        engine
            .run_until(date, |at, event| expected.push((at, event)))
            .unwrap();
        resumed
            .run_until(date, |at, event| found.push((at, event)))
            .unwrap();
        assert_eq!(found, expected);
        signals += found
            .iter()
            .filter(|(_, event)| matches!(event, Event::LevelLow(..)))
            .count();
        resumed = reload(&resumed);
        assert_eq!(resumed, *engine, "{second}");
        if second == 22 {
            middle = Some((save(engine, &base(), "").unwrap(), engine.clone()));
        }
    }
    assert!(signals >= 4, "{signals}");
    let (text, engine) = middle.unwrap();
    assert!(engine.alarm(alarm).unwrap().low && !engine.alarm(charge).unwrap().low);
    for (old, new) in [("low = true", "low = false"), ("below = 97", "below = 90")] {
        assert!(text.contains(old), "{old}\n{text}");
        assert!(
            matches!(load(&text.replace(old, new), &base()), Err(Error::Invalid(_))),
            "{old} -> {new} was accepted"
        );
    }
    // Un autre catalogue change les numéros : le seuil suit sa ressource.
    let larger = catalog("schema_version = 1\n[[resources]]\nid = \"shop:axle\"\nunit = \"piece\"");
    let moved = load(&text, &larger).unwrap().engine;
    let Alarm::Stock { resource, .. } = moved.alarm(alarm).unwrap().alarm else {
        panic!("a stock is expected");
    };
    assert_eq!(Some(resource), larger.resource_id("shop:wood"));
}

#[test]
fn a_service_is_saved_at_any_moment() {
    let mut world = shop();
    let light = Recipe {
        inputs: Vec::new(),
        outputs: Vec::new(),
        duration: SimDuration::from_secs(7).unwrap(),
        power: Power::from_watts(20).unwrap(),
        heat: None,
    };
    let place = world.engine.stores_mut().add_inventory().unwrap();
    let light = world.engine.add_machine(light, place, place);
    let mut resumed = world.engine.clone();
    for second in 1..=30 {
        let expected = run(&mut world.engine, second);
        assert_eq!(run(&mut resumed, second), expected);
        resumed = reload(&resumed);
        assert_eq!(resumed, world.engine, "{second}");
    }
    assert!(matches!(
        world.engine.machine(light),
        Some(Status::Running { .. })
    ));

    // Un cycle qui touche aux stocks ne peut pas avoir perdu son engagement.
    let text = save(&world.engine, &base(), "").unwrap();
    let broken = text.replacen("\nreservation = 3\n", "\n", 1);
    assert_ne!(broken, text);
    let Err(Error::Invalid(detail)) = load(&broken, &base()) else {
        panic!("a cycle without its reservation was accepted");
    };
    assert!(detail.contains("reservation"), "{detail}");
}
