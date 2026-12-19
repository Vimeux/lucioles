# Déploiement

Exemple réel d'installation sur un serveur perso (Ubuntu, Docker, Traefik), joignable uniquement par Tailscale.
À adapter : `serveur` est l'alias SSH de la machine, `lucioles.example.org` l'adresse de l'app.

⚠️ L'app n'a ni compte ni mot de passe : ne jamais l'exposer sur Internet.

## Vue d'ensemble

| Élément | Valeur |
| --- | --- |
| Dossier | `~/docker/lucioles/` (700) : `docker-compose.yml`, `.env` (600), `src/` (code), `data/` (gares), `photos/` (photos compressées, propriétaire 65532, 755), `backup.sh`, `systemd/` |
| Conteneurs | `lucioles-db-1` (`postgis/postgis:18-3.6-alpine`, épinglée), `lucioles-app-1` (image `lucioles:<commit>` construite sur place) |
| Réseaux | `internal` (interne, base + app) ; `proxy` (Traefik, alias `lucioles`, port 8080). Aucun port publié |
| Accès | Traefik `~/docker/traefik/dynamic/lucioles.yml` ; DNS `lucioles.example.org` vers l'IP Tailscale du serveur |
| Sauvegarde | `lucioles-backup.timer`, 20 h (heure de Paris) → `~/backups/lucioles/<date>/`, 14 jours. Photos incluses, en liens physiques vers la sauvegarde précédente |

Le `.env` contient `DB_PASSWORD` (aléatoire, généré sur le serveur), `LUCIOLES_IMAGE=lucioles:<commit>` et
`TRANSITOUS_USER_AGENT` (nom, version et contact ; vide : recherche par numéro de train désactivée).

## Mettre à jour

Depuis le Mac, dans le dépôt, sur un commit propre :

```bash
SHA=$(git rev-parse --short HEAD)
ssh serveur 'rm -rf ~/docker/lucioles/src.new && mkdir -m 700 ~/docker/lucioles/src.new'
git archive HEAD | ssh serveur 'tar -x -C ~/docker/lucioles/src.new'
ssh serveur 'cd ~/docker/lucioles && mv src src.prev && mv src.new src'
```

Puis sur le serveur, dans `~/docker/lucioles` :

```bash
./backup.sh                                            # sauvegarde avant toute mise à jour
cp -p .env .env.$(date +%Y%m%d-%H%M%S).bak
sed -i "s/^LUCIOLES_IMAGE=.*/LUCIOLES_IMAGE=lucioles:$SHA/" .env
docker compose build app
docker compose up -d --no-build --wait
```

Les migrations s'appliquent au démarrage de l'app. Si `docker-compose.yml` change, le recopier depuis `src/`
(après une copie `.bak`) et vérifier avec `docker compose config -q`.

Retour arrière : remettre l'ancienne valeur de `LUCIOLES_IMAGE` dans `.env` et `docker compose up -d --no-build`
(l'ancienne image reste sur la machine). Si une migration a changé la base, restaurer la sauvegarde.

## Réimporter les gares

```bash
curl -sSfL -o data/stations.csv https://raw.githubusercontent.com/trainline-eu/stations/master/stations.csv
chmod 644 data/stations.csv          # lisible par l'utilisateur du conteneur (65532)
docker compose run --rm -T import-stations </dev/null
```

## Mettre des trajets en attente de validation

La liste (privée, jamais dans le dépôt) passe par l'entrée standard, sans être écrite sur le serveur :

```bash
ssh <serveur> 'cd ~/docker/lucioles && docker compose exec -T app /usr/local/bin/lucioles import-proposals -' < trajets.json
```

Relancer la commande est sans danger : les trajets déjà validés ou ignorés ne reviennent pas.

## Restaurer une sauvegarde

```bash
D=~/backups/lucioles/<date>
(cd "$D" && sha256sum -c SHA256SUMS)
docker compose stop app
docker compose exec -T db dropdb -U lucioles lucioles </dev/null        # ⚠️ destructif
docker compose exec -T db createdb -U lucioles lucioles </dev/null
docker compose exec -T db pg_restore -U lucioles -d lucioles --no-owner < "$D/lucioles-db.dump"
sudo rsync -rt --chown=65532:65532 "$D/photos/" photos/     # remet les photos manquantes, n'en supprime aucune
docker compose start app
```

Pour récupérer une seule photo supprimée par erreur : la retrouver dans `~/backups/lucioles/<date>/photos/`
et la renvoyer depuis l'app.

## Pièges

- `docker compose exec/run -T` lit l'entrée standard : dans un script ou via `ssh`, ajouter `</dev/null`.
- Le conteneur tourne sous l'utilisateur 65532 : les fichiers montés (`data/`) doivent lui être lisibles,
  et `photos/` lui appartenir (sinon l'app refuse de démarrer).
- Si le serveur dort la nuit, planifier les tâches en journée (`Persistent=true` rattrape un oubli).
