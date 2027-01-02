# Simwright · Spécifications d’architecture

Phase 0 · Architecture validée · 1er janvier 2027

Les [directives pour les applications](architecture-clients.md) complètent cette base.
Le moteur prend en charge les contenus et scénarios. Le [plan des sept modules
et des trois interfaces](contenus-editeurs.md) détaille les dépendances cibles.
Les éditeurs constituent un projet client indépendant. Bevy reste hors du moteur.

## 1. Périmètre et état des lieux

Le moteur est une bibliothèque Rust stable qui fait évoluer un monde sans écran,
sans joueur et sans accès obligatoire à une horloge système. Une application choisit
les modules, charge ses définitions et soumet des commandes.

Le moteur est indépendant des applications qui l’utilisent. Un premier cas industriel
couvre les stocks, les recettes, les machines et les délais de production. Les mêmes
mécanismes doivent convenir à d’autres domaines, avec leurs contraintes propres.

Chaque application possède ses contenus, ses règles particulières et sa présentation.
Le bois et la recette de référence appartiennent à un scénario d’essai.


Le dossier Moteur_commun est vide au début de l’étude, sans dépôt Git initialisé.
Sur ce Mac Apple Silicon, Rust par défaut est en 1.99.1, le canal stable en 1.99.0.
Cargo, rustfmt, Clippy, llvm-tools et uv sont présents. Copier 9.19.2 est accessible
dans le cache uv. La commande directe est absente du PATH et uvx rencontre une
restriction d’écriture dans son cache par défaut.

Le [guide commun](../../commun/README.md) désigne le [modèle Copier](../../modeles-projets/copier.yml).
En phase 1, utiliser sa version publiée v1.1.0, comme les projets voisins.
Proposition de réponses à consigner via Copier dans le dossier courant :

| Champ | Valeur proposée |
|---|---|
| projet, nom | Moteur commun, moteur-commun |
| description | Moteur de simulation déterministe et modulaire en Rust |
| langage, niveau, forge | rust, 3, github |
| licence, apmp | aucune, false |

Utiliser `uvx copier copy --vcs-ref v1.1.0 ../modeles-projets .` depuis Moteur_commun
avec un cache et un répertoire d’outils accessibles en écriture. Conserver les
réponses générées, le formatage, les contrôles et les exigences. Adapter le paquet
unique du modèle en racine virtuelle Cargo, édition 2024, resolver 3, minimum Rust
1.89 à vérifier, membres explicites sous crates/. Centraliser versions, lints et
profil release avec contrôle des débordements. Retirer les exemples générés et
leurs dépendances inutilisées. Vérifier les conflits de mise à jour Copier sur
Cargo.toml et les scripts. Versionner Cargo.lock pour le prototype.

## 2. Découpage recommandé

Créer chaque crate avec son premier comportement testé. Une flèche signifie
« dépend de ». Les traits pointillés décrivent des extensions envisagées.

```mermaid
graph TD
  sim_cli --> sim_engine
  sim_cli --> sim_persistence
  sim_persistence --> sim_engine
  sim_replay --> sim_persistence
  sim_engine --> sim_core
  sim_engine --> sim_industry
  sim_engine --> sim_resources
  sim_industry --> sim_resources
  sim_industry --> sim_core
  sim_industry --> sim_units
  sim_resources --> sim_units
  sim_engine -.-> sim_logistics
  sim_logistics -.-> sim_resources
  sim_engine -.-> sim_economy
  sim_engine -.-> sim_agents
  sim_agents -.-> sim_memory
  sim_agents -.-> sim_math
  sim_engine -.-> sim_energy
  sim_engine -.-> sim_thermal
  sim_energy -.-> sim_units
  sim_thermal -.-> sim_units
```

- **sim_core** possède temps, séquences, agenda générique et enveloppes typées.
  Les identifiants métier vivent avec leurs objets. Le noyau ignore les recettes.
- **sim_engine** possède l’état global, valide les références entre domaines,
  arbitre les conflits et expose la façade. Les modules calculent localement
  leurs changements. Seul l’assemblage coordonne un engagement multi-domaines.
- **sim_units** fixe les conventions physiques. **sim_resources** gère quantités,
  capacités, réservations et transferts. **sim_industry** porte recettes, machines,
  cycles et, initialement, une alimentation dédiée à puissance plafonnée.
- **sim_replay** note les demandes d’une partie et la rejoue depuis son départ.
- **sim_persistence** convertit une image publique versionnée en fichier et inversement.
  Le moteur produit et vérifie cette image. Cette direction évite une dépendance
  circulaire et laisse les entrées-sorties facultatives. **sim_cli** charge les
  fichiers, pilote le temps réel, affiche les résultats et mesure les coûts.
- Extraire **sim_energy** au premier réseau partagé avec stockage, pertes et
  priorités. **sim_thermal** calcule les échanges et la dissipation. Les coupler
  par des bilans de flux orchestrés par le moteur pour éviter une boucle de crates.
- **sim_logistics** possède les trajets, files, délais et marchandises en transit.
  **sim_economy** tient les écritures équilibrées en unités monétaires entières,
  les propriétés, entreprises, contrats et marchés. L’orchestrateur assure les
  échanges simultanés de biens et de monnaie.
- Commencer la mémoire dans **sim_agents** avec besoins, activités, compétences,
  relations et décisions. Extraire **sim_memory** quand oubli, transmission ou
  connaissances auront un second utilisateur. Extraire **sim_math** au premier
  besoin partagé de calcul ou de tirage reproductible.

À terme, sim_generation produit des définitions et états initiaux. sim_voxel
fournit un stockage spatial. sim_orbital et sim_hydrodynamics calculent des
évolutions physiques sur des intervalles bornés. Les applications assemblent ces
extensions avec le moteur via des commandes et des lectures typées. sim_render
et sim_network consomment la façade depuis l’extérieur. Bevy reste côté client.
Aucun adaptateur spécialisé à créer pendant le prototype.

## 3. Modèle de données et apprentissage Rust

| Approche | Emploi et compromis |
|---|---|
| Structures composées | WorldState possède les tables et l’agenda. Des champs privés protègent les invariants. Un changement de structure impose de revoir les sauvegardes. |
| Identifiants typés | MachineId(u64) et InventoryId(u64) sont distincts à la compilation. Allocation monotone contrôlée, sans réutilisation. Une suppression exige de traiter les références périmées. |
| BTreeMap et Vec | Ordre explicite et recherches logarithmiques pour les objets dynamiques. Un Vec dense facilite les parcours séquentiels des définitions figées, mais ses indices exigent une correspondance stable. |
| Arène générationnelle | Si les créations et suppressions deviennent fréquentes, une paire emplacement/génération détecte les anciens accès. Prévoir le coût des trous et de la sauvegarde des générations. |
| Graphes | Listes d’adjacence triées pour le routage, arêtes identifiées pour les capacités. Départager les chemins équivalents par identifiant. |
| ECS indépendant et colonnes | À évaluer pour parcourir un grand nombre d’agents par composant. Mesurer les gains de cache face au coût des requêtes, des migrations et de l’ordre déterministe. |
| Événements | Un agenda évite de sonder les machines inactives. Les systèmes continus conservent une fréquence fixe pour borner le coût des événements. |

WorldState possède ses données (ownership). Une consultation emprunte une vue
en lecture seule (&State). Sa durée de vie (lifetime) empêche de la conserver
pendant une mutation exclusive (&mut State). Pour un transfert, lire les deux
soldes, calculer les nouvelles valeurs, terminer les emprunts puis écrire les
résultats. On évite ainsi de copier le monde ou de verrouiller chaque stock.
Une interface asynchrone reçoit une projection possédée, limitée aux champs utiles.

Employer Scheduler<T> avec un type T déterminé à la compilation. Un enum fermé
rend le traitement exhaustif et facilite la sauvegarde. Sa taille dépend de la
plus grande variante, donc placer les données volumineuses dans les tables.
Un trait générique permet le dispatch statique et l’inlining au prix de code
machine potentiellement dupliqué. Réserver dyn Trait aux systèmes effectivement
choisis à l’exécution. L’appel indirect et la persistance des types concrets
compliquent alors le rejeu. Commencer avec des fonctions et des enums.

Chaque phase documentera en français le problème, les alternatives, les effets
mémoire, les coûts et les possibilités d’évolution du mécanisme Rust introduit.
Noms de code en anglais, Rustdoc et exemples pour chaque interface publique.

## 4. Temps et ordonnanceur hybride

Une date SimTime et une durée SimDuration encapsulent chacune un u64 en
nanosecondes. L’origine est relative au scénario. L’horizon est d’environ 584 ans.
Vérifier additions et conversions, rejeter tout dépassement. Pour les longues
chronologies spatiales, placer l’époque astronomique dans le scénario et réexaminer
l’horizon avant de figer le format disque.

Le pas de référence du prototype vaut 1 s. Un système périodique a une origine
et une période entière strictement positive. Sa prochaine échéance dérive de
l’échéance précédente. Exemple de fréquences possibles : régulation toutes les
100 ms, décision toutes les 2 s, marché toutes les 60 s. Une fin de fabrication
est un rendez-vous ponctuel. L’agenda saute aux dates utiles, y compris entre
deux pas. Un intégrateur à pas fixe ne s’exécute qu’à ses propres échéances.
Une observation intermédiaire conserve le reliquat sans introduire de pas physique
supplémentaire. Une physique future devra définir comment traiter une discontinuité
entre deux intégrations.

Le pilote convertit les durées réelles monotones en budget simulé par un rapport
entier p/q avec reste conservé. Pause : ignorer le temps réel écoulé et réinitialiser
la référence à la reprise. En pause, step avance explicitement d’un pas et reste
en pause. Le mode libre avance jusqu’à une cible sans attente. Le rendu peut relire
la dernière projection à sa propre cadence. Toute interaction externe reçoit une
date simulée et un numéro de séquence avant exécution.

### Traitement à la date t

1. Avancer jusqu’au minimum de la cible et de la prochaine échéance. Comptabiliser
   l’énergie due sur l’intervalle écoulé [précédente, t), au tarif déjà engagé.
2. Terminer les cycles échus, par MachineId croissant. Consommer les entrées
   réservées, matérialiser les sorties, libérer les engagements et émettre les faits.
3. Appliquer les commandes datées par séquence croissante, puis les systèmes
   périodiques dans un ordre stable défini par configuration.
4. Examiner les machines candidates par MachineId croissant. Engager chaque
   cycle admissible et programmer sa fin. Réexaminer les machines bloquées lors
   d’un changement pertinent. Interdire les cycles de durée nulle.
5. Publier les événements ordonnés et autoriser une lecture ou un instantané.
   Si la cible est atteinte, rendre la main.

Initialiser à t = 0 avec les mêmes règles. run_until(T) inclut toutes les
échéances à T. Répéter la même cible est idempotent. Refuser une cible passée.
L’agenda est un BinaryHeap avec Reverse sur une clé entière (date, phase,
priorité, identifiant stable, séquence unique). Pour les commandes, la séquence
prime sur l’émetteur. Sauvegarder dans l’ordre logique, indépendant du tas en mémoire.
Les réactions internes à date égale visent une phase ultérieure, sinon une date
future. Après clôture, la prochaine commande vise une date strictement future.
Les contrôles du pilote, dont la pause, restent accessibles à chaque borne.

## 5. Contrats, conflits et persistance

| Objet | Règle |
|---|---|
| Command | Demande datée. Vérifier syntaxe et date à la réception, puis droits applicables, références, soldes et capacités à l’exécution. |
| Event | Fait acquis, par exemple CycleCompleted. Diffusion après validation, sans rappel réentrant. |
| Query | Lecture par identifiant ou projection agrégée, sans mutation ni tirage aléatoire. |
| State | Horloge, instances, engagements, agenda, commandes en attente, compteurs et états aléatoires nécessaires à la poursuite. |
| Snapshot | Image possédée prise après clôture, incluant la version du format et les définitions résolues. |

Une commande produit un petit plan de modifications. Vérifier tous les calculs,
les identifiants, les séquences et les échéances avant la première écriture.
Appliquer sans opération métier encore susceptible d’échouer. Result distingue le
succès d’une erreur typée, par exemple UnknownInventory ou InsufficientStock.
Un rejet consomme la demande, conserve les soldes et engagements et fournit
un diagnostic au demandeur. Le journal conserve aussi les rejets. La première
commande valide obtient le stock, la suivante relit le solde. Une machine de
petit identifiant peut monopoliser un stock limité. Si nécessaire, un curseur
tournant persistant permettra de changer cette politique explicitement.

Enregistrer le début et la fin du cycle, les engagements, la puissance, l’énergie
déjà comptabilisée et la dernière date de comptage. Sauvegarder le prochain ID,
la prochaine séquence et la position du journal. Exclure les caches reconstructibles,
les handles de fichiers et l’heure du poste. Charger dans un état temporaire,
vérifier références, bornes, unicité des échéances et bilans avant remplacement.
Migrer version par version, rejeter les versions inconnues. Tester les fichiers
tronqués et conserver la précédente sauvegarde valide jusqu’à écriture réussie.

### Garantie de déterminisme

Pour le prototype entier, viser l’égalité exacte de l’état logique et des faits
ordonnés sur macOS, Linux et Windows à révision, définitions, paramètres, graine
et commandes datées identiques. Vérifier sur chaque cible avant de revendiquer
cette garantie. Exclure des comparaisons les durées de calcul et métadonnées hôtes.
Utiliser des entiers de taille fixe, opérations vérifiées et collections ordonnées.
Un hash de table, une adresse ou l’ordre d’arrivée réseau ne déterminent aucun choix.

Au premier tirage, figer algorithme, version, dérivation de flux indépendants par
système et état complet des flux. Pour une physique flottante, définir un périmètre
par cible et options de compilation, puis des tolérances physiques entre cibles.
Toute décision discrète sensible à un seuil nécessitera une règle d’arrondi testée.
Commencer en série. Un futur calcul parallèle lira un état figé et produira des
intentions fusionnées en ordre canonique avant engagement, sans verrou global.

Pour diagnostiquer une divergence, rejouer depuis un instantané avec le journal
ordonné, comparer aux points de contrôle périodiques, puis comparer les événements
et les champs par identifiant dans le premier intervalle divergent.

## 6. Grandeurs, contenu et dépendances

Séparer dimensions physiques et précision comptable. Stocker les pièces en unités
entières et les flux continus en multiples entiers d’un quantum défini par ressource.
Conserver le reste des conversions ou refuser une valeur non représentable. Pour
l’énergie, calculer en u128 les watts multipliés par les nanosecondes et conserver
le reste sous le joule. Distinguer température absolue et écart de température.
Prévoir masse, longueur, durée, surface, volume, vitesse, accélération, énergie,
puissance, température, pression, débit massique ou volumique et quantité de matière.

Un catalogue immuable associe une clé textuelle stable à une définition. Distinguer
forme physique (solide, liquide, gaz), comptage (discret, continu) et vecteur
énergétique. Un stock dynamique référence la définition avec un identifiant typé.
Pour tout stock, 0 ≤ réservé ≤ total et total + entrées promises ≤ capacité
dans la même unité. Un transfert conserve la somme source, transit et destination.
Vérifier les bilans massiques dès que les masses sont renseignées, consigner les
pertes et rejets. Le ratio de pièces 2 vers 1 seul ne précise aucune masse.

Proposer TOML pour les scénarios rédigés à la main, RON pour des variantes Rust
complexes si nécessaire et JSON pour les échanges et premiers instantanés lisibles.
JSON impose une convention pour les grands entiers lus en JavaScript. Pour le
prototype, réutiliser TOML pour la sauvegarde avec entiers larges encodés en chaînes
décimales et tables ordonnées représentées en listes. Mesurer avant de changer.

Séparer fichiers de définitions (ressources, matériaux, recettes, machines,
bâtiments, compétences, agents, paramètres économiques et physiques) et scénario
(instances, stocks, alimentation, graine et calendrier). Introduire les schémas
au rythme des modules. Charger en deux passes, détecter doublons et champs inconnus,
puis résoudre les références en ordre stable. Rapporter fichier, chemin, valeur et
contrainte, par exemple « recipes[0].duration_s vaut 0, durée positive requise ».
Vérifier en phase 5 qu’une recette modifiée fonctionne avec le même exécutable.

**Décision du 1er janvier 2027.** sim_units définit ses propres types entiers (masse en
milligrammes, puissance en milliwatts, énergie en picojoules) plutôt que d’intégrer uom
ou dimensioned. Trois grandeurs suffisent aujourd’hui, le calcul reste exact et la
compilation n’ajoute aucune dépendance. Réexaminer uom si les lois physiques demandent
de nombreuses dimensions dérivées. Les deux bibliothèques n’ont pas été comparées par mesure.

### Sélection préalable

Phase 1 avec la bibliothèque standard. Le modèle propose clap et thiserror.
Les différer tant que les arguments et erreurs restent simples. Examiner ces
candidats avant leur intégration :

- [uom](https://docs.rs/uom/latest/uom/) fournit le SI et l’analyse dimensionnelle
  statique, sous MIT ou Apache-2.0. Tester en phase 2 les conversions entières,
  la précision et le coût de compilation face à [dimensioned](https://docs.rs/dimensioned/latest/dimensioned/),
  qui encode les dimensions par des vecteurs de types. Critère : puissance × durée
  donne une énergie et une addition masse + énergie échoue à la compilation.
- [Serde](https://docs.rs/serde/latest/serde/) permet de dériver la conversion
  de structures de fichier distinctes de l’état privé. [toml](https://docs.rs/toml/latest/toml/)
  assure lecture et écriture. Les introduire à la première entrée-sortie structurée.

Les pages consultées affichent uom 0.38.0, dimensioned 0.8.0, serde 1.0.230 et
toml 1.2.3. Ce relevé sert à l’étude. Avant chaque ajout, relever les publications
et l’activité de maintenance, vérifier licence et dépendances transitives avec
cargo-deny, tester la version minimale de Rust et consigner la décision.

**Décision du 1er janvier 2027, sauvegardes.** Les entiers larges restent des entiers TOML :
toml 1.2.3 écrit et relit exactement u64 et u128, les chaînes décimales prévues plus haut sont
inutiles. Un outil limité à 63 bits ne lira pas ces fichiers. Ne sont enregistrées que les données
qui ne se recalculent pas : réservations, puissance prise, énergie engagée et dates de fin sont
reconstruites puis vérifiées. Une table finale révèle un fichier tronqué. Le journal des
demandes et le rejeu sont livrés par sim_replay.
Le format 2 ajoute la priorité des machines ; le format 1 reste lisible, avec une priorité nulle. Le format 3 ajoute la place
commune des lieux. Le format 4 ajoute le réglage des pièces gardées, faux dans les formats précédents.

Le format 5 ajoute la commande de plusieurs transferts. Le format 6 ajoute les batteries.
Le format 7 ajoute l’usure et l’entretien. Le format 8 ajoute le changement de recette.
Le format 9 ajoute les arrivages au hasard. Le format 10 ajoute les circuits thermiques et la chaleur des recettes. Le format 11 ajoute les recharges
prises sur la puissance commune. Le format 12 ajoute les marchés.
Le format 13 ajoute les observateurs et leurs observations. Le format 14 ajoute les seuils surveillés et les commandes
de capacité et de batterie. Le format 15 accepte un cycle sans engagement sur les stocks, pour une recette sans entrée
ni sortie qui prend de la puissance ou donne de la chaleur (éclairage, chauffage).

**Décision du 2 janvier 2027, seuils et jauges.** Les stocks gardent des marches, sans débit continu : une machine à
cycles de 60 s coûte 28 801 événements et 5 ms pour dix jours simulés. Un seuil donne un événement à sa date exacte.
Les débits d’un stock sont des estimations, au rythme des cycles en cours. Un stock ne se supprime pas : une capacité
nulle le ferme, sans laisser de machine ni de marché qui citerait un lieu absent.

**Décision du 2 janvier 2027, informations retardées.** Un observateur reçoit des photographies exactes à leur
date d’émission, après un délai calculé par l’application. Rumeurs et mensonges restent hors du moteur. Seule la
dernière observation émise est gardée, par observateur et par sujet : un message plus ancien arrivé après elle
ne la remplace pas. Observer ne change rien au monde. Le module reste dans sim_engine ; sim_agents attend les
métiers, les quarts et les règles de décision.

**Décision du 2 janvier 2027, marchés.** L’argent est une ressource, rangée dans un lieu qui sert de caisse :
il profite des transferts, des sauvegardes et du rejeu existants. Un solde n’est donc jamais négatif ; dettes et
échéances restent dans l’application. Le prix suit le stock par paliers, et une grosse vente les traverse. Un
échange peut être partiel et nomme alors son premier obstacle. Le total est arrondi une seule fois, en faveur
du marché : ni l’aller-retour ni le découpage ne rapportent. Les marchés sont dans sim_engine ; sim_economy
attend les contrats, les entreprises et les faillites.

**Décision du 2 janvier 2027, batteries.** Une batterie alimente une machine ou un groupe, à part de
l’alimentation commune. Un cycle réserve toute son énergie au départ : il ne s’arrête jamais en route.
Entre deux changements de débit, la charge suit une droite coupée à la capacité ; elle se calcule à toute
date, et la date où elle suffira au prochain cycle aussi, sans pas de temps ni cumul d’arrondis. La recharge
a sa propre source, sauf si l’application la branche sur la puissance commune : voir la décision sur la
puissance partagée.

**Décision du 2 janvier 2027, usure.** L’usure compte les cycles terminés, un entier exact et rejouable. À la
limite, la machine finit son cycle puis attend un entretien demandé par une commande datée. L’entretien est
une recette ordinaire faite par la machine : il passe par les mêmes contrôles de stock, de place et
d’énergie. Ni hasard ni usure au temps de marche tant qu’aucune application ne les demande.
Un robot qui change de travail reste une seule machine : sa recette change par une commande datée, plutôt que
de partager une usure entre plusieurs machines dont une seule travaille.

**Décision du 2 janvier 2027, hasard.** Chaque usage a sa propre suite, tirée de la graine de la partie et d’un
nom : ajouter une source ne change pas les tirages des autres. L’algorithme, SplitMix64, est écrit dans
sim_core et vérifié par des valeurs publiées : une dépendance pourrait changer la suite d’une version à
l’autre. Une source arrêtée continue ses tirages sans livrer, pour que son calendrier ne dépende pas des
arrêts. Ce qui ne tient pas dans le stock est perdu et signalé.

**Décision du 1er janvier 2027, journal.** Un enregistreur enveloppe le moteur et n’expose que les demandes
qu’il sait noter : un changement direct des stocks ne peut pas échapper au journal. Les demandes refusées y
figurent avec leur motif. Les événements n’y sont pas : le rejeu les redonne. La vitesse et la pause viennent
du temps réel et ne sont pas notées. Une empreinte tous les
256 événements situe un écart, même après un changement du moteur. Elle ignore les identifiants de
ressources, qui changent avec le catalogue, et ne couvre pas les stocks : comparer aussi l’état final.

**Décision du 2 janvier 2027, puissance partagée.** La recharge d’une batterie peut être prise sur la
puissance commune, à un rang, parmi les machines. Elle est recalculée à chaque examen et peut donc baisser à
tout moment ; un cycle commencé se termine toujours, même si la puissance commune baisse. Ce branchement est
un choix pour chaque batterie : sans lui, la recharge garde sa propre source. L’énergie prise est exactement
la charge gagnée plus ce que les cycles de la batterie ont consommé, et le budget d’énergie l’arrête à temps.

**Décision du 2 janvier 2027, chaleur.** Un circuit reçoit la chaleur des cycles et l’évacue par paliers, que
l’application calcule avec sa propre loi : une puissance quatrième rendrait les dates de seuil approchées. La
chaleur est définie nanoseconde par nanoseconde et calculée par sauts : le découpage des avances ne change
rien. Entre deux paliers, elle se fixe à leur limite. Un cycle commencé se termine, même si le circuit chauffe
trop, comme pour la puissance : l’interrompre obligerait à décider du sort des matières engagées. Le seuil
appartient à chaque machine, ce qui fixe l’ordre des arrêts. Un entretien reste possible à chaud, car il peut
réparer le refroidissement.

**Décision du 2 janvier 2027, ajouts en cours de partie.** L’enregistreur note aussi la création de lieux, de
machines et de batteries, et leurs réglages, aussitôt appliqués. Ce sont les fonctions du moteur, une par une,
et non une description groupée : rien ne démarre avant l’avance suivante, donc un ensemble incomplet n’agit
jamais. Une avance qui reste à la même date peut alors faire démarrer une machine : elle est notée quand le
monde a pu changer, sinon le rejeu ne saurait pas la placer entre deux ajouts. Le journal passe au format 3.

**Décision du 1er janvier 2027, transferts groupés.** Ils se font dans l’ordre donné, tous ou aucun, avec un
seul événement. Chacun profite de la place libérée par les précédents, contrairement à un travail réservé :
le déplacement est immédiat, donc un échange dans une soute pleine reste possible.

**Décision du 1er janvier 2027, pièces gardées.** Une machine bloquée peut garder les entrées libres que
son prochain cycle consommera. Ce n’est pas une réservation : à chaque examen, les machines passent dans
l’ordre et chacune met de côté sa part pour les suivantes. Deux machines ne peuvent donc pas se bloquer
l’une l’autre. Un outil rendu au même lieu n’est pas gardé, car il peut servir à fabriquer la pièce attendue.

**Décision du 1er janvier 2027, place commune.** Un lieu peut limiter la place totale de ses ressources,
en plus de la capacité de chacune. La place par unité est un entier choisi par l’application. Une entrée
promise compte dès sa réservation, et la place rendue par les entrées d’un travail ne compte qu’à sa fin.

**Décision du 1er janvier 2027, ordre des machines.** À une même date, les machines partent par
priorité croissante, puis par ordre de création. Priorité et nombre de cycles changent par commandes
datées, sans interrompre le cycle en cours.

## 7. Essais de réception du prototype

Hypothèses proposées : une machine alimentée dès t = 0, aucune perte, sortie
de capacité 50, puissance disponible 1 000 W, réserve énergétique non limitée.
Chaque démarrage réserve deux bois, une place de sortie et 1 000 W pendant 10 s.
Si un budget fini est donné, garantir aussi 10 000 J avant de démarrer. Les joules
sont débités progressivement. Un arrêt demandé empêche le prochain départ.
Priorité des motifs de blocage : matière, sortie, énergie. À 500 s la matière
manque et la sortie est pleine. Utiliser aussi une capacité de 51 pour isoler la cause.

| Date (s) | Cycles finis | Bois consommé | Bois total | Réservé | Libre | Produits | Énergie (J) | Machine |
|---:|---:|---:|---:|---:|---:|---:|---:|---|
| 0 | 0 | 0 | 100 | 2 | 98 | 0 | 0 | cycle 1 |
| 155 | 15 | 30 | 70 | 2 | 68 | 15 | 155 000 | cycle 16, fin à 160 |
| 300 | 30 | 60 | 40 | 2 | 38 | 30 | 300 000 | cycle 31 |
| 500 | 50 | 100 | 0 | 0 | 0 | 50 | 500 000 | manque de bois |

Pour toute seconde entière t de 0 à 500, le nombre de produits vaut la partie
entière de t/10, le bois total vaut 100 moins deux fois ce nombre et la consommation
vaut 1 000 × t joules. Vérifier ces relations en avançant directement et par étapes.

| Essai | Résultat exigé |
|---|---|
| Sauvegarder à 155 s, recharger dans un moteur neuf | Même état à 155 s, une seule fin à 160 s, même suite d’événements et état complet à 500 s que le témoin. |
| 999 W ou un seul bois | Aucun départ, aucune réservation ni consommation. |
| Budget de 15 000 J | Un cycle, 10 000 J consommés, 5 000 J disponibles, aucun second engagement. |
| Une seule place en sortie | Un produit, 98 bois libres, arrêt à 10 s. |
| Transfert vers une destination pleine | Rejet typé, aucun débit ni événement de transfert. |
| Pause à 155 s puis pas et reprise | Attente sans effet, pas à 156 s encore en pause, résultat final identique. |
| Deux machines, deux bois, deux places, 2 000 W | Le plus petit ID démarre seul, un seul produit à 10 s. |
| Deux machines, quatre bois, deux places, 2 000 W | Deux fins à 10 s en ordre d’ID, une seconde lecture à 10 s ne rejoue rien. |
| Même graine, mêmes commandes, cadences de lecture différentes | Mêmes événements métier et états aux dates communes. |

## 8. Feuille de route et critères de sortie

| Phase | Livraison | Preuve attendue |
|---|---|---|
| 1 | Copier, workspace, sim_core et sim_engine avec pilote minimal | Tests d’ordre, pas, pause, reprise, vitesse rationnelle, bornes, périodes multiples et dépassements. |
| 2 | sim_units, sim_resources et premier catalogue sim_content avec schémas et validation | Tests dimensionnels, réservations concurrentes, transferts atomiques et propriétés de conservation sur petits domaines exhaustifs. |
| 3 | sim_industry et assemblage | Vérifier les bilans à 300 et 500 s, la concurrence et les trois causes d’arrêt. |
| 4 | sim_persistence | Reprise à 155 s, fichiers invalides, version inconnue, comparaison du journal et du monde. |
| 5 | sim_scenario, sim_cli, catalogue externe, scénario et mesures | Exécution en processus séparés, inspection, reprise, modification de recette sans compilation et tableau de réception complet. |
| 6 | Extensions selon les besoins des applications | Routage avec conservation en transit, écritures équilibrées, décisions et oubli reproductibles, bilans énergétique et thermique. |

Après chaque phase, exécuter cargo build --workspace --locked, cargo test
--workspace --locked, cargo clippy --workspace --all-targets --locked -- -D warnings,
cargo fmt --all -- --check et rustdoc avec avertissements bloquants. Ajouter les
contrôles du modèle, dont la couverture de 70 % au niveau 3. Consigner versions,
résultats, corrections, limites et dette. Distinguer tests natifs et compilation
croisée. Tester sur les trois systèmes avec des scénarios de référence communs.

En phase 5, mesurer en release un trafic synthétique de 100, 1 000, 10 000 et
100 000 identifiants ayant chacun une échéance périodique. Refaire les mesures
avec de vrais agents en phase 6. Fixer la graine, la durée simulée, la distribution
des échéances et le nombre de requêtes. Comparer échéances simultanées et étalées.
Après échauffement, relever sur dix répétitions médiane et dispersion du temps
par pas, événements/s, mémoire résidente maximale, latence de recherche, taille
et coût de sérialisation, écriture disque et restauration séparées. Publier matériel,
OS, compilateur, révision, paramètres et état final de contrôle.

## 9. Décisions à valider et risques

Les choix les plus coûteux à réviser sont la résolution et l’horizon du temps,
l’ordre des phases à date égale, la stabilité des identifiants et des clés de
contenu, les quanta, le périmètre du déterminisme et le contrat de sauvegarde.
Les figer dans des tests avant d’accumuler des scénarios.

La garantie énergétique par cycle suppose une alimentation prévisible. Une panne
en cours de cycle exigera une règle explicite de suspension, de reprise ou de perte.
Les sauts temporels risquent de masquer une évolution continue. Comparer chaque
nouveau système à une exécution de référence à petits pas. Mesurer la contention
et les coûts de l’agenda avant de décider du partitionnement spatial, des niveaux
de détail, de l’agrégation des zones éloignées ou du parallélisme.

Architecture validée le 1er janvier 2027. Voir le bilan dans [le README](../README.md).
