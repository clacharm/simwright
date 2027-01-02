# Changelog

Notable changes to this project. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/). No version has been released yet.

## [Unreleased]

### Added

- A recipe without input or output runs if it takes power or gives heat, for a lighting or a heater. Content files accept it too. Saves move to format 15; formats 1 to 14 still load.
- `sim_core`: simulated dates and durations in nanoseconds, and an agenda ordered by date, phase, priority, identifier and sequence.
- `sim_engine`: periodic systems, dated commands to enable or suspend them, pause, single step, resume, rational speed and direct run to a date.
- `simwright`: one library that gives access to all the others.
- User guide for people and coding agents, and an API index generated from the code. Tests keep both up to date.
- `sim_units`: exact mass, power and energy.
- `sim_resources`: stocks with capacity, atomic reservations and transfers, and translated refusals.
- `sim_industry`: recipes and machines driven by the clock, with shared power, an energy budget and a named cause for every stop.
- `sim_engine`: one-off appointments that can be cancelled, dated transfers and machine commands.
- `sim_content`: resources and recipes in TOML, with every error reported by file and line.
- `sim_engine`: watched levels and gauges. `Engine::add_alarm` watches a stock or a battery, and `Event::LevelLow` gives the exact date when its level goes below the threshold or is back. `Engine::stock_gauge` estimates the flows of a stock and the time left; `BatteryState` has the new field `drawn`, `time_to_empty` and `time_to_full`. Capacities change with `Stores::set_capacity`, `Engine::set_battery_capacity` and the dated `Command::SetCapacity`, `LimitSpace` and `SetBatteryCapacity`; `Command::SetBattery` is the dated form of `set_battery`. Scenarios accept `[[alarms]]` and the `battery`, `battery_capacity`, `capacity` and `alarm` commands. `Command`, `Event`, `Error`, `Request` and `Answer` have new cases, and `Names` a new field. Saves move to format 14; formats 1 to 13 still load.
- `sim_engine`: late information. An observer receives exact photos of a market, a stock or a machine, after a delay chosen by the application, with `Engine::add_observer`, `observe`, `known`, `observations` and the dated `Command::Observe`. `Engine::estimate` calculates a trade from the last state received. Scenarios accept `[[observers]]` and the `observe` command; the recorder supports both. `Command`, `Event`, `Error`, `Request` and `Answer` have new cases, and `Names` a new field. Saves move to format 13; formats 1 to 12 still load.
- `sim_engine`: markets that exchange a resource against money, at prices that depend on the stock, with `Engine::add_market`, `quote` and the dated `Command::Trade` and `Command::SetPrices`. Goods and money move together; `Event::Traded` gives the quantity, the total and the cause of what is left. Scenarios accept `[[markets]]` and the `sell`, `buy` and `prices` commands; `Recorder::add_market` records one. `Command`, `Event`, `Error`, `Request` and `Answer` have new cases, and `Names` a new field. Saves move to format 12; formats 1 to 11 still load.
- One power source for machines and recharges, with `Engine::set_recharge_priority` and the dated `Command::SetRechargePriority` and `Command::SetPowerLimit`. Machines and recharges are served by rank; a recharge takes what is left and yields at once, a cycle always ends. `BatteryState` has the new fields `received` and `priority`. By default a recharge keeps its own source. Scenarios accept `recharge_priority` for a battery, and the `recharge_priority` and `power_limit` commands. Saves move to format 11; formats 1 to 10 still load.
- `sim_industry`: heat circuits. Machines pour their heat into a circuit, which cools by steps that the application computes. Each machine has its own limit and stops with `Blocked::Heat`; `Event::Overheated` and `Event::Cooled` signal an alert level. `Command::SetHeatLoad` and `Command::SetCooling` are dated. `Recipe` has a new field `heat`, and content files accept `heat_w`. Scenarios accept `[[circuits]]` and the `heat_load` and `cooling` commands. `Factory::next_recharge` is now `next_retry`. Saves move to format 10; formats 1 to 9 still load.
- `sim_replay`: inventories, machines and batteries added during a recorded game, with `Recorder::add_inventory`, `open`, `add_machine`, `add_battery`, `set_maintenance` and others. The journal keeps them and the replay gives the same identifiers. `Request` and `Answer` have new cases. Journals move to format 3; format 2 still loads.
- `sim_engine`: random deliveries that a seed makes repeatable, with `Engine::add_source`, `Event::Arrived` and the dated `Command::SetSource`. `Random` is the same generator for the rules of an application. `Stores::deliver` and `room_for` bring in what fits. Scenarios accept `[[sources]]` and the `source` command. Saves move to format 9; formats 1 to 8 still load.
- A machine changes its recipe and its places with the dated `Command::SetRecipe`, or `Engine::set_recipe`, and keeps its wear, battery, priority and number of cycles. Scenarios accept the `recipe` command. Saves move to format 8; formats 1 to 7 still load.
- `sim_industry`: wear of machines, one unit for each finished cycle, and maintenance asked with the dated `Command::Maintain`. It takes parts, time and energy like any recipe, and a repair after the limit may have its own recipe. Scenarios accept `maintenance` for a machine and the `maintain` command. Saves move to format 7; formats 1 to 6 still load. `Factory::finish_due` now returns `Change` values.
- `sim_industry`: batteries for one machine or a group, with `Engine::add_battery`, `set_battery` and the dated `Command::SetRecharge`. A cycle starts only if the battery holds all its energy, and a recharged battery wakes the machine at the exact date. Scenarios accept `[[batteries]]`. `Power::time_for` gives the time needed to supply an energy. Saves move to format 6; formats 1 to 5 still load. `Blocked`, `Command`, `Event` and `Error` have new values.
- `sim_content`: `Reader::integers` reads a list of signed whole numbers of a fixed size, such as a position, and `reader::signed` reads one. The guide and the API index now describe the whole `content::reader` module.
- `sim_replay`: record the requests of a game with their answers, save this journal, and replay it to get the same state and the same events. `Engine::same_world` compares two worlds without their speed and pauses. A replay also reports events that differ, between two dates, and `Journal::first_difference` gives the exact date where two games separate.
- Several transfers done together at one date, all or none, with `Command::TransferAll` and `Stores::transfer_all`, also in scenarios. `Command` is no longer `Copy`. Saves move to format 5; formats 1 to 4 still load.
- Errors in content and scenario files can be translated, with `Diagnostic::translate` and `Problem::key`. The command-line program shows them in its language.
- A blocked machine can keep the free inputs that its next cycle consumes, so that the machines after it do not take them. Off by default, dated, also in scenarios. Saves move to format 4; formats 1 to 3 still load.
- A capacity shared by all the resources of an inventory, with the space taken by one unit of each, also in scenarios. Saves move to format 3; formats 1 and 2 still load.
- Dated commands to change the priority of a machine or its number of cycles during the simulation, also in scenarios. Saves move to format 2; format 1 still loads.
- Machines with a cycle in progress are no longer examined at each event: with 100,000 machines that finish at different dates, an event costs 0.3 µs instead of 620 µs.
- Measurements of time, memory and save size, from 100 to 100,000 systems or machines, with `scripts/measure.sh`.
- `simwright` command-line program: check files, run a scenario, save it, resume it and show its state, in English and French.
- `sim_scenario`: describe the start of a simulation in a TOML file, with every error reported by file and line. The reference workshop is in `examples/workshop`.
- `sim_persistence`: save a simulation with the state of the application, resume it exactly, and refuse damaged, inconsistent or unknown files. Saves keep the keys of the resources, so the catalogue can grow.
- `sim_engine`: an engine can be cloned and compared, and its resources listed or renumbered.
- `sim_localization`: translated texts in one TOML file per language, with fallback and a check for incomplete translations.
- English and French texts for the errors of `sim_engine`, with `Error::key`.
- Tests for ordering, bounds, pause, speed and overflow.
- Specifications and roadmap, rules for applications, and plans for content and editors.
- Example content in TOML. Only resources and recipes are loaded today.
- Checks run locally and in CI: formatting, Clippy, tests, coverage, dependency audit and secret scan.
- Contributing guide.
- GPL-3.0-or-later license.

### Changed

- README and changelog are now in English. The design documents stay in French.
- The project is now called Simwright. Its first name was Moteur commun.
- The engine no longer refers to the games that use it, except in a list in the README.
