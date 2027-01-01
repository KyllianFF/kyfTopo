# 24. Le moteur d'installation

**Statut :** accepté, 1er janvier 2027.

**Décision.** `kyf_install` installe, met à jour et retire kyfTopo, sans fenêtre. Il écrit par deux portes : le disque de `kyf_storage`, et `Machine` pour le registre, les raccourcis et les droits. Les essais remplacent les deux. Les appels non sûrs restent dans `kyf_windows`. Aucune dépendance nouvelle.

- **Pour ce compte d'abord.** `%LOCALAPPDATA%\Programs\kyfTopo` et `HKEY_CURRENT_USER`, sans droit d'administrateur. « Pour tous » est dans les types ; le moteur reconnaît une telle installation et s'arrête, sans en faire une seconde.
- **Rien dans `%TEMP%`.** Le contenu est dans l'installateur et va droit à côté de sa place, sous un nom tiré au sort. Il est vidé sur le disque, relu, comparé par son empreinte, puis mis en place d'un coup.
- **Un échec ou « Annuler » remet tout.** Chaque changement se note avant de se faire et se défait à l'envers. « Annuler » s'en va quand le nouveau programme est en place.
- **Une coupure se répare.** L'inventaire (`installation.txt`) est le premier écrit, le programme presque le dernier. Relancer l'installateur répare ; lancer le retrait nettoie. Au retrait, l'entrée de Windows part en dernier.
- **L'inventaire ne commande rien.** Les noms de fichiers et les clés du registre sont des listes fermées, dans le code. Un fichier ne s'efface que si son empreinte est connue. Aucun dossier n'est vidé, aucun schéma cherché.
- **Le programme ouvert.** C'est son fichier que l'on essaie, pas le verrou de kyfTopo : toutes les séances comptent. Il est retenu jusqu'à son remplacement, et personne n'est fermé de force.
- **Le dossier.** Son vrai chemin, sur un disque fixe. Il est refusé si un autre compte peut le changer, ou renommer l'un de ceux qui le contiennent. Les permissions d'applications isolées (`S-1-15-…`) n'y comptent pas : ce ne sont pas des comptes.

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
