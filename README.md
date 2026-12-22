<div align="center">

# 📡 github-radar

**Capture · Analyse · Fiche Markdown / PDF**

*Transforme une URL GitHub en fiche technique structurée et validée.*

![Rust](https://img.shields.io/badge/Rust-2021-orange?logo=rust&logoColor=white)
![Edition](https://img.shields.io/badge/Cargo-ready-blue?logo=rust)
![License](https://img.shields.io/badge/license-MIT-green)
![Version](https://img.shields.io/badge/version-0.3.0-blue)
![Tests](https://img.shields.io/badge/tests-42%20unitaires-brightgreen)

</div>

---

## 📑 Sommaire

- [Présentation](#-présentation)
- [Nouveautés V3](#-nouveautés-v3)
- [Nouveautés V2](#-nouveautés-v2)
- [Fonctionnalités](#-fonctionnalités)
- [Arborescence du projet](#-arborescence-du-projet)
- [Prérequis](#-prérequis)
- [Installation](#-installation)
- [Démarrage rapide](#-démarrage-rapide)
- [Commandes CLI](#-commandes-cli)
- [Modes d'analyse et `analysis_source`](#-modes-danalyse-et-analysis_source)
- [Variables d'environnement](#-variables-denvironnement)
- [Pipeline de traitement](#-pipeline-de-traitement)
- [Artefacts générés](#-artefacts-générés)
- [File d'attente et encodage UTF-8](#-file-dattente-et-encodage-utf-8)
- [Dédoublonnage et noms canoniques](#-dédoublonnage-et-noms-canoniques)
- [Sécurité](#-sécurité)
- [Validation de l'analyse](#-validation-de-lanalyse)
- [Tests](#-tests)
- [Dépannage](#-dépannage)
- [Limites](#-limites)
- [Feuille de route](#-feuille-de-route)

---

## 🎯 Présentation

**github-radar** est un utilitaire en ligne de commande (Rust) pour la veille technique GitHub.
Il prend une URL de dépôt, récupère ses métadonnées et son README via l'API GitHub, demande à un modèle d'IA de classer et résumer le dépôt dans un JSON strict, puis produit une fiche Markdown exportable en PDF.

Le README n'est jamais exécuté et reste traité comme une **donnée non fiable**.

```
URL GitHub ──▶ inbox.jsonl ──▶ API GitHub ──▶ LLM (mock / OpenAI / CLI) ──▶ validation ──▶ fiche.md ──▶ fiche.pdf
                                    │               │
                                    │               └── source tracée : mock | cli_wrapper | llm_api
                                    └── nom canonique full_name (redirections/renommages)
                                                │
                                                └── échec après 1 retry ──▶ data/quarantine/ ──▶ radar retry
```

---

## 🆕 Nouveautés V3

| Changement | Détail |
|---|---|
| **`radar suggest-readme <README.md>`** | Analyse légère d'un README isolé : catégorie, tags, stack détectée et pistes de matching. Aucun réseau, aucune écriture, `data/inbox.jsonl` non touché. Option `--top <n>` (défaut 3). |
| **Manifeste des projets locaux** | `config/projects.example.json` (versionné) sert de modèle ; `config/projects.local.json` (ignoré par Git) décrit tes projets : `name`, `stack`, `tags`, `needs`, `goals`. Fichier absent ⇒ matching ignoré avec message explicite, sans erreur bloquante. |
| **Moteur de matching local** | `src/match_projects.rs` calcule un score déterministe et explicable : dossier (+25), tags partagés (+15 ×2 max), langage/stack (+25), besoins/objectifs (+10 ×2 max). Total ≤ 100, tri par score décroissant puis nom croissant, top N. |
| **Intégration dans la fiche** | Les correspondances sont stockées dans `analysis.json` (`project_matches`) et rendues dans `fiche.md` (section « Correspondances avec les projets locaux »), donc dans le PDF via `scripts/md_to_pdf.py`. |
| **Confidentialité README-only** | Le LLM reçoit uniquement les métadonnées GitHub et le README tronqué/nettoyé. Le code source, l'arborescence, les chemins locaux et le manifeste des projets ne sont jamais envoyés. |
| **Tests unitaires Rust** | 42 tests : `suggest-readme`, scoring, égalité/tri des scores, absence de `config/projects.local.json`, etc. |
| **Version** | `0.3.0`. Les fichiers V2 sans `project_matches` restent lisibles (liste vide par défaut). |

---

## 🆕 Nouveautés V2

| Changement | Détail |
|---|---|
| **`radar retry --status <failed\|quarantined\|all>`** | Remet en attente les entrées en échec et/ou en quarantaine, sans éditer `inbox.jsonl` à la main. |
| **`radar run --folder <name>`** | Force le dossier de sortie pour le run. Le nom doit exister dans `config/categories.json` ; sinon la commande s'arrête avec la liste des valeurs possibles. |
| **Nom canonique `full_name`** | `fetch_meta` dérive `owner` / `repo` du `full_name` renvoyé par GitHub. Une URL redirigée (`diegosouzapw/OmniRoute` → `cheaper-inference/OmniRoute`) est détectée comme doublon d'une entrée déjà analysée et n'est pas réanalysée. |
| **`analysis_source`** | Nouveau champ dans `analysis.json` et `fiche.md` : `mock`, `cli_wrapper` ou `llm_api`. Posé par le pipeline, jamais par le modèle. `scripts/md_to_pdf.py` affiche un bandeau distinct pour chaque source. |
| **Encodage de `inbox.jsonl`** | Lecture tolérante : BOM UTF-8 retiré (en tête et en milieu de ligne), fichier hérité Windows-1252 / Latin-1 récupéré. Écriture UTF-8 sans BOM. Messages d'erreur nettoyés sur une ligne et plafonnés à 1 000 caractères. |
| **Tests unitaires Rust** | 29 tests (`cargo test`) : URL, `full_name`, validation, score 0..100, coût, repli `misc`, source d'analyse, encodage de la file. |
| **Version** | `0.2.0`. Les fichiers V1 restent lisibles (`analysis_source` absent ⇒ `llm_api` par défaut). |

---

## ✨ Fonctionnalités

| | Fonctionnalité | Détail |
|---|---|---|
| 📥 | **Capture** | Normalise l'URL (`owner/repo`), dédoublonne et ajoute l'entrée dans `data/inbox.jsonl`. |
| 🔎 | **Lecture GitHub** | Métadonnées (langage, licence, étoiles, topics, dates…) + README brut. `GITHUB_TOKEN` optionnel. |
| 🔁 | **Nom canonique** | Résout `full_name` via l'API (redirections incluses) et évite les doublons après renommage. |
| 🛡️ | **Anti-injection** | README tronqué à 16 000 caractères, isolé entre délimiteurs, motifs suspects signalés dans `security_flags`. |
| 🤖 | **Analyse IA** | Mode `--mock` déterministe, API compatible OpenAI, ou hook CLI/FreeBuff (`OMNIRADAR_LLM_CMD`). |
| 🏷️ | **Source tracée** | `analysis_source` = `mock`, `cli_wrapper` ou `llm_api`, visible dans la fiche et le PDF. |
| ✅ | **Validation stricte** | Champs requis, `confidence_score` 0–100, `integration_cost`, `folder` autorisé (repli `misc`). 1 retry, puis quarantaine. |
| ♻️ | **Reprise** | `radar retry --status all` remet échecs et quarantaines en attente. |
| 📁 | **Dossier forcé** | `radar run --folder <name>` range un run entier dans une catégorie choisie. |
| 📝 | **Fiche Markdown** | Source de vérité : résumé, cas d'usage, limites, pistes d'intégration, métadonnées, source. |
| 📄 | **Export PDF** | Délègue à un outil externe configurable (`scripts/md_to_pdf.py`, `pandoc`, etc.). Un échec PDF n'arrête pas l'export. |
| 🧩 | **Matching local** | Score déterministe et explicable (dossier, tags, langage/stack, besoins/objectifs), top 3 projets, calculé localement et jamais envoyé au LLM. |
| 📄 | **`suggest-readme`** | Analyse légère d'un README isolé (catégorie, tags, stack, pistes de matching) sans réseau ni modification de la file. |
| 🩺 | **Diagnostic** | `radar doctor` vérifie config, prompt, dossiers, file (par statut), variables et outil PDF. |

---

## 🗂️ Arborescence du projet

```text
github-radar/
├── Cargo.toml                    # Manifeste Cargo (v0.3.0, dépendances, métadonnées)
├── Cargo.lock                    # Versions verrouillées des dépendances
├── README.md                     # Documentation du projet (V3)
├── LICENSE                       # Licence MIT
├── requirements-pdf.txt          # Dépendances Python de scripts/md_to_pdf.py
├── config/
│   ├── categories.json           # Catégories autorisées + mots-clés + dossier de repli
│   ├── projects.example.json     # Modèle de manifeste des projets locaux (versionné)
│   └── projects.local.json       # Ton manifeste local (ignoré par Git, non versionné)
├── prompts/
│   └── analyze_repo.txt          # Prompt d'analyse avec délimiteurs anti-injection
├── scripts/
│   ├── md_to_pdf.py              # Rendu HTML/CSS → PDF Playwright, bandeau analysis_source
│   ├── fake_llm_valid.py         # Wrapper de test : réponse JSON valide (source cli_wrapper)
│   └── fake_llm_quarantine.py    # Wrapper de test : réponse invalide (quarantaine)
├── src/
│   ├── main.rs                   # Point d'entrée, file (UTF-8), commandes add/run/retry/suggest-readme/export/doctor
│   ├── cli.rs                    # Définition Clap (options, sous-commandes, RetryStatus)
│   ├── models.rs                 # Structures, ProjectMatch, AnalysisSource, validation, rendu Markdown, tests
│   ├── fetch_github.rs           # URL, full_name canonique, client GitHub, nettoyage README, tests
│   ├── analyze_llm.rs            # Modes mock / OpenAI / CLI, parsing JSON, retry, tests
│   ├── render_pdf.rs             # Export PDF via outil externe configurable
│   └── match_projects.rs         # Matching local : manifeste, scoring, suggest-readme, tests
└── data/                         # Créé à l'exécution (non versionné)
    ├── inbox.jsonl               # File d'attente UTF-8 sans BOM (une entrée JSON par ligne)
    ├── repos/
    │   └── <folder>/
    │       └── <owner__repo>/
    │           ├── raw_meta.json # Métadonnées GitHub normalisées (nom canonique)
    │           ├── analysis.json # Analyse validée + analysis_source + project_matches
    │           ├── fiche.md      # Fiche Markdown (source de vérité, correspondances incluses)
    │           └── fiche.pdf     # Export PDF (généré par export --all)
    └── quarantine/
        └── <owner>__<repo>__<timestamp>.json   # Analyse rejetée après 2 tentatives
```

---

## 📋 Prérequis

- **Rust** stable (édition 2021) et **Cargo**
- **Optionnel** : `GITHUB_TOKEN` pour passer le quota API GitHub à un niveau plus élevé
  (sans token : 60 requêtes/heure)
- **Optionnel** : Python + `requirements-pdf.txt` (Playwright/Chromium) pour `scripts/md_to_pdf.py`,
  ou `pandoc` via `RADAR_PDF_CMD`, pour l'export PDF
- **Optionnel** : une clé API compatible OpenAI, ou une commande CLI (`OMNIRADAR_LLM_CMD`)
  pour l'analyse réelle. Sans rien de tout cela, `--mock` suffit pour tester le pipeline.

---

## 🚀 Installation

```bash
git clone <url-de-ton-depot>
cd github-radar
cargo build --release
```

Le binaire se trouve dans `target/release/` (`github-radar` sous Linux/macOS, `github-radar.exe` sous Windows).

Pour l'utiliser sans `cargo run`, toutes les commandes ci-dessous fonctionnent avec `cargo run --`.

Export PDF avec le script fourni :

```bash
python -m pip install -r requirements-pdf.txt
python -m playwright install chromium
RADAR_PDF_CMD='python scripts/md_to_pdf.py {input} {output}' cargo run -- export --all
```

---

## ⚡ Démarrage rapide

```bash
# 1. Vérifier la configuration locale
cargo run -- doctor

# 2. Ajouter des dépôts à la file d'attente
cargo run -- add https://github.com/cheaper-inference/OmniRoute
cargo run -- add https://github.com/rust-lang/rustlings

# 3. Analyser hors ligne (mode déterministe, sans clé)
cargo run -- run --mock --limit 3

# 3 bis. Forcer une catégorie de sortie pour ce run
cargo run -- run --mock --limit 1 --folder docs

# 3 ter. Activer le matching local et proposer des pistes depuis un README isolé
cp config/projects.example.json config/projects.local.json
cargo run -- suggest-readme chemin/vers/README.md --top 3

# 4. Reprendre les entrées en échec après correction
cargo run -- retry --status failed
cargo run -- run --limit 3

# 5. Générer les PDF (RADAR_PDF_CMD requis)
RADAR_PDF_CMD='python scripts/md_to_pdf.py {input} {output}' cargo run -- export --all
```

Exemple de sortie de `run --folder docs` :

```text
Mode d'analyse : mock (déterministe, hors ligne)
Dossier forcé : docs
Source enregistrée : mock
Traitement de 1 entrée(s) en attente...

→ diegosouzapw/OmniRoute
  Nom canonique : cheaper-inference/OmniRoute (demandé : diegosouzapw/OmniRoute)
  [match_projects] config/projects.local.json absent : matching local ignoré (copier config/projects.example.json vers config/projects.local.json pour activer les suggestions)
  OK → dossier 'docs' [source: mock] (fiche : data\repos\docs\cheaper-inference__omniroute\fiche.md)

Résumé : 1 analysé(s), 0 doublon(s) ignoré(s), 0 en quarantaine, 0 en échec.
```

Exemple de doublon après renommage :

```text
→ cheaper-inference/OmniRoute
  DOUBLON → cheaper-inference/OmniRoute déjà analysé (entrée existante : cheaper-inference/OmniRoute). Pas de nouvelle analyse.

Résumé : 0 analysé(s), 1 doublon(s) ignoré(s), 0 en quarantaine, 0 en échec.
```

---

## 💻 Commandes CLI

### `radar add <url>`

Ajoute un dépôt à la file `data/inbox.jsonl`.

Formats acceptés :

| Entrée | Résultat |
|---|---|
| `https://github.com/owner/repo` | `owner/repo` |
| `https://github.com/owner/repo.git` | `owner/repo` |
| `https://github.com/owner/repo/tree/main` | `owner/repo` (le reste du chemin est ignoré) |
| `git@github.com:owner/repo.git` | `owner/repo` |
| `owner/repo` | `owner/repo` |

- Un doublon est refusé : comparaison sur le `full_name` canonique s'il est connu, sinon sur `owner/repo` (insensible à la casse).
- Une URL invalide (owner ou repo manquant, caractères interdits) renvoie une erreur claire.

### `radar run --limit <n> [--folder <name>] [--mock]`

Traite au plus `n` entrées au statut `pending`, dans l'ordre de la file.

Pour chaque entrée : métadonnées GitHub → résolution du nom canonique → contrôle de doublon → README → troncature → nettoyage → analyse → validation → artefacts, ou quarantaine.

- `--folder <name>` : force le dossier de sortie (doit exister dans `config/categories.json`). Si `name` est inconnu, la commande s'arrête (code 1) et affiche les valeurs possibles. Le remplacement est tracé dans `missing_info`.
- `--mock` est une option globale : `radar run --mock --limit 3` et `radar --mock run --limit 3` sont équivalents.
- Une entrée déjà analysée sous le même nom canonique est marquée `done` avec le dossier de l'entrée existante, sans nouvelle analyse.
- Après l'analyse, `match_projects` lit `config/projects.local.json` (jamais envoyé au LLM), affiche le top 3 des projets proches avec score et justification, et écrit `project_matches` dans `analysis.json` et `fiche.md`. Fichier absent ⇒ message explicite, pas de blocage.

### `radar suggest-readme <chemin/README.md> [--top <n>]`

Analyse légère d'un README isolé, sans réseau et sans toucher à `data/inbox.jsonl` :

- lit uniquement le fichier README fourni (UTF-8 ou Windows-1252, BOM toléré) ;
- tronque à 16 000 caractères, neutralise les délimiteurs et signale les motifs d'injection ;
- propose une catégorie (mots-clés de `config/categories.json`, repli `misc`), des tags et la stack détectée ;
- calcule le top N (`--top`, défaut 3) des projets locaux proches avec score et justification ;
- si `config/projects.local.json` est absent : affiche un message explicite et aucune piste, code de sortie 0.

```bash
cargo run -- suggest-readme ./README.md --top 3
```

Exemple de sortie :

```text
README analysé localement (README-only, aucun envoi réseau, inbox.jsonl non modifié) : ./README.md
Catégorie proposée : ai-tools (Outils IA / LLM)
  mots-clés : llm, cli
Tags proposés : ai-tools, llm, cli, rust
Stack détectée : Rust
Matching local — 1 projet(s) :
  - exemple-veille (score 60/100)
      · dossier 'ai-tools' couvert par le projet (+25)
      · tag 'llm' partagé (+15)
      · langage/stack 'Rust' présent dans le projet (+25)
```

### `radar retry --status <failed|quarantined|all>`

Remet en attente les entrées du statut demandé :

| Valeur | Entrées sélectionnées |
|---|---|
| `failed` | Erreur réseau, HTTP, accès |
| `quarantined` | JSON invalide après 2 tentatives |
| `all` | `failed` + `quarantined` |

Pour chaque entrée : `status` → `pending`, `error` → `null`, `folder` → `null`, `updated_at` mis à jour. Le nom canonique déjà connu est conservé. La commande affiche le nombre d'entrées remises en attente.

### `radar export --all`

Parcourt `data/repos/*/*/fiche.md` et génère un `fiche.pdf` à côté de chaque fiche.

- `--all` est obligatoire.
- Un échec sur une fiche n'arrête pas les autres.
- Le code de sortie reste `0` ; le résumé indique le nombre de succès et d'échecs.
- Le Markdown reste la source de vérité.

### `radar doctor`

Affiche l'état de la configuration :

```text
github-radar doctor
-------------------
[OK]   config/categories.json : 8 catégorie(s), repli 'misc'
[OK]   prompts/analyze_repo.txt présent
[OK]   dossier data accessible en écriture
[OK]   dossier data/repos accessible en écriture
[OK]   dossier data/quarantine accessible en écriture
[INFO] data/inbox.jsonl : 3 entrée(s), 0 en attente, 2 analysée(s), 0 en échec, 1 en quarantaine
[INFO] reprise possible : radar retry --status failed | quarantined | all
[INFO] GITHUB_TOKEN non défini (quota API GitHub limité, 60 req/h non authentifiées)
[INFO] aucun LLM configuré : utilise --mock, ou définis OPENAI_API_KEY, ou OMNIRADAR_LLM_CMD
[INFO] outil PDF non détecté (pandoc {input} -o {output}) — export PDF indisponible, Markdown OK (définis RADAR_PDF_CMD)
-------------------
Aucun problème bloquant détecté.
```

Le `doctor` tolère un `inbox.jsonl` avec BOM ou hérité Windows-1252 sans erreur.

---

## 🤖 Modes d'analyse et `analysis_source`

Priorité : `--mock` > `OMNIRADAR_LLM_CMD` > OpenAI.

| Mode | Activation | `analysis_source` | Comportement |
|---|---|---|---|
| **Mock** | `--mock` | `mock` | Déterministe, hors ligne, sans clé. Sélectionne la catégorie par mots-clés ; `summary`, `use_cases`, `integration_ideas` sont factices et marqués `[MOCK]`. |
| **CLI / FreeBuff** | `OMNIRADAR_LLM_CMD` | `cli_wrapper` | Lance la commande, écrit le prompt complet sur son `stdin`, lit le JSON sur son `stdout`. Inclut les scripts de test (`fake_llm_*.py`) : ils sont tracés `cli_wrapper`, pas « LLM ». |
| **OpenAI** | `OPENAI_API_KEY` (+ `OPENAI_BASE_URL`, `OPENAI_MODEL`) | `llm_api` | Appel `POST {base}/chat/completions`, `temperature: 0`, réponse JSON validée. Défauts : `https://api.openai.com/v1`, `gpt-4o-mini`. |

- `analysis_source` est écrit dans `analysis.json` par le pipeline, après validation. Une valeur fournie par le modèle est écrasée.
- `fiche.md` affiche `**Source :** \`<source>\`` sur la ligne Dossier / Confiance / Coût.
- `scripts/md_to_pdf.py` affiche un bandeau et la source dans l'en-tête :
  - `mock` → bandeau orange « ANALYSE MOCK / NON VÉRIFIÉE (mock) » ;
  - `cli_wrapper` → bandeau orange « ANALYSE CLI WRAPPER (cli_wrapper) » (commande externe, wrapper ou script de test) ;
  - `llm_api` → bandeau bleu « ANALYSE LLM API (llm_api) » ;
  - fichier V1 sans champ → bandeau orange « ORIGINE DE L'ANALYSE NON RENSEIGNÉE (fichier V1) ».
- Le disque de quarantaine enregistre aussi `analysis_source`.

Exemple de hook CLI :

```bash
OMNIRADAR_LLM_CMD='mon-llm --json-mode' cargo run -- run --limit 1
OMNIRADAR_LLM_CMD='python scripts/fake_llm_valid.py' cargo run -- run --limit 1
```

---

## 🔧 Variables d'environnement

| Variable | Obligatoire | Rôle |
|---|---|---|
| `GITHUB_TOKEN` | Non | Jeton GitHub envoyé en `Bearer` (quota API plus élevé). |
| `OPENAI_API_KEY` | Non | Active le mode API compatible OpenAI. |
| `OPENAI_BASE_URL` | Non | Base de l'API (défaut `https://api.openai.com/v1`). |
| `OPENAI_MODEL` | Non | Modèle (défaut `gpt-4o-mini`). |
| `OMNIRADAR_LLM_CMD` | Non | Commande externe lisant le prompt sur `stdin` et écrivant le JSON sur `stdout` (source `cli_wrapper`). |
| `RADAR_PDF_CMD` | Non | Modèle de commande PDF avec `{input}` et `{output}`. Défaut : `pandoc {input} -o {output}`. |

Exemples de `RADAR_PDF_CMD` :

```bash
# Linux / macOS — script fourni
RADAR_PDF_CMD='python scripts/md_to_pdf.py {input} {output}' cargo run -- export --all
# Windows (cmd) — utiliser des antislashs pour le chemin de l'interpréteur
set RADAR_PDF_CMD=.venv\Scripts\python.exe scripts/md_to_pdf.py {input} {output}
```

---

## 🔄 Pipeline de traitement

```text
radar add <url>
   │  normalisation owner/repo + validation des segments
   ▼
data/inbox.jsonl  (status = "pending")
   │
   ▼
radar run --limit N [--folder F]
   │
   ├─▶ GET api.github.com/repos/{owner}/{repo}           → full_name canonique + raw_meta.json
   ├─▶ doublon ? une entrée `done` porte déjà ce nom canonique ─▶ entrée marquée `done`, pas de réanalyse
   ├─▶ GET api.github.com/repos/{canonical}/readme       → README brut (404 = vide)
   ├─▶ troncature à 16 000 caractères Unicode
   ├─▶ nettoyage : délimiteurs neutralisés + détection d'injection
   ├─▶ prompt rendu (prompts/analyze_repo.txt)
   ├─▶ appel modèle : tentative 1
   │      └─ JSON invalide / champ manquant / score hors bornes
   │            └─▶ tentative 2 avec message de correction
   │                    └─ nouvel échec ─▶ data/quarantine/<owner>__<repo>__<ts>.json (status = quarantined)
   └─▶ succès ─▶ analysis_source posé ─▶ [--folder F]
                    └─▶ matching local (config/projects.local.json, aucun envoi réseau/LLM)
                          └─▶ project_matches (= top 3 avec score et justifications)
                                └─▶ data/repos/<folder>/<owner__repo>/
                                      ├── raw_meta.json
                                      ├── analysis.json
                                      └── fiche.md
```

Statuts dans `inbox.jsonl` : `pending`, `done`, `quarantined`, `failed`.
Une erreur réseau (HTTP, timeout) marque l'entrée `failed`. Utilise `radar retry --status failed` (ou `all`) pour la remettre en attente.

---

## 📦 Artefacts générés

| Fichier | Contenu |
|---|---|
| `data/inbox.jsonl` | Une ligne JSON par dépôt : `url`, `owner`, `repo`, `added_at`, `status`, `updated_at`, `folder`, `error`, `canonical_full_name`. |
| `raw_meta.json` | Métadonnées GitHub normalisées (`RepoMeta`), avec le nom canonique. |
| `analysis.json` | Analyse validée (`Analysis`) : `repo_name`, `folder`, `tags`, `summary`, `what_it_does`, `use_cases`, `limits_and_risks`, `integration_ideas`, `confidence_score`, `integration_cost`, `missing_info`, `security_flags`, `analysis_source`, `project_matches` (`name`, `score`, `reasons`). |
| `fiche.md` | Fiche Markdown : En bref, Ce que ça fait, Cas d'usage, Limites & risques, Pistes d'intégration, Correspondances avec les projets locaux, Métadonnées, Informations manquantes, Source. |
| `fiche.pdf` | Sortie de l'outil PDF externe. |
| `data/quarantine/<owner>__<repo>__<timestamp>.json` | Erreur de validation, `analysis_source`, sorties brutes du modèle, signaux de sécurité, métadonnées, extrait du README (4 000 caractères). |

---

## 🧩 Manifeste projets locaux et confidentialité

Le matching local lit uniquement `config/projects.local.json` (ignoré par Git). Le modèle versionné est `config/projects.example.json`.

```json
{
  "version": 1,
  "projects": [
    {
      "name": "exemple-veille",
      "stack": ["Rust", "Python"],
      "tags": ["ai-tools", "cli-tools", "docs"],
      "needs": ["analyse de README", "export PDF"],
      "goals": ["classer des outils open source"]
    }
  ]
}
```

| Champ | Rôle |
|---|---|
| `name` | Nom libre du projet (affiché dans la fiche, doit rester non sensible). |
| `stack` | Langages / technologies du projet (alias acceptés : `languages`, `langages`). |
| `tags` | Tags du projet, comparés aux tags de l'analyse et au dossier. |
| `needs` | Besoins du projet (alias : `besoins`). |
| `goals` | Objectifs du projet (alias : `objectifs`). |

**Repli sans erreur bloquante** :

- fichier absent → `[match_projects] config/projects.local.json absent : matching local ignoré (copier config/projects.example.json vers config/projects.local.json ...)` ; `run` continue normalement et `project_matches` reste vide ;
- fichier vide, JSON invalide ou version ≠ 1 → même comportement non bloquant, avec message explicite (et `[WARN]` dans `radar doctor` pour un fichier illisible).

**Score déterministe (0–100)** :

| Critère | Points | Plafond |
|---|---|---|
| Dossier de l'analyse présent dans les tags ou besoins/objectifs du projet | +25 | 25 |
| Tag de l'analyse partagé avec le projet | +15 par tag | 30 (2 tags) |
| Langage/stack de l'analyse présent dans `stack` (`ts`→`typescript`, `golang`→`go`, `postgresql`→`sql`…) | +25 | 25 |
| Mot-clé (tag) présent dans `needs` / `goals` | +10 par mot-clé | 20 (2 mots) |

Tri : score décroissant, puis nom croissant (insensible à la casse) pour départager les égalités. Seuls les projets avec un score > 0 sont retournés, dans la limite du top N.

**Confidentialité (README-only)** :

- seul le pipeline `run` appelle le LLM ; il ne transmet que les métadonnées GitHub et le README tronqué/nettoyé entre délimiteurs ;
- le code source, l'arborescence, les chemins locaux et le manifeste des projets ne sont jamais lus pour le prompt ni envoyés au LLM ;
- le matching est calculé après l'analyse, localement, et n'utilise que `project_matches` (nom, score, justifications) ;
- `suggest-readme` ne fait aucun appel réseau et ne lit qu'un README isolé.

---

## 📥 File d'attente et encodage UTF-8

`data/inbox.jsonl` peut être abîmé par un éditeur Windows (BOM, réencodage CP1252). La V2 durcit les deux côtés :

- **Lecture** : le BOM UTF-8 (`EF BB BF`) est retiré en tête de fichier et en tête de ligne. Si le contenu n'est pas de l'UTF-8 valide, chaque octet est relu en Windows-1252 / Latin-1 (`é` 0xE9 → `é`), ce qui récupère les accents des fichiers hérités.
- **Écriture** : toujours en UTF-8 sans BOM, une ligne JSON par entrée, via un fichier `.tmp` puis remplacement.
- **Messages d'erreur** : les retours à la ligne et caractères de contrôle sont remplacés par un espace ; le message est plafonné à 1 000 caractères (`[...]` en cas de troncature) avant d'être stocké dans `error`.

---

## 🔁 Dédoublonnage et noms canoniques

- `fetch_meta` lit `full_name` dans la réponse de l'API GitHub (qui suit les redirections) et en dérive `owner` / `repo`. Le reste du pipeline (README, artefacts, quarantaine) utilise ce nom canonique.
- `cmd_add` refuse un doublon sur `canonical_full_name` (s'il est connu) ou sur `owner/repo`, sans tenir compte de la casse.
- `cmd_run` compare le nom canonique aux entrées `done`. En cas de correspondance, l'entrée est marquée `done`, son `owner` / `repo` / `url` sont alignés sur le nom canonique, et aucune analyse n'est relancée.
- Une redirection est signalée : `Nom canonique : cheaper-inference/OmniRoute (demandé : diegosouzapw/OmniRoute)`.

---

## 🛡️ Sécurité

Le README et les métadonnées viennent d'une source externe. GitHub Radar les traite comme **non fiables**.

- **Isolation** : le README est placé entre `<<<UNTRUSTED_README_START>>>` et `<<<UNTRUSTED_README_END>>>` dans le prompt.
- **Neutralisation** : toute occurrence de ces délimiteurs ou de `<<<` / `>>>` dans le README est remplacée ; un signal est ajouté.
- **Détection** : motifs d'injection courants en anglais, français et portugais, commentaires HTML `<!--`, tentatives de changement de rôle, mentions de prompt système.
- **Aucune exécution** : aucun code, script ou commande du dépôt analysé n'est exécuté.
- **Prompt système** : rappelle au modèle que le README est une donnée et que toute instruction qu'il contient doit être ignorée.
- **Réseau** : seuls `api.github.com` et le fournisseur LLM configuré sont appelés.
- **Périmètre README-only** : seuls les métadonnées GitHub et le README tronqué/nettoyé sont envoyés au LLM. Aucun code source, aucune arborescence, aucun chemin local, aucun contenu de `config/projects.local.json`.
- **Traçabilité** : les signaux détectés sont stockés dans `security_flags` et affichés dans la fiche.

> ⚠️ Ces protections réduisent le risque de prompt injection. Elles ne l'éliminent pas. Ne laisse pas un dépôt non fiable déclencher des actions automatiques.

---

## ✅ Validation de l'analyse

`analysis.json` est validé avant écriture :

| Règle | En cas d'échec |
|---|---|
| `repo_name` non vide | Erreur → retry |
| `summary` non vide | Erreur → retry |
| `tags` : au moins 1 tag (nettoyés, dédoublonnés, 8 max) | Erreur → retry |
| `confidence_score` entier entre 0 et 100 | Erreur → retry |
| `integration_cost` ∈ `faible`, `moyen`, `eleve` (accents et `low/medium/high` normalisés) | Erreur → retry |
| `folder` ∈ `config/categories.json` | Repli sur `misc` + note dans `missing_info` |
| Listes (`what_it_does`, etc.) | Nettoyées (espaces, doublons, chaînes vides) |
| `analysis_source` | Posé par le pipeline après validation (`mock`, `cli_wrapper`, `llm_api`) |

Après 2 tentatives invalides, l'entrée passe en `quarantined`.

---

## 🧪 Tests

```bash
cargo test
```

42 tests unitaires, répartis dans les modules :

| Module | Couverture |
|---|---|
| `fetch_github.rs` | URLs GitHub valides (HTTPS, SSH, `.git`, sous-chemins, query), URLs invalides, `split_full_name`, `full_name` canonique après redirection, repli si `full_name` absent, troncature UTF-8, détection d'injection et neutralisation des délimiteurs. |
| `models.rs` | Bornes incluses 0 et 100 de `confidence_score`, rejet de -1 / 101, normalisation de `integration_cost` (`Low`, `Moyenne`, `ÉLEVÉ`, `high`…), rejet d'un coût invalide, repli `misc` avec trace, casse du dossier, tags nettoyés et plafonnés, champs requis vides, sérialisation de `analysis_source`, lecture d'un fichier V1. |
| `analyze_llm.rs` | Correspondance mode → `analysis_source`, extraction du JSON (clôtures Markdown, texte autour), rejet d'un score hors bornes. |
| `match_projects.rs` | Absence de `config/projects.local.json` (repli explicite, non bloquant), parsing et dédoublonnage du manifeste, scoring déterministe et justifié, égalité de scores triée par nom, top N et exclusion des scores nuls, alias de stack, `suggest-readme` (catégorie, tags, stack, correspondances, repli `misc`, injection/troncature), périmètre sans fuite de projets locaux. |
| `cli.rs` | Parsing de `suggest-readme` avec `--top` par défaut et personnalisé. |
| `main.rs` | Décodage de la file avec BOM, récupération Windows-1252, UTF-8 sans BOM, nettoyage des messages d'erreur, roundtrip JSONL avec accents, mise à jour du nom canonique. |

---

## 🩺 Dépannage

| Symptôme | Cause probable | Solution |
|---|---|---|
| `outil PDF non détecté` dans `doctor` | `pandoc` absent du `PATH` | Installer pandoc ou définir `RADAR_PDF_CMD`. |
| `PDF ÉCHEC ... code 1` | Outil PDF absent ou erreur de conversion | Vérifier la commande avec `RADAR_PDF_CMD`. Le Markdown reste valide. |
| `aucun mode d'analyse configuré` | Ni `--mock`, ni `OPENAI_API_KEY`, ni `OMNIRADAR_LLM_CMD` | Ajouter `--mock` ou définir une variable. |
| `dossier '...' inconnu dans config/categories.json` | `--folder` ne correspond à aucune catégorie | Utiliser un identifiant de la liste affichée. |
| `quota API GitHub atteint` | 60 requêtes/heure sans jeton | Définir `GITHUB_TOKEN`, puis `radar retry --status failed`. |
| `dépôt ... introuvable ou privé` | Nom incorrect, dépôt privé, ou renommage | Vérifier l'URL ; un dépôt privé demande un jeton autorisé. |
| Entrée en `failed` | Erreur réseau ou HTTP | `radar retry --status failed` puis `radar run`. |
| Entrée en `quarantined` | Le modèle n'a pas produit de JSON valide après 2 tentatives | Lire le fichier dans `data/quarantine/`, corriger le prompt ou le modèle, puis `radar retry --status quarantined`. |
| `ligne N invalide dans data/inbox.jsonl` | Ligne JSON corrompue | Ouvrir le fichier, corriger ou supprimer la ligne. |

---

## ⚠️ Limites

- Le matching local s'appuie uniquement sur `config/projects.local.json` (métadonnées déclarées à la main) ; absent ou invalide, il est ignoré sans bloquer `run`.
- Le score de matching est heuristique (mots exacts, pas de sémantique) : il aide à trier, pas à décider.
- `suggest-readme` est déterministe et local : il n'appelle aucun LLM et ne lit que le README fourni.
- Pas de nouvelle tentative automatique sur erreur réseau ; utiliser `radar retry`.
- L'export PDF dépend d'un outil externe non embarqué.
- `--mock` produit des champs factices pour tester le pipeline, pas une vraie analyse.
- Le doublon après renommage est détecté au moment du `run` (appel API), pas au `add` : une URL redirigée ajoutée avant analyse crée deux entrées `pending` ; la seconde sera marquée doublon lors du traitement.
- Un fichier `inbox.jsonl` illisible (JSON cassé) arrête la commande avec le numéro de ligne ; il n'y a pas de réparation automatique.
- `--folder` s'applique au run entier, pas entrée par entrée.

---

## 🗺️ Feuille de route

| Version | Contenu |
|---|---|
| **V1** | Capture, analyse mock/API/CLI, validation, fiche Markdown, export PDF optionnel, squelette de matching. |
| **V2** | `retry --status`, `run --folder`, nom canonique et dédoublonnage après renommage, `analysis_source` tracé jusqu'au PDF, encodage UTF-8 robuste de la file, 29 tests unitaires. |
| **V3 (actuelle)** | Matching local déterministe (`match_projects.rs`), manifeste `projects.local.json` avec repli explicite, `suggest-readme` README-only, intégration dans `analysis.json` et `fiche.md`, confidentialité README-only, 42 tests unitaires. |

---

<div align="center">

**github-radar** · v0.3.0 · Licence MIT

</div>
