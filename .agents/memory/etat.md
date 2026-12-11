# État courant — mis à jour le 2026-12-11 22:21

## Objectif global
Dashboard web (connexion admin / utilisateur) + Site vitrine / landing page, Application desktop (.exe / .dmg), API backend — détecté par Kosmos, à confirmer

## Tâche en cours
Étape 9 : fait : app Android (APK), fermeture facile sur mobile (Retour x2, balayage des apps récentes), bouton pour rouvrir la barre latérale repliée, README refait résultat : 0.1.3 compilée et testée sur l'émulateur Android 16 — statut : TERMINÉ

## Fait récemment
- Mémoire partagée `.agents/memory/`, graphe et hooks installés

## Prochaine étape exacte
Retours de l'utilisateur sur la 0.1.3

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
