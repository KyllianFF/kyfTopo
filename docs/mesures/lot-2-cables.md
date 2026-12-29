# Tracé des câbles, lot 2

Relevé du 29 décembre 2026, version de livraison. Réseaux inventés à câbles à angle, avec des câbles parallèles et des agrégats.

## Calculer tous les tracés

Tracés, coins, ponts et scène entière. Durée médiane de neuf passages, en millisecondes.

| Équipements, câbles | À angle | En peigne | Limite |
|---|---|---|---|
| 50, 81 | 0,4 à 0,5 | 0,1 | |
| 500, 784 | 4,8 | 1,3 | 50 |
| 2 000, 3 115 | 19 | 5 | 300 |

Deux relevés à la suite donnent les mêmes nombres. Plus tôt le même jour, un relevé était une fois et demie plus lent. Le tracé n'est calculé qu'à l'ouverture, pas quand on se déplace.

**Ouvrir** un schéma de 2 000 équipements prend 21 à 23 ms, plus 5 ms pour la première image avec la carte graphique : la fenêtre ne se fige pas. Un schéma de 3 000 équipements et 5 000 câbles prend 35 à 41 ms.

## Les pires fichiers

Un fichier peut être fait exprès pour épuiser la mémoire. Aucun réseau inventé, jusqu'à 5 000 équipements, n'atteint les limites ci-dessous. Au-delà, le schéma s'ouvre quand même, avec un dessin plus simple :

- **À la lecture**, 200 000 points de passage en tout. Un câble qui dépasse garde la route que le plan lui trouve, et il est compté.
- **Au tracé**, 1,5 million de points. Les agrégats n'ont alors plus un trait par port. Si cela ne suffit pas, des câbles perdent leurs points de passage.
- **Pour chercher les routes**, 100 millions de lectures et 16 millions de places. Les câbles restants prennent leur route habituelle, sans éviter les autres.
- **Pour les ponts**, 200 000 ponts, 50 millions de lectures et 4 millions de places. Au-delà, aucun câble n'a de pont.
- **En SVG**, il n'y a pas encore de limite : chaque tiret y est écrit. 800 câbles radio en zigzag, vus à 2 %, donnaient 1,5 Go en 12,7 s. À borner avant de brancher un export.
- **Pour retrouver ce qui est à l'écran**, 16 millions de places. Au-delà, les cases sont plus grandes, et rien ne manque.

Le tracé dit laquelle de ces limites est atteinte. Rien ne l'affiche encore.

Version de livraison, 400 équipements, un agrégat de 8 ports par câble. La mémoire est le plus haut niveau réservé par le programme.

| Cas | Câbles | Durée | Mémoire |
|---|---|---|---|
| Fichier, courbes à 64 points | 18 978 | 0,4 s | 152 Mo |
| Fichier, à angle, 64 points | 9 900 | 0,6 s | 158 Mo |
| Fichier, à angle, 64 points | 18 854 | 0,7 s | 171 Mo |
| Fichier plein de points illisibles | 19 982 | 3 s | 252 Mo |
| Fichier plein de tracés d'autres pages | 19 847 | 1 s | 309 Mo |
| Sans la lecture, courbes à 64 points | 20 000 | 0,3 s | 169 Mo |
| Sans la lecture, à angle, 64 points | 20 000 | 1 s | 326 Mo |
| Sans la lecture, à angle, 64 points | 8 000 | 0,7 s | 226 Mo |

Les fichiers font 17 à 33 Mo ; la lecture refuse au-delà de 32 Mio. Ce sont les pires cas trouvés, pas une preuve qu'il n'y en a pas d'autres. Avant ces limites, les courbes prenaient 4,6 Go, et le cas des 8 000 câbles ne finissait jamais.

## Se déplacer

2560 x 1440, hors écran. Le parcours va deux fois de 10 à 400 %. Médiane / 95 % / 99 % / pire, en millisecondes. **Seuils :** 95 % en 16,6 ms au plus, 99 % en 33 ms.

| Équipements, câbles | RTX 4080 SUPER, à angle | RTX 4080 SUPER, en peigne | Sans carte graphique (WARP), à angle |
|---|---|---|---|
| 50, 81 | 0,44 / 1,27 / 2,09 / 4,09 | 0,32 / 1,07 / 2,05 / 3,47 | 29 / 74 / 83 / 102 |
| 500, 784 | 0,62 / 1,79 / 2,30 / 7,90 | 0,56 / 1,43 / 2,04 / 4,27 | 56 / 92 / 107 / 115 |
| 2 000, 3 115 | 0,84 / 3,01 / 4,51 / 11,25 | 0,61 / 2,29 / 2,79 / 6,07 | 54 / 159 / 176 / 181 |
| 3 000, 5 000 | 0,73 / 2,77 / 3,80 / 6,94 | 0,82 / 2,54 / 3,12 / 5,25 | 74 / 196 / 216 / 220 |

Pour la première colonne, deux relevés à la suite : le tableau garde le premier, plus lent. Le second donne 0,70 / 2,50 / 2,96 / 5,84 à 2 000 équipements.

- **Avec cette carte graphique, les seuils sont tenus**, avec environ cinq fois de marge à 2 000 équipements. Au lot 1, c'était dix fois.
- **Sans carte graphique, ils ne le sont toujours pas**, et le dessin est 1,3 à 1,8 fois plus lent qu'au lot 1.
- Une puce graphique intégrée reste à mesurer.

**Tirets retouchés, même jour.** Ponts et coins pleins, tirets calés sur le plan : la durée ne change pas. À 2 000 équipements, à angle, l'une après l'autre :

| | RTX 4080 SUPER, deux relevés | Sans carte graphique |
|---|---|---|
| Avant | 0,63 / 2,38 / 2,67 / 6,13 et 0,58 / 2,35 / 2,74 / 5,84 | 50 / 157 / 177 / 178 |
| Après | 0,62 / 2,48 / 2,89 / 5,43 et 0,64 / 2,52 / 2,92 / 5,71 | 50 / 159 / 177 / 181 |

Calculer tous les tracés prend toujours 19 ms à angle et 5 ms en peigne.

**Tirets calés sur le plan pendant un zoom.** La durée ne monte pas. À 2 000 équipements, avec la carte graphique, deux relevés chacun : le parcours de 10 à 400 % passe de 2,43 et 2,33 à 2,35 et 2,21 ms (95 %), et de 3,04 et 2,67 à 2,73 et 2,76 ms (99 %). Le survol, tout le plan à l'écran, passe de 3,25 et 3,45 à 2,89 et 2,99 ms (95 %).

## Survoler

Même jour, 2560 x 1440, RTX 4080 SUPER, câbles à angle. Le pointeur change d'équipement toutes les dix images : le relief et le plan pâli changent sans arrêt. Médiane / 95 % / 99 % / pire, en millisecondes.

| Équipements, câbles | À 35 % | Tout le plan à l'écran |
|---|---|---|
| 50, 81 | 0,32 / 0,43 / 0,58 / 1,15 | 0,35 / 0,49 / 0,64 / 1,62 |
| 500, 784 | 0,68 / 0,95 / 1,14 / 1,45 | 0,82 / 1,14 / 1,27 / 1,48 |
| 2 000, 3 115 | 0,84 / 1,08 / 1,25 / 1,55 | 3,01 / 3,51 / 3,72 / 4,24 |
| 3 000, 5 000 | 0,90 / 1,28 / 1,57 / 2,16 | 5,28 / 7,19 / 8,17 / 8,75 |

Les seuils sont tenus. Au repos, aucune image n'est dessinée, même avec un équipement survolé. Sans carte graphique, le survol n'a pas été mesuré.

## Refaire la mesure

- Tracés : `cargo run --release -p xtask -- images lot-2a`. Écrit aussi les images dans `artifacts/lot-2a`.
- Pires fichiers : `cargo run --release -p kyf_app --example pires_cas`, sans ouvrir de fenêtre. Son en-tête donne les commandes. La mémoire se relève du dehors, par exemple avec `PeakPagedMemorySize64` dans PowerShell.
- Déplacement, survol et ouverture : `cargo run --release -p kyf_desktop --example mesurer -- --rapide`, sans ouvrir de fenêtre. `--peigne` range les câbles en peigne, `--logiciel` mesure sans carte graphique.
