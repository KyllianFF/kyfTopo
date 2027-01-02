# 31. Les relations entre équipements

**Statut :** accepté, 2 janvier 2027.

**Décision.** Un schéma qui a des relations se modifie comme un autre. Une relation dit ce qui lie deux équipements sans être un câble : « SRV-Web utilise SRV-Base ». Le format ne change pas.

**Les commandes.** `Relate` en ajoute une, `SetRelation` change sa sorte, son sens, son nom ou son état, `Delete` la retire. Supprimer un équipement ou une page retire ses relations, et le compte. Deux refus : une relation d'un équipement avec lui-même, et une relation déjà notée, c'est-à-dire de même sens, de même sorte et de même nom. Une sorte réciproque (grappe, haute disponibilité, Wi-Fi, VPN, opérateur, réseau de conteneurs) n'a pas de sens : elle est déjà notée dans les deux.

**Une sorte inconnue reste telle quelle.** Un fichier d'une version plus récente peut en dire une nouvelle. Le plan écrit « sorte inconnue », sans flèche, et le fichier garde son mot tant que l'on n'en choisit pas une autre. Sa présence ne met plus le schéma en lecture seule : rien ne s'y perd. Une copie garde aussi ce mot, et un fichier `.kyftopo` masqué également, tant que ce n'est qu'un mot court en minuscules. Sinon il devient « inconnue », jamais « utilise ».

**Le dessin ne peut pas passer pour un câble**, même en noir et blanc : toujours courbe, fin, en tirets courts qu'aucun support n'a, avec une flèche ouverte et un mot sans cadre. Son trait garde sa taille à tous les zooms. Il passe sous les câbles, les équipements et les noms : ce que l'on vient lire d'abord reste entier. Un aller et un retour font deux arcs ; trois relations ou plus entre les deux mêmes en font un seul, « 3 relations ». Un mot ne se pose que là où il ne couvre aucun texte ni aucun équipement ; sans place, il attend que l'on choisisse un de ses équipements. Sous 55 %, les mots s'effacent ; les flèches restent tant que les noms des équipements s'écrivent.

**Ce que l'on voit se règle** : toutes, celles du choix, ou aucune. À partir de 21 relations sur une page, le départ est « Du choisi » : plus nombreuses, elles cachent le plan. Ce réglage vaut pour l'onglet et ne s'enregistre pas. Au premier regard sur une telle page, un message le dit, une seule fois. Suivre un VLAN les cache. Une relation vers une autre page a un renvoi, seulement quand son équipement est choisi.

**On les prend, on les règle, on les retrouve.** Le bouton « Relation » est entre « Connecter » et la suite, ou sous « ··· » quand la barre est étroite. Deux équipements choisis, un clic suffit, et le premier choisi commence la phrase. Sinon la sorte reste en main, du premier au second, même d'une page à l'autre. Une relation choisie a sa petite barre et son tiroir ; un équipement liste les siennes dans « Général ». « Relations du schéma » les a toutes, avec une recherche. Chaque sorte du menu a son mot dans le format, `backup` pour « Sauvegarde vers » et `monitoring` pour « Surveille » : le nom et la sorte sont deux choses, et un flux nommé « Sauvegarde » reste un flux.

**En lecture seule**, « Relation » et « Ajouter » ne se montrent pas. « Affichage » reste, et ouvre aussi « Relations du schéma ».

**Un renvoi reste dans la fenêtre** tant que l'on voit son équipement : il passe de l'autre côté de lui, ou glisse le long du bord.

**Un dessin exporté a les relations que l'écran montre.** Image, PDF, draw.io et Visio suivent le même réglage : toutes, ou aucune. Un dessin n'a pas de choix : « Du choisi » n'en montre donc aucune. Celles qui n'y sont pas se comptent, une seule fois, et « Les montrer » les met dans ce fichier sans changer l'écran. Suivre un VLAN les cache dans les quatre. Une image n'a que sa page : une relation vers une autre n'y manque pas.

- Dans draw.io, elles ont leur calque, sous les autres : on les cache d'un geste. Dans Visio, elles sont les premières formes de la page. Chacune porte ses données : genre, nom, statut.
- Relues par kyfTopo, elles se comptent comme des relations, jamais comme des câbles. Elles ne se reprennent pas encore.
- Une sorte inconnue n'est ni dans draw.io ni dans Visio : rien n'y dirait ce qu'elle est.
- Le tableau n'a que les équipements, et le dit. Pour kyfRev, voir la décision 29.

**Masquer vaut pour leurs noms**, dans tous les formats : noms d'équipements, adresses, adresses MAC et numéros du schéma. Un numéro s'y remplace, comme dans une note : un nom de relation est un texte libre, pas un lieu ni un modèle. Comme ailleurs, une adresse que le schéma ne connaît pas s'annonce au lieu de s'effacer.

**La Revue et le calcul de panne ne lisent que les câbles.** Un tunnel tombe avec les câbles qui le portent : le compter tairait une vraie coupure.

**Écarté.**

- Les dessiner par-dessus les câbles, comme sur la planche : un arc coupait alors des traits et des étiquettes que l'on lit plus souvent que lui.
- Un trait qui grossit avec le zoom : de près, il passait pour un câble.
- Deviner les autres mots de kyfRev : un sens faux est pire qu'un manque dit.

**Ce qu'on y perd.** Sans mot ni flèche, de loin, seules la courbe et les tirets disent qu'une relation réciproque n'est pas un câble de console. Une dépendance peut être refusée comme déjà notée face à une relation de sorte inconnue entre les deux mêmes : en mémoire, celle-ci se lit comme une dépendance.

Un très grand nombre de relations, toutes montrées, peut dépasser la taille d'un fichier Visio que kyfTopo sait relire. « Exporter » le dit avant que l'on choisisse un dossier, et propose de l'écrire sans elles.
