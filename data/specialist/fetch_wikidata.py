#!/usr/bin/env python3
"""Fetch a narrow, science-focused Chinese-English term list from Wikidata.

Instead of processing the 100+ GB Wikidata dump, this asks the public SPARQL
endpoint for items that (a) belong to a science/maths/engineering/medicine
class or field, and (b) have an article on the Chinese Wikipedia, which is the
filter that keeps the list to terms a reader will plausibly meet rather than
millions of obscure species, compounds and genes.

Output: sources/wikidata.tsv with columns (zh falls back to the article title)
    qid  zh_hans  zh_hant  zh  en  en_description
(build_specialist.py reads it). Wikidata is CC0, so no attribution is required.

Usage:
    python fetch_wikidata.py                 # writes sources/wikidata.tsv
    python fetch_wikidata.py --out other.tsv
"""

from __future__ import annotations

import argparse
import csv
import json
import sys
import time
import urllib.parse
import urllib.request
from pathlib import Path

# QLever (a fast public Wikidata mirror) answers the big joins — taxa, maths
# concepts — that time out on the official endpoint, which is the fallback.
ENDPOINTS = ["https://qlever.dev/api/wikidata", "https://query.wikidata.org/sparql"]
USER_AGENT = "chinese-reader-dictionary-build/0.1 (offline dictionary build script)"

# (label, SPARQL pattern binding ?item). "class*" patterns follow subclass-of
# chains, because many technical concepts are modelled as subclasses rather
# than instances. Kept to classes whose trees are small enough not to time out.
QUERIES: list[tuple[str, str]] = [
    # Biology / medicine
    ("taxon", "?item wdt:P31 wd:Q16521 ."),
    ("gene", "?item wdt:P31 wd:Q7187 ."),
    ("protein", "?item wdt:P31 wd:Q8054 ."),
    ("protein family", "?item wdt:P31 wd:Q417841 ."),
    ("enzyme", "?item wdt:P31/wdt:P279* wd:Q8047 ."),
    ("cell type", "?item wdt:P31/wdt:P279* wd:Q189118 ."),
    ("anatomical structure", "?item wdt:P31/wdt:P279* wd:Q4936952 ."),
    ("disease", "?item wdt:P31/wdt:P279* wd:Q12136 ."),
    ("symptom", "?item wdt:P31/wdt:P279* wd:Q169872 ."),
    ("medication", "?item wdt:P31 wd:Q12140 ."),
    # Chemistry
    ("chemical element", "?item wdt:P31 wd:Q11344 ."),
    ("chemical compound", "?item wdt:P31 wd:Q11173 ."),
    # Since 2022 most compounds (e.g. benzene) are "type of chemical entity".
    ("type of chemical entity", "?item wdt:P31 wd:Q113145171 ."),
    ("group of chemical substances", "?item wdt:P31/wdt:P279* wd:Q17339814 ."),
    ("chemical reaction", "?item wdt:P31/wdt:P279* wd:Q36534 ."),
    ("mineral species", "?item wdt:P31 wd:Q12089225 ."),
    # Mathematics
    ("mathematical concept", "?item wdt:P31/wdt:P279* wd:Q24034552 ."),
    ("theorem", "?item wdt:P31 wd:Q65943 ."),
    ("branch of mathematics", "?item wdt:P31/wdt:P279* wd:Q1936384 ."),
    # Physics / engineering
    ("physical quantity", "?item wdt:P31/wdt:P279* wd:Q107715 ."),
    ("unit of measurement", "?item wdt:P31/wdt:P279* wd:Q47574 ."),
    ("scientific law", "?item wdt:P31/wdt:P279* wd:Q408891 ."),
    ("material", "?item wdt:P31 wd:Q214609 ."),
    # Anything whose "studied by" field is one of these disciplines.
    (
        "studied by a science",
        "VALUES ?field { wd:Q395 wd:Q413 wd:Q2329 wd:Q420 wd:Q11023 wd:Q11190 wd:Q21198 wd:Q12483 } "
        "?item wdt:P2579 ?field .",
    ),
]

# Chinese labels are inconsistent: some items only have zh-cn/zh-tw, and
# some none at all, so the Chinese Wikipedia article title is the last resort.
TEMPLATE = """
PREFIX wd: <http://www.wikidata.org/entity/>
PREFIX wdt: <http://www.wikidata.org/prop/direct/>
PREFIX schema: <http://schema.org/>
PREFIX rdfs: <http://www.w3.org/2000/01/rdf-schema#>
SELECT ?item ?hans2 ?hant2 ?zh ?en ?desc WHERE {{
  {pattern}
  ?article schema:about ?item ; schema:isPartOf <https://zh.wikipedia.org/> ; schema:name ?title .
  ?item rdfs:label ?en FILTER(LANG(?en) = "en")
  OPTIONAL {{ ?item rdfs:label ?hans FILTER(LANG(?hans) = "zh-hans") }}
  OPTIONAL {{ ?item rdfs:label ?cn FILTER(LANG(?cn) = "zh-cn") }}
  OPTIONAL {{ ?item rdfs:label ?hant FILTER(LANG(?hant) = "zh-hant") }}
  OPTIONAL {{ ?item rdfs:label ?tw FILTER(LANG(?tw) = "zh-tw") }}
  OPTIONAL {{ ?item rdfs:label ?zh0 FILTER(LANG(?zh0) = "zh") }}
  OPTIONAL {{ ?item schema:description ?desc FILTER(LANG(?desc) = "en") }}
  BIND(COALESCE(?hans, ?cn) AS ?hans2)
  BIND(COALESCE(?hant, ?tw) AS ?hant2)
  BIND(COALESCE(?zh0, ?title) AS ?zh)
}}
"""


def run_query(sparql: str, retries: int = 2) -> list[dict]:
    data = urllib.parse.urlencode({"query": sparql, "format": "json"}).encode()
    for endpoint in ENDPOINTS:
        for attempt in range(retries):
            req = urllib.request.Request(
                endpoint,
                data=data,
                headers={"User-Agent": USER_AGENT, "Accept": "application/sparql-results+json"},
            )
            try:
                with urllib.request.urlopen(req, timeout=300) as resp:
                    return json.load(resp)["results"]["bindings"]
            except Exception as e:  # timeouts and 429s: back off, retry, then try the next endpoint
                wait = 10 * (attempt + 1)
                print(f"    {endpoint} failed ({e}); retrying in {wait}s", file=sys.stderr)
                time.sleep(wait)
    print("    giving up on this query", file=sys.stderr)
    return []


def main() -> None:
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--out", type=Path, default=Path(__file__).parent / "sources" / "wikidata.tsv")
    args = p.parse_args()
    args.out.parent.mkdir(parents=True, exist_ok=True)

    rows: dict[str, list[str]] = {}
    for label, pattern in QUERIES:
        print(f"  {label}…", file=sys.stderr)
        results = run_query(TEMPLATE.format(pattern=pattern))
        before = len(rows)
        for r in results:
            qid = r["item"]["value"].rsplit("/", 1)[-1]
            get = lambda k: r.get(k, {}).get("value", "").replace("\t", " ").replace("\n", " ")
            if not (get("hans2") or get("zh") or get("hant2")):
                continue
            rows.setdefault(qid, [qid, get("hans2"), get("hant2"), get("zh"), get("en"), get("desc")])
        print(f"    {len(results):,} results, {len(rows) - before:,} new", file=sys.stderr)
        time.sleep(1)  # be polite to the public endpoints

    with open(args.out, "w", encoding="utf-8", newline="") as f:
        w = csv.writer(f, delimiter="\t", lineterminator="\n", quoting=csv.QUOTE_NONE, escapechar="\\")
        w.writerow(["qid", "zh_hans", "zh_hant", "zh", "en", "en_description"])
        w.writerows(rows.values())
    print(f"wrote {len(rows):,} terms to {args.out}", file=sys.stderr)


if __name__ == "__main__":
    main()
