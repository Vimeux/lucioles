# Lucioles

Carnet de voyages en train et en car : chaque trajet devient une ligne lumineuse sur une carte de nuit.
Projet personnel, pour une seule personne, en français.

- **Carte** : les trajets s'allument un par un, dans l'ordre chronologique.
- **Journal et voyages** : saisie rapide sur téléphone, prix, notes, photos.
- **Numéro de train** : gares, horaires et vrai tracé retrouvés grâce à Transitous.
- **Stats** : kilomètres, temps, dépenses, pays.

⚠️ L'app n'a ni compte ni mot de passe. Elle est faite pour un réseau privé (Tailscale par exemple),
jamais pour être exposée sur Internet.

## Lancer en local

Rust 1.99, Node 24 et Docker (pour PostGIS).

```
docker compose -f dev/compose.yml up -d
cp .env.example .env               # mot de passe de dev : lucioles-dev
(cd web && npm ci && npm run build)
cargo run -- import-stations data/stations.csv   # voir data/README.md
cargo run                          # http://localhost:8080
cargo test
```

La recherche par numéro demande `TRANSITOUS_USER_AGENT`, avec un contact, dans `.env`
([règles de Transitous](https://transitous.org/api/)). Installation sur un serveur : `docs/deploiement.md`.

## Données

- Gares : [base open data de Trainline](https://github.com/trainline-eu/stations), licence ODbL.
- Contours des pays et régions : [Natural Earth](https://www.naturalearthdata.com/), domaine public.
- Horaires et tracés : [Transitous et ses sources](https://transitous.org/sources/).
- Carte : [OpenFreeMap](https://openfreemap.org), © [OpenMapTiles](https://openmaptiles.org),
  © [contributeurs OpenStreetMap](https://www.openstreetmap.org/copyright).

Les réponses enregistrées pour les tests (`src/services/fixtures/`) sont de courts extraits de ces données
et gardent leur licence d'origine.

## Licence

Code sous licence [MIT](LICENSE). Écrit avec [Claude Code](https://claude.com/claude-code).
