# 20. Les réglages du poste

**Statut :** accepté, 1er janvier 2027. Complété le même jour avec la page « Paramètres » (planche 4A).

**Décision.** Un seul fichier, `%LOCALAPPDATA%\kyfTopo\reglages\reglages.json`, écrit par `kyf_storage`. Il ne porte ni schéma, ni adresse. Un seul chemin peut y être : le dossier par défaut, si l'utilisateur en choisit un. Il reste sur ce poste, et n'est écrit dans aucun journal.

- **Il se lit comme s'il venait d'ailleurs.** Au-delà de 64 Ko, il n'est pas lu. Un mot inconnu vaut la valeur de départ ; chaque réglage se lit seul, et n'en perd pas un autre.
- **Ce que l'on ne comprend pas reste** : les champs d'une version plus récente, et son numéro.
- **La dernière fenêtre gagne, réglage par réglage.** Chacune relit le fichier sous le verrou, change un seul réglage, et réécrit tout d'un coup. Écrire tous les siens remettrait en place ce qu'une autre fenêtre vient de changer.
- **Un fichier abîmé ne dérange personne.** L'application s'ouvre avec les valeurs de départ, sans message, et n'y touche pas. Au premier changement, il est copié à côté, sous le nom `reglages-abime-…json` : trois copies au plus, les plus récentes. Au-delà de 64 Ko, il n'est pas copié. Le nouveau le remplace ensuite d'un coup : à aucun moment le fichier ne manque, car ce serait un premier lancement, et ce qui est perdu ne se dirait plus. Si la copie échoue, l'abîmé reste à sa place. Un fichier que Windows refuse de lire est peut-être bon : rien ne s'écrit par-dessus.
- **La fenêtre n'attend le disque qu'au lancement**, avant de se montrer : sa première image est déjà dans le bon thème. Les changements s'écrivent sur un fil à part ; la fermeture ne les attend pas (voir plus bas).
- **Au départ, le thème est celui de Windows**, et le suit s'il change. Le contraste élevé de Windows passe avant tout choix.

- **La page ne montre que ce qui a un effet.** Une catégorie sans réglage n'existe pas. Tout prend effet tout de suite, sans « Appliquer ».
- **La forme des câbles et les étiquettes valent pour les schémas neufs.** Un schéma ouvert, un fichier et un modèle gardent ce qu'ils montrent : un réglage de ce poste ne modifie jamais un fichier.
- **La taille du texte ne coupe pas la fenêtre.** Si la fenêtre est trop petite pour la taille choisie, elle montre la plus grande qui tient, et la page le dit. Le choix reste.
- **Windows passe avant pour les animations** : s'il demande de les couper, elles le sont, quel que soit le réglage.

**Un réglage perdu.** Revenir sans le dire à la valeur de départ n'est admis que si rien ne peut se perdre ni se montrer par erreur. Deux réglages font exception, quand leur valeur ne se comprend pas ou que le fichier ne se lit pas :

- « Masqué d'office à l'export » : tout se masque. L'application le dit au lancement, et la page tant que l'utilisateur n'a pas choisi.
- « Versions gardées » : aucune ne s'efface toute seule, même au-delà de la place prévue, tant que l'utilisateur n'a pas choisi. Un nombre que cette version ne propose pas, écrit par une plus récente, est respecté.

Un fichier vide a été coupé net : il compte comme illisible, et non comme un premier lancement.

Un fichier qu'un autre programme tient au lancement est bon : kyfTopo le relit pendant quatre secondes environ avant d'y renoncer. Si rien ne se relit, le message dit que tous les réglages valent ceux de départ.

Récrire le fichier pour un autre réglage garde cette marque : ce qui est perdu le reste.

**Un réglage qui ne s'écrit pas.** Il vaut pour la fenêtre, et kyfTopo réessaie : après une seconde, puis de moins en moins souvent, toutes les trente secondes au plus. Un message le dit une fois, la ligne du réglage tant que ce n'est pas écrit, et un autre message quand ça l'est. Fermer malgré tout perd ce choix : le message en prévient.

**Un réglage choisi juste avant de fermer.** La fenêtre part tout de suite ; le programme reste, sans elle, jusqu'à ce que le choix soit écrit, dix secondes au plus. Écrire ce fichier, c'est une dizaine de petits accès, et un antivirus sur un poste chargé peut en retenir plusieurs, une seconde ou deux chacun : deux secondes ne suffisaient pas. Les choix qui attendent s'écrivent donc en une seule fois. Au-delà de dix, le disque ne répond plus, et un programme invisible n'a pas à rester. Si rien n'attend, il finit aussitôt. Si Windows s'arrête, il n'insiste pas.

**Le ménage des versions relit le réglage**, juste avant d'effacer, et garde le plus grand nombre entre celui de sa fenêtre et celui du fichier. Une fenêtre restée à 50 n'efface pas ce qu'une autre vient de demander de garder. Si le fichier ne se lit pas à ce moment, rien ne s'efface cette fois.

**Une case n'écrit qu'elle.** Masquer les noms et masquer les adresses sont deux réglages. Seule la réponse à un choix perdu écrit les deux.

**Effacer des versions.** En garder moins, ou « Effacer des versions… », demande d'abord : rien ne les rend. L'effacement laisse à chaque schéma sa dernière version, et tout ce qui a moins d'une minute. Il ne touche à aucun fichier de l'utilisateur, ni aux brouillons.

**Écarté.** Le registre, et un fichier à côté du programme. Un message quand le reste du fichier est abîmé : il n'y a qu'un thème ou une taille à rechoisir.
