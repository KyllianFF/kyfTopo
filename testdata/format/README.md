# Témoins du format `.kyftopo`

Des fichiers inventés, écrits une fois par la première version du format. **Ils ne se réécrivent jamais** : s'il faut en changer un pour qu'un essai passe, c'est que des schémas déjà enregistrés ne s'ouvrent plus.

| Fichier | Contenu |
|---|---|
| `format-1.kyftopo` | Format 1. Chaque champ, chaque mot de chaque liste, un champ inconnu à chaque niveau et une entrée inconnue |
| `plus-recent.kyftopo` | Un format 2 imaginaire. Se regarde, ne se modifie pas |

Un nouveau format ajoute son témoin à côté. Les essais : `crates/kyf_format/tests/format/witness.rs` et `crates/kyf_app/tests/modifier/files.rs`. La description du format : `docs/format/`.
