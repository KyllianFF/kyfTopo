# 6. Étiquettes : une ancre et une plage de zoom

**Statut :** accepté, 29 décembre 2026.

**Décision.** Chaque étiquette reçoit à l'ouverture une place dans le plan, son ancre, et les zooms où elle s'écrit. Se déplacer, zoomer ou survoler ne la replace jamais.

- La recherche se fait à douze zooms, de 34 à 280 %, du plus loin au plus près. Ce qui est posé reste : une étiquette visible le reste en s'approchant, et aucun texte ne saute.
- Le texte ne grandit pas aussi vite que le plan : deux étiquettes séparées à un zoom le sont à tous les suivants. Un seul contrôle suffit.
- Dans l'ordre : noms, adresses, VLAN, ports. Un rang ne prend jamais la place du précédent.
- Le VLAN court et le VLAN entier ont la même ancre, choisie pour l'entier.
- Une étiquette sans place attend le survol, qui la révèle par-dessus le plan pâli.
- Un port ne s'écrit que si son câble est nettement le plus proche. Mieux vaut l'attendre que lire celui du voisin.

L'écran et le SVG lisent la même scène : ils ont les mêmes textes aux mêmes places, et un essai les compare.

**Ce qu'on y perd.** Déplacer un équipement demandera de replacer des étiquettes : 30 ms pour 2 000 équipements si l'on refait tout. L'édition devra choisir entre tout refaire et se limiter à ce qui l'entoure.
