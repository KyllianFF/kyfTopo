# 2. Format : une archive ZIP, en `.kyftopo`

**Statut :** accepté, 28 décembre 2026. Précisé par la [décision 8](0008-fichier.md) ; les images et l'aperçu viendront plus tard.

**Décision.** Un fichier par schéma : du JSON stable, les images et un aperçu, dans une archive ZIP.

- Un numéro de version entier.
- Un champ inconnu est gardé à la réécriture.
- Si le fichier demande une fonction que l'application ne connaît pas, il s'ouvre en lecture seule.
- Une place est réservée pour un futur chiffrement.

**Écarté.** Le JSON seul : plus simple à comparer, mais lourd dès la première image.
