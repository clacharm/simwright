//! Sauvegarde d'une simulation dans un texte TOML, et reprise exacte.
//!
//! Le texte contient les clés des ressources : il reste lisible quand le
//! catalogue gagne des ressources, même si leurs identifiants changent.

use std::collections::BTreeMap;
use std::fmt;
use std::io::{self, Write};
use std::path::Path;

use serde::{Deserialize, Serialize};
use sim_content::{Catalog, Measure, Resource};
use sim_engine::Engine;
use sim_resources::ResourceId;

/// Version du format des sauvegardes. Les versions précédentes restent lisibles.
///
/// - 15 : cycles sans stock.
/// - 14 : seuils surveillés, commandes de capacité et de batterie.
/// - 13 : observateurs et observations.
/// - 12 : marchés.
/// - 11 : recharges sur la puissance commune, commande de puissance.
/// - 10 : circuits thermiques et chaleur des recettes.
/// - 9 : arrivages.
/// - 8 : changement de recette.
/// - 7 : usure et entretien.
/// - 6 : batteries.
/// - 5 : commande de plusieurs transferts.
/// - 4 : entrées gardées par une machine bloquée.
/// - 3 : place commune des lieux.
/// - 2 : priorité des machines, commandes de priorité et de nombre de cycles.
/// - 1 : premier format.
pub const SCHEMA_VERSION: u64 = 15;

/// Fichiers de langue des erreurs, à joindre à ceux de l'application.
pub const LOCALES: &[&str] = &[
    include_str!("../locales/en.toml"),
    include_str!("../locales/fr.toml"),
];

/// Refus d'écrire ou de lire une sauvegarde.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// Le format porte un numéro de version inconnu.
    Version(u64),
    /// Le texte est tronqué, mal formé ou incohérent. Contient le détail, en anglais.
    Invalid(String),
    /// Le catalogue ne contient plus cette ressource.
    UnknownResource(String),
    /// Une unité de stock de cette ressource n'a plus le même sens.
    ChangedResource(String),
    /// La simulation utilise une ressource absente du catalogue.
    UnnamedResource(ResourceId),
    /// Une valeur ne peut pas être écrite. Contient le détail, en anglais.
    Write(String),
}

impl Error {
    /// Clé du texte à afficher à l'utilisateur, présente dans [`LOCALES`].
    pub fn key(&self) -> &'static str {
        match self {
            Self::Version(_) => "persistence.error.version",
            Self::Invalid(_) => "persistence.error.invalid",
            Self::UnknownResource(_) => "persistence.error.unknown_resource",
            Self::ChangedResource(_) => "persistence.error.changed_resource",
            Self::UnnamedResource(_) => "persistence.error.unnamed_resource",
            Self::Write(_) => "persistence.error.write",
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ({self:?})", self.key())
    }
}
impl std::error::Error for Error {}

/// Partie relue et vérifiée.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Loaded {
    /// Simulation prête à continuer.
    pub engine: Engine,
    /// Texte confié par l'application à [`save`], rendu tel quel.
    pub application: String,
}

#[derive(Deserialize)]
struct Header {
    schema_version: u64,
}

/// La fin est écrite en dernier : son absence révèle un fichier tronqué.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Document<E> {
    schema_version: u64,
    application: String,
    resources: Vec<SavedResource>,
    engine: E,
    end: End,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct End {
    complete: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SavedResource {
    id: ResourceId,
    key: String,
    unit: String,
    quantum_mg: Option<u64>,
}

impl SavedResource {
    fn new(id: ResourceId, resource: &Resource) -> Self {
        Self {
            id,
            key: resource.key.clone(),
            unit: resource.unit.clone(),
            quantum_mg: match resource.measure {
                Measure::Count => None,
                Measure::Mass { quantum } => Some(quantum.milligrams()),
            },
        }
    }
}

/// Écrit toute la simulation dans un texte. `application` contient l'état propre
/// à l'application, dans le format de son choix : il est enregistré avec le reste.
///
/// # Errors
/// Refuse une ressource utilisée mais absente du catalogue.
pub fn save(engine: &Engine, catalog: &Catalog, application: &str) -> Result<String, Error> {
    let resources = engine
        .resources()
        .into_iter()
        .map(|id| {
            let resource = catalog.resource(id).ok_or(Error::UnnamedResource(id))?;
            Ok(SavedResource::new(id, resource))
        })
        .collect::<Result<_, Error>>()?;
    toml::to_string(&Document {
        schema_version: SCHEMA_VERSION,
        application: application.to_owned(),
        resources,
        engine,
        end: End { complete: true },
    })
    .map_err(|error| Error::Write(error.to_string()))
}

/// Relit une sauvegarde et vérifie sa cohérence. Les recettes des machines
/// viennent de la sauvegarde, pas du catalogue.
///
/// # Errors
/// Refuse un texte incomplet ou incohérent, une version inconnue, ou une ressource
/// absente du catalogue ou comptée autrement. La partie en cours n'est pas touchée.
pub fn load(text: &str, catalog: &Catalog) -> Result<Loaded, Error> {
    let invalid = |error: toml::de::Error| Error::Invalid(error.to_string());
    // Un autre format peut avoir d'autres champs : lire d'abord sa version.
    let Header { schema_version } = toml::from_str(text).map_err(invalid)?;
    if !(1..=SCHEMA_VERSION).contains(&schema_version) {
        return Err(Error::Version(schema_version));
    }
    let document: Document<Engine> = toml::from_str(text).map_err(invalid)?;
    if !document.end.complete {
        return Err(Error::Invalid("the save is marked as incomplete".to_owned()));
    }
    let mut table = BTreeMap::new();
    for saved in document.resources {
        let found = catalog
            .resource_id(&saved.key)
            .and_then(|id| Some((id, catalog.resource(id)?)));
        let Some((id, resource)) = found else {
            return Err(Error::UnknownResource(saved.key));
        };
        let current = SavedResource::new(id, resource);
        if (current.unit, current.quantum_mg) != (saved.unit, saved.quantum_mg) {
            return Err(Error::ChangedResource(saved.key));
        }
        if table.insert(saved.id, id).is_some() {
            return Err(Error::Invalid(format!("resource {} is listed twice", saved.id.0)));
        }
    }
    let mut engine = document.engine;
    if !engine.renumber_resources(&table) {
        return Err(Error::Invalid(
            "a resource is missing from the list, or two have the same key".to_owned(),
        ));
    }
    Ok(Loaded {
        engine,
        application: document.application,
    })
}

/// Remplace un fichier en une fois. Le texte est d'abord écrit à côté, dans un
/// fichier de même nom suivi de `.tmp` : en cas d'échec, l'ancien fichier reste intact.
///
/// # Errors
/// Renvoie l'erreur du système de fichiers.
pub fn write_file(path: &Path, text: &str) -> io::Result<()> {
    let mut name = path.as_os_str().to_owned();
    name.push(".tmp");
    let mut file = std::fs::File::create(&name)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    drop(file);
    std::fs::rename(&name, path)
}
