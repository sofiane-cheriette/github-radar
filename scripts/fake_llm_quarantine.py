import sys

# Consomme stdin pour simuler un vrai appel CLI / LLM
_ = sys.stdin.read()

# Sortie volontairement invalide pour déclencher le retry puis la quarantaine
print("NOT_A_VALID_JSON: réponse cassée pour test quarantaine")
