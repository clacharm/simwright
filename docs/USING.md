# Using Simwright

This guide is for people and coding agents who **use** the engine. It is meant to be enough: you should not need to read the source code. Every Rust example below is compiled and run by the tests.

- Exact signatures of everything public: `docs/API.md`, generated from the code.
- Details of one function: its documentation comment, shown by your editor or by `cargo doc --open` (in French).

## Install

Add one dependency, pinned to a commit:

```toml
[dependencies]
simwright = { git = "https://github.com/clacharm/simwright", rev = "<full commit id>" }
```

Read this guide at that same commit: the API still changes. If you use `cargo-deny`, add the repository to `allow-git`.

## Find what you need

| You want to | Use |
|---|---|
| Advance time, pause, step, change speed | `engine::Engine` |
| Run something at a regular interval | `Engine::register`, then react to `Event::Tick` |
| Do something once, at a given date | `Engine::schedule`, then react to `Event::Due` |
| Store things, reserve them, move them | `resources::Stores`, or `Engine::stores_mut` |
| Make things with machines | `industry::Recipe` and `Engine::add_machine` |
| Share one power source between machines and recharges | `Engine::set_power_limit` and `Engine::set_recharge_priority` |
| Run machines on a battery | `industry::Battery` and `Engine::set_battery` |
| Warn when a stock or a battery is low | `Engine::add_alarm`, then react to `Event::LevelLow` |
| Show a gauge, with the time that is left | `Engine::stock_gauge` and `Engine::battery` |
| Heat machines up and cool them | `industry::Circuit` and `Engine::set_circuit` |
| Wear machines out and maintain them | `industry::Maintenance` and `Engine::set_maintenance` |
| Receive goods at random dates | `Engine::add_source` |
| Let a player or a captain act on late information | `Engine::add_observer`, `Command::Observe` and `Engine::known` |
| Sell and buy at a price that depends on the stock | `Engine::add_market`, `Engine::quote` and `Command::Trade` |
| Draw at random in your own rules | `engine::Random` |
| Save a game and load it again | `persistence::{save, load, write_file}` |
| Record a game and replay it | `replay::{Recorder, Journal}` |
| Describe resources and recipes in files | `content::Catalog` |
| Describe the start of a simulation in a file | `scenario::Scenario` |
| Compute with mass, power or energy | `units::{Mass, Power, Energy}` |
| Show texts in several languages | `localization::Translations` |

**Not available yet:** dates and objectives in scenarios, transport, money, agents, heat, net requirements of an order. Do not look for them in the code, and do not assume they exist. The roadmap is in the README.

## Rules to know

1. **The application owns the world.** The engine keeps the time, the stocks and the machines, and tells you what happened. Your own rules and state stay on your side.
2. **Nothing is half done.** An operation that returns an error has changed nothing.
3. **No rounding.** Amounts are whole numbers. A conversion that would lose something returns `None`.
4. **Same inputs, same results.** Do not read the system clock, and do not loop over a `HashMap`, in code that changes the world.
5. **Errors are values.** Match on them. To show one to a user, translate its `key()`.

## Advance time

`SimTime` is a date and `SimDuration` a length, both in nanoseconds. Date 0 is the start. The first tick comes after one full period, and the target date is included.

```rust
use simwright::engine::{Command, Engine, Event, SimDuration, SimTime, SystemId};

const SECOND: u64 = 1_000_000_000;
const PUMP: SystemId = SystemId(1);

let mut engine = Engine::new(SimDuration::from_secs(1).unwrap()); // length of one manual step
engine.register(PUMP, SimDuration::from_secs(10).unwrap()).unwrap();

// A command needs a date later than now. At equal dates it runs before the ticks.
engine.submit(SimTime(20 * SECOND), Command::SetEnabled(PUMP, false)).unwrap();

let mut ticks = Vec::new();
engine.run_until(SimTime(30 * SECOND), |date, event| {
    if event == Event::Tick(PUMP) {
        ticks.push(date.0 / SECOND);
    }
}).unwrap();
assert_eq!(ticks, [10]);

// While paused, only `step` moves time.
engine.pause();
engine.step(|_, _| {}).unwrap();
assert_eq!(engine.now(), SimTime(31 * SECOND));
engine.resume();

// An appointment happens once, unless you cancel it.
let arrival = engine.schedule(SimTime(40 * SECOND)).unwrap();
assert!(engine.cancel(arrival));
```

In a real-time program, call `drive` with the time elapsed since your last call, instead of `run_until`. The speed is a fraction of two non-zero numbers:

```rust
use simwright::engine::{Engine, SimDuration, SimTime};
use std::{num::NonZeroU32, time::Duration};

let mut engine = Engine::new(SimDuration::from_secs(1).unwrap());
engine.set_speed(NonZeroU32::new(3).unwrap(), NonZeroU32::new(1).unwrap()); // three times faster
engine.drive(Duration::from_secs(2), |_, _| {}).unwrap();
assert_eq!(engine.now(), SimTime(6_000_000_000));
```

To read the state, use `now`, `is_paused` and `enabled`.

The closure cannot use the engine, which is already busy. Collect what you need, then act after the call.

## Store, reserve, transfer

An inventory accepts a resource once you `open` it with a capacity. For a job, reserve the inputs and the room for the outputs together, then `complete` or `release` it, once.

```rust
use simwright::resources::{Line, Refusal, ResourceId, Stores};

let (wood, chair) = (ResourceId(1), ResourceId(2));
let mut stores = Stores::default();
let (shelf, shop) = (stores.add_inventory().unwrap(), stores.add_inventory().unwrap());
stores.open(shelf, wood, 100, 5).unwrap(); // capacity 100, 5 in stock
stores.open(shelf, chair, 10, 0).unwrap();
stores.open(shop, chair, 10, 0).unwrap();

let inputs = [Line::new(shelf, wood, 4)];
let outputs = [Line::new(shelf, chair, 1)];
let job = stores.reserve(&inputs, &outputs).unwrap();

// Reserved wood is still there, but no longer free.
let balance = stores.balance(shelf, wood).unwrap();
assert_eq!((balance.total, balance.free()), (5, 1));
assert!(matches!(
    stores.reserve(&inputs, &outputs),
    Err(Refusal::NotEnoughStock { free: 1, .. })
));

stores.complete(job).unwrap();
stores.transfer(Line::new(shelf, chair, 1), shop).unwrap();
assert_eq!(stores.balance(shop, chair).unwrap().total, 1);
```

`check` tells you whether `reserve` would succeed, without changing anything. `holds` tells you whether an open job concerns exactly the given lines. To read the state, use `balance` (with `free` and `room`) and `pending`, the number of open jobs.

To share one capacity between all the resources of an inventory, such as a hold or a warehouse, use `limit_space`. By default one unit takes one space; `set_unit_space` changes it. What is promised already takes its space. Call `limit_space` again to change the space, and `set_capacity` to change the capacity of one resource: both refuse a value too small for what is there or promised. A capacity of zero closes an empty stock.

```rust
use simwright::resources::{Line, Refusal, ResourceId, Stores};

let (ore, ice) = (ResourceId(1), ResourceId(2));
let mut stores = Stores::default();
let (dock, hold) = (stores.add_inventory().unwrap(), stores.add_inventory().unwrap());
stores.open(dock, ore, 100, 50).unwrap();
stores.open(hold, ore, u64::MAX, 0).unwrap(); // no limit of its own
stores.open(hold, ice, u64::MAX, 4).unwrap();
stores.set_unit_space(hold, ice, 2).unwrap(); // one unit of ice takes two spaces
stores.limit_space(hold, 20).unwrap();
assert_eq!(stores.space(hold).unwrap().free(), 12);

assert_eq!(
    stores.transfer(Line::new(dock, ore, 15), hold),
    Err(Refusal::NotEnoughSpace { inventory: hold, needed: 15, free: 12 })
);
```

Room freed by the inputs does not count for the outputs: the inputs are still there during the job.

## Describe resources and recipes in files

You read the files yourself and give their name and text. Keys look like `space:name`, in lowercase ASCII. Without `quantum_mg`, a resource counts objects; with it, one unit of stock is that mass.

```rust
use simwright::{content::Catalog, units::Mass};

let text = r#"
schema_version = 1

[[resources]]
id = "mine:ore"
unit = "kilogram"
quantum_mg = 1_000_000

[[recipes]]
id = "mine:sort_ore"
duration_seconds = 60
power_w = 2000
inputs = [{ resource = "mine:ore", quantity = 10 }]
outputs = [{ resource = "mine:ore", quantity = 9 }]
"#;
let catalog = Catalog::load([("ore.toml", text)]).unwrap();
let id = catalog.resource_id("mine:ore").unwrap(); // give this to `Stores`
let ore = catalog.resource(id).unwrap();
assert_eq!(ore.amount_of(Mass::from_kilograms(6_000).unwrap()), Some(6_000));
assert_eq!(ore.amount_of(Mass::from_grams(1).unwrap()), None); // would need rounding

assert!(catalog.recipe("mine:sort_ore").is_some()); // give this to `add_machine`

// All the errors come at once, with their place.
let errors = Catalog::load([("bad.toml", "schema_version = 1\ncolour = 2")]).unwrap_err();
assert_eq!(errors[0].to_string(), "bad.toml:2: colour: unknown field");
```

To read a file format of your own, with the same errors, use `content::reader::Reader`:

```rust
use simwright::content::reader::{Reader, is_key};

/// Key and thrust of a ship.
fn read_ship(file: &str, text: &str) -> Result<(String, u64), Vec<simwright::content::Diagnostic>> {
    let mut problems = Vec::new();
    let mut reader = Reader::new(file, text, &mut problems);
    let ship = reader.root().and_then(|root| {
        reader.only(&root, "", &["schema_version", "id", "thrust_n"]);
        let id = reader.text(&root, 0, "", "id", is_key, "a key such as \"space:tug\"");
        let thrust = reader.number(&root, 0, "", "thrust_n", |value| (value > 0).then_some(value));
        Some((id?, thrust?))
    });
    ship.filter(|_| problems.is_empty()).ok_or(problems)
}

let text = "schema_version = 1\nid = \"space:tug\"\nthrust_n = 500";
assert_eq!(read_ship("tug.toml", text).unwrap().1, 500);
let errors = read_ship("tug.toml", &text.replace("500", "0")).unwrap_err();
assert_eq!(errors[0].to_string(), "tug.toml:3: thrust_n: expected a whole number within limits");
```

For a list of tables such as `[[dock]]`, use `tables`. It gives the place and the path of each table, to pass to the other functions:

```rust
use simwright::content::{Diagnostic, reader::Reader};

/// Mass and position of each dock.
fn read_docks(file: &str, text: &str) -> Result<Vec<(u64, [i64; 3])>, Vec<Diagnostic>> {
    let (mut problems, mut docks) = (Vec::new(), Vec::new());
    let mut reader = Reader::new(file, text, &mut problems);
    if let Some(root) = reader.root() {
        reader.only(&root, "", &["schema_version", "dock"]);
        reader.field(&root, 0, "", "dock"); // an error if there is no list at all
        for (at, path, dock) in reader.tables(&root, "", "dock") {
            reader.only(dock, &path, &["mass_kg", "position_km"]);
            let mass = reader.number(dock, at, &path, "mass_kg", Some);
            let position = reader.integers(dock, at, &path, "position_km", "three whole numbers");
            docks.extend(mass.zip(position));
        }
    }
    if problems.is_empty() { Ok(docks) } else { Err(problems) }
}

let text = "schema_version = 1\n[[dock]]\nmass_kg = 900\nposition_km = [1, -2, 3]";
assert_eq!(read_docks("docks.toml", text).unwrap(), [(900, [1, -2, 3])]);
let errors = read_docks("docks.toml", &text.replace("900", "-9").replace(", 3", "")).unwrap_err();
assert_eq!(errors[0].to_string(), "docks.toml:3: dock[0].mass_kg: expected a whole number within limits");
assert_eq!(errors[1].to_string(), "docks.toml:4: dock[0].position_km: expected three whole numbers");
```

| To | Use |
|---|---|
| Read the document and check `schema_version` | `root` |
| Refuse unknown fields | `only` |
| Read a required text, number or fixed-size list of signed numbers | `text`, `number`, `integers` |
| Read a required field of another type | `field`, then `integer` or `signed` for a number |
| Read an optional field | `table.get(name)`, then the function for its type if it is present |
| Read an optional list of tables | `tables` |
| Check a name or a `space:name` key | `is_name`, `is_key` |
| Add an error of your own | `report`, with the path from `join` |
| Know the file, or the line of a place | `file`, `line` |

The tables are those of the `toml` crate. To name their types in your own functions, depend on the same major version as the engine.

A recipe may use resources of another file. `power_w` is optional, and so is `heat_w`: see [Heat](#heat). With a power or a heat, `inputs` and `outputs` may both be absent, for a lighting or a heater. `resources` and `recipes` list every definition in the order of the keys. A `ResourceId` may change when the content changes. In your own files, save the keys, never these identifiers.

## Run machines

The engine has its own stocks. Prepare them with `stores_mut`, add machines, and advance the time: each machine starts as soon as it has its inputs, the room for its outputs and its power. It starts again by itself.

```rust
use simwright::engine::{Command, Engine, Event, SimDuration, SimTime};
use simwright::industry::{Blocked, Recipe, Status};
use simwright::resources::{Refusal, ResourceId};
use simwright::units::{Energy, Power};

let (wood, chair) = (ResourceId(1), ResourceId(2));
let mut engine = Engine::new(SimDuration::from_secs(1).unwrap());
let stores = engine.stores_mut();
let shelf = stores.add_inventory().unwrap();
stores.open(shelf, wood, 100, 10).unwrap();
stores.open(shelf, chair, 100, 0).unwrap();

let recipe = Recipe {
    inputs: vec![(wood, 4)],
    outputs: vec![(chair, 1)],
    duration: SimDuration::from_secs(10).unwrap(),
    power: Power::from_watts(500).unwrap(),
    heat: None,
};
engine.set_power_limit(Power::from_watts(800)); // shared by all machines; `None` means no limit
let saw = engine.add_machine(recipe, shelf, shelf); // takes from, puts into

let mut finished = 0;
engine.run_until(SimTime(60_000_000_000), |_, event| {
    if event == Event::Finished(saw) {
        finished += 1;
    }
}).unwrap();

assert_eq!(finished, 2);
assert_eq!(engine.stores().balance(shelf, wood).unwrap().total, 2);
assert_eq!(engine.energy_used(), Energy::from_joules(10_000));
assert!(matches!(
    engine.machine(saw),
    Some(Status::Blocked(Blocked::Stores(Refusal::NotEnoughStock { .. })))
));

// Stop it later. A cycle in progress always ends.
engine.submit(SimTime(70_000_000_000), Command::SetMachine(saw, false)).unwrap();
```

- At one date, the order is: heat alerts, cycles that end, random deliveries, appointments, commands, periodic systems, then cycles that start. Machines go by priority, the smallest number first, then in the order you added them: the first one gets the last piece.
- Inputs are reserved at the start and leave the stock at the end, when the outputs appear.
- `Event::Blocked` comes once for each cause. A new delivery or a finished cycle wakes the machine by itself.
- During the simulation, move goods with `Command::Transfer`: it is dated, so a replay gives the same result. It answers with `Event::Transferred` or `Event::Refused`. For several goods at once, or an exchange, use `Command::TransferAll(vec![(line, to), ...])`: all the moves are done in the order given, or none. Each one may use the space freed by the ones before it, so unload first. `Stores::transfer_all` does the same between two runs.
- `set_cycles(machine, Some(8))` makes a machine stop after 8 more cycles; its status is then `Done`.
- To change the orders during the simulation, send `Command::SetPriority(machine, 2)` or `Command::SetCycles { machine, cycles: Some(8) }`. They are dated, and a cycle in progress always ends. They answer with `Event::PriorityChanged` or `Event::CyclesChanged`. Every machine starts with priority 0; `set_priority` changes it before the start.
- To give a machine other work, send `Command::SetRecipe { machine, recipe, from, to }`. It is dated and answers with `Event::RecipeChanged`. A cycle in progress ends as planned, with its own products and places, then the new recipe is used. The machine stays the same: its wear, battery, priority and number of cycles are kept. So a robot that goes from one ore to another is one machine, not one for each ore. Keep the recipes ready on your side, for example from `Catalog::recipe`. `set_recipe` does the same between two runs.
- By default, a blocked machine keeps nothing: a machine that comes after it may take the pieces it waits for. `set_keep_inputs(machine, true)`, or the dated `Command::SetKeepInputs(machine, true)`, makes it keep the free inputs that its next cycle consumes. The event is `Event::KeepInputsChanged`.
  - It keeps them only from the machines that come after it, and only while it is blocked: not during a cycle, and not when it is stopped. Two machines never block each other this way.
  - What the cycle gives back to the same inventory, such as a tool, is not kept.
  - Nothing is reserved in `Stores`: `balance` still counts these pieces as free, and a transfer may take them.
  - If a piece never arrives, the others stay kept. Turn the setting off to release them.
- For a lighting, a heater or any other constant load, leave `inputs` and `outputs` empty and give a power: the machine takes its power and gives its heat, and touches no stock. It follows the same rules as the others, such as priority, battery and `Blocked::Power`. The load is there only while a cycle runs: choose a duration as long as the delay you accept after `Command::SetMachine(machine, false)`, because each cycle costs two events. Without stock, power or heat, a recipe is refused: `Blocked::Stores(Refusal::ZeroAmount)`.
- To share one tool or one worker between machines, make it a resource: each recipe takes 1 and gives 1 back. Give it a capacity of one more than the number you own, because the tool is still there while its return is promised.
- `set_energy_budget` limits the total energy since the start. A cycle starts only if the whole cycle fits. `power_used` gives the power taken now.

### Batteries

A machine, or a group of machines, can run on a battery instead of the common supply: a robot away from its ship, for example.

```rust
use simwright::engine::{Command, Engine, Event, SimDuration, SimTime};
use simwright::industry::{Battery, Blocked, Recipe, Status};
use simwright::resources::ResourceId;
use simwright::units::{Energy, Power};

const SECOND: u64 = 1_000_000_000;
let ore = ResourceId(1);
let mut engine = Engine::new(SimDuration::from_secs(1).unwrap());
let hold = engine.stores_mut().add_inventory().unwrap();
engine.stores_mut().open(hold, ore, 100, 0).unwrap();
let dig = Recipe {
    inputs: vec![],
    outputs: vec![(ore, 1)],
    duration: SimDuration::from_secs(10).unwrap(),
    power: Power::from_watts(100).unwrap(), // 1,000 J for each cycle
    heat: None,
};
let robot = engine.add_machine(dig, hold, hold);
let battery = engine.add_battery(Battery {
    capacity: Energy::from_joules(2_500),
    charge: Energy::from_joules(2_500),
    recharge: Power::default(), // not plugged in
});
engine.set_battery(robot, Some(battery)).unwrap(); // `None`: back to the common supply

// Two cycles, then 500 J are left: not enough for a third one.
engine.run_until(SimTime(30 * SECOND), |_, _| {}).unwrap();
assert!(matches!(engine.machine(robot), Some(Status::Blocked(Blocked::Battery { .. }))));
assert_eq!(engine.battery(battery).unwrap().charge, Energy::from_joules(500));

// Plugged in at 40 s with 50 W, it has the missing 500 J at 50 s, and starts by itself.
let plug = Command::SetRecharge(battery, Power::from_watts(50).unwrap());
engine.submit(SimTime(40 * SECOND), plug).unwrap();
let mut started = None;
engine.run_until(SimTime(55 * SECOND), |at, event| {
    if event == Event::Started(robot) {
        started = Some(at);
    }
}).unwrap();
assert_eq!(started, Some(SimTime(50 * SECOND)));
```

- A cycle starts only if the battery already holds all its energy, so a machine never runs dry during a cycle. The energy that a recharge would bring during the cycle does not count. A cycle larger than the battery never starts.
- `battery` gives the capacity, the charge, the part reserved by the cycles in progress and the recharge power; `free()` gives what is left for new cycles. The values are exact at any date, and `Power::time_for` gives the time needed to supply an energy.
- `Command::SetRecharge` is dated and answers with `Event::RechargeChanged`. A power of zero unplugs the battery. `set_recharge` does the same between two runs. A battery can recharge while its machines work, and a full one takes no more than it gives.
- A machine on a battery does not depend on `set_power_limit` or `set_energy_budget`, and `power_used` and `energy_used` do not count it. They count the recharge, if it is taken from the common power.
- By default, the recharge has its own source and is not taken from the common power. To take it from the same reactor as the machines, see [One reactor for machines and batteries](#one-reactor-for-machines-and-batteries).
- Machines that share a battery start by priority, as usual, but nothing is kept for a machine that waits: small cycles may keep a larger one waiting. Give each robot its own battery to avoid this.
- `set_battery` applies to the next cycles. A cycle in progress keeps its source. `Command::SetBattery { machine, battery }` does the same at a date, with `Event::BatteryChanged`.
- `set_battery_capacity`, or the dated `Command::SetBatteryCapacity(battery, capacity)`, changes the size of a battery. The charge that no longer fits is lost. The energy promised to the cycles in progress is always kept, so the capacity can be larger than requested: `Event::BatteryCapacityChanged` gives the real one.

### Gauges and alarms

An alarm watches a stock or a battery and tells when its level goes below a threshold, and when it is back. A gauge gives the level, the flows and the time that is left, without moving time.

```rust
use simwright::engine::{Alarm, Command, Engine, Event, SimDuration, SimTime};
use simwright::industry::Recipe;
use simwright::resources::ResourceId;
use simwright::units::Power;

const SECOND: u64 = 1_000_000_000;
let air = ResourceId(1);
let mut engine = Engine::new(SimDuration::from_secs(1).unwrap());
let tank = engine.stores_mut().add_inventory().unwrap();
engine.stores_mut().open(tank, air, 100, 40).unwrap();
let crew = Recipe {
    inputs: vec![(air, 6)], // for one minute
    outputs: vec![],
    duration: SimDuration::from_secs(60).unwrap(),
    power: Power::default(),
    heat: None,
};
engine.add_machine(crew, tank, tank);
let alarm = engine.add_alarm(Alarm::Stock { place: tank, resource: air, below: 20 }).unwrap(); // 20 %

// A larger tank arrives: the threshold follows.
let larger = Command::SetCapacity { place: tank, resource: air, capacity: 150 };
engine.submit(SimTime(100 * SECOND), larger).unwrap();
let threshold = Alarm::Stock { place: tank, resource: air, below: 30 };
engine.submit(SimTime(100 * SECOND), Command::SetAlarm(alarm, threshold)).unwrap();

let mut warned = None;
engine.run_until(SimTime(130 * SECOND), |at, event| {
    if event == Event::LevelLow(alarm, true) {
        warned = Some(at);
    }
}).unwrap();
assert_eq!(warned, Some(SimTime(120 * SECOND))); // 28 left
assert!(engine.alarm(alarm).unwrap().low);

let gauge = engine.stock_gauge(tank, air).unwrap();
assert_eq!(gauge.balance.total, 28);
assert_eq!(gauge.leaving, 100_000_000); // 0.1 unit per second, in billionths
assert_eq!(gauge.time_to_empty(), SimDuration::from_secs(280)); // an estimate
assert_eq!(gauge.time_to_full(), None); // it does not go up
```

- `Event::LevelLow(alarm, true)` comes when the level goes below the threshold, and `false` when it reaches it again. The date is exact, also for a battery between two cycles. It is the last event of its date, after the cycles that start. What goes below and comes back at the same date gives nothing.
- A level that is already low when you add the alarm gives no event: read `alarm`. The level is the total, reserved quantities included.
- A threshold is a quantity, not a percentage. Change it with the capacity: `Command::SetAlarm` answers with `Event::AlarmChanged`, and `set_alarm` does the same between two runs. A threshold of zero never warns.
- Every alarm is read again at each change of the world. Keep a few dozen of them, not one for each object.
- `Command::SetCapacity` and `Command::LimitSpace { place, capacity }` are the dated forms of `set_capacity` and `limit_space`. They answer with `Event::CapacityChanged` or `Event::SpaceChanged`, or with `Event::Refused` if the contents do not fit at that date.
- **The flows of a stock, and its time left, are estimates.** A stock changes only when a cycle ends. `stock_gauge` spreads each cycle in progress over its duration, and does not know about transfers, deliveries, trades or blocked machines. Tell the player that it is an estimate. It reads all the machines: use it for the display.
- For a battery, `BatteryState` gives `received` and `drawn`, and its own `time_to_empty` and `time_to_full`. They are exact as long as no cycle starts or ends and no command changes the recharge.
- For the progress of a cycle, use `since` and `until` of `Status::Running`, and `now`.

### One reactor for machines and batteries

`set_recharge_priority(battery, Some(rank))` takes the recharge of a battery from the common power. Machines and recharges are then served by rank, the smallest number first.

```rust
use simwright::engine::{Command, Engine, Event, SimDuration, SimTime};
use simwright::industry::{Battery, Recipe};
use simwright::resources::ResourceId;
use simwright::units::{Energy, Power};

const SECOND: u64 = 1_000_000_000;
let watts = |value| Power::from_watts(value).unwrap();
let metal = ResourceId(1);
let mut engine = Engine::new(SimDuration::from_secs(1).unwrap());
let hold = engine.stores_mut().add_inventory().unwrap();
engine.stores_mut().open(hold, metal, 100, 0).unwrap();
engine.set_power_limit(Some(watts(1_000))); // the reactor
let refinery = engine.add_machine(Recipe {
    inputs: vec![],
    outputs: vec![(metal, 1)],
    duration: SimDuration::from_secs(10).unwrap(),
    power: watts(600),
    heat: None,
}, hold, hold);
engine.set_priority(refinery, 2).unwrap();
let robot = engine.add_battery(Battery {
    capacity: Energy::from_joules(10_000),
    charge: Energy::default(),
    recharge: watts(500), // at most
});
engine.set_recharge_priority(robot, Some(1)).unwrap(); // before the refinery

// 500 W are left: the refinery waits until the battery is full.
let mut started = None;
engine.run_until(SimTime(25 * SECOND), |at, event| {
    if event == Event::Started(refinery) {
        started = Some(at);
    }
}).unwrap();
assert_eq!(started, Some(SimTime(20 * SECOND)));

// The reactor gets weaker: the cycle still ends.
let weaker = Command::SetPowerLimit { limit: Some(watts(300)) };
engine.submit(SimTime(26 * SECOND), weaker).unwrap();
engine.run_until(SimTime(27 * SECOND), |_, _| {}).unwrap();
assert_eq!(engine.power_used(), watts(600));
```

- At equal rank, machines go before recharges. Among batteries of the same rank, the first one added goes first.
- **A recharge can be reduced at any time, a cycle never.** A recharge takes what is left at its rank, even if it is less than requested, and gives it back as soon as a machine of a smaller or equal rank can start. A machine that waits for power does not hold any.
- `battery` gives the power requested (`recharge`), the power really `received` and the `priority`. A full battery takes only what its own machines use, and leaves the rest at the exact date when it is full.
- `Command::SetPowerLimit { limit }` is dated and answers with `Event::PowerLimitChanged`. When the limit goes down, recharges are reduced at once and cycles in progress end, so `power_used` can be above the limit until then.
- `Command::SetRechargePriority { battery, priority }` is dated too, with `Event::RechargePriorityChanged`. `None` gives the battery its own source again.
- `power_used` and `energy_used` count these recharges, and `set_energy_budget` limits them: they stop when the budget is spent.

### Heat

Machines can share a heat circuit: their cycles pour heat into it, and its radiators take the heat away. Each machine has its own limit, so the drill stops long before the life support.

```rust
use simwright::engine::{Command, Engine, Event, SimDuration, SimTime};
use simwright::industry::{Blocked, Circuit, CoolingStep, HeatLink, Recipe};
use simwright::resources::ResourceId;
use simwright::units::{Energy, Power};

const SECOND: u64 = 1_000_000_000;
let watts = |value| Power::from_watts(value).unwrap();
let ore = ResourceId(1);
let mut engine = Engine::new(SimDuration::from_secs(1).unwrap());
let hold = engine.stores_mut().add_inventory().unwrap();
engine.stores_mut().open(hold, ore, 100, 0).unwrap();
let drill = engine.add_machine(Recipe {
    inputs: vec![],
    outputs: vec![(ore, 1)],
    duration: SimDuration::from_secs(10).unwrap(),
    power: watts(1_500),
    heat: None, // all the power becomes heat
}, hold, hold);

let two_wings = vec![CoolingStep { from: Energy::from_joules(0), power: watts(1_000) }];
let one_wing = vec![CoolingStep { from: Energy::from_joules(0), power: watts(500) }];
let circuit = engine.add_circuit(Circuit {
    heat: Energy::default(), // cold
    load: Power::default(),  // heat from anything that is not a machine
    cooling: two_wings,
    alert: Some(Energy::from_joules(6_000)),
}).unwrap();
let limit = Some(Energy::from_joules(5_000)); // `None`: it never stops for heat
engine.set_circuit(drill, Some(HeatLink { circuit, limit })).unwrap();

// A wing is lost during the first cycle.
engine.submit(SimTime(5 * SECOND), Command::SetCooling { circuit, cooling: one_wing }).unwrap();
let mut log = Vec::new();
engine.run_until(SimTime(15 * SECOND), |at, event| log.push((at.0 / SECOND, event))).unwrap();
assert!(log.contains(&(8, Event::Overheated(circuit))));
assert!(log.contains(&(10, Event::Finished(drill)))); // a cycle always ends
assert!(log.iter().any(|(at, event)| *at == 10 && matches!(event, Event::Blocked(_, Blocked::Heat { .. }))));
assert!(log.contains(&(13, Event::Cooled(circuit))));
assert!(log.contains(&(15, Event::Started(drill)))); // cold enough: 5,000 J
```

- The engine counts heat in joules above a cold state that you choose. For a temperature, divide by the heat capacity of your circuit, in J/K, and add the cold temperature.
- **A cycle in progress always ends**, so the heat can go above the limit of a machine until then. Keep the cycles of hot machines short. Above its limit, a machine does not start a cycle; it starts by itself as soon as the heat is back at the limit.
- `cooling` is a table: from this heat, this power is taken away. Compute it from your own law, such as radiation in space or exchange with water, with as many steps as you need. The heats must increase and the powers must not decrease: `is_cooling` checks it. Below the first step, nothing is taken away.
- When the power received lies between two steps, the heat stays exactly at the boundary. `circuit` gives the heat, the power received from machines (`produced`) and from elsewhere (`load`), and the power `evacuated`. `is_hot` tells whether the heat is above the alert.
- `Event::Overheated` and `Event::Cooled` come when the heat goes above `alert` and when it is no longer above. A circuit that is already hot when you add it gives no event.
- A recipe may give another heat than its power with `heat: Some(power)`, or `heat_w` in a content file: less when the energy leaves with the product, more when the reaction itself gives heat.
- `Command::SetHeatLoad(circuit, power)` sets the heat of an engine, a crew or the sun, with `Event::HeatLoadChanged`. `Command::SetCooling` answers with `Event::CoolingChanged`. `set_heat_load` and `set_cooling` do the same between two runs.
- A maintenance can start even when the circuit is too hot, because it may be the repair of the radiators. Its recipe also gives heat.
- `set_circuit` applies to the next cycles. Circuits do not exchange heat with each other.

### Wear and maintenance

A machine can wear out: one unit for each finished cycle. At the limit it stops, and waits for a maintenance. There is no random failure: the same game gives the same dates.

```rust
use std::num::NonZeroU64;
use simwright::engine::{Command, Engine, Event, SimDuration, SimTime};
use simwright::industry::{Blocked, Maintenance, Recipe};
use simwright::resources::ResourceId;
use simwright::units::Power;

const SECOND: u64 = 1_000_000_000;
let (ore, part) = (ResourceId(1), ResourceId(2));
let mut engine = Engine::new(SimDuration::from_secs(1).unwrap());
let hold = engine.stores_mut().add_inventory().unwrap();
engine.stores_mut().open(hold, ore, 100, 0).unwrap();
engine.stores_mut().open(hold, part, 100, 2).unwrap();
let dig = Recipe {
    inputs: vec![],
    outputs: vec![(ore, 1)],
    duration: SimDuration::from_secs(10).unwrap(),
    power: Power::default(),
    heat: None,
};
let repair = Recipe {
    inputs: vec![(part, 2)],
    outputs: vec![], // or what is left of the old parts
    duration: SimDuration::from_secs(30).unwrap(),
    power: Power::default(),
    heat: None,
};
let drill = engine.add_machine(dig, hold, hold);
engine.set_maintenance(drill, Some(Maintenance {
    limit: NonZeroU64::new(3).unwrap(),
    wear: 0, // a new machine
    recipe: repair,
    repair: None, // or a longer recipe, used when the machine is already worn out
    from: hold,
    to: hold,
})).unwrap();

engine.submit(SimTime(40 * SECOND), Command::Maintain(drill)).unwrap();
let mut log = Vec::new();
engine.run_until(SimTime(70 * SECOND), |at, event| log.push((at.0 / SECOND, event))).unwrap();
assert!(log.contains(&(30, Event::Blocked(drill, Blocked::Worn)))); // three cycles are done
assert!(log.contains(&(40, Event::MaintenanceStarted(drill))));
assert!(log.contains(&(70, Event::MaintenanceFinished(drill))));
assert!(log.contains(&(70, Event::Started(drill))));
assert_eq!(engine.wear(drill).unwrap().cycles, 0);
```

- A worn machine finishes its cycle and keeps its products. It then gives `Event::Blocked` with `Blocked::Worn`, once.
- `Command::Maintain` is a request: the maintenance starts after the cycle in progress, as soon as the parts, the room and the energy are there. If something is missing, the machine is blocked with the usual cause, and starts by itself later. A request made twice counts once.
- You may ask before the limit. The wear goes back to zero in the same way.
- With `repair`, a maintenance that starts once the limit is reached uses this other recipe: longer, or with more parts. The choice is made when the maintenance starts, so a request made during the last cycle before the limit is a repair.
- A stopped machine, or one whose cycles are finished, can be maintained. It does not start working again.
- During a maintenance, the status is `Status::Maintenance`. It uses the same supply as the machine, common or battery, and does not count in `set_cycles`.
- The recipe of a maintenance may come from a catalogue, like any other. Like any recipe, it needs an input, an output, a power or a heat.
- `wear` gives the cycles since the last maintenance and the limit, `None` for a machine that does not wear out. `set_maintenance` starts again from the `wear` you give, and is refused during a maintenance.
- To repair without waiting for a player, react to `Blocked::Worn`, or plan the command in advance.

## Random deliveries

A source brings goods into the world at random dates: a ship that calls at a station, for example. The dates and the goods depend only on its seed, so the same game always gets the same deliveries.

```rust
use simwright::engine::{Engine, Event, Lot, Random, SimDuration, SimTime, Source};
use simwright::resources::ResourceId;

const HOUR: u64 = 3_600;
let (ice, parts) = (ResourceId(1), ResourceId(2));
let mut engine = Engine::new(SimDuration::from_secs(1).unwrap());
let dock = engine.stores_mut().add_inventory().unwrap();
engine.stores_mut().open(dock, ice, 100_000, 0).unwrap();
engine.stores_mut().open(dock, parts, 1_000, 0).unwrap();

let source = engine.add_source(Source {
    random: Random::named(42, "station:dock"), // the seed of the game, and a name of its own
    shortest: SimDuration::from_secs(20 * HOUR).unwrap(),
    longest: SimDuration::from_secs(60 * HOUR).unwrap(),
    to: dock,
    lots: vec![
        Lot { resource: ice, least: 5_000, most: 15_000, weight: 3 },
        Lot { resource: parts, least: 100, most: 500, weight: 1 },
    ],
}).unwrap();

let next = engine.source(source).unwrap().next.unwrap(); // you may announce it
let mut arrivals = Vec::new();
engine.run_until(next, |at, event| {
    if let Event::Arrived { resource, delivered, lost, .. } = event {
        arrivals.push((at, resource, delivered, lost));
    }
}).unwrap();
assert_eq!(arrivals.len(), 1);
assert_eq!(arrivals[0].0, next);
```

- Each arrival brings one lot. A lot of weight 3 comes three times as often as a lot of weight 1. The quantity is between `least` and `most`, both included, in units of stock. The first arrival comes after one full delay.
- What does not fit is lost: `Event::Arrived` gives the quantity `delivered` and the quantity `lost`. `Stores::room_for` tells how much would still fit, and `Stores::deliver` brings goods in the same way between two runs.
- Arrivals come after the cycles that end and before the commands of the same date, so a transfer can use them at once. They wake the machines that wait for them.
- `Command::SetSource(source, false)` stops a source and `true` starts it again, with `Event::SourceChanged`. `set_source` does the same between two runs. The calendar and the draws go on during the stop: what should have arrived is cancelled, and the later arrivals do not change.
- Add the sources before you create a `Recorder`. `add_source` refuses a description that makes no sense, or a resource that the inventory does not accept.

`Random` is also there for your own rules, such as an accident or a discovery: `between(1, 6)` rolls a dice, and `next_number` gives a whole number on 64 bits. Use one `Random` for each purpose, with `Random::named(seed, "purpose")`: one more draw somewhere then changes nothing elsewhere. It implements the `serde` traits: keep it in your own state and save it with the game. Draw only in reaction to the events and dates of the engine, never for the display. It is not made for secrets.

## Markets

A market exchanges one resource against money. Money is a resource like the others, in an inventory that serves as a till: the engine moves it, saves it and replays it without creating or losing any. A balance is never negative, so debts and due dates stay in your application.

```rust
use simwright::engine::{
    Command, Engine, Event, Market, PriceStep, Prices, Shortfall, Side, SimDuration, SimTime, Trade,
};
use simwright::resources::ResourceId;

let (iron, credit) = (ResourceId(1), ResourceId(2)); // iron in kilograms
let mut engine = Engine::new(SimDuration::from_secs(1).unwrap());
let stores = engine.stores_mut();
let dock = stores.add_inventory().unwrap();
stores.open(dock, iron, 20_000, 5_000).unwrap();
stores.open(dock, credit, u64::MAX, 50_000).unwrap();
let ship = stores.add_inventory().unwrap();
stores.open(ship, iron, 20_000, 18_000).unwrap();
stores.open(ship, credit, u64::MAX, 0).unwrap();

let market = engine.add_market(Market {
    place: dock,
    resource: iron,
    till: dock,
    money: credit,
    lot: 1_000.try_into().unwrap(), // prices are for 1,000 kg
    prices: Prices {
        // The fuller the dock, the less it pays.
        buys: vec![PriceStep { from: 0, price: 120 }, PriceStep { from: 10_000, price: 90 }],
        sells: vec![PriceStep { from: 0, price: 130 }, PriceStep { from: 10_000, price: 100 }],
    },
}).unwrap();

let sale = Trade {
    market,
    side: Side::Sell,
    amount: 18_000,
    limit: Some(80), // the lowest price you accept
    goods: ship,
    purse: ship,
    whole: false,
};
let quote = engine.quote(&sale).unwrap(); // nothing is committed
// 15 t fit: 5 t at 120, then 10 t at 90.
assert_eq!((quote.amount, quote.total), (15_000, 1_500));
assert_eq!(quote.shortfall, Some(Shortfall::Room));

engine.submit(SimTime(1), Command::Trade(sale)).unwrap();
let mut answer = None;
engine.run_until(SimTime(1), |_, event| {
    if let Event::Traded(_, quote) = event {
        answer = Some(quote);
    }
}).unwrap();
assert_eq!(answer, Some(quote));
assert_eq!(engine.market(market).unwrap().price(Side::Sell, 20_000), Some(90));
```

- The goods and the money move together, or nothing moves. `Event::Traded` always answers, even when nothing could be exchanged, with the quantity, the total and the first cause that stopped the trade: `Shortfall::Stock`, `Room`, `Money`, `MoneyRoom` or `Price`.
- A step applies from a stock of the market, and counts the pieces reserved by machines. A large trade goes through several steps, and each unit has the price of its own step. Below the first step, the market makes no offer. An empty list means that it does not buy, or does not sell.
- Prices never rise with the stock, and the market never pays more than it asks at the same stock: `add_market` and `set_prices` refuse anything else. `Prices::is_consistent` checks it in advance.
- The total is rounded once, in favour of the market. Selling then buying back, or splitting a sale, never earns anything. A very small sale may bring nothing: show the quote first.
- `whole: true` exchanges the full quantity or nothing. `limit: None` accepts any price.
- A quote is exact for the present state. A dated trade is calculated at its date, so its result can be different: `limit` protects the client.
- Two trades at the same date are served in the order of `submit`.
- The client cannot use the place or the till of the market as its own.
- `Command::SetPrices { market, prices }` changes the prices at a date, with `Event::PricesChanged`. `market` gives the current description, and `price` the price of the next unit at any stock, to draw a curve.
- To make a station consume its stock, add a machine whose recipe has inputs and no output.

## Late information

An observer stands for someone who knows things: the player, a captain, a foreman. An observation is a photo of a market, a stock or a machine. It leaves at one date, arrives later, and shows the world as it was when it left.

```rust
use simwright::engine::{Command, Engine, Event, Facts, SimDuration, SimTime, Subject};
use simwright::resources::{Line, ResourceId};

const SECOND: u64 = 1_000_000_000;
let ice = ResourceId(1);
let mut engine = Engine::new(SimDuration::from_secs(1).unwrap());
let stores = engine.stores_mut();
let station = stores.add_inventory().unwrap();
let tanker = stores.add_inventory().unwrap();
stores.open(station, ice, 100, 10).unwrap();
stores.open(tanker, ice, 100, 90).unwrap();

let captain = engine.add_observer();
let subject = Subject::Stock { place: station, resource: ice };
engine.submit(SimTime(SECOND), Command::Observe {
    observer: captain,
    subject,
    delay: SimDuration::from_secs(600), // you compute it, from the distance for example
}).unwrap();
// Meanwhile, a tanker fills the station.
engine.submit(SimTime(300 * SECOND), Command::Transfer(Line::new(tanker, ice, 90), station)).unwrap();

engine.run_until(SimTime(600 * SECOND), |_, _| {}).unwrap();
assert!(engine.known(captain, subject).is_none()); // nothing received yet

engine.run_until(SimTime(700 * SECOND), |_, _| {}).unwrap();
let known = engine.known(captain, subject).unwrap();
assert_eq!(known.facts, Facts::Stock { total: 10, free: 10, room: 90 }); // out of date
let age = engine.now().0 - known.sent.0;
assert_eq!(age, 699 * SECOND);
```

- The engine only carries facts that were exact when they left. Rumours, lies and secrets belong to your application.
- `Event::Observed { observation, latest }` signals each reception, before the commands of the same date. An observer keeps one observation for each subject, the last one sent. If an older message arrives after a newer one, `latest` is false and nothing is replaced. To draw a curve, keep the events yourself.
- `known` reads what an observer knows about one subject, and `observations` all that it knows. Show the age with `sent`.
- For a market, `Facts::Market` gives its stock, its money and its prices for the next unit. `estimate(observer, &trade)` calculates a trade from the last state received, with the prices of that time, and answers `None` if nothing was received. Compare it with `Event::Traded` to explain a bad surprise.
- `Command::Observe` takes the photo among the commands of its date, in the order of `submit`. Without a delay, the observation is received at once.
- To react to an event, call `observe` after the advance: the photo is taken at the current date. To signal a failure, use it after `Event::Blocked`.
- For a broadcast, observe once for each observer, each with its own delay. For a regular one, use a periodic system.
- An order sent from far away needs nothing special: submit the command at the date when it is received.
- Your interface can read the whole engine. Show only what the observer knows.

## Describe the start in a file

A scenario lists the stocks, the machines and the dated commands of a start. It uses the keys of a catalogue. Loading it gives an engine at date 0.

```rust
use simwright::content::Catalog;
use simwright::engine::SimTime;
use simwright::scenario::Scenario;

let content = r#"
schema_version = 1
[[resources]]
id = "shop:wood"
unit = "piece"
[[resources]]
id = "shop:chair"
unit = "piece"
[[recipes]]
id = "shop:make_chair"
duration_seconds = 10
inputs = [{ resource = "shop:wood", quantity = 4 }]
outputs = [{ resource = "shop:chair", quantity = 1 }]
"#;
let start = r#"
schema_version = 1
id = "shop:first_day"

[[inventories]]
id = "shop:shelf"
stocks = [
    { resource = "shop:wood", capacity = 100, quantity = 40 },
    { resource = "shop:chair", capacity = 20 },
]

[[machines]]
id = "shop:saw"
recipe = "shop:make_chair"
from = "shop:shelf"
to = "shop:shelf"

[[commands]]
at_seconds = 25
stop = "shop:saw"
"#;
let catalog = Catalog::load([("content.toml", content)]).unwrap();
let mut scenario = Scenario::load("start.toml", start, &catalog).unwrap();
scenario.engine.run_until(SimTime(60_000_000_000), |_, _| {}).unwrap();

let shelf = scenario.names.inventories["shop:shelf"]; // from a key to an identifier
let chair = catalog.resource_id("shop:chair").unwrap();
assert_eq!(scenario.engine.stores().balance(shelf, chair).unwrap().total, 3);
```

- Machines and commands keep the order of the file: at equal priority, the first machine gets the last piece.
- A command is one of `start = "<machine>"`, `stop = "<machine>"`, `maintain = "<machine>"`, `recipe = { machine, recipe, from, to }`, `priority = { machine, value }`, `cycles = { machine, value }` (without `value`: no end), `keep_inputs = { machine, value }` (`true` or `false`), `recharge = { battery, power_w }`, `recharge_priority = { battery, value }` (without `value`: its own source), `power_limit = { power_w }` (without `power_w`: no limit), `heat_load = { circuit, power_w }`, `cooling = { circuit, steps }`, `source = { source, value }` (`true` or `false`), `sell = { market, quantity, from, purse, limit, whole }`, `buy = { market, quantity, to, purse, limit, whole }` (`limit` and `whole` are optional), `prices = { market, buys, sells }`, `observe = { observer, delay_seconds }` with `market`, `machine`, or `inventory` and `resource` (without `delay_seconds`: received at once), `battery = { machine, battery }` (without `battery`: the common power), `battery_capacity = { battery, capacity_j }`, `capacity = { inventory, resource, value }` (without `resource`: the shared space), `alarm = { alarm, ... }` with the same fields as in `[[alarms]]`, or `transfer = { resource, quantity, from, to }`. For several transfers done together, give a list of these tables. Its date is at least 1 second.
- An inventory may have a `capacity` shared by all its stocks. The `capacity` of each stock is then optional, and `unit_space` gives the space taken by one unit (1 by default).
- Optional fields: `power_limit_w`, `energy_budget_j` and `step_seconds` (1 by default) at the top, `cycles`, `priority`, `keep_inputs` and `battery` for a machine, `quantity` for a stock (0 by default).
- A battery is a table of `[[batteries]]`, with `id`, `capacity_j`, `charge_j` (full by default) and `recharge_w` (0 by default: not plugged in). With `recharge_priority`, the recharge is taken from the common power, at this rank. A machine uses it with `battery = "<battery>"`.
- A heat circuit is a table of `[[circuits]]`, with `id`, `cooling = [{ from_j, power_w }]`, `heat_j` and `load_w` (0 by default) and `alert_j` (no alert by default). `from_j` is 0 by default. A machine uses it with `circuit = "<circuit>"`, and `heat_limit_j` if it must stop when the circuit is too hot.
- A machine wears out with `maintenance = { limit, wear, recipe, repair, from, to }`. `repair` is optional, `wear` is 0 and `to` is the same inventory as `from` by default.
- Random deliveries are tables of `[[sources]]`, with `id`, `seed`, `shortest_seconds`, `longest_seconds`, `to` and `lots = [{ resource, least, most, weight }]`. `weight` is 1 by default. The key of a source is part of its seed, so two sources may share the same `seed`.
- A market is a table of `[[markets]]`, with `id`, `resource`, `inventory`, `money`, `till`, `lot` (1 by default), and `buys` and `sells`, which are lists of `{ from, price }`. `from` is 0 by default.
- An observer is a table of `[[observers]]`, with only an `id`.
- A watched level is a table of `[[alarms]]`, with `id`, and either `inventory`, `resource` and `below`, or `battery` and `below_j`.
- Errors have the same form as those of the content files. An unknown field is an error.
- `names` stays valid after a save. It implements the `serde` traits, so you can keep it in your own state.
- To start again, clone the engine before you run it. Register your own periodic systems after loading.

To try a scenario without writing any code, use the `simwright` program from a clone of the engine: `cargo run -p sim_cli -- run start.toml --content content.toml --until 60`. It can also `check` files, and save and `resume` a run.

## Save and load

`save` turns the whole engine into one TOML text, between two advances. `load` checks everything and gives back an engine that continues exactly as the first one would have. Your own state goes in the same file, as a text in the format you like.

```rust
use simwright::content::Catalog;
use simwright::engine::{Engine, Event, SimDuration, SimTime};
use simwright::persistence::{Error, load, save};

let text = "schema_version = 1\n[[resources]]\nid = \"shop:wood\"\nunit = \"piece\"";
let catalog = Catalog::load([("shop.toml", text)]).unwrap();
let mut engine = Engine::new(SimDuration::from_secs(1).unwrap());
let shelf = engine.stores_mut().add_inventory().unwrap();
let wood = catalog.resource_id("shop:wood").unwrap();
engine.stores_mut().open(shelf, wood, 100, 10).unwrap();
let arrival = engine.schedule(SimTime(160)).unwrap();
engine.run_until(SimTime(155), |_, _| {}).unwrap();

let saved = save(&engine, &catalog, "player = \"Ada\"").unwrap();
let mut loaded = load(&saved, &catalog).unwrap();
assert_eq!(loaded.engine, engine);
assert_eq!(loaded.application, "player = \"Ada\"");

let mut seen = Vec::new();
loaded.engine.run_until(SimTime(500), |date, event| seen.push((date, event))).unwrap();
assert_eq!(seen, [(SimTime(160), Event::Due(arrival))]);

// A damaged file is refused. The game in progress is not touched.
assert!(matches!(load(&saved[..saved.len() / 2], &catalog), Err(Error::Invalid(_))));
```

- To write the file, use `write_file(path, &text)`: if it fails, the previous save is still there. Read it yourself with `std::fs::read_to_string`.
- Every resource in use must be in the catalogue. The save keeps the keys, so you can add resources later. Removing or renaming one that is in use, or changing its unit, is refused with its key.
- Machines keep the recipe they had when you saved, even if the file of recipes has changed.
- `MachineId`, `InventoryId`, `AppointmentId` and the other identifiers stay valid. For a log or a label, `number` gives the rank of a machine, a battery, an appointment or a command. They implement the `serde` traits, so you can store them in your own state.
- Saves made by an earlier version of the engine still load. A save from a later version is refused with `Error::Version`.
- Events are not kept. To find them again, [record the requests and replay them](#record-and-replay).
- To keep a state in memory only, clone the engine. `resources` lists the resources in use, and `renumber_resources` changes their identifiers; `load` already does it for you. `visit_resources` is the same tool for `Stores`, `Recipe`, `Refusal` and `Command`.

## Record and replay

`Recorder` wraps an engine and writes down every request with its answer, refusals included. From the start and this journal, `replay` plays the same game again: same state, same events.

```rust
use simwright::content::Catalog;
use simwright::engine::{Engine, Event, SimDuration, SimTime};
use simwright::replay::{Journal, Recorder};

// Prepare the world first: stocks, machines, periodic systems. Then record.
let engine = Engine::new(SimDuration::from_secs(1).unwrap());
let mut game = Recorder::new(engine);
let arrival = game.schedule(SimTime(10)).unwrap();
game.run_until(SimTime(9), |_, _| {}).unwrap();
game.cancel(arrival); // the ship is late
let arrival = game.schedule(SimTime(12)).unwrap();
game.run_until(SimTime(20), |_, _| {}).unwrap();

let catalog = Catalog::load([("content.toml", "schema_version = 1")]).unwrap();
let text = game.journal().save(&catalog).unwrap();
let journal = Journal::load(&text, &catalog).unwrap();
assert_eq!(journal.entries().len(), 3);

let mut seen = Vec::new();
let replayed = journal.replay(|date, event| seen.push((date, event))).unwrap();
assert!(replayed.same_world(game.engine()));
assert_eq!(seen, [(SimTime(12), Event::Due(arrival))]);
```

- The recorder has the same operations as the engine for requests and time: `submit`, `schedule`, `cancel`, `run_until`, `drive`, `step`, `pause`, `resume`, `set_speed`. It can also add inventories, machines and batteries during the game: see below. Read everything else with `engine()`. It gives no direct access to `stores_mut`, because such a change could not be replayed: use dated commands.
- Speed and pauses are not recorded, because they do not change the world. So compare with `same_world`, not with `==`.
- `replay_until(date, ...)` stops earlier, for example just before a problem. `date()` gives the end of the journal.
- If the game no longer goes the same way, for example because the rules of the engine have changed, the replay stops with a `Divergence`. `Answer` gives the request and both answers. `Events` gives two dates: the events differ somewhere between them. The journal keeps a short digest every 256 events for this.
- The digest covers dates, machines, systems, commands and reasons, not the amounts in a refusal nor the stocks. After a replay without `Divergence`, `same_world` tells whether the final state is also the same.
- To find the exact date where two games differ, use `first_difference` on their journals, loaded with the same catalogue. Then look at both worlds with `replay_until`.
- To go on with a saved game, load the save and its journal, then use `Recorder::continue_from(engine, journal)`. It gives `None` if they do not end at the same date. `into_parts` gives both back.
- Your own state is not in the journal. Replay it from the events and the `entries`.
- A journal grows with the number of requests, plus one digest every 256 events. To start a shorter one, call `Recorder::new` again. Journals of format 2 still load.

### Add machines and inventories during a recorded game

The player buys a robot: add it between two advances, with its inventory, its battery and its maintenance. These calls are recorded, and the replay gives the same identifiers.

```rust
use simwright::engine::{Command, Engine, Event, SimDuration, SimTime};
use simwright::industry::{Battery, Recipe};
use simwright::replay::Recorder;
use simwright::resources::ResourceId;
use simwright::units::{Energy, Power};

let second = SimDuration::from_secs(1).unwrap();
let mut game = Recorder::new(Engine::new(second));
game.run_until(SimTime(5_000_000_000), |_, _| {}).unwrap();

let ore = ResourceId(0); // normally given by the catalogue
let yard = game.add_inventory().unwrap();
game.open(yard, ore, 100, 0).unwrap();
let dig = Recipe {
    inputs: vec![],
    outputs: vec![(ore, 1)],
    duration: second,
    power: Power::from_watts(100).unwrap(),
    heat: None,
};
let robot = game.add_machine(dig, yard, yard);
let battery = game.add_battery(Battery {
    capacity: Energy::from_joules(1_000),
    charge: Energy::from_joules(1_000),
    recharge: Power::default(),
});
game.set_battery(robot, Some(battery)).unwrap();
game.set_cycles(robot, Some(0)).unwrap(); // it waits for an order

let order = Command::SetCycles { machine: robot, cycles: Some(3) };
game.submit(SimTime(6_000_000_000), order).unwrap();
game.run_until(SimTime(20_000_000_000), |_, _| {}).unwrap();
assert_eq!(game.engine().stores().balance(yard, ore).unwrap().total, 3);
let replayed = game.journal().replay(|_, _| {}).unwrap();
assert!(replayed.same_world(game.engine()));
```

- Stocks: `add_inventory`, `open`, `set_capacity`, `limit_space`, `set_unit_space`. Machines: `add_machine`, `add_battery`, `set_battery`, `set_battery_capacity`, `set_recharge_priority`, `add_circuit`, `set_circuit`, `set_maintenance`, `set_cycles`, `set_priority`, `set_keep_inputs`. Markets: `add_market`. Observers: `add_observer`, `observe`. Alarms: `add_alarm`, `set_alarm`. Each does the same as the function of that name in `Stores` or `Engine`, at the current date.
- A new machine starts at the next advance, at the current date. Make all its settings before that advance. With `set_cycles(machine, Some(0))`, it waits.
- To add something at a given date, take an appointment with `schedule`, advance to this date, then add it.
- `open` may bring an initial stock out of nothing. To pay for a purchase, use `Command::Trade`. To move goods, use `Command::Transfer`.
- A refusal changes nothing and is recorded too, as `Answer::Refused` or `Answer::StockRefused`.
- An advance that stays at the same date can start a new machine. The journal then has an entry `Request::Advance`, which you did not ask for. `first_difference` ignores it.
- Periodic systems, random deliveries, and the limits of power and energy are still set before `Recorder::new`.

## Show texts in several languages

Write one TOML file per language and include it in your program. Add the files of the engine, so that its errors are translated too.

```rust
use simwright::localization::{Translations, requested_language};
use simwright::{content, engine, industry, persistence, resources, scenario};

let en = "schema_version = 1\nlocale = \"en\"\n[messages]\n\"stock.left\" = \"Left: {count}\"";
let fr = "schema_version = 1\nlocale = \"fr\"\n[messages]\n\"stock.left\" = \"Reste : {count}\"";
let files = [en, fr].into_iter()
    .chain(engine::LOCALES.iter().copied())
    .chain(resources::LOCALES.iter().copied())
    .chain(industry::LOCALES.iter().copied())
    .chain(persistence::LOCALES.iter().copied())
    .chain(content::LOCALES.iter().copied())
    .chain(scenario::LOCALES.iter().copied());
let texts = Translations::new("en", files).unwrap();
assert!(texts.problems().is_empty()); // put this line in one of your tests

// `--lang`, then the system language, then the reference language.
let request = requested_language(std::env::args(), |name| std::env::var(name).ok());
let _language = texts.choose(&request);

assert_eq!(texts.text("fr", "stock.left", &[("count", &3)]), "Reste : 3");
assert_eq!(texts.text("fr", engine::Error::UnknownSystem.key(), &[]), "système inconnu");

// Errors in content and scenario files: `translate` gives the whole line.
let errors = content::Catalog::load([("bad.toml", "schema_version = 1\ncolour = 2")]).unwrap_err();
let line = errors[0].translate(|key, arguments| texts.text("fr", key, arguments));
assert_eq!(line, "bad.toml:2: colour: champ inconnu");
```

`Problem::key` gives the key of one problem. The phrase in `Problem::Expected` is also a key: to translate the phrases of your own file formats, add them to your language files.

## When something is missing

Do not copy or patch the engine in your project. If the need is generic, open an issue on the engine with the use case, the inputs, the results and the possible errors. If it only makes sense in your world, write it in your application.
