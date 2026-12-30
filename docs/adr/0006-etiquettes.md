# 6. Étiquettes : une ancre et une plage de zoom

**Statut :** accepté, 29 décembre 2026.

**Décision.** Chaque étiquette reçoit à l'ouverture une place dans le plan, son ancre, et les zooms où elle s'écrit. Se déplacer, zoomer ou survoler ne la replace jamais.

- La recherche se fait à douze zooms, de 34 à 280 %, du plus loin au plus près. Ce qui est posé reste : une étiquette visible le reste en s'approchant, et un texte ne change de place qu'une fois, à 55 %. Voir plus bas.
- Le texte ne grandit pas aussi vite que le plan : deux étiquettes séparées à un zoom le sont à tous les suivants. Un seul contrôle suffit.
- Dans l'ordre : noms, adresses, VLAN, ports. Un rang ne prend jamais la place du précédent.
- Le VLAN court et le VLAN entier ont la même ancre, choisie pour l'entier.
- Une étiquette sans place attend le survol, qui la révèle par-dessus le plan pâli.
- Un port ne s'écrit que si son câble est nettement le plus proche. Mieux vaut l'attendre que lire celui du voisin.

**Le nom et son adresse.** Avant 55 %, le nom est seul, centré sur son côté. À partir de 55 %, il est à la place qu'il a avec son adresse, même si elle attend encore : elle n'apparaît que dans la place prévue. Le nom ne bouge donc qu'à 55 %, comme sur les planches. Un nom coupé en deux lignes de loin peut redevenir une ligne en s'approchant : c'est admis.

**Des câbles parallèles.** Seuls les textes que le groupe partage comptent tous ses câbles pour les leurs. Quand chacun a ses ports ou son VLAN, il les garde nettement plus près de lui que de ses voisins, et ne couvre pas ces voisins.

**Des courbes.** Un texte suit la vraie courbe, découpée jusqu'à un quart d'unité près, et non la corde entre ses bouts.

**Le survol.** Ce qu'on survole ne dépend pas des étiquettes que le survol révèle ailleurs : un pointeur immobile garde toujours la même cible. Le nom de l'équipement choisi ne bouge pas non plus quand on en survole un autre.

L'écran et le SVG lisent la même scène : ils ont les mêmes textes aux mêmes places, et un essai les compare.

**Ce qu'on y perd.** Un nom qui aurait la place seul, mais pas avec son adresse, attend un peu plus. Le côté se choisit donc libre à 85 % et, à égalité, à 55 % aussi : sur les exemples et les réseaux inventés, tous les noms sont là dès 55 %. Des câbles parallèles serrés montrent moins de VLAN et de ports de loin. Le survol les révèle.

Déplacer un équipement demandera de replacer des étiquettes : 40 ms pour 2 000 équipements si l'on refait tout. L'édition devra choisir entre tout refaire et se limiter à ce qui l'entoure.
