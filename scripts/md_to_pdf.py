#!/usr/bin/env python3
"""Fiche de veille github-radar -> PDF (HTML/CSS rendu par Chromium).

Usage : python scripts/md_to_pdf.py <input.md> <output.pdf>
Lit fiche.md + raw_meta.json + analysis.json dans le même dossier.
"""
from __future__ import annotations

import json
import re
import sys
import unicodedata
from datetime import datetime, timezone
from html import escape
from pathlib import Path

from markdown_it import MarkdownIt
from playwright.sync_api import sync_playwright

CSS = """
*{box-sizing:border-box}
html{-webkit-print-color-adjust:exact;print-color-adjust:exact}
body{margin:0;font:9.5pt/1.45 "Segoe UI","Noto Sans",Arial,sans-serif;color:#1d2733}
a{color:#1457a8;text-decoration:none;overflow-wrap:anywhere}
header{border-top:5px solid #14293f;padding-top:10px}
.eyebrow{font-size:7.5pt;letter-spacing:.14em;text-transform:uppercase;color:#5d6b7a}
h1{font-size:21pt;line-height:1.15;margin:3px 0 4px;color:#14293f;overflow-wrap:anywhere}
h2{font-size:12pt;color:#14293f;border-bottom:1px solid #cbd3dc;padding-bottom:3px;margin:17px 0 7px;break-after:avoid}
h3{font-size:10.5pt;margin:11px 0 4px;break-after:avoid}
h4,h5,h6{font-size:9.5pt;margin:8px 0 3px;break-after:avoid}
p{margin:0 0 6px;orphans:3;widows:3} ul,ol{margin:0 0 7px;padding-left:17px} li{margin:1px 0}
.lede{font-size:10.5pt;margin:7px 0}
.tag{display:inline-block;border:1px solid #c5d3e3;background:#eef3f9;border-radius:9px;padding:0 7px;margin:0 3px 3px 0;font-size:7.5pt}
.box{border:1px solid;border-left-width:5px;border-radius:3px;padding:7px 10px;margin:9px 0;break-inside:avoid;overflow-wrap:anywhere}
.box ul{margin:3px 0 0}
.warn{background:#fff5dc;border-color:#c98a00}
.info{background:#edf4fc;border-color:#3d76b8}
.alert{background:#fdecec;border-color:#b3261e}
.kpis{display:grid;grid-template-columns:repeat(4,1fr);gap:7px;margin:10px 0}
.kpi{border:1px solid #cbd3dc;border-top:3px solid #14293f;border-radius:3px;padding:6px 8px;min-width:0}
.kpi span{display:block;font-size:7pt;text-transform:uppercase;letter-spacing:.08em;color:#5d6b7a}
.kpi b{font-size:16pt;color:#14293f;overflow-wrap:anywhere}
table{width:100%;border-collapse:collapse;margin:5px 0 10px;font-size:8.5pt}
thead{display:table-header-group} tr{break-inside:avoid}
th,td{border:1px solid #cbd3dc;padding:3px 6px;text-align:left;vertical-align:top;overflow-wrap:break-word}
.long{overflow-wrap:anywhere;word-break:break-all}
th{background:#e9eef4;color:#14293f}
tbody tr:nth-child(even){background:#f8f9fb}
.meta th{width:19%;font-weight:600} .meta td{width:31%}
pre{background:#f3f5f7;border:1px solid #dde2e8;border-radius:3px;padding:7px 9px;white-space:pre-wrap;overflow-wrap:anywhere;font-size:8pt}
code{font-family:Consolas,"Cascadia Mono","DejaVu Sans Mono",monospace;font-size:.92em;background:#f3f5f7;overflow-wrap:anywhere}
blockquote{margin:6px 0;padding-left:10px;border-left:3px solid #cbd3dc;color:#4b5866}
.note{font-size:7.5pt;color:#5d6b7a}
"""


def load_json(path: Path, warnings: list[str]) -> dict:
    if not path.exists():
        warnings.append(f"{path.name} absent")
        return {}
    try:
        data = json.loads(path.read_text(encoding="utf-8-sig"))
    except (OSError, ValueError) as exc:
        warnings.append(f"{path.name} illisible ({type(exc).__name__})")
        return {}
    if not isinstance(data, dict):
        warnings.append(f"{path.name} : un objet JSON est attendu")
        return {}
    return data


def first(data: dict, *keys):
    for key in keys:
        if data.get(key) not in (None, "", [], {}):
            return data[key]
    return None


def as_list(value) -> list[str]:
    if value in (None, "", [], {}, False):
        return []
    if isinstance(value, list):
        return [text for item in value for text in as_list(item)]
    if isinstance(value, dict):
        return [" · ".join(f"{k} : {', '.join(as_list(v)) or '—'}" for k, v in value.items())]
    return [str(value)]


def number(value) -> float | None:
    if isinstance(value, bool):
        return None
    try:
        return float(value)
    except (TypeError, ValueError):
        return None


def fmt(value) -> str:
    n = number(value)
    if n is not None and n.is_integer():
        return f"{int(n):,}".replace(",", "\u202f")
    if isinstance(value, bool):
        return "oui" if value else "non"
    return ", ".join(as_list(value)) or "—"


def confidence(value) -> str:
    n = number(value)
    if n is None:
        return fmt(value)
    return f"{n:.0%}" if 0 <= n <= 1 else f"{n:g}"


def parse_date(value) -> datetime | None:
    try:
        date = datetime.fromisoformat(str(value).replace("Z", "+00:00"))
    except ValueError:
        return None
    return date if date.tzinfo else date.replace(tzinfo=timezone.utc)


def date_label(value) -> str:
    date = parse_date(value)
    if not date:
        return "—"
    days = max((datetime.now(timezone.utc) - date).days, 0)
    return f"{date:%d/%m/%Y} (il y a {fmt(days)} j)"


def safe_url(value) -> str | None:
    text = str(value or "").strip()
    return text if re.match(r"https?://\S+$", text, re.I) else None


def link(url) -> str:
    good = safe_url(url)
    return f'<a href="{escape(good)}">{escape(good)}</a>' if good else escape(fmt(url))


def normalize(text: str) -> str:
    text = unicodedata.normalize("NFKC", text).casefold()
    return re.sub(r"[^\w]+", " ", text).strip()


SOURCE_BANNERS = {
    "mock": (
        "warn",
        "ANALYSE MOCK / NON VÉRIFIÉE (mock)",
        "Contenu simulé par --mock : ne pas l’utiliser pour décider. "
        "Les métadonnées viennent de raw_meta.json.",
    ),
    "cli_wrapper": (
        "warn",
        "ANALYSE CLI WRAPPER (cli_wrapper)",
        "Réponse produite par une commande externe (OMNIRADAR_LLM_CMD) : outil local, "
        "wrapper ou script de test. Ce n’est pas une analyse LLM standard.",
    ),
    "llm_api": (
        "info",
        "ANALYSE LLM API (llm_api)",
        "Réponse produite par une API compatible OpenAI. "
        "Affirmations à vérifier dans le dépôt.",
    ),
}


def analysis_source_label(analysis: dict) -> str | None:
    source = analysis.get("analysis_source")
    if isinstance(source, str) and source.strip().lower() in SOURCE_BANNERS:
        return source.strip().lower()
    return None


def origin_banner(analysis: dict, fiche: str) -> str:
    """Bandeau d'origine : utilise analysis_source (V2), sinon détection héritée V1."""
    source = analysis_source_label(analysis)
    if source:
        kind, title, text = SOURCE_BANNERS[source]
        return (f'<div class="box {kind}"><b>{escape(title)}</b><br>'
                f'{escape(text)}</div>')

    # Fichier V1 sans analysis_source : détection de secours par marqueurs.
    marker = re.compile(r"\[mock\]|--mock|\bmock[ _-](analysis|mode|llm|provider)\b|\banalyse[ _-]mock\b", re.I)
    text = fiche + "\n" + json.dumps(analysis, ensure_ascii=False)
    if marker.search(text):
        return ('<div class="box warn"><b>ANALYSE MOCK / NON VÉRIFIÉE</b><br>'
                'Contenu simulé : ne pas l’utiliser pour décider. Les métadonnées viennent de raw_meta.json.</div>')
    if not analysis:
        return '<div class="box warn"><b>ORIGINE DE L’ANALYSE INCONNUE / NON VÉRIFIÉE</b></div>'
    return ('<div class="box warn"><b>ORIGINE DE L’ANALYSE NON RENSEIGNÉE (fichier V1)</b><br>'
            'Relancer l’analyse avec la V2 pour indiquer la source (mock, cli_wrapper, llm_api).</div>')


def metadata_table(meta: dict) -> str:
    stars = number(first(meta, "stars", "stargazers_count"))
    forks = number(first(meta, "forks", "forks_count"))
    issues = number(first(meta, "open_issues", "open_issues_count"))
    created = parse_date(meta.get("created_at"))
    lic = meta.get("license")
    if isinstance(lic, dict):
        lic = first(lic, "spdx_id", "name", "key")
    ratio = f"{forks / stars:.1%}" if stars and forks is not None else "—"
    load = f"{issues * 1000 / stars:.1f}" if stars and issues is not None else "—"
    pace = "—"
    if created and stars is not None:
        months = max((datetime.now(timezone.utc) - created).days / 30.44, 1)
        pace = f"{stars / months:.1f}"
    cells = [
        ("Langage", fmt(meta.get("language"))), ("Licence", fmt(lic)),
        ("Création", date_label(meta.get("created_at"))), ("Dernier push", date_label(meta.get("pushed_at"))),
        ("Forks", fmt(forks)), ("Forks / étoiles", ratio),
        ("Issues / 1 000 étoiles", load), ("Étoiles / mois (moy.)", pace),
        ("Branche", fmt(meta.get("default_branch"))), ("Archivé", fmt(meta.get("archived"))),
        ("Fork d’un autre dépôt", fmt(meta.get("fork"))), ("Site", None),
    ]
    rows = ""
    for i in range(0, len(cells), 2):
        rows += "<tr>" + "".join(
            f"<th>{escape(k)}</th><td>{link(meta.get('homepage')) if v is None else escape(v)}</td>"
            for k, v in cells[i:i + 2]) + "</tr>"
    return (f'<h2>Métadonnées et signaux calculés</h2><table class="meta"><tbody>{rows}</tbody></table>'
            '<p class="note">Âges calculés à la date de génération. Le compteur d’issues de l’API GitHub '
            'inclut les pull requests ouvertes. Ces ratios ne mesurent pas la qualité du code.</p>')


def markdown_body(fiche: str) -> str:
    md = MarkdownIt("commonmark", {"html": False, "linkify": True}).enable(["table", "strikethrough", "linkify"])
    md.linkify.set({"fuzzy_link": False})

    def text(self, tokens, idx, options, env):
        parts = re.split(r"(\S{25,})", tokens[idx].content)
        return "".join(f'<span class="long">{escape(t)}</span>' if i % 2 else escape(t)
                       for i, t in enumerate(parts))

    md.add_render_rule("text", text)
    md.add_render_rule("image", lambda self, tokens, idx, options, env: escape(tokens[idx].content))
    return md.render(fiche)


def extra_sections(analysis: dict, fiche: str) -> str:
    known = normalize(fiche)
    sections = (
        ("Fonctionnement", "what_it_does"), ("Cas d’usage", "use_cases"),
        ("Limites et risques", "limits_and_risks"), ("Pistes d’intégration", "integration_ideas"),
        ("Informations manquantes", "missing_info"),
    )
    out = ""
    for title, key in sections:
        items = [t for t in as_list(analysis.get(key)) if normalize(t) not in known]
        if items:
            out += f"<h2>{title}</h2><ul>" + "".join(f"<li>{escape(t)}</li>" for t in items) + "</ul>"
    return out


def build_html(md_path: Path) -> tuple[str, str]:
    fiche = md_path.read_text(encoding="utf-8-sig")
    fiche = re.sub(r"\A---\s*\n.*?\n---\s*(\n|\Z)", "", fiche, flags=re.S)
    warnings: list[str] = []
    meta = load_json(md_path.parent / "raw_meta.json", warnings)
    analysis = load_json(md_path.parent / "analysis.json", warnings)

    name = str(first(meta, "full_name") or first(analysis, "repo_name")
               or md_path.parent.name.replace("__", "/"))
    url = safe_url(first(meta, "html_url"))
    if not url and re.fullmatch(r"[\w.-]+/[\w.-]+", name):
        url = f"https://github.com/{name}"
    tags = list(dict.fromkeys(as_list(analysis.get("tags")) + as_list(meta.get("topics"))))
    folder = first(analysis, "folder") or md_path.parent.parent.name

    fiche_body = re.sub(r"\A\s*# [^\n]*\n", "", fiche)
    cards = (
        ("Confiance", confidence(analysis.get("confidence_score"))),
        ("Coût d’intégration", fmt(analysis.get("integration_cost"))),
        ("Étoiles", fmt(first(meta, "stars", "stargazers_count"))),
        ("Issues + PR ouvertes", fmt(first(meta, "open_issues", "open_issues_count"))),
    )
    summary = " ".join(as_list(analysis.get("summary") or meta.get("description")))
    lede = f'<p class="lede">{escape(summary)}</p>' if summary and normalize(summary) not in normalize(fiche) else ""

    flags = as_list(analysis.get("security_flags"))
    if meta.get("archived") is True:
        flags.append("Dépôt archivé (raw_meta.json)")
    if flags:
        security = ('<div class="box alert"><b>Points de sécurité et d’attention</b><ul>'
                    + "".join(f"<li>{escape(f)}</li>" for f in flags) + "</ul></div>")
    else:
        security = ('<div class="box info"><b>Sécurité :</b> aucun flag renseigné. '
                    'Cela ne vaut pas audit.</div>')
    missing = ""
    if warnings:
        missing = f'<div class="box warn"><b>Données incomplètes :</b> {escape(" ; ".join(warnings))}</div>'

    source = analysis_source_label(analysis)
    source_txt = f" · source {source}" if source else ""

    page = f"""<!doctype html><html lang="fr"><head><meta charset="utf-8">
<title>{escape(name)} — fiche de veille</title><style>{CSS}</style></head><body>
<header><div class="eyebrow">Veille technique · {escape(fmt(folder))}{escape(source_txt)} · générée le {datetime.now():%d/%m/%Y}</div>
<h1>{escape(name)}</h1><p>{link(url) if url else ''}</p>
<div>{''.join(f'<span class="tag">{escape(t)}</span>' for t in tags)}</div></header>
{origin_banner(analysis, fiche)}{missing}{lede}
<div class="kpis">{''.join(f'<div class="kpi"><span>{escape(k)}</span><b>{escape(v)}</b></div>' for k, v in cards)}</div>
{security}{metadata_table(meta)}
<main>{markdown_body(fiche_body)}</main>
{extra_sections(analysis, fiche)}
</body></html>"""
    return page, name


def render_pdf(page_html: str, name: str, output: Path) -> None:
    bar = ('<div style="width:100%;margin:0 15mm;font-family:Arial;font-size:7px;color:#697686;'
           'display:flex;justify-content:space-between">{}</div>')
    with sync_playwright() as p:
        browser = p.chromium.launch()
        try:
            page = browser.new_page(java_script_enabled=False)
            page.route("**/*", lambda route: route.abort())
            page.set_content(page_html, wait_until="load")
            page.pdf(
                path=str(output), format="A4", print_background=True, display_header_footer=True,
                margin={"top": "17mm", "bottom": "17mm", "left": "15mm", "right": "15mm"},
                header_template=bar.format(f"<span>github-radar</span><span>{escape(name)}</span>"),
                footer_template=bar.format(
                    '<span>Document de veille · à vérifier avant décision</span>'
                    '<span>Page <span class="pageNumber"></span> / <span class="totalPages"></span></span>'),
            )
        finally:
            browser.close()


def main(argv: list[str]) -> int:
    if len(argv) != 3:
        print("Usage : python scripts/md_to_pdf.py <input.md> <output.pdf>", file=sys.stderr)
        return 2
    source, output = Path(argv[1]).resolve(), Path(argv[2]).resolve()
    try:
        output.parent.mkdir(parents=True, exist_ok=True)
        page_html, name = build_html(source)
        render_pdf(page_html, name, output)
    except Exception as exc:
        message = f"Erreur md_to_pdf : {type(exc).__name__}: {exc}"
        print(message.encode("ascii", "backslashreplace").decode(), file=sys.stderr)
        return 1
    print(f"PDF: {output}".encode("ascii", "backslashreplace").decode())
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
