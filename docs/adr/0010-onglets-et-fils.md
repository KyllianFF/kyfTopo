# 10. Les onglets, leurs fichiers et deux fils

**Statut :** proposé, 31 décembre 2026.

**Décision.** `kyf_app` décide quand un schéma s'écrit, et le fait. Il dépend donc de `kyf_storage`. La fenêtre ne voit que `kyf_app` : `tabs::Tabs`, `files::Disks` et les phrases de `file_texts`.

- **Décider** : un automate par schéma, `Keeping`. Ni disque ni horloge : l'heure est donnée, il rend des demandes. Toute la règle est là, donc tout s'essaie en mémoire, pannes et suites au hasard comprises.
- **Faire** : un guichet pour les fichiers, un autre pour les copies de reprise. Une demande, une réponse, même si un schéma fait échouer le programme.
- **Attendre** : deux fils. Un partage muet retient celui des fichiers, jamais celui des reprises.

**Trois règles.**

1. « Enregistré » se prouve : la réponse du disque, pour l'état qui est à l'écran.
2. Le fichier et la copie de reprise partent ensemble. La copie ne s'en va que contre la preuve que le fichier a le même travail. Si l'on annule tout, cette preuve est une vraie relecture du fichier.
3. Une seule demande à la fois par schéma. Ce qui change pendant ce temps part ensuite, dans son dernier état.

**Une version ne part qu'une fois figée.** Un même état s'encode toujours à l'octet près. Mais le plan arrive après l'action, et peut choisir d'autres routes sans que le document change de version. L'automate garde donc le même `Saving` pour le fichier et pour la copie : sinon leurs empreintes différeraient, et la copie resterait. En échange, Ctrl+S juste après une action peut écrire les routes d'avant ; elles se recalculent à l'ouverture.

**« Non gardé »** se dit quand la copie échoue et que le fichier échoue aussi, ou n'existe pas ; et de toute façon après dix secondes sans qu'une modification soit écrite quelque part, même si aucun disque n'a répondu.

**Changé ailleurs, rien changé ici** : la nouvelle version est lue, puis adoptée seulement si l'onglet n'a pas bougé entre-temps. Sinon, c'est un conflit.

**Écarté.**

- L'exécution dans `kyf_desktop`, prévue d'abord : elle ne s'essaierait qu'avec une fenêtre.
- Un fil par schéma : trente onglets feraient trente fils, pour des écritures d'une fraction de seconde.
- Reconnaître « Accès contrôlé aux dossiers » : Windows rend le même refus que pour un droit manquant.

**Ce qu'on y perd.** Un dossier qui ne répond plus retarde aussi l'enregistrement des autres schémas. Leur copie de reprise, elle, continue.
