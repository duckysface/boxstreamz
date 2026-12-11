# Décisions

Format : titre (date), Décision, Raison, Alternatives écartées, Validée par.

## App Android en Java sans Gradle (2026-12-11 22:21)
- Décision : Blocage Android par domaines (mêmes 19 listes), 8 processus d'emplacement pour des sessions séparées par app
- Raison : APK de 0,3 Mo compilé avec aapt2, javac, d8 et apksigner, sans aucune dépendance tierce
- Alternatives écartées : Gradle + Kotlin, ou Tauri mobile
- Validée par : claude-code
- Écrite par : claude-code
