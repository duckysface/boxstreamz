# BoxStreamz

Transforme n'importe quel site en **app Windows** avec sa propre fenêtre, son icône dans le menu Démarrer, et un bloqueur intégré : **pubs, traqueurs, redirections, pop-ups et nouveaux onglets bloqués**. Chaque app reste dans **une seule fenêtre, un seul onglet**.

Écrit en Rust (fenêtre native `tao` + WebView2 via `wry`, moteur de blocage `adblock-rust`, celui de Brave).

## Installer

Télécharger `BoxStreamz-Setup-x.y.z.exe` dans les [Releases](https://github.com/duckysface/boxstreamz/releases), puis le lancer. Aucun droit administrateur n'est nécessaire : l'app s'installe dans `%LOCALAPPDATA%\Programs\BoxStreamz`. Une petite fenêtre « Installation en cours… » s'affiche : l'app est copiée, les raccourcis (menu Démarrer et Bureau) sont créés, toutes les listes de blocage sont téléchargées, puis BoxStreamz s'ouvre. Désinstallation : Paramètres Windows > Applications > BoxStreamz.

Prérequis : Windows 10 (1809+) ou 11, avec le runtime WebView2 (déjà présent sur Windows 11).

## Utiliser

1. Ouvrir **BoxStreamz** (le store).
2. **Store** (ou `Ctrl+N`) : coller un lien, donner un nom, puis **Installer**. L'icône du site est récupérée et un raccourci est créé dans le menu Démarrer (et sur le Bureau si coché).
3. Ouvrir l'app depuis le store, le menu Démarrer ou le Bureau.

Dans une app : `Alt+←` / `Alt+→` pour précédent et suivant, `Alt+Début` pour revenir à l'accueil du site, `F5` pour recharger, `F11` pour le plein écran. Le blocage est silencieux : rien ne s'affiche dans la page. Les liens bloqués (pubs, traqueurs, pop-ups, redirections) se consultent dans le store, onglet **Bloqués** (ou le bouclier d'une app). Pour une page externe légitime (par exemple une connexion via un autre domaine), ajoute ce domaine avec **Modifier** dans le store (clic droit sur l'app).

## Ce qui est bloqué

| Quoi | Comment |
|---|---|
| Pubs, traqueurs, domaines malveillants | Moteur `adblock-rust` (Brave) avec 19 listes : EasyList, EasyPrivacy, uBlock Origin (filtres, vie privée, malveillants, quick-fixes, abus de ressources, unbreak), Brave (specific, first-party, unbreak), AdGuard (base, pistage, pop-ups, français), Liste FR, URLhaus, Fanboy cookies, Peter Lowe |
| Scripts anti-bloqueur et scripts de pub | Scriptlets de Brave (`+js(...)`) injectés avant les scripts de la page ; ressources neutres pour les règles `$redirect` |
| Emplacements de pub vides | Masquage cosmétique (règles propres au site + règles génériques) |
| Redirections et pages externes | La fenêtre reste sur le site de l'app (et les domaines autorisés) ; toute navigation vers un autre site est annulée |
| Nouveaux onglets et fenêtres | Aucun : `window.open`, `about:blank`, `target="_blank"`, faux clics générés par script et formulaires vers un nouvel onglet sont bloqués. Un vrai clic sur un lien du même site s'ouvre dans la même fenêtre |
| Pistage | Prévention de pistage **stricte** de WebView2, en-têtes `Sec-GPC: 1` et `DNT: 1` |
| Mélange des comptes | Chaque app a son propre navigateur : cookies, connexions et stockage gardés d'une ouverture à l'autre, séparés des autres apps. L'app rouvre sur la dernière page consultée |

Les listes se mettent à jour automatiquement tous les 4 jours, ou à la demande avec la cloche du store.

## Données

Tout est dans `%APPDATA%\BoxStreamz` : `apps.json` (les apps), `filters/` (listes et moteur compilé), `profiles/` (un profil par app), `icons/`, `stats/`, `blocked/` (les 400 derniers liens bloqués par app).

## Compiler

```powershell
cargo build --release
```

Installateur (`setup/`, en Rust ; il embarque l'exe de BoxStreamz) :

```powershell
pwsh installer/build.ps1
```

L'exécutable et l'installateur sont écrits dans `dist/`.

Ligne de commande : `boxstreamz.exe` ouvre le store, `boxstreamz.exe --app <id>` ouvre une app, `boxstreamz.exe --update-filters` met à jour les listes, `boxstreamz.exe --uninstall` désinstalle tout.

## Licences

Polices Inter et JetBrains Mono sous SIL OFL 1.1 (`assets/fonts/LICENCES.txt`). Listes de filtres : chacune sous la licence de ses auteurs, téléchargée sur le poste de l'utilisateur (non redistribuée).
