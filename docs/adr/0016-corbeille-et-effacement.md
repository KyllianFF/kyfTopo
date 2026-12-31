# 16. La Corbeille et l'effacement

**Statut :** proposé, 31 décembre 2026.

**Décision.** « Mettre à la Corbeille » passe par la Corbeille de Windows, sans question : une version est gardée avant, et « Annuler » rend le fichier. « Supprimer pour de bon… » demande, puis efface le fichier et tout ce que ce poste en garde. Sans Corbeille à cet endroit, kyfTopo le dit au lieu d'effacer.

- **Un fichier se désigne par ce qu'il est** : son volume et son numéro. Ils se relisent sur le fichier ouvert, avec sa taille et sa date, et c'est ce fichier ouvert qui s'efface : de cette lecture à l'effacement, aucun programme ne peut y écrire. S'il a changé depuis la question, il reste. Un disque qui ne donne pas de numéro sûr n'efface rien, et le dit. « Annuler » déplace de même le fichier ouvert, après avoir vérifié son numéro : la Corbeille a pu se vider, et un autre y prendre la même place.
- **Un oui ne vaut que pour ce que la question a dit.** Un travail de plus, un onglet, une version ou un second nom apparus depuis la reposent, et rien ne s'efface. Un travail qui s'écarte au même moment compte aussi : la question l'attend, puis ses copies partent avec le reste. À la Corbeille, il reste une version. De même pour les versions qui suivent un fichier retrouvé ailleurs : la question les attend, puis les compte. Si elles tardent plus de cinq secondes, rien ne s'efface, et le message le dit.
- **Un onglet ouvert par un autre chemin garde le fichier.** Rien ne s'efface : le message le dit, et mène à cet onglet.
- **Un arrêt au milieu se finit au lancement suivant, si kyfTopo a noté que le fichier est effacé.** Une marque s'écrit avant qu'il parte : son format, son chemin, son volume et son numéro. Si elle ne s'écrit pas, rien ne s'efface. Dès qu'il est effacé, elle se réécrit sans numéro. Elle s'en va quand plus rien ne parle de lui.
- **Dans le doute, on garde, et on le dit.** Au lancement, une marque sans numéro finit le travail, sauf si un fichier est revenu à cette place. Une marque avec un numéro ne permet rien : si le fichier manque, l'utilisateur l'a peut-être rangé ailleurs, même sur un autre disque. Elle s'en va seule, ses versions restent, sa ligne aussi, et kyfTopo dit que l'effacement a été interrompu. La question du fichier déjà parti permet alors de finir. Sur un partage ou un lecteur amovible, la marque attend.
- **Un fichier déjà parti peut encore s'effacer d'ici** : une autre question le dit, et ne propose que les copies de ce poste. Il faut en être sûr : son disque fixe est là sans lui, ou le dossier de son partage répond sans lui. Son menu, dans les récents, dit alors « Effacer ce que ce poste garde… ». Un lecteur amovible ne le prouve jamais, même s'il répond : un autre a pu prendre la même lettre. Un partage qui ne répond pas non plus. Le menu ne le propose alors pas, et « Supprimer pour de bon… » ne fait rien et le dit.
- **Tant qu'il reste des versions sous un ancien nom, sa ligne reste.** « Chercher le fichier… » ne les déplace que si c'est bien le même schéma, et si la nouvelle place n'en a pas. Sinon, le fichier retrouvé prend l'épingle, et l'ancienne ligne, marquée introuvable, permet de les effacer.
- **Une copie de reprise illisible reste** : on ne sait pas de quel schéma elle est. La question le dit.

**Ce qui attend le lancement suivant** : les copies qui ont résisté à l'effacement, celles d'un effacement interrompu après le départ du fichier, et les marques devenues inutiles.

**Ce qu'on y perd.**

- Des versions peuvent rester sous un ancien nom. Leur dossier porte l'empreinte d'un chemin, pas le chemin : kyfTopo ne sait pas lesquelles étaient à ce schéma, et la question posée sur le nouveau nom ne l'annonce pas. Seule l'ancienne ligne permet de les effacer : « Retirer de la liste » ôte ce moyen.
- Un schéma neuf enregistré sous cet ancien nom reçoit ces versions, puisque kyfTopo ne reconnaît un schéma que par sa place. Elles se montrent avec les siennes, et sa question les compte et les efface avec elles.
- Ce que ce poste garde d'un fichier disparu d'un lecteur amovible ne s'efface pas d'ici, sauf si le fichier y revient.
- Après « Mettre à la Corbeille », les versions restent sans limite de durée. La ligne quitte la liste : vider la Corbeille ne les efface pas, et kyfTopo ne propose plus de le faire.
- La marque contient le chemin du fichier en clair, dans les données locales de ce compte. Pour un fichier d'un partage ou d'un lecteur amovible, elle peut y rester, avec les copies : regarder si un fichier y est revenu irait sur le réseau sans que l'utilisateur l'ait demandé. Rouvrir un fichier à cette place la retire.
- Un arrêt entre l'effacement du fichier et la réécriture de la marque laisse ses versions sur ce poste, alors que l'utilisateur avait dit oui. kyfTopo le dit une fois, et il faut le lui redemander.
- Un fichier revenu à cette place garde ses versions, sauf s'il revient pendant que kyfTopo finit d'effacer : les anciennes partent alors.
- Un dossier que Windows rend sensible à la casse peut avoir « A » et « a » : ce sont deux fichiers, mais kyfTopo leur donne la même ligne et les mêmes versions. Le numéro empêche d'effacer l'un pour l'autre, pas d'effacer leurs versions communes.
- Un nuage, une sauvegarde, un disque SSD ou l'historique de Windows peuvent garder une trace du fichier : la question le dit, sauf pour l'historique.
