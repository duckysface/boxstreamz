# Journal (append-only)

Ne jamais réécrire ni supprimer une entrée : pour corriger, ajouter une nouvelle entrée.
Chaque entrée indique l'agent qui l'a écrite.

## 2026-12-11 20:22 — Session préproduction — Kosmos — installation de la mémoire
- Objectif : rendre le projet reprenable par n'importe quel agent
- Fait : mémoire `.agents/memory/`, graphe `.agents/graph/`, hooks et fichiers d'instructions installés
- Commandes importantes lancées : scaffold_memory.py
- Problèmes : voir problemes.md
- Décisions : voir decisions.md

## 2026-12-11 20:40 — Session préproduction — claude-code — Étape 9 : Clôture
- fait : BoxStreamz 0.1.0 (Rust, tao + wry/WebView2, adblock-rust 19 listes + scriptlets Brave, blocage silencieux des pop-ups/about:blank/redirections, store calqué sur la maquette fournie, installateur Inno Setup)
- résultat : dépôt privé duckysface/boxstreamz, release v0.1.0 avec BoxStreamz-Setup-0.1.0.exe
