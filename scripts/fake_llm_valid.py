import json
import sys

_ = sys.stdin.read()

payload = {
    "repo_name": "rust-lang/rustlings",
    "folder": "cli-tools",
    "tags": ["rust", "exercices", "apprentissage", "cli"],
    "summary": "Collection d'exercices interactifs en ligne de commande pour apprendre la syntaxe et les idioms Rust.",
    "what_it_does": [
        "Propose des petits exercices progressifs avec verification automatique via cargo/rustc.",
        "Aide a diagnostiquer les erreurs courantes du compilateur Rust."
    ],
    "use_cases": [
        "Montee en competence rapide sur Rust en autonomie.",
        "Onboarding de developpeurs sur un projet Rust."
    ],
    "limits_and_risks": [
        "Outil pedagogique : ne remplace pas la pratique sur un projet reel.",
        "Depend de l'environnement local Rust/Cargo."
    ],
    "integration_ideas": [
        "Utiliser comme support d'atelier interne avant de contribuer a un depot Rust."
    ],
    "confidence_score": 88,
    "integration_cost": "faible",
    "missing_info": [
        "Reponse simulee par wrapper de test (pas d'appel LLM reel)."
    ],
    "security_flags": []
}

print(json.dumps(payload, ensure_ascii=False))
