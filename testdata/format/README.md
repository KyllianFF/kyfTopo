# Témoins du format `.kyftopo`

Des fichiers inventés, écrits une fois par la première version du format. **Ils ne se réécrivent jamais** : s'il faut en changer un pour qu'un essai passe, c'est que des schémas déjà enregistrés ne s'ouvrent plus.

| Fichier | Contenu |
|---|---|
| `format-1.kyftopo` | Format 1. Chaque champ, chaque mot de chaque liste, un champ inconnu à chaque niveau et une entrée inconnue |
| `format-1-pages.kyftopo` | Format 1, trois pages. Un équipement sur plusieurs, et chaque façon pour un câble d'y être tracé ; un champ inconnu sur une page, sur une place et sur un tracé. Des objets n'y disent pas leur page : ils sont sur la première, et la gagnent en se réécrivant |
| `format-1-zones.kyftopo` | Format 1, deux pages. Chaque champ et chaque mot des zones, des notes et des relations, des groupes, une vraie image, une image absente et une d'une autre sorte ; un champ inconnu à chacun de ces niveaux |
| `format-1-details.kyftopo` | Format 1, une page. Chaque champ et chaque mot des détails d'un équipement, d'une interface, d'un câble, d'un agrégat et d'un VLAN, ceux du schéma lui-même, et des points de la revue à ne plus dire ; un mot inconnu dans chacune de leurs listes fermées sauf `view`, et un champ inconnu à chacun de ces niveaux, jusque dans les listes sans identifiant |
| `format-1-reseau-a-venir.kyftopo` | Format 1, une page. `network` à la racine, sur un équipement, une interface, un agrégat, un câble et un VLAN ; une interface de VLAN et une sous-interface ; un agrégat `static`, et un autre qui ne dit rien. Ce que `network` contient a des noms en `x-`, que le format n'emploiera jamais : lui donner un sens plus tard ne fera pas échouer ce témoin |
| `format-1-tunnel-a-venir.kyftopo` | Format 1, une page. Un tunnel, qui est une relation et non un câble, avec `network`. À part du précédent, car kyfTopo ouvre encore en lecture seule un schéma qui a une relation |
| `plus-recent.kyftopo` | Un format 2 imaginaire. Se regarde, ne se modifie pas |

Un nouveau format ajoute son témoin à côté. Les essais : `crates/kyf_format/tests/format/witness.rs`, `crates/kyf_app/tests/modifier/files.rs` et, pour le réseau à venir, `crates/kyf_app/tests/modifier/network.rs`. La description du format : `docs/format/`.
