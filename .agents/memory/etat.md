# État courant — mis à jour le 2026-12-11 21:47

## Objectif global
Dashboard web (connexion admin / utilisateur) + Site vitrine / landing page, Application desktop (.exe / .dmg), API backend — détecté par Kosmos, à confirmer

## Tâche en cours
Étape 9 : fait : v0.1.2 — reprise à la dernière page, veille à la fermeture (instance unique par app, signaux Windows nommés), section Ouvertes + Fermer complètement, onglet Protection réparé, bordure de bannière retirée, store adaptatif (barre d'onglets en bas sous 860 px) résultat : session gardée et isolée testée (2 apps), veille/réveil/fermeture testés — statut : TERMINÉ

## Fait récemment
- Mémoire partagée `.agents/memory/`, graphe et hooks installés

## Prochaine étape exacte
Version Android : attendre l'accord pour installer le SDK Android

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
