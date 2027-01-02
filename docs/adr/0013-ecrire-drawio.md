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

La règle : une valeur masquée n'est plus dans le fichier, ou la fenêtre le dit. Après avoir masqué, les textes que ce format écrit sont donc relus. S'annoncent, sans être remplacés :

- une partie de nom, un nom collé à un mot, un domaine ; un nom collé se découpe à ses majuscules avant qu'elles ne soient retirées (« Paie » pour « SrvPaie ») ;
- un mot de cinq lettres ou plus, dans les deux sens : pris dans un nom et lu au milieu d'un texte (« SwitchLyrane »), ou écrit dans un texte et lu au milieu d'un nom (« Lyrane » pour « srvlyrane01 ») ;
- un nom fait de chiffres, quel que soit ce qui les sépare (« 4501 22 » pour « 4501-22 ») ; un nombre de quatre chiffres ou plus pris dans un nom, d'un seul tenant (« 88412 » pour « Client 88412 ») ;
- un nom écrit dans un champ d'adresse, traité comme celui d'un équipement ;
- un début d'adresse ; trois ou quatre nombres séparés par un à trois signes quelconques, s'ils commencent comme une adresse du schéma (« srv10-0-99-7 », « (10)(0)(99)(7) ») ; de même, le début d'une IPv6 du schéma (« 2001:db8 »).

Les adresses se lisent en premier, puis les noms les plus rares ; « et 4 autres » ouvre toute la liste. Un mot du catalogue ou un mot de lieu reste muet, même collé. Un avis de trop vaut mieux qu'un silence, mais un avis qui revient à chaque export ne se lit plus : un mot du catalogue (« Internet », « NAS ») et « Web » ne s'annoncent pas.

**Ce que l'on ne masque pas se dit toujours.** Dès qu'une case est cochée, une phrase sous les cases cite le titre, le nom du fichier, et les noms de ports, d'agrégats, de VLAN ou de types inconnus. Elle ne cite que ce que ce format écrit et que ce schéma contient. Le titre n'est pas remplacé d'office : lui seul dit de quel plan il s'agit. Sa place est gardée avant de cocher, pour que rien ne bouge sous la souris. Tant que tout tient, rien ne défile non plus : l'aperçu cède la place qu'il faut.

**Un fichier masqué n'a aucun point ignoré de la Revue, et le dit.** L'empreinte d'une adresse la rendrait à qui les essaierait toutes. La règle d'une version plus récente est un texte que l'on ne sait pas lire : la couper pourrait laisser une valeur, la garder aussi.

Ce qui reste en clair sans être annoncé :

- une adresse IP écrite en un seul nombre, décimal ou hexadécimal ;
- une adresse MAC de douze chiffres sans séparateur, ou en deux moitiés, sauf si le schéma l'a, si « MAC » ou un autre indice la désigne (décision 28), ou si elle commence comme celles d'un fabricant courant : c'est peut-être un numéro de client ; de même, un mot comme « façade » suivi de chiffres ;
- une adresse MAC aux séparateurs rares (« 3c/5a/b4/9f/e1/7d », « [3c][5a]… », « 3c, 5a, b4… »), ou coupée au milieu d'un groupe écrit d'un seul tenant ; de même, sans lettre ni indice, une adresse coupée dont les groupes de quatre ne finissent pas leur ligne par un point, ou ne commencent pas l'autre ainsi (« 5666.0579 », puis « 0353 » ; « 5666 », puis « 0579.0353 » ; « 5666-0579- », puis « 0353 ») : ce sont plus souvent des ports, des années ou des tailles ; qui tient sur trois lignes sans signe (« 56:66 », « 05:79 », « 03:53 »), ou qui se lit comme trois heures ; ou à qui un zéro manque juste après la coupure (« 56:66:5:79 », puis « 3:53 ») ;
- trois nombres comme « 1.2.3 » ou « 8.8.8 », pris pour une version, sauf s'ils commencent par 20 ou plus, par un réseau privé, ou comme une adresse du schéma ;
- le milieu ou la fin d'une adresse (« 0.99 », « :db8:77 »), des nombres séparés par quatre signes ou plus, une IPv6 sans aucun séparateur ;
- un mot de quatre lettres ou moins collé à un autre sans majuscule (« paie » pour « srvpaie »), ou suivi d'un « s » ;
- un mot tronqué (« Lyra »), un mot collé des deux côtés quand le nom l'est aussi, ou ses lettres espacées ; un nombre tronqué, ou de trois chiffres et moins ;
- des lettres d'un autre alphabet qui imitent les nôtres ;
- un mot de lieu seul (« étage », « accueil »).

À l'inverse, « VLAN 10 20 30 40 » devient une adresse si le schéma contient 10.20.30.40. « C::D » reste tel quel : une IPv6 courte ne se reconnaît qu'avec un groupe de trois signes ou plus, ou « :: » au début ou à la fin, sauf si le schéma la contient.

**Ne rien remplacer par erreur.** Ni le fichier d'un schéma ouvert, ni celui d'un onglet fermé que l'on peut rouvrir, ni un dessin importé ne se remplacent. Le compte se refait au moment du oui. Un schéma ouvert par kyfTopo dans une autre session Windows, ou sur un autre poste, n'est pas reconnu : son fichier peut se remplacer après un oui, et l'ancien va dans les versions précédentes.

**Écrire puis relire** rend les mêmes équipements, câbles, ports et VLAN montrés. Un mode tu se relit au plus simple : un VLAN seul est un accès, une liste un trunk. Un compte rendu dit ce qui ne passe pas : agrégats, rôles et adresses des ports, ports sans câble, verrous, étiquettes sans place, câbles dont les coudes, calculés jusque-là, sont maintenant posés.

La lecture a été complétée pour cela : débit et VLAN de chaque bout, port hybride, tirets habituels d'un support, taille exacte, et une étiquette qui répète ses données n'est plus devinée.

**Plusieurs pages** (1er janvier 2027). Un schéma de plusieurs pages s'écrit dans un seul fichier, avec les pages cochées, toutes d'office. Un schéma d'une page donne les mêmes octets qu'avant. Chaque page porte son nom ; le titre du schéma n'y est plus, et c'est dit. Un équipement présent sur deux pages est dessiné sur les deux, compté une fois ; réimporté, il y en aura deux, et c'est dit aussi.

Un câble dont l'autre bout est ailleurs devient un renvoi : un trait et un cadre « vers SW-3, Étage 1 », avec le nom entier. Le cadre porte un lien de page (`data:page/id,page-2`), la forme que draw.io écrit lui-même. Vers une page non cochée, le texte reste sans lien. Notre lecture reconnaît ces décors et ne les prend pas pour des équipements.

**Une page non cochée ne laisse rien.** Rien de ce qui ne vient que d'elle n'entre dans le fichier : ni ses équipements, ni ses zones (nom, sorte, couleur), ni ses VLAN, même déclarés pour tout le schéma, ni leurs numéros sur l'étiquette d'un câble, ni ce que l'on compte ou dit perdu. Le schéma est réduit une fois, dans `kyf_app::exporting::apart`, avant d'être écrit : la même règle vaut pour draw.io, Visio et le PDF, et pour une image, qui n'a que la page regardée. Un VLAN dont aucune page ne se sert reste : il est à tout le schéma. Une image et un PDF gardent aussi le numéro du VLAN que l'on suit : on l'a demandé.

**Une seule exception** : un renvoi vers une page non cochée garde le nom de l'équipement d'en face et celui de sa page. La page cochée les montre à l'écran ; sans eux, le câble n'irait nulle part. L'avertissement le dit en premier, une fois, avec leur nombre : « 2 renvois nomment des pages non cochées ». « Masquer les noms » les remplace tous les deux, la page par « Page 3 ».

L'exception s'arrête là où l'on peut s'en passer : si l'équipement d'en face est aussi sur une page cochée, le renvoi mène à celle-là, avec son lien, et la page non cochée ne se nomme pas. À l'écran, il pouvait nommer l'autre.

kyfTopo, kyfRev et le tableau n'ont pas de pages à cocher : ils les écrivent toutes, et la fenêtre le dit.

`write_pages` ne sait rien masquer, exprès : un renvoi nomme un équipement d'une autre page, donc le schéma entier se masque avant que l'on prenne ses pages.

**Choix faits au plus prudent**

- Une courbe garde sept points de passage, tous sur le tracé : draw.io les longe sans tout à fait y passer. Avec plus, elle ne se retoucherait plus.
- Un fichier que la lecture refuserait, de plus de 32 Mo ou de 400 000 éléments, ne s'écrit pas : l'erreur le dit.
- Au-delà de 16 Mo d'images, chaque équipement devient un carré de la couleur de son type : draw.io n'a pas de dessin partagé, chacun porte le sien.
- « Garder de quoi le réimporter » n'est pas proposé : il faudrait joindre le document, donc ce qu'il cache.

**Écarté.** Les icônes Cisco de draw.io : le plan changerait d'allure, et nos types n'y sont pas tous. Laisser draw.io tracer les câbles à angle : ils passeraient ailleurs.
