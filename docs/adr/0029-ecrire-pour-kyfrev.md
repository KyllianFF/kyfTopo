# 29. Écrire pour kyfRev : un nouveau fichier, et rien de coupé

**Statut :** accepté, 1er janvier 2027. **Aucun fichier n'a encore été ouvert dans kyfRev** : à faire à la main avant de publier une version.

**Décision.** `kyf_exchange::to_kyfrev` écrit tout le schéma, avec toutes ses pages, dans un fichier `.json`. Il n'écrit que ce que notre lecture de kyfRev (décision 18) connaît, avec ses mots. Relu par kyfTopo, le fichier rend le même schéma, à ce qui est compté près.

**Toujours un nouveau fichier.** L'import de kyfRev ne reprend pas tout : remplacer l'original perdrait le reste. Un nom déjà pris est donc refusé, même après un oui dans la fenêtre de Windows. La fenêtre rappelle à chaque fois de garder le fichier d'origine : rien, dans un schéma, ne dit d'où il vient.

**Ce qui n'y tient pas se compte** : groupes d'objets, formes, flèches et images, points ignorés de la Revue, champs vides ou en double. Une relation s'écrit quand kyfRev a un mot connu pour sa sorte : flux de données, haute disponibilité, VPN. « Sauvegarde vers » et « Surveille » y deviennent des flux, et cela se dit. Les autres se comptent : mieux vaut cela que deviner un mot. Son tracé vaut sur une seule page ; ceux des autres pages se comptent aussi.

**Une limite dépassée arrête l'export**, avec les deux nombres : plus de 256 ports par membre de pile (`XCH-022`), un texte trop long (`XCH-023`), un fichier de plus de 8 Mo (`XCH-024`). Rien n'est coupé à la place de l'utilisateur.

**Toutes les pages y sont**, et la fenêtre le dit : ce format n'a pas de pages à cocher.

**Masqué**, il suit la même règle que les autres formats, identifiants refaits.

**Supposé, faute d'avoir kyfRev sous la main**

- Il donne un identifiant à un schéma qui n'en a pas.
- Il accepte une interface sans `origine`, `nomAuto`, `connecteur` ni `membre`, et un membre de pile aux `groupes` vides.
- Sa limite de ports vaut pour chaque membre d'une pile.
- Il prend « statique » pour l'absence de choix : un agrégat statique d'ici se relit sans négociation dite.
- L'affichage « Modes » n'a pas de mot : il s'écrit par l'absence de `vlans`, hors de la vue logique.

**Écarté.** Partir du fichier importé et n'y changer que le schéma : il faudrait le garder, avec ce que l'utilisateur a masqué ou supprimé.
