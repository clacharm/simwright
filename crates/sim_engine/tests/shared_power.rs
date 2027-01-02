//! Un réacteur alimente des machines et la recharge de robots.
#![allow(clippy::unwrap_used)]

use sim_engine::{Command, Engine, Error, Event, Random, SimDuration, SimTime};
use sim_industry::{Battery, BatteryId, Blocked, MachineId, Recipe, Status};
use sim_resources::{InventoryId, Refusal, ResourceId};
use sim_units::{Energy, Power};

const SECOND: u64 = 1_000_000_000;

fn watts(value: u64) -> Power {
    Power::from_watts(value).unwrap()
}

fn joules(value: u64) -> Energy {
    Energy::from_joules(value)
}

struct Ship {
    engine: Engine,
    hold: InventoryId,
}

fn ship(limit: Option<u64>) -> Ship {
    let mut engine = Engine::new(SimDuration::from_secs(1).unwrap());
    let hold = engine.stores_mut().add_inventory().unwrap();
    engine
        .stores_mut()
        .open(hold, ResourceId(1), u64::MAX, 0)
        .unwrap();
    engine.set_power_limit(limit.map(watts));
    Ship { engine, hold }
}

impl Ship {
    /// Une machine aux cycles de 10 s.
    fn machine(&mut self, power: u64, priority: u32) -> MachineId {
        let recipe = Recipe {
            inputs: Vec::new(),
            outputs: vec![(ResourceId(1), 1)],
            duration: SimDuration::from_secs(10).unwrap(),
            power: watts(power),
            heat: None,
        };
        let id = self.engine.add_machine(recipe, self.hold, self.hold);
        self.engine.set_priority(id, priority).unwrap();
        id
    }

    /// Une batterie dont la recharge est branchée sur le réacteur.
    fn battery(&mut self, capacity: u64, charge: u64, recharge: u64, priority: u32) -> BatteryId {
        let id = self.engine.add_battery(Battery {
            capacity: joules(capacity),
            charge: joules(charge),
            recharge: watts(recharge),
        });
        self.engine.set_recharge_priority(id, Some(priority)).unwrap();
        id
    }

    fn submit(&mut self, second: u64, command: Command) {
        self.engine.submit(SimTime(second * SECOND), command).unwrap();
    }

    fn run(&mut self, seconds: u64) -> Vec<(u64, Event)> {
        let mut log = Vec::new();
        self.engine
            .run_until(SimTime(seconds * SECOND), |at, event| {
                assert_eq!(at.0 % SECOND, 0);
                log.push((at.0 / SECOND, event));
            })
            .unwrap();
        log
    }

    /// Charge en joules et puissance reçue en watts.
    fn read(&self, id: BatteryId) -> (u128, u64) {
        let state = self.engine.battery(id).unwrap();
        (state.charge.joules().0, state.received.milliwatts() / 1_000)
    }
}

/// Support de vie d'abord, robot ensuite, raffinerie en dernier.
#[test]
fn a_full_battery_lets_the_next_machine_start_at_the_exact_date() {
    let mut ship = ship(Some(1_000));
    let refinery = ship.machine(600, 2);
    let life = ship.machine(200, 0);
    let robot = ship.battery(10_000, 0, 500, 1);
    let blocked = Blocked::Power {
        needed: watts(600),
        free: watts(300),
    };
    assert_eq!(
        ship.run(19),
        [
            (0, Event::Started(life)),
            (0, Event::Blocked(refinery, blocked)),
            (10, Event::Finished(life)),
            (10, Event::Started(life)),
        ]
    );
    assert_eq!(ship.read(robot), (9_500, 500));
    assert_eq!(ship.engine.power_used(), watts(700));
    assert!(ship.run(20).contains(&(20, Event::Started(refinery))));
    assert_eq!(ship.read(robot), (10_000, 0));
    assert_eq!(ship.engine.power_used(), watts(800));
    // 20 s à 200 W, et une batterie remplie.
    assert_eq!(ship.engine.energy_used(), joules(14_000));
}

#[test]
fn two_robots_and_a_drill_share_a_weak_reactor() {
    let mut ship = ship(Some(1_000));
    let drill = ship.machine(700, 1);
    let second = ship.battery(9_000, 0, 250, 3);
    let first = ship.battery(9_000, 0, 200, 2);
    ship.run(5);
    assert_eq!((ship.read(first), ship.read(second)), ((1_000, 200), (500, 100)));
    ship.submit(
        6,
        Command::SetRechargePriority {
            battery: second,
            priority: Some(0),
        },
    );
    assert_eq!(
        ship.run(6),
        [(6, Event::RechargePriorityChanged(second, Some(0)))]
    );
    // 300 W pour deux robots, puis 750 W restent pour la foreuse, qui repart.
    assert_eq!((ship.read(first), ship.read(second)), ((1_200, 50), (600, 250)));
    let log = ship.run(10);
    assert_eq!(log, [(10, Event::Finished(drill)), (10, Event::Started(drill))]);
    assert_eq!(ship.engine.power_used(), watts(1_000));
}

/// La recharge cède à la machine, puis le réacteur faiblit au milieu de son cycle.
#[test]
fn a_recharge_yields_but_a_cycle_always_ends() {
    let mut ship = ship(Some(1_000));
    let refinery = ship.machine(600, 2);
    ship.engine.set_cycles(refinery, Some(0)).unwrap();
    let robot = ship.battery(50_000, 0, 800, 5);
    ship.submit(
        4,
        Command::SetCycles {
            machine: refinery,
            cycles: None,
        },
    );
    let limit = Some(watts(500));
    ship.submit(6, Command::SetPowerLimit { limit });
    ship.submit(7, Command::SetPowerLimit { limit });
    ship.run(3);
    assert_eq!(ship.read(robot), (2_400, 800));
    assert!(ship.run(5).contains(&(4, Event::Started(refinery))));
    assert_eq!(ship.read(robot), (3_600, 400));
    assert_eq!(ship.run(13), [(6, Event::PowerLimitChanged(limit))]);
    assert_eq!(ship.read(robot), (4_000, 0));
    // Au-dessus de la nouvelle limite, jusqu'à la fin du cycle.
    assert_eq!(ship.engine.power_used(), watts(600));
    let blocked = Blocked::Power {
        needed: watts(600),
        free: watts(500),
    };
    assert_eq!(
        ship.run(15),
        [
            (14, Event::Finished(refinery)),
            (14, Event::Blocked(refinery, blocked)),
        ]
    );
    assert_eq!(ship.read(robot), (4_500, 500));
    assert_eq!(ship.engine.energy_used(), joules(6_000 + 4_500));
}

/// Une batterie pleine prend seulement ce que ses machines consomment.
#[test]
fn a_full_battery_makes_up_for_its_machines() {
    let mut ship = ship(Some(1_000));
    let robot = ship.battery(5_000, 5_000, 400, 1);
    let arm = ship.machine(100, 3);
    ship.engine.set_battery(arm, Some(robot)).unwrap();
    let press = ship.machine(950, 4);
    let blocked = Blocked::Power {
        needed: watts(950),
        free: watts(900),
    };
    assert_eq!(
        ship.run(7),
        [(0, Event::Started(arm)), (0, Event::Blocked(press, blocked))]
    );
    assert_eq!(ship.read(robot), (5_000, 100));
    assert_eq!(ship.engine.energy_used(), joules(700));
    // Débranchée du réacteur, la même recharge ne compte plus.
    ship.engine.set_recharge_priority(robot, None).unwrap();
    assert!(ship.run(8).contains(&(7, Event::Started(press))));
    assert_eq!(ship.read(robot), (5_000, 100));
    assert_eq!(ship.engine.energy_used(), joules(700 + 950));
    assert_eq!(ship.engine.power_used(), watts(950));
}

#[test]
fn recharges_stop_when_the_energy_budget_is_spent() {
    let mut ship = ship(None);
    let batteries = [300, 200].map(|power| ship.battery(1_000_000, 0, power, 1));
    ship.engine.set_energy_budget(Some(joules(5_000)));
    ship.run(9);
    assert_eq!(batteries.map(|id| ship.read(id)), [(2_700, 300), (1_800, 200)]);
    ship.run(500);
    assert_eq!(batteries.map(|id| ship.read(id)), [(3_000, 0), (2_000, 0)]);
    assert_eq!(ship.engine.energy_used(), joules(5_000));
    // Un cycle ne trouve plus rien.
    let machine = ship.machine(1, 0);
    ship.run(501);
    assert!(matches!(
        ship.engine.machine(machine),
        Some(Status::Blocked(Blocked::Energy { .. }))
    ));
}

#[test]
fn an_unknown_battery_is_refused() {
    let mut ship = ship(None);
    let mut other = self::ship(None);
    let unknown = other.battery(1, 1, 1, 1);
    let before = ship.engine.clone();
    assert_eq!(
        ship.engine.set_recharge_priority(unknown, Some(1)),
        Err(Error::UnknownBattery)
    );
    let command = Command::SetRechargePriority {
        battery: unknown,
        priority: None,
    };
    assert_eq!(
        ship.engine.submit(SimTime(1), command),
        Err(Error::UnknownBattery)
    );
    assert_eq!(ship.engine, before);
}

/// Parties au hasard : rien ne dépend du découpage, et chaque joule pris au réacteur
/// se retrouve dans un cycle ou dans une batterie.
#[test]
fn every_joule_is_accounted_for() {
    for seed in 0..60 {
        let mut random = Random::named(seed, "power");
        let mut ship = ship(Some(random.between(200, 2_000)));
        let budget = (seed % 3 == 0).then(|| joules(random.between(1_000, 90_000)));
        ship.engine.set_energy_budget(budget);
        // Sans débranchement, la charge de chaque batterie suffit au bilan.
        let unplugs = seed % 2 == 1;
        let mut batteries = Vec::new();
        for _ in 0..3 {
            let capacity = random.between(2_000, 9_000);
            let charge = random.between(0, capacity);
            let id = ship.battery(
                capacity,
                charge,
                random.between(0, 700),
                random.between(0, 4) as u32,
            );
            batteries.push((id, joules(charge)));
        }
        let mut machines = Vec::new();
        for number in 0..5 {
            let power = random.between(1, 600);
            let id = ship.machine(power, random.between(0, 4) as u32);
            // Les deux premières travaillent sur batterie.
            if let Some((battery, _)) = batteries.iter().take(2).nth(number) {
                ship.engine.set_battery(id, Some(*battery)).unwrap();
            }
            machines.push((id, watts(power)));
        }
        for _ in 0..14 {
            let battery = batteries[random.between(0, 2) as usize].0;
            let command = match random.between(0, 4) {
                0 => Command::SetRecharge(battery, Power::from_milliwatts(random.between(0, 900_000))),
                1 => Command::SetPowerLimit {
                    limit: Some(Power::from_milliwatts(random.between(0, 2_000_000))),
                },
                2 => Command::SetMachine(
                    machines[random.between(0, 4) as usize].0,
                    random.between(0, 2) > 0,
                ),
                _ => Command::SetRechargePriority {
                    battery,
                    priority: (!unplugs || random.between(0, 2) > 0).then(|| random.between(0, 4) as u32),
                },
            };
            let second = random.between(1, 149);
            ship.submit(second, command);
        }
        let (mut whole, mut cut) = (ship.engine.clone(), ship.engine);
        let (mut expected, mut found) = (Vec::new(), Vec::new());
        let end = SimTime(150 * SECOND);
        whole
            .run_until(end, |at, event| expected.push((at, event)))
            .unwrap();
        while cut.now() < end {
            let next = cut.now().0 + random.between(1, 4 * SECOND);
            cut.run_until(SimTime(next).min(end), |at, event| found.push((at, event)))
                .unwrap();
            assert!(
                budget.is_none_or(|budget| cut.energy_used() <= budget),
                "seed {seed}"
            );
        }
        assert_eq!(found, expected, "seed {seed}");
        assert_eq!(cut, whole, "seed {seed}");
        if unplugs {
            continue;
        }
        let worked = machines.iter().map(|&(id, power)| {
            let mut total = Energy::default();
            for (at, event) in &expected {
                if *event == Event::Started(id) {
                    let time = (end.0 - at.0).min(10 * SECOND);
                    let energy = SimDuration::from_nanos(time).map(|time| power.during(time));
                    total = total.checked_add(energy.unwrap_or_default()).unwrap();
                }
            }
            total
        });
        // Pris au réacteur + charges de départ = cycles + charges finales.
        let sum = |energies: &mut dyn Iterator<Item = Energy>| energies.map(Energy::picojoules).sum::<u128>();
        let given = whole.energy_used().picojoules() + sum(&mut batteries.iter().map(|(_, charge)| *charge));
        let left = sum(&mut batteries.iter().map(|(id, _)| whole.battery(*id).unwrap().charge));
        assert_eq!(given, sum(&mut worked.into_iter()) + left, "seed {seed}");
    }
}

/// Un service ne touche à aucun stock. Il se comporte comme une machine qui prend puis rend
/// un jeton dont elle dispose toujours : même dates, mêmes causes d'arrêt, même énergie.
#[test]
fn a_service_runs_like_a_machine_with_its_own_token() {
    let play = |token: bool| {
        let mut ship = ship(Some(100));
        let battery = ship.battery(3_000, 500, 30, 2);
        let token = if token {
            vec![(ResourceId(2), 1)]
        } else {
            Vec::new()
        };
        ship.engine
            .stores_mut()
            .open(ship.hold, ResourceId(2), 9, 3)
            .unwrap();
        let mut service = |power, seconds, priority| {
            let recipe = Recipe {
                inputs: token.clone(),
                outputs: token.clone(),
                duration: SimDuration::from_secs(seconds).unwrap(),
                power: watts(power),
                heat: None,
            };
            let id = ship.engine.add_machine(recipe, ship.hold, ship.hold);
            ship.engine.set_priority(id, priority).unwrap();
            id
        };
        let (light, heater, pump) = (service(20, 60, 0), service(50, 7, 3), service(90, 5, 4));
        ship.engine.set_battery(pump, Some(battery)).unwrap();
        ship.machine(40, 1);
        ship.submit(
            33,
            Command::SetPowerLimit {
                limit: Some(watts(65)),
            },
        );
        ship.submit(200, Command::SetMachine(light, false));
        ship.submit(300, Command::SetPowerLimit { limit: None });
        // La batterie se remplit parfois entre deux secondes : les dates restent en nanosecondes.
        let mut events = Vec::new();
        ship.engine
            .run_until(SimTime(600 * SECOND), |at, event| events.push((at, event)))
            .unwrap();
        let energy = ship.engine.energy_used();
        (events, energy, [light, heater, pump])
    };
    let (events, energy, services) = play(false);
    assert_eq!((events.clone(), energy, services), play(true));
    for id in services {
        assert!(events.iter().any(|(_, event)| *event == Event::Finished(id)));
    }
    let short =
        |event: &Event| matches!(event, Event::Blocked(id, Blocked::Power { .. }) if *id == services[1]);
    assert!(events.iter().any(|(_, event)| short(event)));
}

/// Sans stock, sans puissance et sans chaleur, une recette est un oubli : elle reste refusée.
#[test]
fn a_recipe_that_does_nothing_is_refused() {
    let mut ship = ship(None);
    let mut add = |heat| {
        let recipe = Recipe {
            inputs: Vec::new(),
            outputs: Vec::new(),
            duration: SimDuration::from_secs(10).unwrap(),
            power: Power::default(),
            heat,
        };
        ship.engine.add_machine(recipe, ship.hold, ship.hold)
    };
    let (idle, cold, warm) = (add(None), add(Some(Power::default())), add(Some(watts(5))));
    let events = ship.run(10);
    for id in [idle, cold] {
        let refused = Event::Blocked(id, Blocked::Stores(Refusal::ZeroAmount));
        assert!(events.contains(&(0, refused)), "{events:?}");
    }
    assert!(events.contains(&(10, Event::Finished(warm))));
}
