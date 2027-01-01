# 20. Les réglages du poste

**Statut :** accepté, 1er janvier 2027. Le thème est le premier réglage gardé ; les autres de la planche 4A suivront dans le même fichier.

**Décision.** Un seul fichier, `%LOCALAPPDATA%\kyfTopo\reglages\reglages.json`, écrit par `kyf_storage`. Il ne porte ni schéma, ni adresse, ni chemin.

- **Il se lit comme s'il venait d'ailleurs.** Au-delà de 64 Ko, il n'est pas lu. Un mot inconnu vaut la valeur de départ ; chaque réglage se lit seul, et n'en perd pas un autre.
- **Ce que l'on ne comprend pas reste** : les champs d'une version plus récente, et son numéro.
- **La dernière fenêtre gagne, réglage par réglage.** Chacune relit le fichier sous le verrou, change un seul réglage, et réécrit tout d'un coup. Écrire tous les siens remettrait en place ce qu'une autre fenêtre vient de changer.
- **Un fichier abîmé ne dérange personne.** L'application s'ouvre avec les valeurs de départ, sans message, et n'y touche pas. Au premier changement, il est gardé à côté, sous le nom `reglages-abime-…json` : trois copies au plus, les plus récentes. Au-delà de 64 Ko, il n'est pas gardé : il s'en va. Un fichier que Windows refuse de lire est peut-être bon : rien ne s'écrit par-dessus.
- **La fenêtre n'attend le disque qu'au lancement**, avant de se montrer : sa première image est déjà dans le bon thème. Les changements s'écrivent sur un fil à part ; la fermeture leur laisse deux secondes.
- **Au départ, le thème est celui de Windows**, et le suit s'il change. Le contraste élevé de Windows passe avant tout choix.

**Écarté.** Le registre, et un fichier à côté du programme. Un message quand le fichier est abîmé, ou un mot inconnu : il n'y a qu'un thème à rechoisir.

**Seulement pour le thème.** Revenir sans le dire à la valeur de départ n'est admis que pour lui. Dès qu'un réglage touche à la sécurité ou à la vie privée, comme « masquer par défaut », l'application devra dire qu'il a été perdu.
