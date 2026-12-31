# Déplacer un équipement, lot 3

Relevé du 30 décembre 2026, version de livraison, sans ouvrir de fenêtre. D'abord le calcul seul ; le dessin à l'écran est dans la dernière partie.

Ce jour-là, le poste est presque deux fois plus lent que lors du relevé des tracés : le code d'avant ce lot prend 30 ms pour tracer 2 000 équipements, au lieu de 19. Il en faut autant avec le nouveau, sans mémoire : l'ouverture n'a pas ralenti.

## Pendant le geste

Une image retrace les câbles touchés, choisit leur route en évitant tout le reste, puis dessine leurs ponts. Deux cents images par ligne, trois pixels d'écart entre deux. En millisecondes : médiane, puis 95 %. L'objectif du calcul est 16 ms à 500 équipements et 33 à 2 000.

| Équipements déplacés | 500 à angle | 500 en peigne | 2 000 à angle | 2 000 en peigne |
|---|---|---|---|---|
| Un poste | 0,02 – 0,03 | 0,10 – 0,12 | 0,01 – 0,01 | 0,3 – 0,5 |
| Le plus relié, 12 câbles | 0,2 – 0,2 | 0,1 – 0,2 | 0,2 – 0,2 | 0,4 – 0,6 |
| 50, partout dans le plan | 1,7 – 2,5 | 0,7 – 1,5 | 1,0 – 1,6 | 0,9 – 1,6 |
| Un quart, d'un bloc | 0,2 – 0,3 | 0,3 – 0,5 | 1,1 – 1,9 | 1,3 – 2,1 |
| Un sur cinq | 2,7 – 3,8 | 1,2 – 2,9 | **8,5 – 11,5** | 4,6 – 8,1 |
| Un sur deux | 4,6 – 6,5 | 2,2 – 4,3 | 2,3 – 3,1 | 2,8 – 3,7 |

Le pire est juste sous la limite de 1 000 câbles qui cherchent leur route : 953 ici. Au-delà, un sur deux à 2 000, ils prennent la route habituelle.

**Préparer le geste**, une fois au départ : 2 à 4 ms à 500, 7 à 11 ms à 2 000, 16 au pire à 95 %. C'est plus que les 1,4 ms estimées : tous les tracés sont refaits à partir de la mémoire, pour ne pas garder deux fois le plan.

## Au lâcher

Le plan entier, avec la mémoire des routes.

| | 500 à angle | 500 en peigne | 2 000 à angle | 2 000 en peigne |
|---|---|---|---|---|
| Tracer sans mémoire | 8,3 | 1,9 | 31 | 7,3 |
| Tracer après un geste | 2,4 | 2,0 | 7,5 à 9 | 7 à 9 |
| Le même, un sur deux | 2,2 | 2,2 | 39 | 20 |
| Tracer, puis placer les étiquettes | 17 à 22 | 29 à 34 | 76 à 86, 129 un sur deux | 144 à 152 |

Retenir les routes d'un plan : 0,3 ms à 500, 0,9 à 2 000. Les étiquettes prennent presque tout : à faire dans un autre fil.

## Ce qui change autour

Les étiquettes d'autrui qui changent dans une fenêtre de 1920 × 1080 à 100 %, centrée sur l'équipement lâché. 500 équipements, 40 essais, déplacement de 150.

| | Changées | dont noms | Au pire | Aucune |
|---|---|---|---|---|
| Sans mémoire | 4,42 | 1,20 | 18 | 20 % |
| Avec les routes | 2,95 | 1,15 | 10 | 25 % |
| Avec les routes et la place des étiquettes (essai, retiré) | 1,62 | 0,45 | 5 | 37 % |

Les câbles d'autrui qui changent passent de 2,23 à 0,03 : seuls bougent ceux que l'équipement lâché couvre.

**La place des étiquettes n'est pas retenue.** Le seuil décidé d'avance était de moins de 1 en moyenne. L'essai n'avait qu'une règle : chacune reprend sa place si elle est libre, et les autres choisissent ensuite. Sur ses 65 changements, 17 étiquettes étaient sous l'équipement lâché, son nom ou ses étiquettes, 32 sous ses câbles, 12 apparaissaient dans la place libérée, et 4 bougeaient par ricochet. Les 49 premières doivent bouger : cela fait déjà 1,2 par essai. Aucune règle de plus ne passerait donc sous 1.

## Le dessin s'abîme-t-il ?

Cent déplacements à la suite, 500 équipements, comparés au même document rouvert.

| | À angle, avec mémoire | Rouvert | En peigne, avec mémoire | Rouvert |
|---|---|---|---|---|
| Passages sur un équipement | 31 | 35 | 0 | 0 |
| Croisements | 1 290 | 1 213 | 3 513 | 3 610 |
| Longueur de câbles superposés | 48 600 | 55 000 | 569 700 | 583 300 |

Non : 6 % de croisements en plus à angle, et moins de câbles superposés.

## Dans la session

Une action entière, par la session, sur l'équipement le plus relié. Essai `les_temps_d_une_action`, version de livraison, médianes de quinze, en millisecondes. Le poste varie presque du simple au double d'un moment à l'autre.

| | 500 | 2 000 |
|---|---|---|
| Commencer le geste | 3 | 7 à 13 |
| Une image | 0,2 | 0,1 à 0,2 |
| Lâcher | 1 | 2 à 5 |
| Le nouveau plan, dans un autre fil | 18 | 41 à 76 |
| Le recevoir | 2 | 5 à 10 |
| Annuler, sans le plan | 0,6 | 1,4 à 2,6 |

Recevoir un plan, c'est surtout libérer l'ancien : 4,2 ms sur 4,7 à 2 000. Le reste refait la mémoire des deux pas voisins et le relief.

**L'ouverture** prend 1 ms de plus à 2 000 équipements, soit 1 % : c'est retenir les routes. Cent ouvertures de chaque version, en alternance : 100,9 ms avant, 102,1 après. Le parcours, le déplacement et le survol n'ont pas changé.

## À l'écran, dessin compris

Relevé du 30 décembre 2026 : `mesurer --rapide --geste`, image de 2 560 × 1 440 rendue dans une texture, RTX 4080 SUPER. Le geste passe par les mêmes événements que la souris. Une image entière, en millisecondes : médiane, puis 95 %, puis la pire. L'objectif est 16,7.

| Équipements déplacés | 500 à 35 % | 500 à 100 % | 2 000 à 35 % | 2 000 à 100 % |
|---|---|---|---|---|
| Le plus relié | 0,6 – 0,8 – 1,1 | 0,7 – 0,9 – 1,5 | 0,9 – 1,4 – 2,4 | 1,1 – 2,1 – 2,9 |
| Un sur cinq | 2,2 – 2,8 – 3,7 | 0,6 – 3,1 – 4,4 | 6,0 – 7,7 – 10,8 | 1,2 – 8,3 – 10,8 |
| Un sur deux | 3,3 – 4,3 – 5,0 | 0,7 – 4,3 – 5,6 | 3,5 – 5,0 – 6,8 | 1,6 – 4,6 – 7,1 |
| Première image du geste | 3 à 7 | 3 à 9 | 9 à 16 | 11 à 19 |
| Pire image, du lâcher au nouveau plan | 1,1 à 1,5 | 1,1 à 2,0 | 3,5 à 4,7 | 3,5 à 5,4 |

Le nouveau plan arrive 12 à 14 ms après le lâcher à 500 équipements, 50 à 71 à 2 000. D'ici là, l'écran garde la dernière image du geste.

La première image prépare le geste et le dessin de ce qui ne bouge pas : à 2 000 équipements, elle peut dépasser une image. L'ancien plan se libère sur un autre fil.

Pas mesuré : le rendu logiciel, et le défilement au bord de la fenêtre, où ce dessin se refait à chaque image.
