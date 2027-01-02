//! Lecture des fichiers de contenu et diagnostics.
#![allow(clippy::unwrap_used)]

use std::fmt::Display;

use sim_content::reader::Reader;
use sim_content::{Catalog, Diagnostic, LOCALES, Measure, Problem};
use sim_localization::Translations;
use sim_resources::{Line, Stores};
use sim_units::Mass;

const WOOD: &str = "schema_version = 1\n[[resources]]\nid = \"shop:wood\"\nunit = \"piece\"\n";
const ORE: &str =
    "schema_version = 1\n[[resources]]\nid = \"mine:ore\"\nunit = \"kilogram\"\nquantum_mg = 1_000_000\n";

/// Le texte anglais est celui de `Display`, et chaque phrase attendue est traduite.
fn check_translations(found: &[Diagnostic]) {
    let texts = Translations::new("en", LOCALES.iter().copied()).unwrap();
    assert_eq!(texts.problems(), []);
    for diagnostic in found {
        let say = |language: &'static str| {
            let texts = &texts;
            move |key: &str, arguments: &[(&str, &dyn Display)]| texts.text(language, key, arguments)
        };
        assert_eq!(diagnostic.translate(say("en")), diagnostic.to_string());
        assert_ne!(diagnostic.translate(say("fr")), diagnostic.to_string());
        if let Problem::Expected(what) = diagnostic.problem {
            assert_ne!(texts.text("fr", what, &[]), what);
        }
    }
}

fn errors(text: &str) -> Vec<String> {
    let found = Catalog::load([("a.toml", text)]).unwrap_err();
    check_translations(&found);
    found.iter().map(ToString::to_string).collect()
}

#[test]
fn identifiers_do_not_depend_on_file_order() {
    let catalog = Catalog::load([("a", WOOD), ("b", ORE)]).unwrap();
    assert_eq!(Catalog::load([("z", ORE), ("y", WOOD)]).unwrap(), catalog);
    let keys: Vec<_> = catalog
        .resources()
        .map(|resource| resource.key.as_str())
        .collect();
    assert_eq!(keys, ["mine:ore", "shop:wood"]);
    let wood = catalog.resource_id("shop:wood").unwrap();
    assert_eq!(catalog.resource(wood).unwrap().measure, Measure::Count);
    assert_eq!(catalog.resource_id("shop:iron"), None);
}

#[test]
fn a_mass_fills_a_store_without_rounding() {
    let catalog = Catalog::load([("ore.toml", ORE), ("wood.toml", WOOD)]).unwrap();
    let id = catalog.resource_id("mine:ore").unwrap();
    let ore = catalog.resource(id).unwrap();
    let amount = |kilograms| ore.amount_of(Mass::from_kilograms(kilograms).unwrap()).unwrap();
    let mut stores = Stores::default();
    let (hold, dock) = (stores.add_inventory().unwrap(), stores.add_inventory().unwrap());
    stores.open(hold, id, amount(15_000), amount(15_000)).unwrap();
    stores.open(dock, id, amount(6_000), 0).unwrap();
    stores.transfer(Line::new(hold, id, amount(6_000)), dock).unwrap();
    assert_eq!(stores.balance(hold, id).unwrap().total, amount(9_000));
    assert_eq!(ore.amount_of(Mass::from_grams(1).unwrap()), None);
    let wood = catalog
        .resource(catalog.resource_id("shop:wood").unwrap())
        .unwrap();
    assert_eq!(wood.amount_of(Mass::from_kilograms(1).unwrap()), None);
}

#[test]
fn every_error_is_reported_with_its_line() {
    let text = "schema_version = 1\ncolour = 2\n\n[[resources]]\nid = \"Wood\"\nunit = 3\n\n[[resources]]\nid = \"shop:nail\"\nquantum_mg = 0\nweight = 1\n";
    assert_eq!(
        errors(text),
        [
            "a.toml:2: colour: unknown field",
            "a.toml:5: resources[0].id: expected a key such as \"workshop:plank\"",
            "a.toml:6: resources[0].unit: expected a name such as \"piece\"",
            "a.toml:8: resources[1].unit: missing field",
            "a.toml:10: resources[1].quantum_mg: expected a whole number, 1 or more",
            "a.toml:11: resources[1].weight: unknown field",
        ]
    );
}

#[test]
fn documents_of_another_shape_are_refused() {
    for (text, expected) in [
        ("a = ", "a.toml:1: invalid TOML"),
        ("\n\nid = \"a\" b", "a.toml:3: invalid TOML"),
        ("", "a.toml:1: schema_version: missing field"),
        (
            "schema_version = 2\nfuture = 1",
            "a.toml:1: schema_version: expected",
        ),
        ("schema_version = \"1\"", "a.toml:1: schema_version: expected"),
        (
            "schema_version = 1\nresources = 3",
            "a.toml:2: resources: expected a list",
        ),
        (
            "schema_version = 1\nresources = [3]",
            "a.toml:2: resources[0]: expected a table",
        ),
    ] {
        let found = errors(text);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].starts_with(expected), "{found:?}");
    }
    for key in [
        "wood",
        ":wood",
        "shop:",
        "shop:Wood",
        "shop:1",
        "a:b:c",
        "shop:wo od",
    ] {
        assert_eq!(errors(&WOOD.replace("shop:wood", key)).len(), 1, "{key}");
    }
}

#[test]
fn duplicates_name_the_first_definition() {
    let expected = ["b.toml:2: shop:wood: already defined in a.toml:2"];
    for files in [
        [("a.toml", WOOD), ("b.toml", WOOD)],
        [("b.toml", WOOD), ("a.toml", WOOD)],
    ] {
        let found = Catalog::load(files).unwrap_err();
        assert_eq!(
            found.iter().map(ToString::to_string).collect::<Vec<_>>(),
            expected
        );
    }
}

#[test]
fn published_example_loads() {
    let text = include_str!("../../../examples/content/catalog.toml");
    let catalog = Catalog::load([("catalog.toml", text)]).unwrap();
    assert!(catalog.resource_id("factory:wood_log").is_some());
}

const CHAIR: &str = r#"
schema_version = 1

[[recipes]]
id = "shop:make_chair"
duration_seconds = 30
power_w = 200
inputs = [{ resource = "shop:wood", quantity = 4 }]
outputs = [{ resource = "shop:chair", quantity = 1 }]

[[resources]]
id = "shop:chair"
unit = "piece"
"#;

#[test]
fn a_recipe_finds_resources_of_other_files() {
    let catalog = Catalog::load([("chair.toml", CHAIR), ("wood.toml", WOOD)]).unwrap();
    let recipe = catalog.recipe("shop:make_chair").unwrap();
    assert_eq!(recipe.inputs, [(catalog.resource_id("shop:wood").unwrap(), 4)]);
    assert_eq!(recipe.outputs, [(catalog.resource_id("shop:chair").unwrap(), 1)]);
    assert_eq!(recipe.duration.nanos(), 30_000_000_000);
    assert_eq!(recipe.power.milliwatts(), 200_000);
    assert_eq!(catalog.recipes().count(), 1);
    assert_eq!(catalog.recipe("shop:make_table"), None);
}

#[test]
fn recipe_errors_are_located() {
    assert_eq!(
        errors(CHAIR),
        ["a.toml:8: recipes[0].inputs[0].resource: no resource is called \"shop:wood\""]
    );
    let text = CHAIR
        .replace("duration_seconds = 30", "duration_seconds = 0")
        .replace("power_w = 200", "power_w = -1")
        .replace("quantity = 4", "quantity = 0")
        .replace("quantity = 1", "count = 1");
    assert_eq!(
        errors(&text),
        [
            "a.toml:6: recipes[0].duration_seconds: expected a whole number within limits",
            "a.toml:7: recipes[0].power_w: expected a whole number within limits",
            "a.toml:8: recipes[0].inputs[0].quantity: expected a whole number within limits",
            "a.toml:9: recipes[0].outputs[0].count: unknown field",
            "a.toml:9: recipes[0].outputs[0].quantity: missing field",
        ]
    );
    assert_eq!(
        errors("schema_version = 1\n[[recipes]]\nid = \"a:b\"\nduration_seconds = 1"),
        ["a.toml:2: recipes[0].outputs: missing field"]
    );
}

#[test]
fn published_recipe_loads_with_its_resources() {
    let files = [
        (
            "catalog.toml",
            include_str!("../../../examples/content/catalog.toml"),
        ),
        (
            "cut_wood.toml",
            include_str!("../../../examples/content/recipes/cut_wood.toml"),
        ),
    ];
    assert!(Catalog::load(files).unwrap().recipe("factory:cut_wood").is_some());
}

#[test]
fn a_list_of_signed_numbers_has_an_exact_size() {
    let read = |list: &str| {
        let text = format!("schema_version = 1\nposition = {list}");
        let mut problems = Vec::new();
        let mut reader = Reader::new("a.toml", &text, &mut problems);
        let root = reader.root().unwrap();
        let position = reader.integers::<3>(&root, 0, "", "position", "three whole numbers");
        let errors: Vec<_> = problems.iter().map(ToString::to_string).collect();
        (position, errors)
    };
    assert_eq!(read("[0x10, -1_000, 0]"), (Some([16, -1_000, 0]), Vec::new()));
    let limits = read("[-9223372036854775808, 9223372036854775807, 0]").0;
    assert_eq!(limits, Some([i64::MIN, i64::MAX, 0]));
    for wrong in [
        "[1, 2]",
        "[1, 2, 3, 4]",
        "[1, 2.5, 3]",
        "[1, 2, 9223372036854775808]",
        "7",
    ] {
        let expected = "a.toml:2: position: expected three whole numbers".to_owned();
        assert_eq!(read(wrong), (None, vec![expected]), "{wrong}");
    }
}

#[test]
fn a_recipe_may_give_another_heat_than_its_power() {
    let load = |extra: &str| {
        let text = format!(
            "schema_version = 1\n[[resources]]\nid = \"a:b\"\nunit = \"piece\"\n[[recipes]]\nid = \"a:c\"\nduration_seconds = 1\npower_w = 9\noutputs = [{{ resource = \"a:b\", quantity = 1 }}]\n{extra}"
        );
        Catalog::load([("a.toml", text.as_str())]).map(|found| found.recipe("a:c").unwrap().heat)
    };
    assert_eq!(load(""), Ok(None));
    assert_eq!(load("heat_w = 0"), Ok(Some(sim_units::Power::default())));
    assert!(load("heat_w = -1").unwrap_err()[0].path.ends_with("heat_w"));
}

#[test]
fn a_recipe_without_resources_needs_power_or_heat() {
    let load = |extra: &str| {
        let text =
            format!("schema_version = 1\n[[recipes]]\nid = \"a:light\"\nduration_seconds = 60\n{extra}");
        Catalog::load([("a.toml", text.as_str())])
            .map(|found| found.recipe("a:light").unwrap().inputs.len())
            .map_err(|errors| errors.iter().map(ToString::to_string).collect::<Vec<_>>())
    };
    assert_eq!(load("power_w = 200"), Ok(0));
    assert_eq!(load("heat_w = 200"), Ok(0));
    assert_eq!(load("power_w = 200\nheat_w = 0"), Ok(0));
    for nothing in ["", "power_w = 0", "power_w = 0\nheat_w = 0"] {
        let expected = "a.toml:2: recipes[0].outputs: missing field".to_owned();
        assert_eq!(load(nothing), Err(vec![expected]), "{nothing}");
    }
    assert_eq!(load("power_w = -1").unwrap_err().len(), 1);
}
