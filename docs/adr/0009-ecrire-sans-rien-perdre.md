# 9. Écrire sans rien perdre

**Statut :** accepté, 31 décembre 2026.

**Décision.** Un crate, `kyf_storage`, écrit tous les fichiers de l'utilisateur. Il ne voit que des octets. Il passe par une petite interface, `Disk`, pour que les essais puissent couper le courant entre deux opérations.

**Remplacer un fichier, par étapes.** L'appelant encode, relit en mémoire et compare ; puis `kyf_storage` :

1. trouve le vrai fichier (un lien reste un lien) et lit ses droits ;
2. crée un temporaire dans le même dossier, seulement si le nom est libre, et lui donne ces droits avant d'y écrire ;
3. écrit ;
4. vide sur le disque ;
5. relit le fichier et compare son empreinte SHA-256 à celle qu'il connaît ;
6. le remplace d'un seul coup ;
7. le relit, et alors seulement le dit enregistré.

- **À tout moment, le fichier est l'ancien ou le nouveau, entier.** Son nom n'est jamais absent.
- **Changé ailleurs** : rien n'est remplacé. Une date ou une taille ne suffit pas à le dire.
- **Tenu par un autre programme** : dix essais en un peu plus d'une seconde, comparaison comprise, car celui qui le tenait a pu le changer. Ensuite, c'est à l'appelant de revenir.
- **Disparu** : attendu 2 s, jamais recréé.
- **Une réponse perdue**, quand un partage se coupe pendant le remplacement, n'est pas prise ensuite pour un changement venu d'ailleurs.
- **Un fichier nouveau** n'est créé que si personne ne porte son nom.

**La porte entre comparer et remplacer.** Pendant ces deux gestes, le fichier est ouvert en interdisant à tout autre d'y écrire. Sur NTFS, Windows accepte de remplacer un fichier ouvert si on le lui demande « à la manière d'Unix » (`FileRenameInfoEx`) ; `MoveFileExW` le refuse. Reste le programme qui, au même instant, remplace lui aussi le fichier entier : rien ne permet de le voir. Sur un disque qui ne connaît pas cette demande, le fichier est rendu juste avant, et la porte reste ouverte un court instant.

**Ce qui suit le fichier** : la liste d'accès telle quelle, le chiffrement de Windows, la marque « venu d'Internet », l'épinglage du nuage, « caché » s'il l'était. « Archive » reste posé : c'est à lui que les sauvegardes voient un fichier changé. Jamais « temporaire » : Proton Drive et OneDrive n'envoient pas un tel fichier. Si les droits ne se recopient pas, l'enregistrement est refusé. Ne suivent pas : le propriétaire, qui devient celui qui écrit, et les autres flux cachés.

**La copie de reprise est un seul fichier**, donc une seule écriture sûre. La fiche qui dit d'où elle vient (`recovery.json`) est dans l'archive, mise par l'appelant : une fiche à côté pourrait ne plus aller avec sa copie après une coupure. Chaque fenêtre a son dossier, avec un verrou que Windows rend si elle meurt. Au lancement, seul ce dossier est lu ; le chemin d'origine, peut-être sur un partage, ne l'est pas.

**Le rythme** : 2 s après une modification. Quand elles s'enchaînent, une écriture part toutes les 9 s, pour être finie avant 10.

**Rien ne se retire sans preuve.** Une copie de reprise ne part que contre un enregistrement relu, au moins aussi récent qu'elle ; un reste d'arrêt brutal, contre une copie identique, dans les versions ou dans la fenêtre courante.

**Les versions** gardent l'état d'ouverture avant le premier remplacement, et l'état qu'un conflit écarte. Si cette version ne peut pas s'écrire, l'enregistrement s'arrête et le dit. L'utilisateur peut passer outre.

**Une erreur** est un code stable (`STO-001` à `STO-011`), une étape et le code du système. Elle ne contient aucun chemin.

**Écarté.**

- `ReplaceFileW` : il garde les droits, mais peut laisser le nom absent.
- `tempfile` : il pose l'attribut « temporaire ».
- Verrouiller le fichier de l'utilisateur : une synchronisation ne pourrait plus le lire.
- Un journal des différences pour la reprise : un second format à tenir pour toujours.

**Ce qu'on y perd.** Chaque enregistrement relit le fichier deux fois. Sur un partage lent, cela se sent : rien de tout cela ne tourne dans le fil de la fenêtre.
