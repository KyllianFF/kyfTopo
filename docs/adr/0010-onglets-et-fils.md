# 10. Les onglets, leurs fichiers et leurs fils

**Statut :** proposé, 31 décembre 2026.

**Décision.** `kyf_app` décide quand un schéma s'écrit, et le fait. Il dépend donc de `kyf_storage`. La fenêtre ne voit que `kyf_app` : `tabs::Tabs`, `files::Disks`, `launch::Launch` et les phrases de `file_texts`.

- **Décider** : un automate par schéma, `Keeping`. Ni disque ni horloge : l'heure est donnée, il rend des demandes. Toute la règle est là, donc tout s'essaie en mémoire, pannes et suites au hasard comprises.
- **Faire** : un guichet par emplacement pour les fichiers, un autre pour les copies de reprise. Une demande, une réponse, même si un schéma fait échouer le programme.
- **Attendre** : un fil par guichet. Un partage muet ne retient que le sien : ni les autres disques, ni les reprises.

**Quatre règles.**

1. « Enregistré » se prouve : la réponse du disque, pour l'état qui est à l'écran, sur un contenu que nous avons écrit ou lu. Accepter de remplacer la version d'un autre n'en fait pas la nôtre : seule l'écriture réussie le fait.
2. Le fichier et la copie de reprise partent ensemble. La copie ne s'en va que contre la preuve que le fichier a le même travail. Si l'on annule tout, cette preuve est une vraie relecture du fichier.
3. Une seule demande à la fois par schéma. Ce qui change pendant ce temps part ensuite, dans son dernier état.
4. Une réponse prend effet à l'écran dès `Tabs::receive`. Un geste de l'utilisateur ne peut pas se glisser entre les deux et disparaître.

**Un fil par emplacement.** Un emplacement est un lecteur, ou un partage. Son fil naît à la première demande, et le garde : ce qui se demande pour un même fichier reste dans l'ordre. Huit fils au plus ; au-delà, un emplacement neuf partage celui qui a le moins à faire. « Enregistrer ailleurs » vers un disque sain part tout de suite, sur l'autre fil.

**Deux chemins, un fichier.** `Z:` et le partage qu'il désigne ont deux fils. Un registre commun retient l'identité que le système donne à chaque fichier ouvert : le second chemin ramène à l'onglet qui l'a déjà. Si le système ne la donne pas, l'empreinte protège encore : le fichier est relu juste avant d'être remplacé, et un contenu inconnu est un conflit, jamais un écrasement.

**Les routes se calculent en écrivant.** Un même état donne toujours les mêmes octets. Mais son plan arrive après l'action, et peut choisir d'autres routes. Attendre ce plan retarderait Ctrl+S, et un onglet quitté n'en reçoit plus. Or ces routes ne dépendent que du document et du dessin d'avant : le fil du disque les calcule quand le plan n'est pas là, les mêmes que les siennes. Le schéma rouvert a donc le même dessin.

**« Non gardé »** se dit quand la copie échoue et que le fichier échoue aussi, ou n'existe pas ; et de toute façon après dix secondes sans qu'une modification soit écrite quelque part, même si aucun disque n'a répondu.

**Changé ailleurs, rien changé ici** : la nouvelle version est lue, puis adoptée seulement si l'onglet n'a pas bougé entre-temps. Sinon, c'est un conflit. Un fichier devenu illisible ou introuvable n'est pas adopté : l'onglet en est peut-être la dernière bonne version, et sa copie de reprise s'écrit.

**Fermer.** Un onglet ouvert ou rouvert pendant que kyfTopo se ferme se ferme aussi. Un onglet qui se ferme attend ce qui est en route, deux secondes au plus : une écriture, un « Enregistrer sous », une relecture. Au bout, ce qui n'est pas prouvé reste dans une copie de reprise. Un travail fermé dont le fichier attend un choix ou ne s'écrit pas est annoncé tout de suite, avec la raison et « Rouvrir », puis de nouveau si l'on rouvre ce fichier. « Fermer sans garder » ne jette rien tant qu'un autre onglet retient la fermeture : « Rester » rend tout, et un onglet redemandé entre-temps ne part plus sans un nouveau oui.

**Une copie d'un fichier protégé par Windows** demande la même protection avant d'exister. Si l'emplacement ne la connaît pas, rien n'est écrit et une question revient ; l'écrire en clair est un choix à part. Un travail protégé un jour l'est jusqu'à la fin : s'il doit aller dans un fichier qui ne l'est pas, parce que ce fichier a perdu sa protection ou qu'une copie de reprise retrouve un fichier en clair, la même question se pose. Le oui vaut pour ce fichier, pas pour un autre. Les versions et les copies de reprise restent protégées dans tous les cas. Une copie de reprise est chiffrée aussi quand le dossier de ce poste l'est : sa fiche dit donc si le travail, lui, doit l'être. Sans cette réponse, il est gardé comme protégé.

**Une seule fenêtre par séance et par poste.** La première tient un verrou dans un dossier de ce compte. Un lancement de plus y dépose un message, un fichier de 256 chemins au plus ; la fenêtre ouverte le relève en une demi-seconde, et ouvre ces fichiers comme les autres. Elle n'en garde pas plus de 256 en attente ; le reste est pris au relevé suivant, ou s'ouvre dans sa propre fenêtre. Prendre un message, c'est créer un fichier que le disque ne laisse créer qu'une fois : il est fait une fois, et une seule. Le lancement qui l'a confié s'arrête aussitôt : une fenêtre qui se ferme attend donc les messages qu'elle est en train de prendre, trente secondes au plus, et reste ouverte pour les servir. Le dossier est refusé s'il est accessible à un autre compte. Si personne ne répond en trois secondes, une nouvelle fenêtre s'ouvre. Le système rend le verrou d'une fenêtre morte. Celle qui a la place publie le numéro de son programme : avant de lui confier ses fichiers, le lancement lui cède le droit de passer devant, s'il s'agit bien d'un programme vivant de la même séance et du même compte. Aucune touche n'est simulée ; si Windows refuse, la fenêtre se signale autrement. kyfTopo lancé en tant qu'administrateur ne reçoit rien : les autres programmes n'ont pas ses droits.

**Écarté.**

- L'exécution dans `kyf_desktop`, prévue d'abord : elle ne s'essaierait qu'avec une fenêtre.
- Un fil par schéma : trente onglets feraient trente fils, et l'ordre pour un même fichier ne serait plus tenu.
- Un canal nommé ou un port pour l'instance unique : un service de plus, à fermer aux autres comptes, pour quelques chemins.
- Reconnaître « Accès contrôlé aux dossiers » : Windows rend le même refus que pour un droit manquant.

**Ce qu'on y perd.** Un lien de `C:` vers un partage muet retient le fil de `C:`, car l'emplacement se lit dans le chemin. Avec plus de huit emplacements, l'un d'eux peut attendre un partage muet. Les copies de reprise, elles, continuent.
