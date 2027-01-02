# 26. Imprimer en PDF, et sortir les équipements dans un tableau

**Statut :** accepté, 1er janvier 2027. « Exporter… » s'en sert.

**Décision.** Une page du schéma fait une feuille, A4 ou A3, debout ou couchée selon son plan. `kyf_render::Sheet` compose la feuille à partir de la même scène que l'écran, et `kyf_render::pdf` l'écrit. L'aperçu est cette feuille, pas une imitation.

**Pas de second moteur.** Le PDF part du SVG de la feuille, déjà lu par `usvg` pour l'aperçu : mêmes tracés, mêmes lettres, à la même place. L'écriture du format est à nous, avec `skrifa` et `flate2`, déjà là. Une bibliothèque de PDF aurait apporté ses propres polices, ses propriétés et sa façon de dater le fichier.

**Le texte reste du texte.** Chaque police est réduite aux signes employés et jointe, avec la table qui rend les vraies lettres à qui cherche ou copie. Un signe que la police n'a pas se dessine en carré, comme à l'écran, et se copie juste.

**Rien d'autre dans le fichier.** Il vient de la copie masquée (décision 13). Ses propriétés sont le titre et l'auteur du cartouche, s'ils y sont : ni compte, ni chemin, ni logiciel, ni heure. Il n'a ni script, ni lien, ni action, ni pièce jointe. Le même schéma avec les mêmes réglages donne les mêmes octets.

**L'auteur ne se devine pas.** Windows connaît le nom du compte ; kyfTopo ne le lit pas pour cela. Le dernier auteur écrit se garde dans les réglages du poste, avec le papier, le cartouche et la légende.

**La légende** dit ce que sa feuille montre. Trop longue pour la bande, elle va sur une feuille à elle, à la fin. Quand le plan suit un VLAN, chaque feuille le suit aussi, et sa légende ne garde que ce VLAN et le câble pâli : les autres étiquettes n'y sont plus.

**Le tableau.** Une ligne par équipement, toutes pages confondues. UTF-8 avec sa marque, points-virgules et fins de ligne de Windows : ce qu'attend un tableur en français. Une valeur qu'il prendrait pour une formule reçoit une apostrophe devant elle ; un nombre négatif, un numéro de téléphone ou un tiret seul, non.

**Le masque des numéros** de série et d'inventaire, membres de pile compris, vaut pour tous les formats. C'est celui des noms et des adresses, avec une sorte de plus : des mots entiers, et un seul remplaçant par texte. Un numéro se remplace dans son champ, dans les descriptions, dans les notes et dans la valeur d'un champ libre. Ailleurs, le même texte est un nom, un modèle, un rôle ou un lieu : il reste, et « À vérifier » le dit. Une date ne change jamais ; un numéro de série qui s'écrit comme elle (« 01/02/27 ») s'annonce. Un numéro de quatre chiffres est souvent une mesure : dans « débit 1000 Mb/s », il reste et s'annonce ; partout ailleurs, il se remplace. À partir de cinq signes, il se remplace même là.

**D'office.** Dès que les noms ou les adresses sont masqués, les numéros le sont aussi : ils désignent un équipement aussi sûrement que son nom. Le fichier de kyfTopo et le tableau, qui en portent le champ, ont une case : la décocher ne vaut que pour cet export. Les autres formats n'ont pas de case, et suivent toujours. Un fichier de kyfTopo masqué, même de ses seuls numéros, part du schéma masqué : ni ce qu'une version plus récente y avait ajouté, ni ses images ne suivent.

**Ce qui reste se nomme.** La phrase sous les cases cite les modèles, les systèmes, leurs versions, les lieux et les numéros seulement si le schéma en a et si ce format les écrit. Un essai met un mot témoin dans chaque champ de texte du modèle, puis le cherche dans chaque format : un champ nouveau ne se compile pas sans le sien.

**Les zéros du début.** Un tableur lit « 00123 » comme 123, et arrondit au-delà de quinze chiffres. Le fichier garde la valeur entière ; la fenêtre nomme les colonnes à importer en texte, seulement s'il y en a. Écrire `="00123"` l'aurait changée pour tous les autres programmes.

**Ce qui manque se dit.** Une phrase nomme au plus quatre informations que ce schéma a et que le fichier n'a pas ; la liste entière est au survol, et le lecteur d'écran la lit.

**À revoir** quand le plan dessinera les statuts, les zones, les notes et les renvois.
