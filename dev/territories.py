"""Prepares src/data/territories.json (countries and regions of Europe) from Natural Earth.

Natural Earth is in the public domain: https://www.naturalearthdata.com
Run once, only to change the outlines:
    curl -fsSLO https://raw.githubusercontent.com/nvkelso/natural-earth-vector/master/geojson/ne_10m_admin_1_states_provinces.geojson
    docker compose -f dev/compose.yml up -d
    python3 dev/territories.py ne_10m_admin_1_states_provinces.geojson
Shapes are simplified together by PostGIS, so neighbours keep sharing the same border.
"""

import json
import pathlib
import re
import subprocess
import sys
import unicodedata

# Natural Earth gives small units for these countries: use their group instead.
GROUPED = {"FR", "IT", "ES", "BE", "HU", "IE", "SI", "LV", "BA"}
# Units too small to mean anything: the country is its own region.
WHOLE = {"MK", "MC", "LI", "SM", "AD", "VA", "MT", "LU", "ME", "XK", "GI", "JE", "GG", "IM", "AX", "FO", "MD"}
# Far from Europe, or nobody there to take a train.
SKIPPED = {"Bonaire", "Saba", "Sint Eustatius", "St. Eustatius", "Svalbard", "Bouvet Island", "Bouvetøya"}
COUNTRIES = {
    "FR": "France", "DE": "Allemagne", "AT": "Autriche", "BE": "Belgique", "NL": "Pays-Bas",
    "LU": "Luxembourg", "CH": "Suisse", "IT": "Italie", "ES": "Espagne", "PT": "Portugal",
    "GB": "Royaume-Uni", "IE": "Irlande", "PL": "Pologne", "CZ": "Tchéquie", "SK": "Slovaquie",
    "HU": "Hongrie", "RO": "Roumanie", "BG": "Bulgarie", "RS": "Serbie", "BA": "Bosnie-Herzégovine",
    "HR": "Croatie", "SI": "Slovénie", "ME": "Monténégro", "MK": "Macédoine du Nord", "AL": "Albanie",
    "GR": "Grèce", "DK": "Danemark", "SE": "Suède", "NO": "Norvège", "FI": "Finlande", "EE": "Estonie",
    "LV": "Lettonie", "LT": "Lituanie", "MC": "Monaco", "LI": "Liechtenstein", "SM": "Saint-Marin",
    "AD": "Andorre", "VA": "Vatican", "MT": "Malte", "XK": "Kosovo", "UA": "Ukraine",
    "BY": "Biélorussie", "MD": "Moldavie", "TR": "Turquie", "IS": "Islande",
}
NAMES = {
    "Provence-Alpes-Côte-d'Azur": "Provence-Alpes-Côte d'Azur",
    "Abruzzo": "Abruzzes", "Apulia": "Pouilles", "Calabria": "Calabre", "Campania": "Campanie",
    "Emilia-Romagna": "Émilie-Romagne", "Friuli-Venezia Giulia": "Frioul-Vénétie julienne",
    "Lazio": "Latium", "Liguria": "Ligurie", "Lombardia": "Lombardie", "Marche": "Marches",
    "Piemonte": "Piémont", "Sardegna": "Sardaigne", "Sicily": "Sicile", "Toscana": "Toscane",
    "Trentino-Alto Adige": "Trentin-Haut-Adige", "Umbria": "Ombrie", "Valle d'Aosta": "Vallée d'Aoste",
    "Veneto": "Vénétie", "Basilicata": "Basilicate",
    "Andalucía": "Andalousie", "Asturias": "Asturies", "Canary Is.": "Îles Canaries",
    "Cantabria": "Cantabrie", "Castilla y León": "Castille-et-León",
    "Castilla-La Mancha": "Castille-La Manche", "Cataluña": "Catalogne", "Extremadura": "Estrémadure",
    "Foral de Navarra": "Navarre", "Galicia": "Galice", "Islas Baleares": "Îles Baléares",
    "La Rioja": "La Rioja", "Murcia": "Murcie", "País Vasco": "Pays basque",
    "Valenciana": "Communauté valencienne", "Aragón": "Aragon",
    "Capital Region": "Bruxelles-Capitale", "Flemish": "Flandre", "Walloon": "Wallonie",
    "Central Hungary": "Hongrie centrale", "Central Transdanubia": "Transdanubie centrale",
    "Great Southern Plain": "Grande Plaine méridionale", "Northern Great Plain": "Grande Plaine septentrionale",
    "Northern Hungary": "Hongrie septentrionale", "Southern Transdanubia": "Transdanubie méridionale",
    "Western Transdanubia": "Transdanubie occidentale",
    "Federacija Bosna i Hercegovina": "Fédération de Bosnie-et-Herzégovine",
    "Repuplika Srpska": "République serbe de Bosnie",
    "Border": "Frontière (Irlande)", "Mid-East": "Moyen-Est", "Mid-West": "Moyen-Ouest",
    "Midlands": "Midlands (Irlande)", "South-East": "Sud-Est", "South-West": "Sud-Ouest", "West": "Ouest",
    "England": "Angleterre", "Scotland": "Écosse", "Wales": "Pays de Galles",
    "Northern Ireland": "Irlande du Nord",
}
PREFIX = re.compile(
    r"^(voïvodie|région|canton|județ|comitat|comté|district|province|oblast|raion)\s+(de la |de |du |des |d['’]|d’)",
    re.I,
)


def slug(text):
    text = unicodedata.normalize("NFKD", text).encode("ascii", "ignore").decode().lower()
    return re.sub(r"[^a-z0-9]+", "-", text).strip("-")


def region(p, country):
    """Code and French name of the region this unit belongs to."""
    if country in WHOLE:
        return country, COUNTRIES[country]
    if country == "GB":
        key = p["geonunit"]
    elif country in GROUPED and p["region"]:
        key = p["region"]
    else:
        name = PREFIX.sub("", p["name_fr"] or p["name"])
        name = {"Voblast de Homiel": "Homiel", "Plzeň-město": "Plzeň"}.get(name, name)
        name = name.removeprefix("D'")
        return p["iso_3166_2"], name[0].upper() + name[1:]
    return f"{country}-{slug(key)}", NAMES.get(key, key)


def main(source):
    rows = []
    for feature in json.load(open(source))["features"]:
        p = feature["properties"]
        country = {"KOS": "XK"}.get(p["adm0_a3"], p["iso_a2"])
        if country not in COUNTRIES or p["type_en"] == "Overseas department":
            continue
        if p["name"] in SKIPPED or p["type_en"] == "Special Municipality":
            continue
        code, name = region(p, country)
        rows.append([country, code, name, json.dumps(feature["geometry"])])

    quote = lambda s: "'" + s.replace("'", "''") + "'"
    sql = ["\\set ON_ERROR_STOP on", "BEGIN;",
           "CREATE TEMP TABLE unit (country text, code text, name text, geom geometry);"]
    sql += [
        f"INSERT INTO unit VALUES ({quote(c)}, {quote(k)}, {quote(n)}, "
        f"ST_MakeValid(ST_SetSRID(ST_GeomFromGeoJSON({quote(g)}), 4326)));"
        for c, k, n, g in rows
    ]
    sql.append("""
        CREATE TEMP TABLE merged AS
            SELECT country, code, min(name) AS name, ST_Union(geom, 0.00001) AS geom
            FROM unit GROUP BY country, code;
        CREATE TEMP TABLE region AS
            SELECT country, code, name, ST_CoverageSimplify(geom, 0.02) OVER () AS geom FROM merged;
        -- Tiny islands weigh a lot and show nothing.
        CREATE TEMP TABLE light AS
            SELECT country, code, name, ST_Multi(ST_Collect(part)) AS geom
            FROM (SELECT r.*, (ST_Dump(ST_CollectionExtract(ST_MakeValid(geom), 3))).geom AS part,
                         ST_Area(geom) AS total FROM region r) AS d
            WHERE ST_Area(part) > least(0.004, total * 0.2)
            GROUP BY country, code, name;
        \\t on
        \\pset format unaligned
        \\o /tmp/territories.txt
        SELECT json_build_object('kind', 'region', 'country', country, 'code', code, 'name', name,
                                 'geometry', ST_AsGeoJSON(geom, 3)::json)
        FROM light ORDER BY code;
        SELECT json_build_object('kind', 'country', 'country', country, 'code', country,
                                 'geometry', ST_AsGeoJSON(ST_Multi(ST_Union(geom, 0.001)), 3)::json)
        FROM light GROUP BY country ORDER BY country;
        \\o
        ROLLBACK;""")
    docker = ["docker", "exec", "-i", "lucioles-dev-db-1"]
    subprocess.run(docker + ["psql", "-q", "-U", "lucioles", "-d", "lucioles"],
                   input="\n".join(sql), text=True, check=True)
    lines = subprocess.run(docker + ["cat", "/tmp/territories.txt"], capture_output=True, text=True, check=True)
    items = [json.loads(line) for line in lines.stdout.splitlines() if line.strip()]
    for item in items:
        if item["kind"] == "country":
            item["name"] = COUNTRIES[item["code"]]
    target = pathlib.Path(__file__).parent.parent / "src/data/territories.json"
    text = ",\n".join(json.dumps(i, ensure_ascii=False, separators=(",", ":")) for i in items)
    target.write_text(f"[\n{text}\n]\n")
    print(len(items), "territories,", target.stat().st_size // 1024, "KiB")


main(sys.argv[1])
