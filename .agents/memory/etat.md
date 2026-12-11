# État courant — mis à jour le 2026-12-11 20:40

## Objectif global
Dashboard web (connexion admin / utilisateur) + Site vitrine / landing page, Application desktop (.exe / .dmg), API backend — détecté par Kosmos, à confirmer

## Tâche en cours
Étape 9 : fait : BoxStreamz 0.1.0 (Rust, tao + wry/WebView2, adblock-rust 19 listes + scriptlets Brave, blocage silencieux des pop-ups/about:blank/redirections, store calqué sur la maquette fournie, installateur Inno Setup) résultat : dépôt privé duckysface/boxstreamz, release v0.1.0 avec BoxStreamz-Setup-0.1.0.exe — statut : TERMINÉ

## Fait récemment
- Mémoire partagée `.agents/memory/`, graphe et hooks installés

## Prochaine étape exacte
Tester l'installateur v0.1.0 sur le poste, ajouter les premières apps, vérifier les captures du store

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
