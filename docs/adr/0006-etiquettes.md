# 6. Étiquettes : une ancre et une plage de zoom

**Statut :** accepté, 29 décembre 2026 ; complété le 1er janvier 2027 (noms longs).

**Décision.** Chaque étiquette reçoit à l'ouverture une place dans le plan, son ancre, et les zooms où elle s'écrit. Se déplacer, zoomer ou survoler ne la replace jamais.

- La recherche se fait à douze zooms, de 34 à 280 %, du plus loin au plus près. Ce qui est posé reste : une étiquette visible le reste en s'approchant, et un texte ne change de place qu'une fois, à 55 %. Voir plus bas.
- Le texte ne grandit pas aussi vite que le plan : deux étiquettes séparées à un zoom le sont à tous les suivants. Un seul contrôle suffit.
- Dans l'ordre : noms, adresses, VLAN, ports. Un rang ne prend jamais la place du précédent.
- Le VLAN court et le VLAN entier ont la même ancre, choisie pour l'entier.
- Une étiquette sans place attend le survol, qui la révèle par-dessus le plan pâli.
- Un port ne s'écrit que si son câble est nettement le plus proche. Mieux vaut l'attendre que lire celui du voisin.

**Le nom et son adresse.** Avant 55 %, le nom est seul, centré sur son côté. À partir de 55 %, il est à la place qu'il a avec son adresse, même si elle attend encore : elle n'apparaît que dans la place prévue. Le nom ne bouge donc qu'à 55 %, comme sur les planches. Un nom sur deux lignes peut redevenir une ligne en s'approchant : c'est admis.

**Un nom trop long.** Sans place avec son adresse, un nom s'essaie seul, puis sur deux lignes, puis coupé au milieu par « … », à quatre largeurs fixes, et de très loin avec le début et la fin l'un sous l'autre. Son début et sa fin restent : « étage 1 » et « étage 2 » ne deviennent jamais le même nom. Le texte entier reste dans l'étiquette, pour le survol.

- Un nom pour chaque équipement passe avant un nom entier. Si un nom n'a aucune place, ceux qui le gênent et apparaissent au même palier se raccourcissent, s'ils sont longs. Un nom court ne cède pas. Les schémas aux noms courts ne changent pas, sauf très serrés (un équipement tous les 75 à 160) : plus de noms s'écrivent, quelques-uns changent de place, et quelques adresses n'ont plus la leur.
- Un nom ne se raccourcit que pour un équipement, un câble ou un autre nom, jamais pour une adresse ou un VLAN : ils passent après lui.
- En s'approchant, un nom ne fait que se compléter, sans changer de côté. L'adresse ne s'écrit que si elle tient aussi sous le nom plus complet qui viendra : une fois là, elle reste.
- Les largeurs sont fixes pour que des voisins soient coupés pareil et que le texte ne change pas à chaque palier. Sous une dizaine de lettres, un nom coupé ne dirait plus rien : il attend.
- draw.io et Visio écrivent toujours le nom entier.

**Des câbles parallèles.** Seuls les textes que le groupe partage comptent tous ses câbles pour les leurs. Quand chacun a ses ports ou son VLAN, il les garde nettement plus près de lui que de ses voisins, et ne couvre pas ces voisins.

**Des courbes.** Un texte suit la vraie courbe, découpée jusqu'à un quart d'unité près, et non la corde entre ses bouts.

**Le survol.** Ce qu'on survole ne dépend pas des étiquettes que le survol révèle ailleurs : un pointeur immobile garde toujours la même cible. Le nom de l'équipement choisi ne bouge pas non plus quand on en survole un autre.

L'écran et le SVG lisent la même scène : ils ont les mêmes textes aux mêmes places, et un essai les compare.

**Ce qu'on y perd.** Deux noms longs qui ne diffèrent qu'au milieu peuvent s'écrire pareil une fois coupés : le « … » le signale, et le survol les distingue. À 55 %, des noms longs prennent la place d'un tiers des VLAN environ ; à 85 %, ils sont tous revenus. Un nom long qui cachait un câble à 85 %, faute de place libre, le cache maintenant de plus loin aussi. Le côté se choisit libre à 85 % et, à égalité, à 55 % aussi : sur les exemples et les réseaux inventés, tous les noms sont là dès 55 %. Des câbles parallèles serrés montrent moins de VLAN et de ports de loin. Le survol les révèle.

Déplacer un équipement demandera de replacer des étiquettes : 40 ms pour 2 000 équipements si l'on refait tout, 65 avec des noms longs. L'édition devra choisir entre tout refaire et se limiter à ce qui l'entoure.
