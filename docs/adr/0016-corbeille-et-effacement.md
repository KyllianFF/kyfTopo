# 16. La Corbeille et l'effacement

**Statut :** proposé, 31 décembre 2026.

**Décision.** « Mettre à la Corbeille » passe par la Corbeille de Windows, sans question : une version est gardée avant, et « Annuler » rend le fichier. « Supprimer pour de bon… » demande, puis efface le fichier et tout ce que ce poste en garde. Sans Corbeille à cet endroit, kyfTopo le dit au lieu d'effacer.

- **Un fichier se désigne par ce qu'il est** : son volume et son numéro. Ils se relisent sur le fichier ouvert, avec sa taille et sa date, et c'est ce fichier ouvert qui s'efface : de cette lecture à l'effacement, aucun programme ne peut y écrire. S'il a changé depuis la question, il reste. Un disque qui ne donne pas de numéro sûr n'efface rien, et le dit. « Annuler » déplace de même le fichier ouvert, après avoir vérifié son numéro : la Corbeille a pu se vider, et un autre y prendre la même place.
- **Un oui ne vaut que pour ce que la question a dit.** Un travail de plus, un onglet, une version ou un second nom apparus depuis la reposent, et rien ne s'efface.
- **Un arrêt au milieu se finit au lancement suivant, si le fichier n'existe sûrement plus.** Une marque s'écrit avant qu'il parte, et s'en va quand plus rien n'en parle. Elle dit son format, son chemin, son volume et son numéro. Si elle ne s'écrit pas, rien ne s'efface. Au lancement, un fichier revenu à cette place, ou qui vit encore ailleurs sur ce disque, Corbeille comprise, garde ses versions : la marque s'en va seule. Dans le doute, elle attend. Si l'effacement échoue et que la marque ne part pas, kyfTopo le dit.
- **Un fichier déjà parti peut encore s'effacer d'ici** : une autre question le dit, et ne propose que les copies de ce poste. Il faut en être sûr : son disque fixe est là sans lui, ou son dossier répond sans lui.
- **Une copie de reprise illisible reste** : on ne sait pas de quel schéma elle est. La question le dit.

**Ce qui attend le lancement suivant** : les copies qui ont résisté à l'effacement, celles d'un effacement interrompu, et les marques devenues inutiles.

**Ce qu'on y perd.**

- Les versions gardées sous un ancien nom ne suivent pas le fichier. Leur dossier porte l'empreinte d'un chemin, pas le chemin : kyfTopo ne sait pas lesquelles étaient à ce schéma, et la question ne l'annonce pas. Tant que l'ancien nom est dans la liste des récents, « Supprimer pour de bon… » sur sa ligne les efface.
- Après « Mettre à la Corbeille », les versions restent sans limite de durée. La ligne quitte la liste : vider la Corbeille ne les efface pas, et kyfTopo ne propose plus de le faire.
- La marque contient le chemin du fichier en clair, dans les données locales de ce compte. Pour un fichier d'un partage ou d'un lecteur amovible, elle peut y rester, avec les copies : regarder si un fichier y est revenu irait sur le réseau sans que l'utilisateur l'ait demandé. Rouvrir un fichier à cette place la retire.
- Un arrêt juste après la marque, ou une marque qui n'a pas pu partir, laisse le fichier en place. S'il passe ensuite sur un autre disque avant le lancement suivant, son numéro n'existe plus ici : ses versions s'effacent.
- Un fichier qui a un second nom vit encore après l'effacement. Si une de ses copies a résisté, ou après un arrêt, le lancement suivant n'efface donc rien, et kyfTopo ne le promet pas.
- Un dossier que Windows rend sensible à la casse peut avoir « A » et « a » : ce sont deux fichiers, mais kyfTopo leur donne la même ligne et les mêmes versions. Le numéro empêche d'effacer l'un pour l'autre, pas d'effacer leurs versions communes.
- Un nuage, une sauvegarde, un disque SSD ou l'historique de Windows peuvent garder une trace du fichier : la question le dit, sauf pour l'historique.
