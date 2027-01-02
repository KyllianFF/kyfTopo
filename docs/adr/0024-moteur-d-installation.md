# 24. Le moteur d'installation

**Statut :** accepté, 1er janvier 2027.

**Décision.** `kyf_install` installe, met à jour et retire kyfTopo, sans fenêtre. Il écrit par deux portes : le disque de `kyf_storage`, et `Machine` pour le registre, les raccourcis et les droits. Les essais remplacent les deux. Les appels non sûrs restent dans `kyf_windows`. Aucune dépendance nouvelle.

- **Pour ce compte d'abord.** `%LOCALAPPDATA%\Programs\kyfTopo` et `HKEY_CURRENT_USER`, sans droit d'administrateur. « Pour tous » est dans les types ; le moteur reconnaît une telle installation et s'arrête, sans en faire une seconde.
- **Rien dans `%TEMP%`.** Le contenu est dans l'installateur et va droit à côté de sa place, sous un nom tiré au sort. Il est vidé sur le disque, relu, comparé par son empreinte, puis mis en place d'un coup.
- **Un échec ou « Annuler » remet tout.** Chaque changement se note avant de se faire et se défait à l'envers. « Annuler » s'en va quand le nouveau programme est en place.
- **Rien à un autre ne se défait ni ne se remplace.** Le dossier est tenu ouvert du premier regard au dernier geste : ni lui ni ceux qui le contiennent ne peuvent devenir un lien. Un fichier neuf ne prend qu'un nom libre ; un ancien n'est remplacé que si c'est encore celui que l'on a copié. Tout se défait par identité, jamais par nom. À l'un de nos noms, un fichier que l'inventaire ne reconnaît pas est gardé à côté (`mis-de-cote-a1b2c3-…`), et cela se dit. Le refuser empêcherait de réparer un programme abîmé. Il est renommé, jamais copié : il n'existe qu'une fois, une coupure ne le perd ni ne le double, et il garde ses dates, ses droits et la marque « venu d'Internet ». kyfTopo ne l'efface jamais. Un retour en arrière lui rend son nom ; si la place est prise ou tenue, il reste à côté et l'échec le nomme, sauf si quelqu'un l'a effacé depuis. Chaque installation nomme aussi ceux d'avant : coupée, elle n'aurait rien pu dire. Sans inventaire, cela ne vaut que dans un dossier nommé `kyfTopo`. « Pour tous » passera par les mêmes gestes : c'est là qu'un autre compte pourrait vouloir s'en servir.
- **Une coupure se répare.** L'inventaire (`installation.txt`) est le premier écrit, aussitôt suivi, dans le registre, du dossier choisi ; le programme est presque le dernier. Relancer l'installateur répare ; lancer le retrait nettoie. Au retrait, l'entrée de Windows part en dernier. Si un retour en arrière échoue en partie, l'inventaire et l'adresse du dossier restent, pour finir plus tard. Un inventaire sans aucun de nos fichiers n'est pas une installation.
- **L'inventaire ne commande rien.** Les noms de fichiers et les clés du registre sont des listes fermées, dans le code. Un fichier ne s'efface que si son empreinte est connue. Aucun dossier n'est vidé, aucun schéma cherché.
- **Le programme ouvert.** C'est son fichier que l'on essaie, pas le verrou de kyfTopo : toutes les séances comptent. Il est retenu jusqu'à son remplacement, et personne n'est fermé de force.
- **Le dossier.** Son vrai chemin, sur un disque fixe. Il est refusé si un autre compte peut le changer, ou renommer l'un de ceux qui le contiennent. Les permissions d'applications isolées (`S-1-15-…`) n'y comptent pas : ce ne sont pas des comptes.

- **Les données ne s'effacent que vues, et libres.** Le retrait prend d'abord le verrou de chaque fenêtre : un kyfTopo lancé d'ailleurs garde ses copies de reprise, et le retrait attend. Les travaux à effacer se comparent un par un à ceux qui ont été montrés, pas à leur nombre. Un verrou en lecture seule se prend comme un autre.
- **Rien ne s'installe qui ne se retirerait pas.** Si le désinstallateur ne peut pas se copier dans le dossier des programmes, l'installation est refusée, où que l'on installe.
- **Le retrait commencé va au bout.** La lecture seule ne retient ni les avis, ni le désinstallateur, ni l'inventaire, ni les données à effacer : elle est retirée du fichier reconnu, désigné par son identité.
- **Jamais deux installations sans le dire.** Si le dossier noté par Windows ne peut pas être atteint (disque débranché), l'installation s'arrête (`Away`). Le retrait de ce dossier enlève alors les raccourcis et l'entrée ; ses fichiers restent sur leur disque. Si un autre compte peut maintenant écrire dans ce dossier, elle s'arrête aussi (`Unfit`), et le retrait, lui, efface ses fichiers. Si le disque répond mais que kyfTopo n'y est plus (dossier effacé, lettre reprise par un autre disque), l'installation peut se faire ailleurs, et elle le dit avant (`Situation::Gone`) : l'entrée de Windows changera de dossier. Les raccourcis à notre nom qui visent ce dossier disparu sont les nôtres : l'installation les remplace. L'inventaire étant perdu, le retrait n'enlève que les clés à notre nom : les clés communes restent, même vides (voir plus bas).

**Le désinstallateur s'efface lui-même.** Un programme qui tourne ne s'efface pas. `desinstaller.exe` lance donc une copie, dans le dossier des programmes du compte, ouverte « à supprimer à la fermeture ». Mais Windows garde l'image d'un programme un instant après sa mort : 0,6 ms le plus souvent, 20 ms au plus sur 60 arrêts ; 631 ms au plus sur 200 arrêts, tous les cœurs occupés (Windows 11, 26300). Un antivirus peut la tenir plus longtemps. Si la dernière ouverture se ferme à ce moment, l'effacement est refusé, et Windows ne réessaie pas : le fichier reste pour de bon, libre.

| Qui tient le programme à sa mort | Ce qu'il devient |
| --- | --- |
| Personne, et l'ouverture se ferme avec lui | il reste |
| Un autre le lit | il part quand l'autre a fini |
| Un autre tient son image | il reste, 7 fois sur 8 |
| L'ouverture lui survit de 5 ms à 1 s | il part, 240 fois sur 240 |

L'ouverture doit donc lui survivre.

- **Il finit de lui-même** : son dernier geste est de lancer `net.exe`, sans argument, qui hérite de l'ouverture, écrit son aide dans le vide et s'arrête. Il vit de 0,3 à 4,4 s, et de 0,5 à 7,4 s sur un poste chargé. Aucune copie n'est restée, sur 260. rustup se désinstalle ainsi ([`complete_windows_uninstall`](https://github.com/rust-lang/rustup/blob/master/src/cli/self_update/windows.rs)).
- **Il est arrêté net** : trois `sort.exe`, lancés dès son début, la tiennent quelques millisecondes. C'est une chance de partir, pas une promesse : sur un poste (Windows 11), 2 copies sont restées sur 210, et 42 sur 42 sans ces témoins ; chez GitHub (Windows Server 2025), au moins 4 sur 5, où ces quelques millisecondes ne suffisent pas. La chance baisse aussi si la copie occupe beaucoup de mémoire : elle ne fait donc qu'attendre un second exemplaire, qui porte la fenêtre. Ce qui est sûr, et essayé pour chaque arrêt : elle part, ou elle reste entière, arrêtée, et ouverte par personne.
- **Une copie peut rester**, s'il est arrêté net ou si un autre tient son image plus longtemps que `net.exe`. C'est accepté : le passage suivant de l'installateur ou du désinstallateur l'efface. C'est ce que demandent les essais : partie, ou libre ; un essai qui la voulait toujours partie échouait de loin en loin sur un poste chargé. Image tenue exprès plus longtemps que `net.exe` : restée et libre, 12 fois sur 12. Son nom porte le début de son empreinte ; un fichier d'un autre contenu n'est pas touché. Sans passage suivant, elle reste dans le dossier des programmes, sans danger.

**L'ouverture ne va qu'à la copie et à ceux qui la tiennent.** Windows transmet une ouverture héritable à tout programme lancé à ce moment, même par un autre fil, et celui-ci la garde jusqu'à sa propre fin. Deux conséquences, prouvées par un essai chacune :

- La fenêtre du désinstallateur, lancée par la copie, recevait l'ouverture, puis la transmettait à kyfTopo (« Les reprendre d'abord ») : la copie restait tant qu'il était ouvert. C'était un défaut. La copie lance maintenant la fenêtre sans rien lui transmettre (`run_next`) ; rien de ce que la fenêtre lance ne la retient. `desinstaller.exe`, qui fait cette ouverture, n'a ni fenêtre ni autre fil à ce moment, et l'installateur n'en fait aucune.
- Les essais de `kyf_windows` tournent ensemble dans un seul programme, et se retenaient ainsi l'un l'autre : d'où leurs échecs groupés. Chacun fait maintenant cette ouverture dans un programme à part, comme `desinstaller.exe`.

Les deux programmes viennent de System32 : ni `cmd`, ni PowerShell, ni tâche, ni flux caché.

**Les clés qui en contiennent d'autres.** Sur un compte neuf, `…\Uninstall` et `Software\Classes\Applications` manquent : les créer oblige à les retirer, et seulement elles. L'inventaire note celles qui manquaient. Chaque coupure, annulation et panne est essayée sur un tel compte, avec une clé qui apparaît ou disparaît à chaque opération (`cles`). Deux oublis en sont sortis, corrigés :

- une clé vide qu'un autre programme retirait après le premier regard : elle est maintenant regardée de nouveau juste avant d'être créée, et notée d'abord ;
- le 2 janvier 2027, chez GitHub : l'inventaire perdu, le retrait enlevait toute clé commune trouvée vide, `Uninstall` comprise, même là avant nous.

**Dans le doute, une clé commune reste.** kyfTopo n'enlève une clé qui ne porte pas son nom que si l'inventaire dit qu'il l'a créée. Une clé vide, sans danger, demeure donc dans quatre cas : elle disparaît entre ce dernier regard et sa création ; l'inventaire est perdu (dossier effacé ou inventaire abîmé, ou retrait coupé après l'avoir effacé) ; une installation est coupée dans un dossier choisi, entre notre clé et sa première valeur, puis refaite ailleurs ; un autre programme occupe la clé à l'instant où nous la retirons. Elle est à lui, et nous ne la retirons plus ensuite.

À l'inverse, une valeur qu'un autre programme écrirait dans une de ces clés entre « est-elle vide ? » et son effacement partirait avec elle. Windows refuse d'effacer une clé qui a des sous-clés, mais pas une clé qui a des valeurs, et n'offre pas d'effacement « si elle est vide ». Seules les transactions du registre fermeraient cet instant : trop lourd pour un cas si rare. Le regard est juste avant l'effacement.

Un contrôle chez GitHub a montré une fois cette clé déjà là, donc absente de l'inventaire. Le dernier cas donne exactement ce résultat sur le faux registre ; sa cause réelle n'est pas prouvée. `vrai_poste` voit maintenant les clés vides, et note chaque geste du moteur : le prochain échec dira si nous l'avons oubliée, ou si un autre l'occupait ou l'a recréée.

**Le registre de GitHub bouge tout seul.** Windows y installe parfois ses propres paquets du Store pendant l'essai : 383 lignes en plus dans `Software\Classes`, le 2 janvier 2027. La comparaison (`ecart`, essayée par `ecarts`) met de côté ce qui ne mène qu'à un paquet arrivé depuis le premier relevé, et le dit en une ligne. Toute classe où l'installateur écrit, et toute ligne qui nomme kyfTopo, restent comparées telles quelles ; le reste, inexpliqué, est un échec.

Ce même jour, vingt lignes de Windows ont semblé retirées : toutes celles qui suivent `Local Settings` dans l'ordre du registre, et elles seules. kyfTopo ne peut pas les atteindre : il n'écrit et ne retire que dans une liste fermée de vingt clés, une valeur à la fois, et une clé seulement si elle est vide ; le faux registre le vérifie à chaque coupure. Au relevé suivant, elles étaient là de nouveau, identiques. Le relevé s'est donc très probablement arrêté en chemin, pendant que Windows enregistrait ses paquets ; son prochain arrêt le dira. Il compare maintenant les clés nommées et les clés lues, recommence s'il en manque, et échoue s'il reste incomplet. Aucune absence n'est excusée.

**Écarté.**

- Renommer et effacer au redémarrage : il faut être administrateur.
- `RunOnce` : rien de kyfTopo ne doit se lancer avec Windows.
- Un sous-dossier pour la copie : vide, il restait une fois sur dix.
- `ping.exe` à la place de `net.exe` : il dure un temps choisi, mais « attendre avec `ping`, puis s'effacer » est un motif que les antivirus connaissent, et nos programmes ne sont pas signés.

**Contrôlé.** Le moteur est arrêté, privé de place et annulé à chaque opération, sur un faux disque et un faux registre. À la fin, chaque fichier inconnu du départ existe encore une fois, octet pour octet, et le rapport le nomme s'il a changé de nom. Le vrai essai (`vrai_poste`) ne tourne que chez GitHub et compare le registre avant, après, et après le retrait.

**Ce qu'on y perd.**

- Une mise à jour demande la place des deux versions, le temps de réussir.
- Un raccourci que Windows refuse n'arrête pas l'installation : elle le dit.
- Coupé entre le désinstallateur et l'entrée de Windows, le retrait laisse une ligne dans « Applications installées » qui ne lance plus rien. Réinstaller la répare.
- Coupée dans l'instant qui sépare l'inventaire du registre, une première installation dans un dossier choisi y laisse ce petit fichier.
- Un inventaire abîmé arrête tout (`Damaged`) : le retrait laisse alors les fichiers, qu'il ne reconnaît plus, et le dit. Réinstaller au même endroit les garde à côté ; c'est à l'utilisateur de les effacer.
- Ce qui est gardé à côté n'est jamais effacé par kyfTopo.
- Des données derrière un lien ne sont ni comptées ni effacées. Un `kyftopo.exe` en lecture seule n'est ni mis à jour ni retiré. Les deux se disent.
