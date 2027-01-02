//! Contenus décrits dans des fichiers TOML, vérifiés avant toute simulation.
//!
//! ```
//! use sim_content::Catalog;
//! let file = r#"
//! schema_version = 1
//!
//! [[resources]]
//! id = "workshop:plank"
//! unit = "piece"
//! "#;
//! let catalog = Catalog::load([("resources.toml", file)]).unwrap();
//! let plank = catalog.resource_id("workshop:plank").unwrap();
//! assert_eq!(catalog.resource(plank).unwrap().unit, "piece");
//! ```

use std::collections::BTreeMap;
use std::fmt;

use sim_core::SimDuration;
use sim_industry::Recipe;
use sim_resources::ResourceId;
use sim_units::{Mass, Power};
use toml::de::DeTable;

pub mod reader;

use reader::{Reader, integer, is_key, is_name, join};

/// Textes des erreurs de contenu, un fichier par langue, pour `sim_localization`.
pub const LOCALES: &[&str] = &[
    include_str!("../locales/en.toml"),
    include_str!("../locales/fr.toml"),
];

/// Version du format des fichiers de contenu et de scénario.
pub const SCHEMA_VERSION: u64 = 1;

/// Ce que compte une unité de stock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Measure {
    /// Des objets entiers.
    Count,
    /// Des multiples d'une masse fixe.
    Mass {
        /// Masse d'une unité de stock, jamais nulle.
        quantum: Mass,
    },
}

/// Définition immuable d'une ressource.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resource {
    /// Clé stable, de la forme `espace:nom`.
    pub key: String,
    /// Nom de l'unité, choisi par l'application.
    pub unit: String,
    /// Sens d'une unité de stock.
    pub measure: Measure,
}

impl Resource {
    /// Convertit une masse en unités de stock. Refuse un arrondi, ou une
    /// ressource qui se compte en objets.
    pub fn amount_of(&self, mass: Mass) -> Option<u64> {
        match self.measure {
            Measure::Count => None,
            Measure::Mass { quantum } => mass.in_quanta(quantum),
        }
    }
}

/// Erreur dans un fichier de contenu, avec sa position.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Diagnostic {
    /// Nom du fichier, tel que fourni au chargement.
    pub file: String,
    /// Ligne, à partir de 1.
    pub line: usize,
    /// Champ concerné, par exemple `resources[0].id`. Vide pour tout le fichier.
    pub path: String,
    /// Nature de l'erreur.
    pub problem: Problem,
}

/// Nature d'une erreur de contenu.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Problem {
    /// Le document n'est pas du TOML valide.
    Syntax(String),
    /// Champ obligatoire absent.
    Missing,
    /// Champ inconnu, souvent une faute de frappe.
    Unknown,
    /// Valeur du mauvais type ou hors limites. Contient ce qui est attendu.
    Expected(&'static str),
    /// Aucune ressource ne porte cette clé.
    UnknownResource(String),
    /// Rien ne porte cette clé à cet endroit : recette, stock ou machine.
    NotFound(String),
    /// Clé déjà définie ailleurs.
    Duplicate {
        /// Fichier de la première définition.
        file: String,
        /// Ligne de la première définition.
        line: usize,
    },
}

impl Problem {
    /// Clé du texte à afficher à l'utilisateur, présente dans [`LOCALES`]. Ce texte
    /// attend un paramètre `detail`, sauf pour un champ absent ou inconnu.
    /// [`Diagnostic::translate`] le fournit.
    pub fn key(&self) -> &'static str {
        match self {
            Self::Syntax(_) => "content.problem.syntax",
            Self::Missing => "content.problem.missing",
            Self::Unknown => "content.problem.unknown",
            Self::Expected(_) => "content.problem.expected",
            Self::UnknownResource(_) => "content.problem.unknown_resource",
            Self::NotFound(_) => "content.problem.not_found",
            Self::Duplicate { .. } => "content.problem.duplicate",
        }
    }
}

impl Diagnostic {
    /// Erreur complète dans une autre langue, avec sa position. `text` donne le texte
    /// d'une clé, par exemple avec `Translations::text`.
    ///
    /// La phrase de [`Problem::Expected`] est elle-même une clé : une application peut
    /// traduire les siennes dans ses fichiers de langue. Sans traduction, elle reste
    /// telle quelle. Le détail d'une erreur de syntaxe reste en anglais.
    pub fn translate(&self, text: impl Fn(&str, &[(&str, &dyn fmt::Display)]) -> String) -> String {
        let detail = match &self.problem {
            Problem::Missing | Problem::Unknown => String::new(),
            Problem::Expected(what) => text(what, &[]),
            Problem::Syntax(detail) | Problem::UnknownResource(detail) | Problem::NotFound(detail) => {
                detail.clone()
            }
            Problem::Duplicate { file, line } => format!("{file}:{line}"),
        };
        let problem = text(self.problem.key(), &[("detail", &detail)]);
        self.located(&problem)
    }

    fn located(&self, problem: &str) -> String {
        let Self { file, line, path, .. } = self;
        if path.is_empty() {
            format!("{file}:{line}: {problem}")
        } else {
            format!("{file}:{line}: {path}: {problem}")
        }
    }
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}: ", self.file, self.line)?;
        if !self.path.is_empty() {
            write!(f, "{}: ", self.path)?;
        }
        match &self.problem {
            Problem::Syntax(detail) => write!(f, "invalid TOML: {detail}"),
            Problem::Missing => f.write_str("missing field"),
            Problem::Unknown => f.write_str("unknown field"),
            Problem::Expected(what) => write!(f, "expected {what}"),
            Problem::UnknownResource(key) => write!(f, "no resource is called \"{key}\""),
            Problem::NotFound(key) => write!(f, "nothing of this kind is called \"{key}\""),
            Problem::Duplicate { file, line } => write!(f, "already defined in {file}:{line}"),
        }
    }
}

/// Définitions vérifiées. Les identifiants suivent l'ordre des clés : ils ne
/// dépendent ni du nom ni de l'ordre des fichiers. Ils changent si le contenu
/// change, donc une sauvegarde doit garder les clés.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Catalog {
    resources: Vec<Resource>,
    recipes: BTreeMap<String, Recipe>,
}

impl Catalog {
    /// Lit et vérifie des documents déjà chargés en mémoire, avec leur nom.
    ///
    /// # Errors
    /// Renvoie toutes les erreurs trouvées, triées par fichier puis par ligne.
    pub fn load<'a>(files: impl IntoIterator<Item = (&'a str, &'a str)>) -> Result<Self, Vec<Diagnostic>> {
        let mut problems = Vec::new();
        let (mut resources, mut recipes) = (Vec::new(), Vec::new());
        for (file, text) in files {
            let mut reader = Reader::new(file, text, &mut problems);
            reader.document(&mut resources, &mut recipes);
        }
        let resources = unique(resources, &mut problems);
        let mut catalog = Self {
            resources: resources.into_iter().map(|found| found.value).collect(),
            recipes: BTreeMap::new(),
        };
        for Found { file, key, value, .. } in unique(recipes, &mut problems) {
            let mut resolve = |amounts: Vec<Amount>| -> Vec<(ResourceId, u64)> {
                let mut resolved = Vec::new();
                for amount in amounts {
                    match catalog.resource_id(&amount.resource) {
                        Some(id) => resolved.push((id, amount.quantity)),
                        None => problems.push(Diagnostic {
                            file: file.clone(),
                            line: amount.line,
                            path: amount.path,
                            problem: Problem::UnknownResource(amount.resource),
                        }),
                    }
                }
                resolved
            };
            let recipe = Recipe {
                inputs: resolve(value.inputs),
                outputs: resolve(value.outputs),
                duration: value.duration,
                power: value.power,
                heat: value.heat,
            };
            catalog.recipes.insert(key, recipe);
        }
        if problems.is_empty() {
            Ok(catalog)
        } else {
            problems.sort();
            Err(problems)
        }
    }

    /// Identifiant d'une ressource pour les stocks.
    pub fn resource_id(&self, key: &str) -> Option<ResourceId> {
        let index = self
            .resources
            .binary_search_by(|resource| resource.key.as_str().cmp(key))
            .ok()?;
        u64::try_from(index).ok().map(ResourceId)
    }

    /// Recette prête pour une machine.
    pub fn recipe(&self, key: &str) -> Option<&Recipe> {
        self.recipes.get(key)
    }

    /// Toutes les recettes, dans l'ordre de leurs clés.
    pub fn recipes(&self) -> impl Iterator<Item = (&str, &Recipe)> {
        self.recipes.iter().map(|(key, recipe)| (key.as_str(), recipe))
    }

    /// Définition d'une ressource.
    pub fn resource(&self, id: ResourceId) -> Option<&Resource> {
        self.resources.get(usize::try_from(id.0).ok()?)
    }

    /// Toutes les ressources, dans l'ordre de leurs clés.
    pub fn resources(&self) -> impl Iterator<Item = &Resource> {
        self.resources.iter()
    }
}

/// Élément lu, avec son fichier et sa ligne.
struct Found<T> {
    file: String,
    line: usize,
    key: String,
    value: T,
}

/// Recette dont les ressources ne sont pas encore cherchées.
struct Draft {
    inputs: Vec<Amount>,
    outputs: Vec<Amount>,
    duration: SimDuration,
    power: Power,
    heat: Option<Power>,
}

struct Amount {
    line: usize,
    path: String,
    resource: String,
    quantity: u64,
}

/// Garde la première définition de chaque clé et signale les autres.
fn unique<T>(mut found: Vec<Found<T>>, problems: &mut Vec<Diagnostic>) -> Vec<Found<T>> {
    found.sort_by(|a, b| (&a.key, &a.file, a.line).cmp(&(&b.key, &b.file, b.line)));
    let mut kept: Vec<Found<T>> = Vec::new();
    for item in found {
        match kept.last() {
            Some(first) if first.key == item.key => problems.push(Diagnostic {
                file: item.file,
                line: item.line,
                path: item.key,
                problem: Problem::Duplicate {
                    file: first.file.clone(),
                    line: first.line,
                },
            }),
            _ => kept.push(item),
        }
    }
    kept
}

impl Reader<'_> {
    fn document(&mut self, resources: &mut Vec<Found<Resource>>, recipes: &mut Vec<Found<Draft>>) {
        let Some(root) = self.root() else {
            return;
        };
        let root = &root;
        self.only(root, "", &["schema_version", "resources", "recipes"]);
        for (at, path, table) in self.tables(root, "", "resources") {
            if let Some(value) = self.resource(table, at, &path) {
                resources.push(self.found(at, value.key.clone(), value));
            }
        }
        for (at, path, table) in self.tables(root, "", "recipes") {
            if let Some((key, value)) = self.recipe(table, at, &path) {
                recipes.push(self.found(at, key, value));
            }
        }
    }

    fn found<T>(&self, at: usize, key: String, value: T) -> Found<T> {
        Found {
            file: self.file().to_owned(),
            line: self.line(at),
            key,
            value,
        }
    }

    fn recipe(&mut self, table: &DeTable<'_>, at: usize, path: &str) -> Option<(String, Draft)> {
        self.only(
            table,
            path,
            &["id", "duration_seconds", "power_w", "heat_w", "inputs", "outputs"],
        );
        let key = self.text(table, at, path, "id", is_key, "a key such as \"workshop:plank\"");
        let duration = self.number(table, at, path, "duration_seconds", SimDuration::from_secs);
        let power = match table.get("power_w") {
            None => Some(Power::default()),
            Some(_) => self.number(table, at, path, "power_w", Power::from_watts),
        };
        let heat = match table.get("heat_w") {
            None => Some(None),
            Some(_) => self
                .number(table, at, path, "heat_w", Power::from_watts)
                .map(Some),
        };
        let inputs = self.amounts(table, path, "inputs");
        let outputs = self.amounts(table, path, "outputs");
        // Une recette vide doit au moins prendre de la puissance ou donner de la chaleur.
        let none = Power::default();
        let idle = power == Some(none) && heat.is_some_and(|heat| heat.unwrap_or(none) == none);
        if idle && !table.contains_key("inputs") && !table.contains_key("outputs") {
            self.report(at, &join(path, "outputs"), Problem::Missing);
        }
        let draft = Draft {
            inputs,
            outputs,
            duration: duration?,
            power: power?,
            heat: heat?,
        };
        Some((key?, draft))
    }

    fn amounts(&mut self, table: &DeTable<'_>, path: &str, name: &str) -> Vec<Amount> {
        let mut amounts = Vec::new();
        for (at, path, item) in self.tables(table, path, name) {
            self.only(item, &path, &["resource", "quantity"]);
            let resource = self.text(
                item,
                at,
                &path,
                "resource",
                is_key,
                "a key such as \"workshop:plank\"",
            );
            let quantity = self.number(item, at, &path, "quantity", |value| (value > 0).then_some(value));
            if let (Some(resource), Some(quantity)) = (resource, quantity) {
                amounts.push(Amount {
                    line: self.line(at),
                    path: join(&path, "resource"),
                    resource,
                    quantity,
                });
            }
        }
        amounts
    }

    fn resource(&mut self, table: &DeTable<'_>, at: usize, path: &str) -> Option<Resource> {
        self.only(table, path, &["id", "unit", "quantum_mg"]);
        let key = self.text(table, at, path, "id", is_key, "a key such as \"workshop:plank\"");
        let unit = self.text(table, at, path, "unit", is_name, "a name such as \"piece\"");
        let measure = match table.get("quantum_mg") {
            None => Some(Measure::Count),
            Some(value) => match integer(value) {
                Some(milligrams) if milligrams > 0 => Some(Measure::Mass {
                    quantum: Mass::from_milligrams(milligrams),
                }),
                _ => {
                    let path = format!("{path}.quantum_mg");
                    self.report(
                        value.span().start,
                        &path,
                        Problem::Expected("a whole number, 1 or more"),
                    );
                    None
                }
            },
        };
        Some(Resource {
            key: key?,
            unit: unit?,
            measure: measure?,
        })
    }
}
