# Fluidité et netteté, lot 1

Relevé du 28 décembre 2026, version de livraison, 2560 x 1440. Le parcours va deux fois de 10 à 400 % en se déplaçant. Réseaux inventés, câbles droits.

**Seuils :** 95 % des images en 16,6 ms au plus, 99 % en 33 ms.

Durées en millisecondes : médiane / 95 % / 99 % / pire. « Image complète » attend la fin du dessin, hors écran.

| Équipements, câbles | Processeur | Image complète, RTX 4080 SUPER | Image complète, sans carte graphique (WARP) |
|---|---|---|---|
| 50, 79 | 0,08 / 0,53 / 1,07 / 1,94 | 0,23 / 0,76 / 1,57 / 2,82 | 21 / 39 / 68 / 74 |
| 500, 768 | 0,18 / 0,63 / 1,05 / 2,73 | 0,38 / 0,93 / 1,70 / 4,54 | 30 / 52 / 61 / 84 |
| 2 000, 3 053 | 0,23 / 1,20 / 1,44 / 2,52 | 0,44 / 1,59 / 1,88 / 4,19 | 33 / 116 / 130 / 133 |
| 3 000, 5 000 | 0,25 / 1,19 / 1,46 / 3,26 | 0,46 / 1,66 / 2,11 / 5,18 | 40 / 154 / 170 / 172 |

Remesuré sur la carte graphique après les dernières corrections, en trois passages : à 2 000 équipements, 95 % en 1,6 ms et 99 % en 1,9 ms ; à 3 000, 95 % en 1,9 ms au plus et 99 % en 2,5 ms au plus.

- **Avec cette carte graphique, les seuils sont tenus**, avec environ dix fois de marge. Elle est bien plus rapide qu'une puce intégrée, qui reste à mesurer.
- **Sans carte graphique, ils ne le sont pas**, même à 50 équipements. C'est le cas de certaines machines virtuelles.
- **Netteté :** la largeur des noms s'écarte de 0,03 pixel au plus à 37, 100 et 250 %.
- **Exécutable :** 12,5 Mo.

## Reste à vérifier à la main

- L'essai de dix secondes (F12) sur un vrai écran, puis sur un PC à puce intégrée.
- Les touches mortes d'un clavier AZERTY, le Narrateur, le pavé tactile, le passage d'un écran à 100 % vers un écran à 150 %.

## Refaire la mesure

`cargo run --release -p kyf_desktop --example mesurer`, sans ouvrir de fenêtre. `--logiciel` mesure sans carte graphique.
