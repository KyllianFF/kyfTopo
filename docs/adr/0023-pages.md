# 23. Plusieurs pages dans un schéma

**Statut :** accepté, 1er janvier 2027. Le modèle, le fichier et l'écran les portent. Les champs sont dans [docs/format](../format/README.md).

**Décision.** Un schéma a une liste de pages, et **un équipement est un seul objet, posé à une place sur chaque page où il est**. Son nom, ses ports et ses câbles sont les mêmes partout. L'inventaire, la revue et les agrégats portent sur le schéma entier, sans rien réunir.

**Une page se montre par projection.** `Document::on_page` rend un document ordinaire : les équipements de la page à leur place d'ici, les câbles dont les deux bouts y sont, les agrégats de ces équipements. Le plan, les étiquettes, le rendu et les exports d'image ne savent donc rien des pages. Le port d'un câble dessiné ailleurs y est marqué pris, comme le fait déjà l'import de kyfRev. Rien de ce que rend une projection ne revient dans le schéma : les commandes portent sur le schéma entier.

**Une seule page ne coûte rien.** Un tel schéma est sa propre projection, sans copie, et s'écrit octet pour octet comme avant les pages. Une page se désigne par son rang ; un schéma qui n'en écrit aucune en a une, de rang 0.

**Un câble ne dit pas où il se dessine.** Ses deux bouts en décident : poser un équipement sur une page y amène ses câbles, et aucune liste ne peut mentir. Le câble ne garde, page par page, que le tracé fait à la main. Un tracé pour une page où il n'est plus dessiné demeure : retirer un équipement d'une page, puis l'y remettre, le rend.

**La route d'un câble à angle se retient page par page**, comme le promet la [décision 8](0008-fichier.md). Elle reste hors du document : c'est un souvenir, oublié sans bruit s'il y en a trop.

**Un objet qui ne dit pas sa page est sur la première**, ce qui laisse les anciens fichiers tels quels. **Mais un fichier de plusieurs pages l'écrit toujours** : un autre programme qui change leur ordre ne déplace alors rien par mégarde. Dans la mémoire, un objet peut encore ne pas la dire ; `Document::explicit` donne le schéma tel que son fichier le rendra, et c'est à lui que se compare la relecture.

**Dans le fichier, `requires` porte `pages` dès la deuxième.** Une version d'avant dessinerait toutes les pages l'une sur l'autre : elle ouvre donc en lecture seule. Avec une page, elle ouvre et modifie. Le numéro du format reste 1.

**Les zones, les notes et les relations suivent les mêmes règles.** Une zone ou une note est sur une seule page. Une relation se dessine comme un câble, sur chaque page où ses deux équipements sont, et ses tracés comptent avec ceux des câbles. Elle a son mot dans `requires`, `relations` : sans elle, un lien manquerait sans que rien ne le dise. Une zone ou une note que l'on ne montre pas ne trompe pas sur le réseau : une version d'avant les garde et modifie le reste.

**Les images sont hors du document**, comme les routes : une note dit seulement le nom de la sienne, qui est l'empreinte de son contenu. La même image ne s'écrit donc qu'une fois, et copier un schéma dans la mémoire ne la recopie pas. Une image retirée demeure jusqu'à la fermeture, pour qu'« Annuler » la rende.

**Un câble dont un seul bout est ici se montre par un renvoi.** `Document::beyond` les donne, à part de la projection : un renvoi n'est ni un équipement ni un câble, il ne se choisit pas et ne se compte pas. Il dit où le câble continue et y mène.

**Chaque page garde sa vue** le temps que le schéma est ouvert, et le choix se vide quand on en change. Ni l'un ni l'autre n'est un pas d'« Annuler ».

**Une page citée et absente est un refus**, comme un câble sans équipement. La même page deux fois pour un objet aussi : laquelle des deux places croire ?

**L'inconnu d'une autre page** se garde par objet et par page. Il compte avec ce qui l'entoure dans la borne de l'inconnu, pour que tout fichier ouvert en écriture puisse se réécrire.

**Bornes.** 200 pages ; 100 000 équipements comptés sur chaque page, leur page comprise ; 100 000 tracés de câbles et de relations hors de leur page ; un million de lignes dans les `elsewhere`, même celles qui ne disent rien. Sans elles, 20 000 équipements sur 200 pages feraient quatre millions de places.

**Écarté.**

- Un document par page : un équipement présent deux fois serait deux équipements, et renommer l'un laisserait l'autre.
- La page comme simple filtre à l'affichage : chaque partie du programme devrait y penser, et un oubli dessinerait une autre page.
- Une liste d'objets dans chaque page : elle pourrait citer un objet absent, ou en oublier un.
- Un nouveau numéro de format : les schémas d'une page, de loin les plus nombreux, ne s'ouvriraient plus dans une version d'avant.

**Ce qu'on y perd.** Changer de page recopie ce qui s'y montre. Un champ inconnu porté par une place s'en va si cette page devient la page principale de l'objet : le fichier n'a alors plus de ligne pour lui.

**À revoir** quand l'écran montrera des relations : jusque-là, `kyf_app` ouvre un schéma qui en a en lecture seule.
