<div align="center">

<img src="docs/images/logo.png" width="96" alt="Logo BoxStreamz">

# BoxStreamz

**Tes sites préférés, en vraies apps. Sans pubs, sans pop-ups, sans redirections.**

Colle un lien : BoxStreamz en fait une app avec sa propre fenêtre, son icône et son propre navigateur.<br>
Pubs, traqueurs, pop-ups, nouveaux onglets et redirections sont bloqués en silence.

[![Version](https://img.shields.io/github/v/release/duckysface/boxstreamz?label=version&color=1550f5)](https://github.com/duckysface/boxstreamz/releases/latest)
![Windows](https://img.shields.io/badge/Windows-10%20%7C%2011-0b6cff)
![Android](https://img.shields.io/badge/Android-9%2B-03cea4)
![Rust](https://img.shields.io/badge/Rust-2024-021552)

[**Télécharger pour Windows**](https://github.com/duckysface/boxstreamz/releases/latest) · [**Télécharger pour Android**](https://github.com/duckysface/boxstreamz/releases/latest)

<br>

<img src="docs/images/store-windows.jpg" width="820" alt="Le store BoxStreamz sur Windows">

</div>

## Pourquoi BoxStreamz

| | |
|---|---|
| 🛡️ **Blocage façon Brave** | 19 listes (EasyList, uBlock Origin, Brave, AdGuard, Liste FR…) et le moteur de blocage de Brave. Rien ne s'affiche à l'écran : les liens bloqués se consultent dans **Bloqués**. |
| 🪟 **Une app = une fenêtre, un onglet** | `window.open`, `about:blank`, liens « nouvel onglet », faux clics de scripts : aucune page ne s'ouvre à côté. L'app reste sur son site. |
| 🔐 **Un navigateur par app** | Cookies, connexions et stockage gardés d'une ouverture à l'autre, et séparés des autres apps. |
| 💤 **Veille comme sur un téléphone** | Fermer la fenêtre met l'app en pause : la vidéo s'arrête, la page est gardée. On la reprend là où on était, ou on la **ferme complètement** depuis le store. |
| 📱 **Partout** | Windows (fenêtres natives) et Android (APK), avec le même store, qui s'adapte du téléphone à l'écran large. |

## Installer

### Windows

1. Télécharger **`BoxStreamz-Setup-x.y.z.exe`** dans les [Releases](https://github.com/duckysface/boxstreamz/releases/latest).
2. Le lancer : une petite fenêtre « Installation en cours… » copie l'app, crée les raccourcis, télécharge les listes de blocage et ouvre BoxStreamz.

Aucun droit administrateur n'est nécessaire. Windows 10 (1809+) ou 11 avec WebView2 (déjà présent sur Windows 11). Désinstallation : **Paramètres > Applications > BoxStreamz**.

### Android

1. Télécharger **`BoxStreamz-x.y.z.apk`** dans les [Releases](https://github.com/duckysface/boxstreamz/releases/latest) depuis le téléphone.
2. L'ouvrir et autoriser l'installation depuis cette source si Android le demande.

Android 9 ou plus récent.

<div align="center">
<img src="docs/images/android-home.jpg" width="260" alt="Le store sur Android">
&nbsp;&nbsp;
<img src="docs/images/android-add.jpg" width="260" alt="Ajouter une app sur Android">
</div>

## Utiliser

1. Ouvrir **BoxStreamz**, puis **+** (ou **Ajouter**).
2. Coller un lien, choisir un nom (facultatif), puis **Installer**. L'icône du site est récupérée automatiquement. Sur Android, on peut aussi **partager** un lien vers BoxStreamz depuis n'importe quelle app.
3. Ouvrir l'app depuis le store, le menu Démarrer, le Bureau ou l'écran d'accueil.

| | Windows | Android |
|---|---|---|
| Mettre en veille | Fermer la fenêtre | Bouton Accueil |
| Fermer complètement | Store > **Ouvertes** > Fermer | **Retour** deux fois, glisser l'app hors des apps récentes, ou Store > Fermer |
| Page précédente / suivante | `Alt+←` / `Alt+→` | Retour |
| Plein écran | `F11` | Bouton plein écran des vidéos |

Un site a besoin d'un autre domaine (connexion via Google, vidéos sur un CDN) ? Ajoute-le dans **Modifier** (menu ··· de l'app).

## Ce qui est bloqué

| Quoi | Comment |
|---|---|
| Pubs, traqueurs, domaines malveillants | 19 listes : EasyList, EasyPrivacy, uBlock Origin (filtres, vie privée, malveillants, quick-fixes, abus de ressources, unbreak), Brave (specific, first-party, unbreak), AdGuard (base, pistage, pop-ups, français), Liste FR, URLhaus, Fanboy cookies, Peter Lowe |
| Scripts anti-bloqueur *(Windows)* | Scriptlets de Brave injectés avant les scripts de la page, ressources neutres pour les règles `$redirect` |
| Emplacements de pub vides *(Windows)* | Masquage cosmétique (règles propres au site et génériques) |
| Redirections et pages externes | L'app reste sur son site et les domaines autorisés ; toute navigation ailleurs est annulée |
| Nouveaux onglets et fenêtres | Aucun : `window.open`, `about:blank`, `target="_blank"` et faux clics sont bloqués |
| Pistage | Prévention de pistage stricte (Windows), cookies tiers refusés (Android), `Sec-GPC` et `DNT` |

Les listes se mettent à jour tous les 4 jours, ou à la demande avec la cloche du store.

> Sur Android, la vue web du système ne permet pas le moteur complet de Brave : BoxStreamz y applique les règles de domaine des mêmes listes (environ 240 000 domaines), qui couvrent l'essentiel des pubs et traqueurs.

## Compiler

**Windows** (Rust 1.85+, Visual Studio Build Tools) :

```powershell
cargo build --release          # l'app
pwsh installer/build.ps1       # l'installateur (setup/, en Rust), écrit dans dist/
```

**Android** (SDK Android avec `platforms;android-36` et `build-tools;36.1.0`, JDK 17+, sans Gradle) :

```powershell
pwsh android/build.ps1         # écrit dist/BoxStreamz-x.y.z.apk
```

La clé de signature Android est créée au premier passage dans `~/.boxstreamz/` : garde-la, elle sert aux mises à jour.

Ligne de commande Windows : `boxstreamz.exe` ouvre le store, `--app <id>` ouvre une app, `--update-filters` met à jour les listes, `--uninstall` désinstalle tout.

## Structure

```
src/        app Windows (store, fenêtres d'apps, blocage, veille)
setup/      installateur Windows
assets/     store (HTML), logo, polices, script injecté
android/    app Android (Java, sans Gradle) et son script de compilation
```

Données : `%APPDATA%\BoxStreamz` sur Windows (`apps.json`, `filters/`, `profiles/`, `icons/`, `stats/`, `blocked/`, `sessions/`), dossier privé de l'app sur Android.

## Licences

Polices Inter et JetBrains Mono sous SIL OFL 1.1 (`assets/fonts/LICENCES.txt`). Les listes de filtres restent sous la licence de leurs auteurs : elles sont téléchargées sur l'appareil de l'utilisateur, pas redistribuées.
