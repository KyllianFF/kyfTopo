# Textes des étiquettes, lot 2

Relevé du 29 décembre 2026, version de livraison. Rien n'est encore placé ni dessiné : ce sont la lecture des interfaces, des débits et des VLAN, et le calcul des textes.

## Le réseau inventé, 2 000 équipements

3 115 câbles, 6 416 interfaces, un fichier de 1 Mo. Six ouvertures :

| | Durée |
|---|---|
| Lire le fichier | 13 à 38 ms, et 190 ms la première fois |
| Calculer tous les textes | 8 à 30 ms |

Les durées varient beaucoup d'un relevé à l'autre ; la cause n'a pas été cherchée. Ces textes se calculent à l'ouverture, pas quand on se déplace.

## Les pires fichiers

400 équipements, environ 20 000 câbles. La mémoire est le plus haut niveau réservé par le programme ; entre parenthèses, celle d'avant les étiquettes (voir [le tracé des câbles](lot-2-cables.md)).

| Cas | Lecture | Textes | Mémoire |
|---|---|---|---|
| 500 000 interfaces, le plus qu'un document garde | 0,2 à 0,9 s | 0,2 à 0,8 s | 136 Mo |
| Listes de 500 plages de VLAN, relues par chaque câble | 0,1 à 0,2 s | 0,7 à 2,1 s | 146 Mo |
| Courbes à 64 points | 0,3 s | 0,2 s | 180 Mo (152) |
| À angle, 64 points, 9 900 câbles | 0,2 s | 0,1 s | 170 Mo (158) |
| À angle, 64 points | 0,3 s | 0,2 s | 193 Mo (171) |
| Points illisibles | 3,5 s | 0,2 s | 276 Mo (252) |
| Tracés d'autres pages | 0,5 s | 0,2 s | 342 Mo (309) |

Ce qui borne un fichier hostile :

- **À la lecture**, 4 096 interfaces par équipement et 500 000 en tout, 4 094 VLAN, 80 caractères par nom, 500 plages par liste de VLAN. Le reste est compté.
- **Au calcul**, 400 caractères par texte, 64 lignes par pile, 1 000 caractères pour le texte entier d'une étiquette coupée.

## Refaire

`cargo run --release -p kyf_app --example pires_cas`, sans ouvrir de fenêtre. Son en-tête donne les commandes ; les cas sont `reseau-2000`, `interfaces`, `listes-de-vlan`, et ceux du tracé.
