# État courant — mis à jour le 2026-12-11 20:59

## Objectif global
Dashboard web (connexion admin / utilisateur) + Site vitrine / landing page, Application desktop (.exe / .dmg), API backend — détecté par Kosmos, à confirmer

## Tâche en cours
Étape 9 : fait : v0.1.1 — store façon Play Store (icônes seules, bouclier sans chiffres, page Liens bloqués avec journal par app), style inspiré de softriver.co (Inter serré, puces pilule, JetBrains Mono pour les données), plus de captures de page, barres de défilement overlay, installateur Rust façon Chrome (setup/) remplaçant Inno Setup, --uninstall résultat : installateur testé sur le poste (installe, raccourcis, entrée Windows unique, lance l'app) — statut : TERMINÉ

## Fait récemment
- Mémoire partagée `.agents/memory/`, graphe et hooks installés

## Prochaine étape exacte
Ajouter de vraies apps depuis le store et vérifier les icônes récupérées

## Action en cours au moment de l'arrêt (si applicable)
- Commande / modification : aucune
- Fichiers concernés : aucun
- Résultat connu : terminé

## Commandes pour reprendre
- Installer : `cargo build`
- Lancer / tester : `cargo run` ; `cargo test`

## Fichiers clés touchés dans cette tâche
- aucun pour l'instant

## Questions ouvertes pour l'utilisateur
- Qui se connecte (admin seul, admin + utilisateurs) ? MFA obligatoire ?
- Le site doit-il avoir des parties dynamiques (formulaire de contact, blog, espace client) ?
- Cibles : Windows (.exe), macOS (.dmg), Linux ? Données locales seulement ou synchronisées ?
- Le backend sert-il plusieurs clients (web + mobile + desktop) ?

## Points de vigilance
- Base vérifiée le 2026-12-11 — 0 point(s) bloquant(s) ouvert(s) (docs/security/fondations.md)
- connexion présente : Argon2id, cookies HttpOnly, rate limit (voir docs/security/exigences.md)
