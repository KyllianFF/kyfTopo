# 9. Écrire sans rien perdre

**Statut :** accepté, 31 décembre 2026.

**Décision.** Un crate, `kyf_storage`, écrit tous les fichiers de l'utilisateur. Il ne voit que des octets. Il passe par une petite interface, `Disk`, pour que les essais puissent couper le courant entre deux opérations.

**Remplacer un fichier, par étapes.** L'appelant encode, relit en mémoire et compare ; puis `kyf_storage` :

1. trouve le vrai fichier (un lien reste un lien), vérifie que l'on a le droit d'y écrire, et lit ce qu'il porte ;
2. crée un temporaire dans le même dossier, seulement si le nom est libre, et lui donne ces droits avant d'y écrire ;
3. écrit ;
4. vide sur le disque ;
5. relit le fichier et compare son empreinte SHA-256 à celle qu'il connaît, puis relit ses droits et vérifie que son nom mène toujours à lui ;
6. le remplace d'un seul coup ;
7. le relit, et alors seulement le dit enregistré.

- **À tout moment, le fichier est l'ancien ou le nouveau, entier.** Son nom n'est jamais absent.
- **Changé ailleurs** : rien n'est remplacé. Une date ou une taille ne suffit pas à le dire.
- **Interdit d'écrire** : refusé, et rien n'est remplacé. Le remplacement ne dépend que des droits du dossier : sans cette question, il passerait outre. Sur NTFS, Windows regarde les droits (code 5) avant le partage (code 32), vu sous Windows 11 et Windows Server 2025 : « tenu » veut donc dire que le droit est là. Un autre disque ou un filtre pourrait répondre dans l'autre ordre ; rien ne le garantit.
- **Droits changés en route** : le temporaire est refait avec les nouveaux.
- **Tenu par un autre programme** : dix essais en un peu plus d'une seconde, comparaison comprise, car celui qui le tenait a pu le changer. Ensuite, c'est à l'appelant de revenir.
- **Disparu** : attendu 2 s, jamais recréé.
- **Une réponse perdue**, quand un partage se coupe pendant le remplacement, n'est pas prise ensuite pour un changement venu d'ailleurs.
- **Un fichier nouveau** n'est créé que si personne ne porte son nom, et si Windows garde ce nom tel quel. Point ou espace final, deux-points, CON, NUL : Windows écrirait sous un autre nom, dans un flux caché ou vers un appareil. Refusé (`STO-012`). Le fichier créé garde son vrai chemin, même si le lien par lequel on est venu change.

**La porte entre comparer et remplacer.** Pendant ces deux gestes, le fichier est ouvert en interdisant à tout autre d'y écrire. Sur NTFS, Windows accepte de remplacer un fichier ouvert si on le lui demande « à la manière d'Unix » (`FileRenameInfoEx`) ; `MoveFileExW` le refuse. Un autre programme peut encore remplacer le fichier entier : le numéro du fichier le montre, et il est vérifié en dernier. Restent deux instants très courts que rien ne ferme : entre cette vérification et le remplacement, et entre la dernière lecture des droits et lui.

Un disque ou un partage qui ne connaît pas cette demande le dit (codes 1, 50, 87 et 124 ; ou code 5, si le volume n'annonce pas savoir le faire). Alors seulement, `MoveFileExW` sert, après une nouvelle comparaison. Le fichier est rendu juste avant : là, la porte reste ouverte un court instant. C'est le cas du seul partage essayé, celui de ce poste. Un remplacement refusé n'est jamais retenté sans comparer de nouveau.

**Ce qui suit le fichier** : la liste d'accès telle quelle, le chiffrement de Windows, la marque « venu d'Internet », l'épinglage du nuage, « caché » s'il l'était. « Archive » reste posé : c'est à lui que les sauvegardes voient un fichier changé. Jamais « temporaire » : Proton Drive et OneDrive n'envoient pas un tel fichier. Si les droits ne se recopient pas, l'enregistrement est refusé. Ne suivent pas : le propriétaire, qui devient celui qui écrit, et les autres flux cachés.

**Un fichier chiffré par Windows (EFS)** donne des versions et des reprises chiffrées, dès leur création. Si leur disque ne chiffre pas, elles ne s'écrivent pas, et on le dit. Un fichier chiffré pour plusieurs certificats n'est pas remplacé : le nouveau ne s'ouvrirait plus qu'à nous. Reste à enregistrer une copie. Une copie suit son dossier : dans un dossier ordinaire, elle est en clair, et l'interface doit le dire. Tout cela est essayé en mémoire seulement : chiffrer un vrai fichier créerait un certificat sur le poste.

**Un fichier qui a plusieurs noms (liens physiques)** se sépare d'eux : le nom enregistré reçoit le nouveau contenu, les autres gardent l'ancien. C'est le prix d'un remplacement d'un seul coup. Écrire sur place les garderait ensemble, mais une coupure abîmerait tout.

**Le même fichier par deux chemins** se reconnaît à son volume et à son numéro, même par un partage de ce poste (`\\localhost\C$`), dont le vrai chemin est différent. Sans ces numéros, seuls les vrais chemins se comparent. L'empreinte protège dans tous les cas. Les versions, elles, sont rangées par vrai chemin : un tel fichier en a deux dossiers.

**La copie de reprise est un seul fichier**, donc une seule écriture sûre. La fiche qui dit d'où elle vient (`recovery.json`) est dans l'archive, mise par l'appelant : une fiche à côté pourrait ne plus aller avec sa copie après une coupure. Chaque fenêtre a son dossier, avec un verrou que Windows rend si elle meurt. Au lancement, ce dossier est lu, et le fichier d'origine seulement s'il est sur un disque fixe de ce poste : un partage ou une clé ne se touchent pas sans un geste.

**Le rythme** : 2 s après une modification. Quand elles s'enchaînent, une écriture part toutes les 9 s, pour être finie avant 10.

**Rien ne se retire sans preuve.** Une copie de reprise ne part que contre un enregistrement relu du même travail : même numéro et même contenu, ou numéro plus grand. L'empreinte comparée est celle du travail sans sa fiche : un même état doit donc toujours s'encoder pareil, sinon la copie reste. Un reste d'arrêt brutal ne part que contre une copie identique, et chiffrée s'il l'est, dans les versions ou dans la fenêtre courante ; ou contre son fichier d'origine, s'il dit exactement le même travail et n'est pas plus ancien : kyfTopo s'est arrêté juste avant de la retirer, et il n'y a rien à demander. Un travail que l'utilisateur accepte de perdre laisse parfois une copie plus ancienne : elle est déplacée dans les versions, ce qui marche même sur un disque plein, et n'est plus proposée. Si elle résiste, elle reste.

**Les versions** gardent l'état d'ouverture avant le premier remplacement, et l'état qu'un conflit écarte. « Garder la mienne » garde les deux : l'état d'ouverture reste en mémoire jusque-là, car un conflit l'a effacé du disque. Si cette version ne peut pas s'écrire, l'enregistrement s'arrête et le dit. L'utilisateur peut passer outre.

Le ménage garde les cinquante dernières versions d'un fichier, puis une par jour pendant trente jours, et 500 Mo en tout. **Ce qui vient d'être gardé reste** : rien de ce qui a moins d'une minute ne part. Une version datée de plus d'une minute après maintenant vient d'une horloge remise à l'heure depuis. Elle ne compte pas parmi les cinquante, et part la première si la place manque. En deçà, c'est l'écart ordinaire de deux postes ou de deux fenêtres : elle compte comme les autres.

**Un fichier déplacé** hors de kyfTopo garde ses versions si on le retrouve par « Chercher le fichier… », et si c'est bien lui : le mauvais choix ne doit rien mélanger.

- **Le même contenu que celui que l'on connaît** : elles vont à sa nouvelle place. Pour un onglet, ce contenu est celui de son dernier enregistrement. Pour une ligne de l'accueil, c'est celui de son aperçu : ce que ce poste a vu en dernier dans ce fichier. L'aperçu seul décide. La dernière version est plus vieille que lui, et une copie de sauvegarde peut l'avoir aussi.
- **Un autre contenu, depuis un onglet** : elles y vont après « Garder la mienne » ou « Prendre celle du disque ». Jamais après « à côté » ni « plus tard ».
- **Un autre contenu, depuis l'accueil** : jamais. Dans le doute non plus : un schéma protégé n'a pas d'aperçu, et c'est le seul cas où sa dernière version sert de preuve.

**Une place qui a déjà des versions n'en reçoit jamais d'autres**, même si le contenu est le même : dans une seule liste, le ménage ferait partir celles de l'un pour celles de l'autre. Elles restent alors où elles sont, entières, et ne se voient plus depuis la nouvelle place. Un message le dit, à la suite de « est retrouvé » ou de « était déjà ouvert » : « Ses versions précédentes sont restées à l'ancienne place. » Il se dit aussi quand le contenu est un autre depuis l'accueil, ou quand le déplacement échoue. Rien ne se dit après « à côté » ni « plus tard ». Depuis un onglet, on regarde si la place est vide au moment où le fichier est retrouvé : l'état que l'enregistrement y met ensuite, celui que l'utilisateur vient d'écarter par exemple, ne compte pas. Cela fait deux versions au plus : s'il y en a davantage, quelqu'un a travaillé là entre-temps, et rien ne bouge.

Si le déplacement échoue, elles restent où elles étaient, et le fichier s'ouvre quand même. Une coupure au milieu en laisse des deux côtés, chacune entière : aucune n'est perdue, mais celles restées à l'ancienne place ne se voient plus depuis la nouvelle, et n'y iront plus, puisqu'elle en a déjà. Rouvert autrement, par « Ouvrir… » ou depuis l'Explorateur, un fichier déplacé ne les retrouve pas : elles sont rangées par chemin, et rien ne dit que c'est le même fichier.

**Des versions gardées avant qu'un fichier ne soit chiffré restent en clair.** Seules celles d'après sont chiffrées. Elles partent avec le ménage, comme les autres.

**Une erreur** est un code stable (`STO-001` à `STO-013`), une étape et le code du système. Elle ne contient aucun chemin.

**Écarté.**

- `ReplaceFileW` : il garde les droits, mais peut laisser le nom absent.
- `tempfile` : il pose l'attribut « temporaire ».
- Verrouiller le fichier de l'utilisateur : une synchronisation ne pourrait plus le lire.
- Un journal des différences pour la reprise : un second format à tenir pour toujours.

**Ce qu'on y perd.** Chaque enregistrement relit le fichier deux fois. Sur un partage lent, cela se sent : rien de tout cela ne tourne dans le fil de la fenêtre.
