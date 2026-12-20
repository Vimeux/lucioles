# Lucioles

Carnet de voyages en train et en car, perso, pour un seul utilisateur.
Chaque trajet devient une ligne lumineuse sur une carte sombre ; l'app calcule des stats,
des badges et un récap annuel. Historique uniquement : pas de voyages à venir.

La fiche projet complète (vision, fonctionnalités, design, risques) est dans `docs/fiche-projet.md` :
la consulter pour le détail. Ce fichier résume ce qu'il faut savoir pour coder.

## Principes

- Une seule personne utilise l'app : pas de comptes, pas d'écran de connexion, pas de multi-utilisateurs.
- L'app n'est jamais exposée sur Internet : accès uniquement via Tailscale.
- Le code est open source (condition d'usage de l'API Transitous). Aucun secret dans le dépôt.
- Chaque étape de la feuille de route doit laisser l'app utilisable avant de passer à la suivante.
- Faire simple : pas de framework front lourd, pas de microservices, une seule app Rust.
- Langue de l'interface : français. Code, noms de variables et commits : anglais.

## Stack

| Couche | Choix |
| --- | --- |
| Back | Rust (édition 2021), axum, tokio, sqlx (PostgreSQL), serde, tracing |
| Base | PostgreSQL 18 + PostGIS 3.6, conteneur dédié `postgis/postgis:18-3.6-alpine` (version épinglée par empreinte) |
| Géométries | PostGIS côté base ; conversion via `ST_AsGeoJSON` / `ST_GeomFromGeoJSON` dans les requêtes, ou la crate `geozero` (feature sqlx) |
| Front | HTML + TypeScript léger, bundlé avec Vite, servi par axum (`tower-http::ServeDir`) |
| Carte | MapLibre GL JS 6.20 (chargé à la demande), style sombre maison (`web/src/map/style.ts`), tuiles vectorielles OpenFreeMap sans clé (passage possible à des PMTiles hébergés sur le serveur) |
| PWA | manifest + service worker minimal (installable sur iPhone) |
| Déploiement | Docker Compose sur le serveur Ubuntu |
| Accès | adresse privée via Traefik (réseau Docker `proxy`, aucun port publié), DNS vers l'IP Tailscale : joignable par le tailnet seulement |

## Structure du dépôt

```
lucioles/
├── CLAUDE.md
├── docs/
│   └── fiche-projet.md    # fiche projet complète
├── Cargo.toml
├── src/
│   ├── main.rs            # démarrage, config, routeur
│   ├── config.rs          # variables d'environnement
│   ├── db.rs              # pool sqlx, migrations au démarrage
│   ├── error.rs           # type d'erreur commun -> réponses HTTP
│   ├── routes/            # handlers axum, un fichier par ressource
│   ├── models/            # structs partagées (Station, Trip, Journey…)
│   └── services/          # import des gares, stats, Transitous, tracés, import mails
├── migrations/            # migrations sqlx (sqlx migrate add <nom>)
├── web/                   # front Vite + TypeScript
│   ├── index.html
│   ├── src/
│   └── public/            # manifest, icônes, service worker
├── data/                  # fichiers importés (gares), ignorés par git sauf un README
├── dev/compose.yml         # PostGIS local pour le développement (127.0.0.1:5433)
├── docker-compose.yml     # déploiement sur le serveur (~/docker/lucioles/)
├── deploy/                # sauvegarde, unités systemd, route Traefik (copiés sur le serveur)
└── Dockerfile             # build multi-étapes : front, puis Rust, image finale légère
```

## Modèle de données

Le trajet (`trips`) est l'unité de base. Un voyage (`journeys`) regroupe un ou plusieurs trajets.
Toutes les stats se calculent à partir des trajets.

- `stations` : id, name, uic_code, country (ISO 2 lettres), kind (`train` | `bus`), position `geography(Point, 4326)`,
  time_zone (IANA), is_main, is_suggestable, source (`trainline` | `manual`), source_ref (id dans la source, unique avec source)
- `journeys` : id, title, started_on, note
- `trips` : id, journey_id (nullable), from_station_id, to_station_id, departed_at, arrived_at, departure_time_known,
  mode (`train` | `bus`), train_type (TGV, TER, Ouigo, Intercités, nuit, étranger…), operator, number,
  price_cents, distance_km, track `geography(LineString, 4326)`, track_source (`straight` | `transitous` | `direct` | `connection` |
  `road` | `routed`), distance_manual_km, track_searched_at, note
- `photos` : id, trip_id, file_path, caption, taken_at, width, height, size_bytes, upload_id (unique, évite les doublons si l'envoi est repris)
- `imports` : id, source (texte libre), message_id + position (unique : plusieurs trajets par mail), status (`pending` | `imported` | `ignored`),
  proposal (jsonb, champs de `TripInput`), journey_title, warning, trip_id
- `transitous_cache` : key, payload (jsonb), fetched_at — départs d'une gare (gardés un jour), circulations et
  tracés par liaison et famille (gardés ; recherche sans résultat : 7 jours)
- `badges` : badges déjà vus (code unique, date) ; les règles vivent dans `services/badges.rs` et sont toujours recalculées à partir des trajets
- `territories` : id, kind (`country` | `region`), code, name, country, geom `geography(MultiPolygon, 4326)` ; chargée au démarrage
  depuis `src/data/territories.json` quand sa version change (`data_versions`)
- `trip_territories` : trip_id, territory_id, visited (monté ou descendu dans la zone) ou seulement traversée, share (part du trajet).
  Recalculée quand un trajet change (`trips.territories_ready`, remis à faux par un déclencheur)

Règles :
- Heures saisies = heures locales de la gare concernée, converties par PostgreSQL (`AT TIME ZONE`, Europe/Paris par défaut).
  Sans date d'arrivée, une arrivée avant le départ passe au lendemain. Heure inconnue : midi local, `departure_time_known = false`.
- Recherche des gares : colonne générée `search_name` (`normalize_station_name` : sans accents, « saint » = « st »), index trigramme.
- Tests base de données : `#[sqlx::test]`, avec le PostGIS de dev (`DATABASE_URL`) ; chaque test a sa base jetable.
- Durée d'un trajet : exacte si les deux heures sont connues, sinon estimée (temps fixe + distance / vitesse de la famille,
  `estimate_minutes`). Jamais stockée en base, toujours signalée par « ≈ » à l'écran.
- Prix en centimes (entier), jamais en flottant. Prix inconnu : « — », jamais 0 €.
- Photos : fichiers dans `PHOTOS_DIR`, nommés par le serveur (`<id>-<horodatage>.jpg` et `-thumb.jpg`), jamais réutilisés
  (cache navigateur permanent). Pas d'original conservé. Supprimer un trajet supprime ses photos.
- Dates en `timestamptz`. Afficher dans le fuseau de la gare concernée.
- Territoires : seuls les pays et régions visités comptent pour les badges et les totaux ; une zone traversée est affichée plus pâle.
  Sans vrai tracé, un trajet ne compte que ses zones de départ et d'arrivée.
- Images à partager (`web/src/night/`) : dessinées sur le téléphone, **jamais de prix**, rien n'est publié par l'app.
- Index GiST sur toutes les colonnes géométriques.
- Un vrai tracé est gardé tant que gares et mode ne changent pas, ni le numéro (`transitous`, la circulation exacte)
  ou le type (autres sources).
- `distance_km` (`services/tracks.rs`) : distance saisie à la main, sinon longueur du tracé, sinon estimation
  (vol d'oiseau × coefficient de la famille), toujours signalée par « ≈ ».
- Recherche du tracé, en arrière-plan après l'enregistrement : train direct de la même famille, sinon direct, sinon avec
  correspondances (détour limité), route pour les cars. Le tracé doit commencer et finir près des gares.
- Les durées estimées partent du vol d'oiseau (vitesses calibrées ainsi), pas de `distance_km`.
- Tant qu'aucun vrai tracé n'existe, `track` est une ligne droite entre les deux gares (`track_source = 'straight'`).

## Sources de données externes

- **Gares** : base open data de Trainline (`stations.csv`, séparateur `;`, licence ODbL).
  Import par une commande dédiée, idempotent (upsert sur l'id Trainline). Citer la source dans l'app.
- **Transitous** (API MOTIS 2, `https://api.transitous.org/api/`) : recherche par numéro de train et tracés
  des trajets récents. Règles : User-Agent identifiable avec un contact, appels rares,
  résultats mis en cache en base, jamais d'appel en boucle. Ne connaît surtout que les horaires actuels :
  la saisie manuelle reste toujours possible.
- **Contours des pays et régions** : Natural Earth (domaine public), simplifiés par `dev/territories.py` (PostGIS de dev) dans
  `src/data/territories.json`, embarqué dans l'application.
- **OpenRailRouting** : en réserve, non utilisé (Transitous suffit à l'étape 7). Calcul des tracés sur les voies. Lancé à la demande, les tracés
  sont stockés en base pour pouvoir arrêter le moteur. Le serveur n'a que 8 Go de RAM :
  commencer par la France et les pays visités, ne pas tenter toute l'Europe d'un coup.
- **Mails de billets** (étape 8) : lus hors de l'app, par Claude avec son connecteur Gmail en lecture seule, à la demande.
  Le serveur n'a aucun accès à la boîte. La liste des trajets (format : `models/import.rs`) passe par l'entrée standard de
  `import-proposals` et n'entre jamais dans le dépôt. Les prochains billets : saisie par numéro de train, ou nouvel import.

## Design

Identité « Lucioles » : une nuit, et des lucioles qui s'allument là où on est passé.

- Fond de carte bleu nuit (pas noir pur), frontières et côtes à peine visibles.
- Trajets en traits lumineux avec un léger halo ; un tronçon souvent parcouru brille plus.
- Une teinte chaude par famille (grande vitesse, régional, nuit, car) : jaunes, ambres, verts « luciole ».
- Gares en petits points qui scintillent doucement.
- Effet signature : au chargement, les trajets s'allument un par un dans l'ordre chronologique.
- Stats en gros chiffres, typographie sobre et lisible.
- Mobile d'abord : la saisie d'un trajet doit tenir en quelques gestes sur iPhone.
- Icônes : un seul jeu dessiné au trait (`web/src/icons.ts`), jamais d'emoji ni de caractère en guise d'icône (sauf les drapeaux).
  Badges : un médaillon par code (`web/src/badgeArt.ts`) ; une nouvelle règle dans `services/badges.rs` demande son dessin.
- Carte sur téléphone : outils à portée du pouce, compteur de kilomètres qui monte pendant l'allumage, traits plus fins de loin.
- Journal : trajets groupés par voyage (par mois sans voyage), prix alignés à droite.

## Commandes

```
docker compose -f dev/compose.yml up -d   # PostGIS local
cargo run                       # lance l'API (charge .env)
cargo test
cargo clippy -- -D warnings
cargo fmt
sqlx migrate add <nom>          # nouvelle migration
cargo run -- import-stations data/stations.csv
cd web && npm run dev           # front en dev, proxy vers l'API
cargo run -- import-proposals trajets.json   # met des trajets en attente de validation (« - » : entrée standard)
cargo run -- healthcheck        # vérifie /api/health (utilisé par Docker)
docker compose up -d --build    # déploiement sur le serveur (voir docs/deploiement.md)
```

## Configuration (.env, non versionné ; fournir un .env.example)

```
DATABASE_URL=postgres://lucioles:***@localhost:5433/lucioles
BIND_ADDR=127.0.0.1:8080
STATIC_DIR=web/dist
PHOTOS_DIR=data/photos
TRANSITOUS_USER_AGENT=Lucioles/0.1 (+contact)
```

## Feuille de route

1. ✅ **Socle** (terminé le 2026-12-19) : projet Rust, PostGIS, migrations, Docker, accès via Tailscale
   (adresse privée), import des gares, sauvegarde quotidienne. Détail : `docs/deploiement.md`.
2. ✅ **Saisie** (terminé le 2026-12-19) : formulaire avec autocomplétion des gares, journal, voyages, prix et note,
   horaires facultatifs (`departure_time_known`), arrêts créés à la main (position via Nominatim), PWA installable.
3. ✅ **Carte** (terminé le 2026-12-19) : écran d'accueil, `GET /api/map` (GeoJSON trajets + gares), arcs du grand cercle,
   familles (grande vitesse, régional, nuit, car) calculées dans `models/family.rs`, éclat selon le nombre de passages,
   allumage chronologique, gares qui scintillent, bulles, filtres année et famille.
4. ✅ **Stats de base** (terminé le 2026-12-19) : écran Stats, `GET /api/stats?year=&mode=` (`services/stats.rs`, aussi utilisé
   par les totaux du journal) : km (réels depuis l'étape 7), temps, dépenses, gares, pays des gares, par famille, par année ou par mois.
5. ✅ **Photos** (terminé le 2026-12-19) : compression sur le téléphone (2048 px, JPEG, sans GPS, `web/src/photoPrepare.ts`),
   envoi une par une avec reprise, galerie par trajet et par voyage, plein écran avec légende, vignette dans le journal,
   photos incluses dans la sauvegarde.
6. ✅ **Numéro de train** (terminé le 2026-12-19) : `GET /api/trains` (`services/transitous.rs`) à partir de la gare de
   départ, de la date et du numéro ; préremplissage, vrai tracé coupé entre les deux gares. Date trop ancienne
   (plus de quelques jours) : horaires actuels du même jour de la semaine, signalés « à vérifier ».
7. ✅ **Vrais tracés** (terminé le 2026-12-19) : `POST /api/trips/{id}/track` (`services/tracks.rs`), tracés Transitous
   cherchés après chaque enregistrement, bouton « Chercher les vrais tracés » dans le journal, distances réelles partout,
   estimation sinon, distance modifiable à la main.
8. ✅ **Import des mails** (terminé le 2026-12-19) : `import-proposals` (`services/imports.rs`) met les trajets lus dans les mails
   en attente, écran « À valider » (valider, corriger, ignorer, doublons et doutes signalés), `GET /api/imports`.
   Rien n'entre dans le journal sans validation ; un trajet validé ou ignoré n'est jamais reproposé.
9. ✅ **Côté ludique** (terminé le 2026-12-19) : pays et régions visités ou traversés (`services/territories.rs`, bouton
   « Territoires » de la carte, liste dans les stats), 22 badges (`services/badges.rs`, écran Badges), récap annuel
   (`GET /api/recaps/{année}`, `web/src/views/recap.ts`), images à partager en format story ou carré
   (carte, trajet, récap : `web/src/night/`).

Les neuf étapes sont terminées : la suite se décide au cas par cas.

## Façon de travailler

- Avant une étape, proposer un court plan et attendre mon accord.
- Dépôt public : aucune adresse, aucun nom de machine ni e-mail dans le code, la doc et les commits
  (détails du serveur dans un fichier privé, hors du dépôt).
- Ne jamais pousser la branche locale `historique-prive` (pousser `main` seulement).
- Petits commits, un sujet par commit.
- Tests sur la logique métier (stats, import des gares, analyse des mails avec de vrais exemples anonymisés).
- Ne jamais supprimer de données en base sans me demander.
- Sauvegarde : `pg_dump` quotidien de la base `lucioles` ; surveiller l'espace disque (partition de 100 Go).
- Mettre à jour la section « Feuille de route » de ce fichier quand une étape est terminée.
