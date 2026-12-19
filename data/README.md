# data/

Fichiers importés, non versionnés (sauf ce README).

## Gares : `stations.csv`

Base open data des gares de Trainline, licence ODbL
(<https://github.com/trainline-eu/stations>, aussi sur data.gouv.fr).

```
curl -sSfL -o data/stations.csv https://raw.githubusercontent.com/trainline-eu/stations/master/stations.csv
cargo run -- import-stations data/stations.csv
```

L'import est idempotent : il met à jour les gares déjà connues (clé : id Trainline) et ajoute les nouvelles.
Il ignore les villes (regroupements de gares, sauf celles qui sont en fait une gare, comme Nevers), les aéroports et les lignes sans coordonnées.
