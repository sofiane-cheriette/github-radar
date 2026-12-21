<div align="center">

# 📡 github-radar

**Capture · Analyse · Fiche Markdown / PDF**

*Transforme une URL GitHub en fiche technique structurée et validée.*

![Rust](https://img.shields.io/badge/Rust-2021-orange?logo=rust&logoColor=white)
![Edition](https://img.shields.io/badge/Cargo-ready-blue?logo=rust)
![License](https://img.shields.io/badge/license-MIT-green)
![Version](https://img.shields.io/badge/version-0.1.0-blue)

</div>

---

## 📑 Sommaire

- [Présentation](#-présentation)
- [Fonctionnalités](#-fonctionnalités)
- [Arborescence du projet](#-arborescence-du-projet)
- [Prérequis](#-prérequis)
- [Installation](#-installation)
- [Démarrage rapide](#-démarrage-rapide)
- [Commandes CLI](#-commandes-cli)
- [Modes d'analyse](#-modes-danalyse)
- [Variables d'environnement](#-variables-denvironnement)
- [Pipeline de traitement](#-pipeline-de-traitement)
- [Artefacts générés](#-artefacts-générés)
- [Sécurité](#-sécurité)
- [Validation de l'analyse](#-validation-de-lanalyse)
- [Dépannage](#-dépannage)
- [Limites de la V1](#-limites-de-la-v1)
- [Feuille de route](#-feuille-de-route)

---

## 🎯 Présentation

**github-radar** est un utilitaire en ligne de commande (Rust) pour la veille technique GitHub.
Il prend une URL de dépôt, récupère ses métadonnées et son README via l'API GitHub, demande à un modèle d'IA de classer et résumer le dépôt dans un JSON strict, puis produit une fiche Markdown exportable en PDF.

Le README n'est jamais exécuté et reste traité comme une **donnée non fiable**.

```
URL GitHub ──▶ inbox.jsonl ──▶ API GitHub ──▶ LLM (mock / OpenAI / CLI) ──▶ validation ──▶ fiche.md ──▶ fiche.pdf
                                                │
                                                └── échec après 1 retry ──▶ data/quarantine/
```

---

## ✨ Fonctionnalités

| | Fonctionnalité | Détail |
|---|---|---|
| 📥 | **Capture** | Normalise l'URL (`owner/repo`), dédoublonne et ajoute l'entrée dans `data/inbox.jsonl`. |
| 🔎 | **Lecture GitHub** | Métadonnées (langage, licence, étoiles, topics, dates…) + README brut. `GITHUB_TOKEN` optionnel. |
| 🛡️ | **Anti-injection** | README tronqué à 16 000 caractères, isolé entre délimiteurs, motifs suspects signalés dans `security_flags`. |
| 🤖 | **Analyse IA** | Mode `--mock` déterministe, API compatible OpenAI, ou hook CLI/FreeBuff (`OMNIRADAR_LLM_CMD`). |
| ✅ | **Validation stricte** | Champs requis, `confidence_score` 0–100, `integration_cost`, `folder` autorisé (repli `misc`). 1 retry, puis quarantaine. |
| 📝 | **Fiche Markdown** | Source de vérité : résumé, cas d'usage, limites, pistes d'intégration, métadonnées. |
| 📄 | **Export PDF** | Délègue à un outil externe configurable (`pandoc`, etc.). Un échec PDF n'arrête pas l'export. |
| 🧩 | **Match projets** | Squelette `match_projects.rs` en dry-run pour la V3. |
| 🩺 | **Diagnostic** | `radar doctor` vérifie config, prompt, dossiers, file, variables et outil PDF. |

---

## 🗂️ Arborescence du projet

```text
github-radar/
├── Cargo.toml                    # Manifeste Cargo (dépendances et métadonnées)
├── Cargo.lock                    # Versions verrouillées des dépendances
├── README.md                     # Documentation du projet
├── config/
│   └── categories.json           # Catégories autorisées + mots-clés + dossier de repli
├── prompts/
│   └── analyze_repo.txt          # Prompt d'analyse avec délimiteurs anti-injection
├── src/
│   ├── main.rs                   # Point d'entrée, commandes add / run / export / doctor
│   ├── cli.rs                    # Définition Clap (options et sous-commandes)
│   ├── models.rs                 # Structures, validation et rendu de la fiche Markdown
│   ├── fetch_github.rs           # Normalisation d'URL, client GitHub, nettoyage du README
│   ├── analyze_llm.rs            # Modes mock / OpenAI / CLI, parsing JSON, retry
│   ├── render_pdf.rs             # Export PDF via outil externe configurable
│   └── match_projects.rs         # Squelette V3 (dry-run)
└── data/                         # Créé à l'exécution (non versionné)
    ├── inbox.jsonl               # File d'attente (une entrée JSON par ligne)
    ├── repos/
    │   └── <folder>/
    │       └── <owner__repo>/
    │           ├── raw_meta.json # Métadonnées GitHub normalisées
    │           ├── analysis.json # Analyse validée
    │           ├── fiche.md      # Fiche Markdown (source de vérité)
    │           └── fiche.pdf     # Export PDF (généré par export --all)
    └── quarantine/
        └── <owner>__<repo>__<timestamp>.json   # Analyse rejetée après 2 tentatives
```

---

## 📋 Prérequis

- **Rust** stable (édition 2021) et **Cargo**
- **Optionnel** : `GITHUB_TOKEN` pour passer le quota API GitHub à un niveau plus élevé
  (sans token : 60 requêtes/heure)
- **Optionnel** : `pandoc` (ou tout outil via `RADAR_PDF_CMD`) pour l'export PDF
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

---

## ⚡ Démarrage rapide

```bash
# 1. Vérifier la configuration locale
cargo run -- doctor

# 2. Ajouter un dépôt à la file d'attente
cargo run -- add https://github.com/cheaper-inference/OmniRoute

# 3. Analyser hors ligne (mode déterministe, sans clé)
cargo run -- run --mock --limit 3

# 4. Générer les PDF (nécessite pandoc ou RADAR_PDF_CMD)
cargo run -- export --all
```

Exemple de sortie de `run --mock` :

```text
Mode d'analyse : mock (déterministe, hors ligne)
Traitement de 1 entrée(s) en attente...

→ cheaper-inference/OmniRoute
  [match_projects] dry-run (V3 à venir)
    repo   : cheaper-inference/OmniRoute
    dossier: ai-tools (catégorie connue: true)
  OK → dossier 'ai-tools' (fiche : data\repos\ai-tools\cheaper-inference__omniroute\fiche.md)

Résumé : 1 analysé(s), 0 en quarantaine, 0 en échec.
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

- Un doublon `owner/repo` est refusé avec un message.
- Une URL invalide (owner ou repo manquant, caractères interdits) renvoie une erreur claire.

### `radar run --limit <n> [--mock]`

Traite au plus `n` entrées au statut `pending`, dans l'ordre de la file.

Pour chaque entrée : métadonnées GitHub → README → troncature → nettoyage → analyse → validation → artefacts, ou quarantaine.

`--mock` est une option globale : `radar run --mock --limit 3` et `radar --mock run --limit 3` sont équivalents.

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
[INFO] data/inbox.jsonl : 0 entrée(s), 0 en attente
[INFO] GITHUB_TOKEN non défini (quota API GitHub limité, 60 req/h non authentifiées)
[INFO] aucun LLM configuré : utilise --mock, ou définis OPENAI_API_KEY, ou OMNIRADAR_LLM_CMD
[INFO] outil PDF non détecté (pandoc {input} -o {output}) — export PDF indisponible, Markdown OK (définis RADAR_PDF_CMD)
-------------------
Aucun problème bloquant détecté.
```

---

## 🤖 Modes d'analyse

Priorité : `--mock` > `OMNIRADAR_LLM_CMD` > OpenAI.

| Mode | Activation | Comportement |
|---|---|---|
| **Mock** | `--mock` | Déterministe, hors ligne, sans clé. Sélectionne la catégorie par mots-clés ; `summary`, `use_cases`, `integration_ideas` sont factices et marqués `[MOCK]`. |
| **OpenAI** | `OPENAI_API_KEY` (+ `OPENAI_BASE_URL`, `OPENAI_MODEL`) | Appel `POST {base}/chat/completions`, `temperature: 0`, réponse JSON validée. Défauts : `https://api.openai.com/v1`, `gpt-4o-mini`. |
| **CLI / FreeBuff** | `OMNIRADAR_LLM_CMD` | Lance la commande, écrit le prompt complet sur son `stdin`, lit le JSON sur son `stdout`. |

Exemple de hook CLI :

```bash
OMNIRADAR_LLM_CMD='mon-llm --json-mode' cargo run -- run --limit 1
```

---

## 🔧 Variables d'environnement

| Variable | Obligatoire | Rôle |
|---|---|---|
| `GITHUB_TOKEN` | Non | Jeton GitHub envoyé en `Bearer` (quota API plus élevé). |
| `OPENAI_API_KEY` | Non | Active le mode API compatible OpenAI. |
| `OPENAI_BASE_URL` | Non | Base de l'API (défaut `https://api.openai.com/v1`). |
| `OPENAI_MODEL` | Non | Modèle (défaut `gpt-4o-mini`). |
| `OMNIRADAR_LLM_CMD` | Non | Commande externe lisant le prompt sur `stdin` et écrivant le JSON sur `stdout`. |
| `RADAR_PDF_CMD` | Non | Modèle de commande PDF avec `{input}` et `{output}`. Défaut : `pandoc {input} -o {output}`. |

Exemples de `RADAR_PDF_CMD` :

```bash
# Linux / macOS
RADAR_PDF_CMD='pandoc {input} -o {output}' cargo run -- export --all
# Windows (cmd)
set RADAR_PDF_CMD=pandoc {input} -o {output}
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
radar run --limit N
   │
   ├─▶ GET api.github.com/repos/{owner}/{repo}           → raw_meta.json
   ├─▶ GET api.github.com/repos/{owner}/{repo}/readme    → README brut (404 = vide)
   ├─▶ troncature à 16 000 caractères Unicode
   ├─▶ nettoyage : délimiteurs neutralisés + détection d'injection
   ├─▶ prompt rendu (prompts/analyze_repo.txt)
   ├─▶ appel modèle : tentative 1
   │      └─ JSON invalide / champ manquant / score hors bornes
   │            └─▶ tentative 2 avec message de correction
   │                    └─ nouvel échec ─▶ data/quarantine/<owner>__<repo>__<ts>.json
   └─▶ succès ─▶ data/repos/<folder>/<owner__repo>/
                    ├── raw_meta.json
                    ├── analysis.json
                    └── fiche.md
```

Statuts dans `inbox.jsonl` : `pending`, `done`, `quarantined`, `failed`.
Une erreur réseau (HTTP, timeout) marque l'entrée `failed` ; elle peut être rejouée en remettant `"status":"pending"` dans le fichier.

---

## 📦 Artefacts générés

| Fichier | Contenu |
|---|---|
| `data/inbox.jsonl` | Une ligne JSON par dépôt : `url`, `owner`, `repo`, `added_at`, `status`, `updated_at`, `folder`, `error`. |
| `raw_meta.json` | Métadonnées GitHub normalisées (`RepoMeta`). |
| `analysis.json` | Analyse validée (`Analysis`) : `repo_name`, `folder`, `tags`, `summary`, `what_it_does`, `use_cases`, `limits_and_risks`, `integration_ideas`, `confidence_score`, `integration_cost`, `missing_info`, `security_flags`. |
| `fiche.md` | Fiche Markdown : En bref, Ce que ça fait, Cas d'usage, Limites & risques, Pistes d'intégration, Métadonnées, Informations manquantes. |
| `fiche.pdf` | Sortie de l'outil PDF externe. |
| `data/quarantine/<owner>__<repo>__<timestamp>.json` | Erreur de validation, sorties brutes du modèle, signaux de sécurité, métadonnées, extrait du README (4 000 caractères). |

---

## 🛡️ Sécurité

Le README et les métadonnées viennent d'une source externe. GitHub Radar les traite comme **non fiables**.

- **Isolation** : le README est placé entre `<<<UNTRUSTED_README_START>>>` et `<<<UNTRUSTED_README_END>>>` dans le prompt.
- **Neutralisation** : toute occurrence de ces délimiteurs ou de `<<<` / `>>>` dans le README est remplacée ; un signal est ajouté.
- **Détection** : motifs d'injection courants en anglais, français et portugais, commentaires HTML `<!--`, tentatives de changement de rôle, mentions de prompt système.
- **Aucune exécution** : aucun code, script ou commande du dépôt analysé n'est exécuté.
- **Prompt système** : rappelle au modèle que le README est une donnée et que toute instruction qu'il contient doit être ignorée.
- **Réseau** : seuls `api.github.com` et le fournisseur LLM configuré sont appelés.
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

Après 2 tentatives invalides, l'entrée passe en `quarantined`.

---

## 🩺 Dépannage

| Symptôme | Cause probable | Solution |
|---|---|---|
| `outil PDF non détecté` dans `doctor` | `pandoc` absent du `PATH` | Installer pandoc ou définir `RADAR_PDF_CMD`. |
| `PDF ÉCHEC ... code 1` | Outil PDF absent ou erreur de conversion | Vérifier la commande avec `RADAR_PDF_CMD`. Le Markdown reste valide. |
| `aucun mode d'analyse configuré` | Ni `--mock`, ni `OPENAI_API_KEY`, ni `OMNIRADAR_LLM_CMD` | Ajouter `--mock` ou définir une variable. |
| `quota API GitHub atteint` | 60 requêtes/heure sans jeton | Définir `GITHUB_TOKEN`. |
| `dépôt ... introuvable ou privé` | Nom incorrect, dépôt privé, ou renommage | Vérifier l'URL ; un dépôt privé demande un jeton autorisé. |
| Entrée en `failed` | Erreur réseau ou HTTP | Remettre `"status":"pending"` dans `data/inbox.jsonl` puis relancer `run`. |
| Entrée en `quarantined` | Le modèle n'a pas produit de JSON valide après 2 tentatives | Lire le fichier dans `data/quarantine/` pour voir la sortie brute. |

---

## ⚠️ Limites de la V1

- `match_projects.rs` est un **squelette** en dry-run : aucune source de projets existants n'est lue.
- Pas de nouvelle tentative automatique sur erreur réseau ; seule la validation JSON a un retry.
- L'export PDF dépend d'un outil externe non embarqué.
- `--mock` produit des champs factices pour tester le pipeline, pas une vraie analyse.
- Le dédoublonnage se fait sur `owner/repo` tel quel : deux URL qui redirigent l'une vers l'autre comptent comme deux entrées.
- Aucun test automatisé n'est fourni dans cette V1.

---

## 🗺️ Feuille de route

| Version | Contenu |
|---|---|
| **V1 (actuelle)** | Capture, analyse mock/API/CLI, validation, fiche Markdown, export PDF optionnel, squelette de matching. |
| **V2** | Enrichissement de la fiche, filtres de file, reprise sur erreur réseau. |
| **V3** | Croisement réel avec les projets existants (`match_projects.rs`) et suggestions d'intégration. |

---

<div align="center">

**github-radar** · v0.1.0 · Licence MIT

</div>

## 🧪 Contexte du projet (test FreeBuff)

Ce dépôt (`github-radar`) a été conçu comme un mini-projet pratique dans VS Code pour **tester l'outil GitHub FreeBuff** sur un cas d'usage du quotidien : capturer des dépôts GitHub, les classer, produire une fiche Markdown/PDF et préparer un futur matching avec des projets existants (V3).

- **État actuel :** V1 validée (`doctor`, `add`, `run --mock`, `OMNIRADAR_LLM_CMD`, quarantaine, export PDF via `.venv` + Playwright/Chromium).
- **Fichiers de test locaux :** les wrappers `scripts/fake_llm_*.py` servent uniquement à valider les chemins nominal et d'échec (quarantaine).
