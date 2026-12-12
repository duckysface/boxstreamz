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

## 2026-12-11 20:59 — Session préproduction — claude-code — Étape 9 : Clôture
- fait : v0.1.1 — store façon Play Store (icônes seules, bouclier sans chiffres, page Liens bloqués avec journal par app), style inspiré de softriver.co (Inter serré, puces pilule, JetBrains Mono pour les données), plus de captures de page, barres de défilement overlay, installateur Rust façon Chrome (setup/) remplaçant Inno Setup, --uninstall
- résultat : installateur testé sur le poste (installe, raccourcis, entrée Windows unique, lance l'app)

## 2026-12-11 21:47 — Session préproduction — claude-code — Étape 9 : Clôture
- fait : v0.1.2 — reprise à la dernière page, veille à la fermeture (instance unique par app, signaux Windows nommés), section Ouvertes + Fermer complètement, onglet Protection réparé, bordure de bannière retirée, store adaptatif (barre d'onglets en bas sous 860 px)
- résultat : session gardée et isolée testée (2 apps), veille/réveil/fermeture testés

## 2026-12-11 22:21 — Session préproduction — claude-code — Étape 9 : Clôture
- fait : app Android (APK), fermeture facile sur mobile (Retour x2, balayage des apps récentes), bouton pour rouvrir la barre latérale repliée, README refait
- résultat : 0.1.3 compilée et testée sur l'émulateur Android 16

## 2026-12-12 16:24 — Session préproduction — claude-code — Étape 9 : Clôture
- fait : page d'erreur BoxStreamz (au lieu de celle d'Edge) quand un site ne répond pas, avec nouvel essai automatique
- résultat : 0.1.4 testée (adresse introuvable, page 404 du site gardée)
