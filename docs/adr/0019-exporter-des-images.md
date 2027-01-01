# 19. Exporter en image : le plan entier, à 100 %, d'après la copie masquée

**Statut :** accepté, 1er janvier 2027. « Exporter… » s'en sert.

**Décision.** Un export SVG ou PNG montre tout le schéma tel qu'il se voit à 100 %, avec une marge de 24 pixels. `kyf_render::Picture` le dessine, à partir de la même scène que l'écran.

**Le zoom n'est pas la densité.** Le zoom décide de ce qui s'écrit : à 150 %, les ports apparaissent. L'image reste donc à 100 %, et un PNG a seulement deux pixels pour un. Les ports et les débits n'y sont jamais ; la fenêtre le dit d'avance si le schéma en montre.

**Le masquage passe avant.** L'image vient de la copie masquée (décision 13), étiquettes replacées d'après leurs nouveaux textes : la largeur d'un fond trahirait la longueur du vrai nom. Une image masquée est, au pixel près, celle d'un schéma dont les valeurs ont été remplacées à la main.

**Ce qui se compte.** Les adresses et les noms annoncés viennent des étiquettes que l'image écrit, pas de celles d'un dessin draw.io. Une étiquette sans place n'y est pas : elle se compte et se dit. Un nom coupé aussi : une image n'a pas de survol, et seuls draw.io et Visio l'écrivent en entier. Les numéros de VLAN ne se masquent pas : la phrase sous les cases le dit quand un câble en écrit un.

**Rien d'autre dans le fichier.** Un PNG n'a que son en-tête et ses pixels. Un SVG n'a ni titre, ni description, ni commentaire, ni identifiant du schéma, ni script, ni adresse à charger, ni signe qui inverse le sens d'écriture. Le même schéma donne les mêmes octets. « Garder de quoi le réimporter » (planche 3C) ne se fait pas : la case remettrait les vraies valeurs dans un fichier dit masqué.

**Les polices d'un SVG.** Les textes restent des textes : ils se cherchent, se copient et se corrigent. Les deux polices de kyfTopo sont jointes dans le fichier, seulement les graisses employées, soit 70 à 90 Ko chacune ; leur licence (OFL) le permet. Des contours à la place des lettres auraient été fidèles partout, mais muets pour un lecteur d'écran et bien plus lourds. Un programme qui ignore les polices jointes prend la sienne ; chaque texte dit alors sa largeur, et reste dans son fond.

**La taille d'un PNG.** 8 000 pixels de côté au plus : au-delà, la densité baisse et la fenêtre le dit. Si les textes font moins de 6 pixels, elle conseille le SVG. La taille se vérifie avant de réserver la mémoire.

**Le PNG s'écrit bande par bande**, huit à la fois au plus : l'image entière n'est jamais en mémoire, et l'on peut renoncer entre deux. `png` devient une dépendance directe pour cela ; `resvg` l'amenait déjà, à la même version.

**À revoir** avec la légende, le cartouche, les pages et le PDF.
