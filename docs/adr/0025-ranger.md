# 25. Remettre un schéma en ordre

**Statut :** accepté, 1er janvier 2027. Planche 2I, variante R1.

**Décision.** « Redresser… » et « Ranger par rôle… » montrent un aperçu, et **rien ne s'écrit avant « Garder »** : ni dans le schéma, ni dans son historique, ni dans la copie de reprise. L'aperçu est une copie à part, avec son propre plan et sa propre vue. Refuser n'a donc rien à rendre : le schéma et son cadrage n'ont pas bougé. Garder joue une seule commande, que le même Ctrl+Z défait, et montre le plan déjà calculé.

**Un étage par rôle**, de haut en bas : Internet et les opérateurs ; pare-feu et routeurs ; cœur ; switchs ; puis serveurs, postes, bornes et téléphones. Le rôle vient du type d'équipement, jamais de son nom. Un type inconnu est en bas. Un routeur branché à un pare-feu du même étage passe au-dessus de lui.

**La lisibilité passe avant zéro croisement.** L'ordre d'un étage suit ce qui est relié au-dessus et au-dessous, et réduit les croisements sans jamais changer un équipement d'étage ni l'éloigner des siens. Les câbles de redondance se croisent encore. Deux jumeaux, reliés entre eux ou aux mêmes voisins, restent côte à côte.

**Tout se lit à 100 %.** Un câble à angle ne passe ni sur un équipement qui n'est pas le sien, ni sur un nom, et chaque nom s'écrit. Chaque écart compte la largeur réelle des noms. Les postes d'un switch tiennent sur une rangée, ou sur plusieurs séparées par des couloirs : un vertical au milieu, sous le switch, et un horizontal au-dessus de chaque rangée. Un plan plus grand vaut mieux qu'un plan illisible.

**Les câbles suivent ces couloirs parce que le schéma s'en souvient**, comme de toute route choisie (ADR 8). Le routeur de l'ouverture n'a pas changé : un schéma déjà dessiné ne bouge pas.

**Rien ne s'étire sans fin.** Un étage de plus de 4 800 unités se coupe, si le plan y gagne nettement. Deux sites reliés seulement par Internet, un opérateur ou un VPN se rangent chacun de leur côté ; de même pour ce qui n'est pas relié.

**Un équipement verrouillé ne bouge pas, et rien ne se pose dessus.** Le rangement se place d'après le plus relié d'entre eux. Un nom compte dans la place que prend un équipement.

**Le même schéma donne toujours le même résultat.** Rien n'est tiré au hasard, et l'ordre de départ est celui des rôles, des noms et des identifiants. Seul le milieu de l'ancien plan compte encore, pour que l'aperçu tombe au même endroit.

**Redresser garde la forme.** Seuls bougent les équipements à moins de 32 unités d'une même ligne ou colonne, et ceux qui se couvrent. À la même place, le nom puis l'identifiant départagent, jamais l'ordre du fichier. Un passage suffit, et un plan déjà rangé par rôle ne bouge pas.

**Ce que rien ne rachète.** L'aperçu compare les deux plans à 100 %. Il ne cache jamais un nom de plus, ne pose jamais un équipement de plus sur un autre, et aucune zone ne prend un étranger.

**Le reste se compense, pour Ranger.** Un équipement hors de la rangée des siens ou plus haut que ce qui le dessert, un écart inégal, un câble sur une icône ou sur un nom, deux câbles confondus : chacun compte pour un. Huit croisements de plus comptent pour un ; de moins, ils ne rachètent rien. Aligner une rangée vaut donc quelques câbles de plus près d'une icône : le bandeau les compte, et c'est à l'utilisateur de juger. La règle est la même pour tout le schéma et pour quelques équipements choisis.

**Sinon des câbles à angle, sinon rien.** Si le rangement n'y gagne pas avec la forme actuelle des câbles, mais y gagne à angle, l'aperçu les montre à angle et le bandeau le dit avant « Garder ». Sinon : « Rien de mieux trouvé. » On n'a pas tout essayé, et on ne dit donc pas que c'est au mieux. « Tout est déjà rangé. » ne se dit que d'un plan que Ranger laisserait exactement comme il est ; s'il a des verrouillés, la phrase ajoute qu'ils restent en place.

**Redresser n'abîme rien.** Il retouche un plan qui convient : jamais un câble de plus sur une icône, ni plus de gêne en tout. Il laisse donc en place ceux qui se retrouveraient sous un câble, et ne change pas la forme des câbles. Seule exception, faute de mieux : un nom qui ne déborde plus de sa zone vaut un câble de plus sur un nom. Au-delà de cent mille passages, le compte exact s'arrête.

**Les câbles qui passeront sur des icônes se comptent dans le bandeau.** Si des câbles à angle les évitent tous, il propose d'y passer. C'est un autre aperçu, et toujours un seul Ctrl+Z.

**Une zone n'englobe jamais quelqu'un de plus.** Elle suit ses équipements avec les mêmes marges. Si elle en couvrait un autre, elle reste en place avec les siens, le reste se range à côté, et le bandeau le dit. Il en va de même si elle couvrait une autre zone, ou sortait de celle qui l'entoure. Une zone verrouillée ne bouge jamais, et aucun des siens n'en sort. Quand seules des zones sont choisies, ce sont leurs équipements qui se rangent.

**Une zone contient les siens avec leurs noms et leurs adresses, et aucun autre nom n'y entre** ni n'en touche le titre, à partir de 55 % de zoom. Les places se mesurent sur le plan dessiné, et le calcul recommence tant qu'un nom déborde, six fois au plus. Pour écarter, une bande s'ouvre entre deux colonnes ou deux rangées : tout ce qui est après recule d'autant, et ce qui était aligné le reste. Il reste des cas où un nom déborde encore : 1 plan sur 1 554 tirés au hasard, jamais pire qu'avant. De plus loin que 55 %, un texte garde sa taille à l'écran et prend trop de place dans le plan. Une zone verrouillée ne grandit pas et n'avance pas : un nom coincé contre elle peut encore déborder, jamais plus qu'avant.

**Des zones mêlées se rangent à part, puis se posent sur une ou plusieurs lignes.** Leur nombre de lignes est celui qui donne au plan la forme d'un écran, moins les barres de la fenêtre. Une ligne a six zones au plus (davantage au-delà de trente-six zones), et les lignes sont aussi égales que possible. Deux zones très reliées se suivent. Ce qui vient du dehors, les pare-feu et les cœurs hors de toute zone restent en haut : au-dessus des zones, ou avec l'une d'elles, entre les autres. Une zone qui en contient d'autres les pose de même. Le découpage se choisit d'après le schéma seul, jamais d'après les places du moment.

**Un câble ne longe ni le titre ni le bord d'une zone** s'il a un autre couloir. Il coupe le bord tout droit, à côté du titre : le cadre s'élargit un peu à gauche s'il le faut.

**Une page à la fois.** Seule la page affichée se range : le même équipement garde sa place sur les autres, et le menu dit « Toute cette page ». L'aperçu se ferme si l'on change de page, et un calcul en route s'arrête. La forme des câbles est celle du schéma entier : avec plusieurs pages, l'aperçu ne propose donc pas de passer à angle, ce qui redessinerait les autres. S'il ne trouve rien, il dit donc « Rien de mieux trouvé avec cette forme de câbles. »

**Un renvoi n'est pas un équipement.** Il ne se compte pas et ne se range pas, mais son cadre prend de la place comme un nom. Un renvoi qui n'a plus la place de dire où il mène à 100 % compte comme un nom caché : rien ne le rachète.

**Ce qui suit.** Un câble plié à la main suit si ses deux bouts bougent d'autant ; sinon il se retrace, et le bandeau le dit avant.

**Une note ne se pose ni sur un équipement, ni sur un nom, ni sur un câble, ni sur un titre de zone**, ni dans une zone qui n'est pas la sienne. Le câble compte tel qu'il est dessiné, courbes et coins compris. Une note posée exprès sur ce qui n'a pas bougé y reste.

**Une note suit l'équipement dont elle parle, s'il n'y a aucun doute**, dehors comme dans une zone. Une note n'est reliée à rien : seule sa place le dit. Les distances vont du bord de la note à celui de l'équipement, nom compris. Les seuils sont en tête de `kyf_layout/src/tiers/notes.rs`, et nulle part ailleurs.

| Seuil | Valeur | Raison |
| --- | --- | --- |
| `NEAR` | une largeur d'icône et demie | Plus loin, un autre équipement tiendrait entre les deux : la note parle du plan. |
| `SURE` | le deuxième deux fois plus loin, et d'au moins une demi-icône | Le double se voit d'un coup d'œil. La demi-icône compte quand la note touche presque : deux fois rien ne dit rien. |
| `AIR` | 12 unités | Une fois rangée, son équipement reste le plus proche, d'un air entier. Un plan rangé est serré : y redemander `SURE` écarterait la moitié des notes. |

**Au moindre doute, elle ne suit personne.** Dehors, elle garde sa place si elle n'y cache rien et si aucun équipement déplacé n'arrive à moins de `NEAR`. Sinon elle va au bord du plan, du côté le plus proche : au milieu, elle aurait l'air de parler de son nouveau voisin. « Redresser » garde la forme du plan : elle ne s'écarte que de ce qu'elle cacherait, ou d'un équipement dont elle aurait l'air de parler.

**Une note reste dans sa zone.** Celle qui ne suit personne garde sa distance au bord qu'elle longeait. Si sa place est prise, ou si un équipement y arrive trop près, elle va le long d'un bord, à plus de `NEAR` de tous ; sinon ailleurs dans la zone, puis dans la zone agrandie. Les notes de la zone la plus intérieure se placent d'abord : celles de la grande zone ne l'empêchent pas de s'agrandir. Une note sort de sa zone si celle-ci est verrouillée et pleine, ou trop petite pour elle avant même de ranger. Cela arrive encore parfois dans une zone libre très serrée, et le bandeau le dit. Une zone agrandie garde au moins 12 unités avec ses voisines, et ne longe pas un câble de plus ; un câble qui la longeait déjà ne l'empêche pas de grandir.

**Une note n'a jamais l'air de parler d'un autre équipement que le sien**, ni d'un seul si elle n'en suivait aucun. Il suffit pour cela d'un nom qui change de côté ou d'un voisin qui s'en va : les deux comptent, même si l'équipement ne bouge pas. La même vérification, `seems`, juge chaque place, pour les deux commandes, dehors comme en zone. Une note dont l'équipement n'a plus de place libre près de lui reste à part, et le bandeau, qui relit les places prises, le dit : combien suivent, combien restent à part.

**Le calcul est sur un autre fil**, dans `kyf_layout::tiers`, sans bibliothèque de plus. Il s'arrête sur demande. Si le schéma change pendant ce temps, il repart de ce qu'il est devenu, avec les mêmes équipements choisis.

**Écarté.**

- Écrire tout de suite et compter sur Ctrl+Z : on ne saurait pas ce qui a bougé.
- Deux petites images, avant et après : dès trente équipements, aucun nom ne s'y lit.
- Un placement par forces ou par recuit : il éparpille les équipements et change d'une fois à l'autre.

**Ce qu'on y perd.** Une zone qui réunit des équipements de rôles éloignés, la sécurité et les serveurs par exemple, se range à part : ses étages ne sont plus ceux du reste. Avec des zones, le plan prend plus de place : d'un dixième à un cinquième le plus souvent pour un réseau de bureau, et plus du double pour 1 plan sur 768. Quand les zones sont posées au hasard, sans suivre les câbles, c'est le cas d'un plan sur douze, et près du triple au pire. Un câble du cœur vers une zone de la deuxième ligne traverse celles de la première. Un câble entre deux équipements d'une même rangée va tout droit, et passe donc sur ceux qui sont entre eux : le câble qui ferme la boucle d'une pile, ou des sites reliés chacun à tous les autres. Avec des câbles droits, une centaine de postes sur un seul switch se cachent encore les uns les autres. Un plan très large, vu en entier, n'a plus la place d'écrire tous ses noms.
