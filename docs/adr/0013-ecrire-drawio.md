# 13. Écrire un dessin draw.io : le plan tel qu'il se voit, sans rien de caché

**Statut :** accepté, 31 décembre 2026. « Exporter… » s'en sert. **Aucun fichier n'a encore été ouvert dans draw.io** : à faire à la main avant de publier une version.

**Décision.** `kyf_exchange::to_drawio` écrit un schéma dans un fichier `.drawio`, en clair, à partir du document et de son tracé. Le tracé est celui de l'écran : il est donné, jamais refait. Le fichier sert à retoucher un plan dans draw.io, pas à garder un schéma.

**Ce qui est écrit**

| Sur le plan | Dans draw.io |
|---|---|
| Équipement | Une image, avec notre icône en SVG dans son style. Nom et adresse du même côté qu'à l'écran |
| Câble | Un trait collé à ses deux équipements, au même endroit de leur bord, qui passe par les mêmes coudes |
| Support, tirets, épaisseur, couleur | Les mêmes, dans le thème demandé, fond compris |
| Étiquettes de ports et de VLAN | Des étiquettes du câble : elles le suivent quand il bouge |
| Agrégat | Son ellipse, et un trait par interface |
| VLAN | Une légende sous le plan, si elle est demandée |

Les textes sont ceux qu'on voit à 150 %, où les ports apparaissent et où chacun a trouvé sa place. Ils sont donc un peu plus petits qu'à 100 %.

**Rien de caché.** Le schéma n'est jamais joint au fichier. L'étiquette d'un câble ne dit les VLAN qu'une fois, ceux de son premier bout : à l'autre bout, ils ne s'écrivent que s'ils sont les mêmes. Le mode n'est écrit que si l'étiquette le dit ; une liste qu'elle coupe est coupée au même numéro ; un débit n'est écrit que s'il se lit au bout du câble, donc pas celui d'un faisceau quand « Débit des faisceaux » est éteint. L'étiquette d'un faisceau parle pour tous ses câbles : le nom d'un port suit ce qu'elle dit, pas ce que chaque câble demandait. Tout ce qui est tu est compté.

Une étiquette qui n'a pas trouvé sa place sur le plan n'est pas écrite, mais ce qu'elle dit reste dans les données du câble : le schéma a choisi de le montrer, seule la place manquait. Un essai au hasard le vérifie : aucune valeur du document n'est dans le fichier si aucune étiquette ne la dit, et `leaks` n'en oublie aucune. Un port, un VLAN ou une adresse que le schéma ne montre pas n'y est pas ; les identifiants non plus, car ils peuvent venir d'un nom. Ni date, ni auteur, ni chemin. Les données d'une forme répètent en clair ce qu'elle montre.

**Masquer.** Le nom et l'adresse d'un équipement se remplacent par six carrés noirs, avant tout le reste : ce qui écrit ne voit jamais l'original, et ni la longueur du texte ni la place de l'étiquette ne le trahissent. Le titre, les noms de ports et de VLAN restent : un réglage du schéma les cache. Un port, un agrégat, un VLAN ou un titre qui répète un nom masqué, ou qui contient une adresse, reste donc en clair : `leaks` les compte avant d'écrire, et le compte rendu les redit. De même pour une adresse dans le nom d'un équipement, ou un nom dans une adresse, quand l'un des deux seulement est masqué. Les deux cents premiers textes sont rendus pour l'écran d'export ; leur forme de journal n'en dit que la sorte, et celle d'un export que sa taille. Notes et numéros de série n'existent pas encore dans un document ; ils devront passer par le même endroit.

**Dans la fenêtre d'export**, le masque de l'écriture ne sert pas : il laisserait en clair les textes qui répètent une valeur. `kyf_app::exporting::mask` remplace d'abord chaque nom et chaque adresse dans tous les textes d'une copie du schéma, et tout le reste part de cette copie, y compris un fichier `.kyftopo`, dont les identifiants sont refaits. La même valeur a toujours le même remplaçant, « Équipement 3 » ou « Adresse 2 ». Un nom se reconnaît entier, sans majuscules ni accents, quoi qui sépare ses mots ; une adresse, dans toutes ses écritures. Un nom de moins de trois signes, un nombre ou un mot de tous les réseaux n'est remplacé que sur son équipement.

La règle : une valeur masquée n'est plus dans le fichier, ou la fenêtre le dit. Après avoir masqué, les textes que ce format écrit sont donc relus : une partie de nom, un nom collé à un mot, un domaine ou un début d'adresse s'annoncent. Un avis de trop vaut mieux qu'un silence. Trois limites : une adresse écrite en un seul nombre, décimal ou hexadécimal, ne se reconnaît pas ; une adresse MAC reste ; trois nombres comme « 1.2.3 » passent pour une version, sauf s'ils commencent par 20 ou plus, par un réseau privé, ou comme une adresse du schéma.

**Écrire puis relire** rend les mêmes équipements, câbles, ports et VLAN montrés. Un mode tu se relit au plus simple : un VLAN seul est un accès, une liste un trunk. Un compte rendu dit ce qui ne passe pas : agrégats, rôles et adresses des ports, ports sans câble, verrous, étiquettes sans place, câbles dont les coudes, calculés jusque-là, sont maintenant posés.

La lecture a été complétée pour cela : débit et VLAN de chaque bout, port hybride, tirets habituels d'un support, taille exacte, et une étiquette qui répète ses données n'est plus devinée.

**Choix faits au plus prudent**

- Une courbe garde sept points de passage, tous sur le tracé : draw.io les longe sans tout à fait y passer. Avec plus, elle ne se retoucherait plus.
- Un fichier que la lecture refuserait, de plus de 32 Mo ou de 400 000 éléments, ne s'écrit pas : l'erreur le dit.
- Au-delà de 16 Mo d'images, chaque équipement devient un carré de la couleur de son type : draw.io n'a pas de dessin partagé, chacun porte le sien.
- « Garder de quoi le réimporter » n'est pas proposé : il faudrait joindre le document, donc ce qu'il cache.

**Écarté.** Les icônes Cisco de draw.io : le plan changerait d'allure, et nos types n'y sont pas tous. Laisser draw.io tracer les câbles à angle : ils passeraient ailleurs.
