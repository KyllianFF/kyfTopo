# Étiquettes, lot 2

Relevé du 29 décembre 2026, version de livraison, sans ouvrir de fenêtre : lecture des interfaces et des VLAN, calcul des textes, placement, dessin.

## Le réseau inventé, 2 000 équipements

3 115 câbles, 6 416 interfaces, 2 651 étiquettes de VLAN et 6 106 de ports, un fichier de 1 Mo.

### Ouvrir

Médiane de quinze ouvertures, sans la lecture du fichier (9 ms) :

| | Durée |
|---|---|
| Tracer les câbles | 18 ms |
| Placer et écrire toutes les étiquettes | 30 ms |
| dont calculer les textes des câbles | 5 ms |
| **En tout** | **50 ms** |

À 500 équipements, 13 ms en tout. La première version prenait 102 ms. Trois économies : une grille plus fine, des essais de place qui ne refont pas les textes, et les textes des câbles préparés dans un second fil pendant que les noms se placent.

Rien n'est replacé quand on se déplace ou qu'on zoome.

### Se déplacer, zoomer, survoler

RTX 4080 SUPER, 2560 × 1440, 600 images par ligne, dessin compris, en millisecondes. L'objectif est 16,6.

| | Médiane | 95 % | 99 % | Pire |
|---|---|---|---|---|
| Parcours de 10 à 400 % | 0,67 | 2,21 | 2,60 | 3,22 |
| Déplacement à 35 % | 0,69 | 0,90 | 1,18 | 1,40 |
| Survol à 35 % | 0,75 | 0,96 | 1,14 | 1,28 |
| Survol, tout le plan visible | 2,41 | 2,75 | 3,15 | 3,50 |

## Ce qui se montre

Part des étiquettes écrites, selon le zoom. Le reste attend le survol. Les ports ne s'écrivent qu'à partir de 150 %.

| | VLAN 55 % | 85 % | 100 % | 150 % | 200 % | Ports 150 % | 200 % |
|---|---|---|---|---|---|---|---|
| Siège | 55 | 100 | 100 | 100 | 100 | — | — |
| Petit bureau | — | — | — | — | — | 94 | 100 |
| Étage | 67 | 100 | 100 | 100 | 100 | 93 | 93 |
| Site distant | 80 | 100 | 100 | 100 | 100 | 85 | 92 |
| Laboratoire | 100 | 100 | 100 | 100 | 100 | 100 | 100 |
| Centre de données | 100 | 100 | 100 | 100 | 100 | 100 | 100 |
| 50 équipements | 40 | 84 | 88 | 93 | 94 | 78 | 80 |
| 500 | 46 | 86 | 88 | 90 | 95 | 80 | 80 |
| 2 000 | 43 | 86 | 88 | 90 | 95 | 80 | 81 |

Le schéma du siège n'affiche pas ses ports ; le petit bureau n'a pas de VLAN.

Aucun VLAN sous 80 % à 100 % de zoom. Il manque 1 157 ports à 200 % dans le réseau de 2 000 équipements. Presque toujours, un câble passe sur chacune des douze places essayées : les câbles partent serrés, et un texte n'y tient pas. Écarter davantage ces départs, ou essayer plus de places, en montrerait sans doute plus. Avec des câbles droits au lieu de câbles à angle, la part tombe à 75 %.

Un port ne s'écrit que si son câble est nettement le plus proche : un autre doit être une fois et demie plus loin. Cette règle coûte un point au plus sur les réseaux inventés, et un port sur le site distant à 150 %.

## Les pires fichiers

400 équipements, environ 20 000 câbles. La mémoire est le plus haut niveau réservé par le programme ; entre parenthèses, celle d'avant les étiquettes (voir [le tracé des câbles](lot-2-cables.md)).

| Cas | Lecture | Textes | Tout ouvrir | Mémoire |
|---|---|---|---|---|
| 500 000 interfaces, le plus qu'un document garde | 0,2 s | 0,1 s | 1 s | 138 Mo |
| Listes de 500 plages de VLAN, relues par chaque câble | 0,1 s | 0,7 s | 2 s | 156 Mo |
| Noms de 80 signes et piles de cinquante réglages | 0,05 s | 0,05 s | 0,2 s | 58 Mo |
| Courbes à 64 points | 0,2 s | 0,1 s | 2 s | 563 Mo (152) |
| À angle, 64 points, 9 900 câbles | 0,1 s | 0,03 s | 1 s | 497 Mo (158) |
| À angle, 64 points | 0,2 s | 0,1 s | 2 s | 536 Mo (171) |
| Points illisibles | 2,2 s | 0,1 s | 4 s | 623 Mo (252) |
| Tracés d'autres pages | 0,3 s | 0,1 s | 2 s | 621 Mo (309) |

La mémoire des tracés à 64 points a doublé ou triplé : le placement garde chaque morceau de câble, jusqu'à 1,8 million ici contre 4 600 pour le réseau inventé. Ce dernier s'ouvre avec 21 Mo.

Ce qui borne un fichier hostile :

- **À la lecture**, 4 096 interfaces par équipement et 500 000 en tout, 4 094 VLAN, 80 caractères par nom, 500 plages par liste de VLAN. Le reste est compté.
- **Au calcul**, 400 caractères par texte, 64 lignes par pile, 1 000 caractères pour le texte entier d'une étiquette coupée.
- **Au placement**, 28 cadratins par ligne, 8 lignes au bout d'un câble, 60 000 étiquettes et 50 millions de lectures. Au-delà, des étiquettes manquent et le plan le dit. Un survol en révèle 64 au plus.

## Refaire

`cargo run --release -p kyf_app --example pires_cas`, sans ouvrir de fenêtre. Son en-tête donne les commandes ; les cas sont `reseau-2000`, `interfaces`, `listes-de-vlan`, `piles`, et ceux du tracé.

La fluidité : `cargo run --release -p kyf_desktop --example mesurer -- --rapide`. Les images : `cargo run --release -p xtask -- etiquettes`.
