# 24. Le moteur d'installation

**Statut :** accepté, 1er janvier 2027.

**Décision.** `kyf_install` installe, met à jour et retire kyfTopo, sans fenêtre. Il écrit par deux portes : le disque de `kyf_storage`, et `Machine` pour le registre, les raccourcis et les droits. Les essais remplacent les deux. Les appels non sûrs restent dans `kyf_windows`. Aucune dépendance nouvelle.

- **Pour ce compte d'abord.** `%LOCALAPPDATA%\Programs\kyfTopo` et `HKEY_CURRENT_USER`, sans droit d'administrateur. « Pour tous » est dans les types ; le moteur reconnaît une telle installation et s'arrête, sans en faire une seconde.
- **Rien dans `%TEMP%`.** Le contenu est dans l'installateur et va droit à côté de sa place, sous un nom tiré au sort. Il est vidé sur le disque, relu, comparé par son empreinte, puis mis en place d'un coup.
- **Un échec ou « Annuler » remet tout.** Chaque changement se note avant de se faire et se défait à l'envers. « Annuler » s'en va quand le nouveau programme est en place.
- **Rien à un autre ne se défait ni ne se remplace.** Le dossier est tenu ouvert du premier regard au dernier geste : ni lui ni ceux qui le contiennent ne peuvent devenir un lien. Un fichier neuf ne prend qu'un nom libre ; un ancien n'est remplacé que si c'est encore celui que l'on a copié. Tout se défait par identité, jamais par nom. « Pour tous » passera par les mêmes gestes : c'est là qu'un autre compte pourrait vouloir s'en servir.
- **Une coupure se répare.** L'inventaire (`installation.txt`) est le premier écrit, aussitôt suivi, dans le registre, du dossier choisi ; le programme est presque le dernier. Relancer l'installateur répare ; lancer le retrait nettoie. Au retrait, l'entrée de Windows part en dernier.
- **L'inventaire ne commande rien.** Les noms de fichiers et les clés du registre sont des listes fermées, dans le code. Un fichier ne s'efface que si son empreinte est connue. Aucun dossier n'est vidé, aucun schéma cherché.
- **Le programme ouvert.** C'est son fichier que l'on essaie, pas le verrou de kyfTopo : toutes les séances comptent. Il est retenu jusqu'à son remplacement, et personne n'est fermé de force.
- **Le dossier.** Son vrai chemin, sur un disque fixe. Il est refusé si un autre compte peut le changer, ou renommer l'un de ceux qui le contiennent. Les permissions d'applications isolées (`S-1-15-…`) n'y comptent pas : ce ne sont pas des comptes.

- **Les données ne s'effacent que vues, et libres.** Le retrait prend d'abord le verrou de chaque fenêtre : un kyfTopo lancé d'ailleurs garde ses copies de reprise, et le retrait attend. Les travaux à effacer se comparent un par un à ceux qui ont été montrés, pas à leur nombre.
- **Rien ne s'installe qui ne se retirerait pas.** Si le désinstallateur ne peut pas se copier dans le dossier des programmes, l'installation est refusée, où que l'on installe.

**Le désinstallateur s'efface lui-même.** Un programme qui tourne ne s'efface pas. `desinstaller.exe` lance donc une copie, dans le dossier des programmes du compte, ouverte « à supprimer à la fermeture ». Mesuré sous Windows 11 (26300), sur un programme témoin :

| Ce qui tient l'ouverture en dernier | Copies restées |
| --- | --- |
| La copie seule | toutes |
| `sort.exe`, lancé par la copie | 0 sur 500, mais 40 sur 40 si elle occupe 400 Mo |
| `sort.exe`, et une copie légère qui attend la lourde | 3 sur 700 |
| Trois `sort.exe` l'un après l'autre, et la copie légère | 0 sur 400 |

La dernière est retenue. `sort.exe` vient de System32 et attend sur un tuyau vide : ni `cmd`, ni PowerShell, ni tâche, ni flux caché. Une copie qui resterait est retirée par l'installation suivante.

**Écarté.**

- Renommer et effacer au redémarrage : il faut être administrateur.
- `RunOnce` : rien de kyfTopo ne doit se lancer avec Windows.
- Un sous-dossier pour la copie : vide, il restait une fois sur dix.

**Contrôlé.** Le moteur est arrêté, privé de place et annulé à chaque opération, sur un faux disque et un faux registre. Le vrai essai (`vrai_poste`) ne tourne que chez GitHub et compare le registre avant, après, et après le retrait.

**Ce qu'on y perd.**

- Une mise à jour demande la place des deux versions, le temps de réussir.
- Un raccourci que Windows refuse n'arrête pas l'installation : elle le dit.
- Coupé entre le désinstallateur et l'entrée de Windows, le retrait laisse une ligne dans « Applications installées » qui ne lance plus rien. Réinstaller la répare.
- Coupée dans l'instant qui sépare l'inventaire du registre, une première installation dans un dossier choisi y laisse ce petit fichier.
- Un inventaire abîmé arrête tout (`Damaged`) : le retrait laisse alors les fichiers, qu'il ne reconnaît plus, et le dit.
- Des données derrière un lien ne sont ni comptées ni effacées. Un `kyftopo.exe` en lecture seule n'est ni mis à jour ni retiré. Les deux se disent.
