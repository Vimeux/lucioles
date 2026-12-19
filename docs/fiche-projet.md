# Lucioles — fiche projet

19 décembre 2026

## Vision

Lucioles est un carnet de voyages en train et en car, perso, qui transforme chaque trajet en une ligne lumineuse sur une carte sombre. Au fil des années, la carte s’allume comme un essaim de lucioles, et les stats racontent tous ces voyages : kilomètres, temps à bord, dépenses, pays traversés.

L’app sert à retrouver et revivre ses voyages, pas à en préparer : elle ne gère que l’historique.

## Périmètre et décisions

| Sujet | Décision |
| --- | --- |
| Utilisateurs | Une seule personne, pas de comptes ni d’écran de connexion |
| Accès | Uniquement via Tailscale, depuis le Mac et l’iPhone |
| Format | Appli web installée sur l’iPhone (PWA), hébergée sur le serveur perso |
| Zone | France et Europe |
| Transports | Train (TGV, TER, Ouigo, Intercités, trains de nuit, trains étrangers) et car |
| Temporalité | Historique uniquement, pas de voyages à venir |
| Saisie | À la main, par numéro de train, par import des mails de réservation |
| Infos par trajet | Gares, date, horaires, type, numéro, prix payé, photos, note |
| Style | Sombre et cartographique, lignes lumineuses |

Hors périmètre : métro, tram, RER, avion, ferry, partage social, détection GPS automatique.

Licence : le code de Lucioles est publié en open source, ce qui respecte les conditions d’usage de Transitous.

## Fonctionnalités

La v1 couvre la saisie, la carte et les stats de base ; tout le reste vient ensuite, par ordre d’intérêt.

**v1 — le carnet utilisable**

- Base de gares européennes avec recherche et autocomplétion
- Ajout, modification et suppression d’un trajet à la main
- Regroupement de trajets en voyages (correspondances, allers-retours)
- Prix payé, note et photos sur chaque trajet
- Liste chronologique des trajets, filtrable par année et par type
- Carte sombre avec un trait lumineux par trajet
- Stats de base : kilomètres, temps à bord, nombre de trajets, gares visitées, dépenses

**v2 — la saisie facile et les vrais tracés**

- Ajout par numéro de train : gares et horaires retrouvés automatiquement
- Import des trajets lus dans les mails de billets (trains et cars, France et étranger), à valider un par un
- Tracé réel sur les voies à la place des lignes droites, distance réelle en kilomètres
- Arrêts de car via OpenStreetMap ou un point posé sur la carte
- Stats avancées : CO₂ évité par rapport à la voiture, records, plus long trajet, gare la plus fréquentée

**v3 — le côté ludique**

- Badges et défis, dessinés comme des lucioles qui s’allument
- Carte des pays et régions visités qui se colorent
- Récap annuel façon Wrapped
- Images à partager : ta carte ou un trajet en visuel prêt pour les réseaux

## Design et identité

Le nom donne toute l’identité : une nuit, et des lucioles qui s’allument là où tu es passé.

- **Carte** : fond très sombre, bleu nuit plutôt que noir pur, avec des frontières et des côtes à peine visibles.
- **Trajets** : des traits lumineux avec un léger halo. Plus un tronçon a été parcouru, plus il brille.
- **Couleurs par type** : une teinte chaude par famille (grande vitesse, régional, nuit, car), toutes dans des jaunes, ambres et verts « luciole ».
- **Gares** : de petits points qui scintillent doucement.
- **Badges** : chaque badge est une luciole, éteinte tant qu’il n’est pas débloqué.
- **Animations** : au chargement, les trajets s’allument un par un dans l’ordre chronologique. C’est l’effet signature de l’app.
- **Typographie** : sobre et lisible, chiffres en gros pour les stats, dans l’esprit d’une app sportive.
- **Icône** : une luciole stylisée dont la traînée lumineuse dessine un bout de voie ferrée.

## Architecture technique

Schéma (résumé en texte) : une seule app Rust sur le serveur, joignable via Tailscale.

- L'iPhone (PWA) et le Mac (navigateur) accèdent à l'app **Lucioles** (Rust, axum : API, front PWA, imports, tracés, stats) via Tailscale.
- Sur le serveur Ubuntu, dans Docker : Lucioles s'appuie sur **Postgres avec PostGIS**, un dossier de **photos compressées**, et **OpenRailRouting** (tracés calculés puis stockés).
- Sources externes : la **base des gares Trainline** (import CSV), **Transitous** (numéros de train, horaires) et les **mails de billets** (lus hors de l'app).

Une seule app Rust sert l’API et le front ; le moteur de tracés ne tourne que le temps de calculer les nouveaux trajets.

| Couche | Choix | Pourquoi |
| --- | --- | --- |
| Back | Rust, axum, sqlx | Même base que tes autres projets Rust |
| Base | PostgreSQL et PostGIS | Déjà installé sur le serveur ; PostGIS calcule les régions traversées et les kilomètres par pays |
| Front | HTML et TypeScript léger, PWA | Installable sur l’iPhone, pas de framework lourd |
| Carte | MapLibre GL, style sombre maison | Rendu fluide des lignes lumineuses et des halos |
| Déploiement | Docker sur le serveur Ubuntu | Comme mes autres services |
| Accès | Tailscale | Aucune exposition sur Internet, pas d’écran de connexion |
| Code | Écrit avec Claude Code, guidé par un CLAUDE.md | Comme mes autres projets |

## Sources de données

Toutes les données viennent de sources ouvertes et gratuites, compatibles avec un usage perso.

| Besoin | Source | Remarques |
| --- | --- | --- |
| Gares européennes | [Base des gares de Trainline](https://www.data.gouv.fr/datasets/5be56fd6634f4161bdf03fb2) | Environ 30 000 gares et arrêts dans 44 pays, codes UIC, coordonnées. Licence ODbL : citer la source |
| Recherche par numéro de train, tracés des trajets récents | [API Transitous (MOTIS 2)](https://transitous.org/api/) | Service communautaire européen, sans clé. Réservé aux projets libres et non commerciaux, peu gourmands. Envoyer un User-Agent identifiable |
| Tracé sur les voies | [OpenRailRouting](https://github.com/geofabrik/OpenRailRouting) | Calcul d’itinéraires sur les voies d’OpenStreetMap, auto-hébergé |
| Arrêts de car | OpenStreetMap (recherche d’adresses et d’arrêts) | Ou point posé à la main sur la carte |
| Fond de carte sombre | Tuiles OpenStreetMap vectorielles, style sombre personnalisé | À héberger ou à prendre chez un fournisseur gratuit |
| Pays et régions | Contours ouverts des pays et régions européennes | Pour la carte des territoires visités |

Transitous connaît surtout les horaires actuels : pour un trajet ancien, la recherche par numéro échouera souvent, et la saisie à la main prend le relais.

## Modèle de données

Le trajet est l’unité de base : un voyage regroupe un ou plusieurs trajets, et toutes les stats se calculent à partir des trajets.

| Table | Champs principaux | Rôle |
| --- | --- | --- |
| gares | id, nom, code\_uic, position (point PostGIS), pays, type (gare ou arrêt de car), source | Toutes les gares et arrêts connus, importés ou ajoutés à la main |
| voyages | id, titre, date\_debut, note | Regroupe des trajets : « Week-end à Lyon », un aller-retour, une série de correspondances |
| trajets | id, voyage\_id, gare\_depart\_id, gare\_arrivee\_id, depart\_le, arrivee\_le, mode (train ou car), type (TGV, TER, Ouigo, nuit…), operateur, numero, prix\_centimes, distance\_km, trace (ligne PostGIS), trace\_source (ligne droite, calculé, Transitous), note | Un tronçon parcouru entre deux gares |
| photos | id, trajet\_id, chemin\_fichier, legende, prise\_le | Photos compressées, stockées sur le disque du serveur |
| imports | id, source, identifiant\_mail et rang du trajet, trajet proposé, doute à vérifier, statut, trajet\_id | File d’attente : évite d’importer deux fois le même billet, rien n’entre dans le journal sans validation |
| badges | id, code, debloque\_le | Badges déjà vus ; les règles vivent dans le code, recalculées à partir des trajets |
| territoires | id, type (pays ou région), code, nom, pays, contour (PostGIS) | Contours des pays et régions |
| trajets\_territoires | trajet\_id, territoire\_id, visité ou traversé, part du trajet | Zones de chaque trajet |

Les prix sont stockés en centimes et les dates en heure locale avec leur fuseau, pour éviter les surprises entre pays. Les territoires permettent à PostGIS de croiser chaque tracé avec les frontières.

## Feuille de route

Chaque étape livre quelque chose d’utilisable avant de passer à la suivante.

1. **Socle** : projet Rust, base Postgres avec PostGIS et migrations, conteneur Docker, accès via Tailscale, import de la base des gares.
2. **Saisie** : formulaire avec autocomplétion des gares, liste des trajets, regroupement en voyages, prix et note. Objectif : commencer à tout noter.
3. **Carte** : carte sombre, un trait par trajet en ligne droite, couleurs par type, animation d’allumage.
4. **Stats de base** : kilomètres à vol d’oiseau en attendant les vrais tracés, temps, dépenses, gares, filtres par année.
5. **Photos** : envoi depuis l’iPhone, compression, galerie par trajet.
6. **Numéro de train** : recherche via Transitous, préremplissage des gares, horaires et tracé.
7. **Vrais tracés** : calcul sur les voies pour tous les trajets, distances réelles, recalcul des stats.
8. **Import des mails** : mails de billets lus hors de l'app (le serveur n'a aucun accès à la boîte), trajets mis en attente, écran de validation avant enregistrement.
9. **Côté ludique** : badges, pays et régions visités, récap annuel, images à partager.

## Risques et questions ouvertes

Le principal risque est le calcul des tracés sur les voies pour toute l’Europe avec 8 Go de RAM.

| Risque | Pourquoi | Parade |
| --- | --- | --- |
| Tracés européens trop gourmands | Les moteurs basés sur GraphHopper demandent beaucoup de mémoire : [environ 80 Go pour le réseau routier européen](https://discuss.graphhopper.com/t/running-out-of-120gb-of-memory-when-loading-planet-latest-osm-pbf/3675). OpenRailRouting ne garde que les voies ferrées, donc beaucoup moins, mais rien ne garantit que l’Europe tienne dans 8 Go | Tester d’abord la France et les pays visités. Calculer les tracés une fois et les stocker, pour pouvoir éteindre le moteur ensuite. Sinon, utiliser les tracés fournis par Transitous pour les trajets récents |
| Conditions d’usage de Transitous | L’API est [réservée aux projets libres et non commerciaux](https://transitous.org/api/), au mieux de leurs moyens | Publier le code en open source, limiter les appels et mettre les résultats en cache |
| Numéros de trains anciens introuvables | Les horaires disponibles sont surtout ceux en vigueur | Saisie à la main, la recherche par numéro n’étant qu’un raccourci |
| Import des mails fragile | Le format des confirmations change sans prévenir | Pas d'analyseur dans l'app : lecture à la demande hors du serveur, et un écran de validation avant enregistrement |
| Place sur le disque | La partition Ubuntu fait 100 Go et les photos s’accumulent | Compresser les photos, surveiller l’espace avec Beszel, sauvegarder la base chaque nuit avec pg\_dump |

Historique : le premier voyage est un trajet vers Londres, il y a plus de dix ans, réservé par quelqu’un d’autre ; il sera saisi à la main. Toutes les réservations faites ensuite sont dans la boîte Gmail, seule source de l’import.
