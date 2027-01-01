# 24. Remettre un schéma en ordre

**Statut :** accepté, 1er janvier 2027. Planche 2I, variante R1.

**Décision.** « Redresser… » et « Ranger par rôle… » montrent un aperçu, et **rien ne s'écrit avant « Garder »** : ni dans le schéma, ni dans son historique, ni dans la copie de reprise. L'aperçu est une copie à part, avec son propre plan et sa propre vue. Refuser n'a donc rien à rendre : le schéma et son cadrage n'ont pas bougé. Garder joue une seule commande, que le même Ctrl+Z défait, et montre le plan déjà calculé.

**Un étage par rôle**, de haut en bas : Internet et les opérateurs ; pare-feu et routeurs ; cœur ; switchs ; puis serveurs, postes, bornes et téléphones. Le rôle vient du type d'équipement, jamais de son nom. Un type inconnu est en bas.

**La lisibilité passe avant zéro croisement.** L'ordre d'un étage suit ce qui est relié au-dessus et au-dessous, et réduit les croisements sans jamais changer un équipement d'étage ni l'éloigner des siens. Les câbles de redondance se croisent encore. Deux jumeaux, reliés entre eux ou aux mêmes voisins, restent côte à côte.

**Rien ne s'étire sans fin.** Les postes d'un switch forment un bloc de plusieurs rangées sous lui. Un étage de plus de 4 800 unités se coupe. Deux sites reliés seulement par Internet, un opérateur ou un VPN se rangent chacun de leur côté ; de même pour ce qui n'est pas relié.

**Un équipement verrouillé ne bouge pas, et rien ne se pose dessus.** Le rangement se place d'après le plus relié d'entre eux. Un nom compte dans la place que prend un équipement.

**Le même schéma donne toujours le même résultat.** Rien n'est tiré au hasard, et l'ordre de départ est celui des rôles, des noms et des identifiants. Seul le milieu de l'ancien plan compte encore, pour que l'aperçu tombe au même endroit.

**Redresser garde la forme.** Seuls bougent les équipements à moins de 32 unités d'une même ligne ou colonne, et ceux qui se couvrent.

**Ce qui suit.** Un câble plié à la main suit si ses deux bouts bougent d'autant ; sinon il se retrace, et le bandeau le dit avant. Une zone garde les mêmes marges autour de ce qu'elle contenait. Un texte libre ne bouge pas.

**Le calcul est sur un autre fil**, dans `kyf_layout::tiers`, sans bibliothèque de plus. Il s'arrête sur demande, et de lui-même si le schéma change.

**Écarté.**

- Écrire tout de suite et compter sur Ctrl+Z : on ne saurait pas ce qui a bougé.
- Deux petites images, avant et après : dès trente équipements, aucun nom ne s'y lit.
- Un placement par forces ou par recuit : il éparpille les équipements et change d'une fois à l'autre.

**Ce qu'on y perd.** Une zone dont les équipements s'éloignent s'agrandit, et peut en couvrir d'autres. Au-delà d'une centaine de postes sur un seul switch, les câbles restent un faisceau serré.
