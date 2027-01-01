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

**Redresser garde la forme.** Seuls bougent les équipements à moins de 32 unités d'une même ligne ou colonne, et ceux qui se couvrent.

**Ce qui suit.** Un câble plié à la main suit si ses deux bouts bougent d'autant ; sinon il se retrace, et le bandeau le dit avant. Une zone garde les mêmes marges autour de ce qu'elle contenait. Un texte libre ne bouge pas.

**Le calcul est sur un autre fil**, dans `kyf_layout::tiers`, sans bibliothèque de plus. Il s'arrête sur demande, et de lui-même si le schéma change.

**Écarté.**

- Écrire tout de suite et compter sur Ctrl+Z : on ne saurait pas ce qui a bougé.
- Deux petites images, avant et après : dès trente équipements, aucun nom ne s'y lit.
- Un placement par forces ou par recuit : il éparpille les équipements et change d'une fois à l'autre.

**Ce qu'on y perd.** Une zone dont les équipements s'éloignent s'agrandit, et peut en couvrir d'autres. Un câble entre deux équipements d'une même rangée va tout droit, et passe donc sur ceux qui sont entre eux : le câble qui ferme la boucle d'une pile, ou des sites reliés chacun à tous les autres. Avec des câbles droits, une centaine de postes sur un seul switch se cachent encore les uns les autres. Un plan très large, vu en entier, n'a plus la place d'écrire tous ses noms.
