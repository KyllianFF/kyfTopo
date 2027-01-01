# Étiquettes, lot 2

Relevé du 30 décembre 2026, version de livraison, sans ouvrir de fenêtre : lecture des interfaces et des VLAN, calcul des textes, placement, dessin.

## Le réseau inventé, 2 000 équipements

3 115 câbles, 6 416 interfaces, 2 651 étiquettes de VLAN et 6 106 de ports, un fichier de 1 Mo.

### Ouvrir

Médiane de trente et une ouvertures, sans la lecture du fichier (9 ms) :

| | Durée |
|---|---|
| Tracer les câbles | 18 ms |
| Placer et écrire toutes les étiquettes | 39 ms |
| dont calculer les textes des câbles | 5 ms |
| **En tout** | **57 ms** |

À 500 équipements, 15 ms en tout. Le même jour, la version d'avant la relecture prenait 54 et 14 ms : garder au nom la place de son adresse et suivre les vraies courbes coûtent 2 à 3 ms. La première version prenait 102 ms. Trois économies : une grille plus fine, des essais de place qui ne refont pas les textes, et les textes des câbles préparés dans un second fil pendant que les noms se placent.

Rien n'est replacé quand on se déplace ou qu'on zoome.

Relevé du 1er janvier 2027, avant et après la coupe des noms longs : placer et écrire toutes les étiquettes, 2 000 équipements. Le meilleur temps de 246 essais, car la machine était très occupée :

| Noms | Avant | Après |
|---|---|---|
| Courts, ceux du réseau inventé | 40 ms | 39 ms |
| « ACC-5 du bâtiment des archives, au fond » | 47 ms | 65 ms |
| Une centaine de lettres | 61 ms | 80 ms |

Écrits à 55 %, avec ces noms de la deuxième ligne : 815 noms avant, 2 000 après ; 756 adresses avant, 1 792 après ; 1 055 VLAN avant, 678 après. À 85 %, autant de VLAN qu'avant.

### Se déplacer, zoomer, survoler

RTX 4080 SUPER, 2560 × 1440, 600 images par ligne, dessin compris, en millisecondes. L'objectif est 16,6. Relevé du 29 ; refait le 30 en alternant avec la version d'avant la relecture, sans écart au-delà du bruit.

| | Médiane | 95 % | 99 % | Pire |
|---|---|---|---|---|
| Parcours de 10 à 400 % | 0,67 | 2,21 | 2,60 | 3,22 |
| Déplacement à 35 % | 0,69 | 0,90 | 1,18 | 1,40 |
| Survol à 35 % | 0,75 | 0,96 | 1,14 | 1,28 |
| Survol, tout le plan visible | 2,41 | 2,75 | 3,15 | 3,50 |

## Ce qui se montre

Part des étiquettes écrites, selon le zoom. Le reste attend le survol.

Les noms et les adresses :

| | Noms 40 % | 55 % | 85 % | Adresses 55 % | 85 % |
|---|---|---|---|---|---|
| Siège | 100 | 100 | 100 | 100 | 100 |
| Petit bureau | 100 | 100 | 100 | 71 | 100 |
| Étage | 100 | 100 | 100 | 100 | 100 |
| Site distant | 100 | 100 | 100 | 100 | 100 |
| Laboratoire | 100 | 100 | 100 | 100 | 100 |
| Centre de données | 90 | 100 | 100 | 100 | 100 |
| 50 équipements | 100 | 100 | 100 | 76 | 100 |
| 500 | 100 | 100 | 100 | 76 | 100 |
| 2 000 | 100 | 100 | 100 | 82 | 100 |

Ce sont les adresses des documents eux-mêmes, relevées par l'essai `la_plupart_des_noms_et_des_adresses_s_ecrivent`. Le côté d'un nom se choisit libre à 85 % et, à égalité, libre aussi à 55 %.

Les VLAN et les ports. Les ports ne s'écrivent qu'à partir de 150 %.

| | VLAN 55 % | 85 % | 100 % | 150 % | 200 % | Ports 150 % | 200 % |
|---|---|---|---|---|---|---|---|
| Siège | 55 | 100 | 100 | 100 | 100 | — | — |
| Petit bureau | — | — | — | — | — | 94 | 100 |
| Étage | 67 | 100 | 100 | 100 | 100 | 93 | 93 |
| Site distant | 80 | 100 | 100 | 100 | 100 | 85 | 92 |
| Laboratoire | 100 | 100 | 100 | 100 | 100 | 100 | 100 |
| Centre de données | 100 | 100 | 100 | 100 | 100 | 100 | 100 |
| 50 équipements | 40 | 84 | 88 | 93 | 94 | 78 | 80 |
| 500 | 45 | 86 | 88 | 90 | 95 | 80 | 80 |
| 2 000 | 46 | 86 | 88 | 90 | 95 | 80 | 81 |

Le schéma du siège n'affiche pas ses ports ; le petit bureau n'a pas de VLAN.

Aucun VLAN sous 80 % à 100 % de zoom. Il manque 1 157 ports à 200 % dans le réseau de 2 000 équipements. Presque toujours, un câble passe sur chacune des douze places essayées : les câbles partent serrés, et un texte n'y tient pas. Écarter davantage ces départs, ou essayer plus de places, en montrerait sans doute plus. Avec des câbles droits au lieu de câbles à angle, la part tombe à 75 %.

Un port ne s'écrit que si son câble est nettement le plus proche : un autre doit être une fois et demie plus loin. Cette règle coûte un point au plus sur les réseaux inventés, et un port sur le site distant à 150 %.

Elle vaut aussi entre câbles parallèles qui ont chacun leurs ports ou leur VLAN. Sur des groupes serrés tirés au hasard, 1 496 ports sur 32 658 étaient plus près d'un voisin que de leur câble ; il n'y en a plus. En échange, un tiers des VLAN de ces groupes attend qu'on s'approche.

## Les pires fichiers

400 équipements, environ 20 000 câbles. La mémoire est le plus haut niveau réservé par le programme ; entre parenthèses, celle d'avant les étiquettes (voir [le tracé des câbles](lot-2-cables.md)).

| Cas | Lecture | Textes | Tout ouvrir | Mémoire |
|---|---|---|---|---|
| 500 000 interfaces, le plus qu'un document garde | 0,2 s | 0,1 s | 1 s | 147 Mo |
| Listes de 500 plages de VLAN, relues par chaque câble | 0,1 s | 0,7 s | 2 s | 152 Mo |
| Noms de 80 signes et piles de cinquante réglages | 0,05 s | 0,05 s | 0,2 s | 56 Mo |
| Courbes à 64 points | 0,2 s | 0,1 s | 2 s | 409 Mo (152) |
| À angle, 64 points, 9 900 câbles | 0,1 s | 0,03 s | 1 s | 236 Mo (158) |
| À angle, 64 points | 0,2 s | 0,1 s | 2 s | 282 Mo (171) |
| Points illisibles | 2,2 s | 0,1 s | 4 s | 412 Mo (252) |
| Tracés d'autres pages | 0,3 s | 0,1 s | 2 s | 410 Mo (309) |

Les tracés à 64 points demandent jusqu'à 2,7 fois la mémoire d'avant les étiquettes : le placement garde chaque morceau de câble. Sa grille prenait à elle seule jusqu'à 38 millions de places ; au-delà de 8 millions, elle prend maintenant des cases quatre fois plus grandes. Dans quatre de ces cas, 3 à 6 ports ne s'écrivent plus ; le plan y disait déjà que des étiquettes manquent. Le réseau inventé n'occupe que 28 000 places et s'ouvre avec 26 Mo.

Ce qui borne un fichier hostile :

- **À la lecture**, 4 096 interfaces par équipement et 500 000 en tout, 4 094 VLAN, 80 caractères par nom, 500 plages par liste de VLAN. Le reste est compté.
- **Au calcul**, 400 caractères par texte, 64 lignes par pile, 1 000 caractères pour le texte entier d'une étiquette coupée.
- **Au placement**, 28 cadratins par ligne, 8 lignes au bout d'un câble, 60 000 étiquettes, 50 millions de lectures, 8 millions de places dans la grille et 500 000 morceaux de courbe ajoutés. Au-delà, des étiquettes manquent, la grille prend de plus grandes cases ou les dernières courbes sont suivies par leurs cordes. Le plan le dit, sauf pour la grille, qui reste exacte. Un survol en révèle 64 au plus.

## Refaire

`cargo run --release -p kyf_app --example pires_cas`, sans ouvrir de fenêtre. Son en-tête donne les commandes ; les cas sont `reseau-2000`, `interfaces`, `listes-de-vlan`, `piles`, et ceux du tracé.

La fluidité : `cargo run --release -p kyf_desktop --example mesurer -- --rapide`. Les images : `cargo run --release -p xtask -- etiquettes`.
