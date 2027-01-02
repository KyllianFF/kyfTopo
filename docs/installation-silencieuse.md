# Installer et retirer sans fenêtre

Pour un script ou un parc de postes. Aucune question, aucune fenêtre, aucun redémarrage. kyfTopo s'installe pour le compte qui lance la commande, sans droit d'administrateur.

## Installer

```bat
start /wait kyfTopo-0.1.0-installateur.exe --silencieux
echo %errorlevel%
```

Sans `start /wait`, la console n'attend pas la fin. Dans PowerShell :

```powershell
(Start-Process .\kyfTopo-0.1.0-installateur.exe -ArgumentList '--silencieux' -Wait -PassThru).ExitCode
```

`--silencieux` vient en premier. Ensuite, dans n'importe quel ordre :

| Option | Effet |
| --- | --- |
| `--dossier CHEMIN` | Un autre dossier, sur un disque de ce PC. Sans elle : `%LOCALAPPDATA%\Programs\kyfTopo`. |
| `--bureau` | Pose aussi un raccourci sur le Bureau. |
| `--sans-menu-demarrer` | Pas de raccourci dans le menu Démarrer. |
| `--sans-kyftopo` | N'ouvre pas les fichiers `.kyftopo` avec kyfTopo. |
| `--sans-drawio-vsdx` | Ne propose pas kyfTopo pour `.drawio` et `.vsdx`. |

Un mot inconnu, répété ou incomplet arrête tout, avant la moindre écriture.

La même commande met à jour et répare. kyfTopo garde alors son dossier et ses choix : les options ne comptent que la première fois. Réparer remet un raccourci effacé ; une mise à jour ne le remet pas. S'il est ouvert, il n'est pas fermé : la commande s'arrête avec le code 4.

## Retirer

```bat
"%LOCALAPPDATA%\Programs\kyfTopo\desinstaller.exe" --silencieux
```

C'est aussi la valeur `QuietUninstallString` que lit Windows.

- Les schémas ne sont jamais touchés. Les réglages, les versions et les brouillons sont toujours gardés. Pour les supprimer, il faut la fenêtre.
- Le désinstallateur s'efface lui-même : il passe la main à une copie et s'arrête aussitôt. Le code 0 veut donc dire « commencé ». C'est fini quand le dossier n'existe plus. Il reste si kyfTopo ne reconnaît plus ses fichiers, ou s'il contient autre chose.
- Si kyfTopo est ouvert, rien n'est retiré.

## Codes de sortie

Un code ne changera pas de sens. Un script peut traiter tout code autre que 0 comme un échec.

| Code | Sens | Ce qui a changé |
| --- | --- | --- |
| 0 | Fait. Pour le désinstallateur : commencé. | |
| 1 | La fenêtre ne s'ouvre pas. | rien |
| 2 | Un mot de la commande n'est pas compris. | rien |
| 3 | Annulé, ou la séance de Windows se ferme. | rien |
| 4 | kyfTopo est ouvert. | rien |
| 5 | Une version plus récente est déjà là. | rien |
| 6 | Il manque de la place. | rien |
| 7 | Ce dossier ne convient pas, ou celui de l'installation d'avant ne convient plus. | rien |
| 8 | kyfTopo est déjà installé pour tous les comptes. | rien |
| 9 | Un autre installateur de kyfTopo travaille. | rien |
| 10 | L'installation d'avant ne se lit plus, ou son disque n'est pas là. | rien |
| 11 | Un échec. | tout est remis comme avant |
| 12 | Un échec au milieu. | relancer la commande répare |
| 13 | L'installateur est vide ou abîmé. | rien |
| 14 | Lancé en tant qu'administrateur. | rien |
| 15 | Windows refuse de limiter la recherche des bibliothèques. | rien |
| 16 | kyfTopo n'est pas installé là. | rien |

Lancé depuis un compte d'administrateur, sans « Exécuter en tant qu'administrateur », l'installateur marche comme ailleurs.

L'installateur n'est pas signé. Windows peut le dire, ou le bloquer. Comparez son empreinte à celle qui est publiée :

```powershell
Get-FileHash .\kyfTopo-0.1.0-installateur.exe -Algorithm SHA256
```
