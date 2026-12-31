# 11. La fenêtre et ses fichiers

**Statut :** proposé, 31 décembre 2026.

**Décision.** La fenêtre ne lit et n'écrit aucun fichier elle-même. À chaque image, elle relève les réponses du disque, fait avancer les onglets, puis dépose leurs demandes. Les fils la réveillent quand ils répondent ; sinon elle dort jusqu'à l'heure que donne `Tabs::wake`.

- **Une réponse n'interrompt pas un geste.** Un bouton tenu appartient au schéma que l'on voit : les réponses attendent qu'il se relâche.
- **Deux portes vers l'extérieur**, que les essais remplacent : `Store`, le disque, et `Dialogs`, les fenêtres de Windows. Seul le vrai lancement prend les vraies.
- **Les fenêtres de Windows** (ouvrir, enregistrer sous) s'ouvrent sur leur propre fil : le plan continue d'être dessiné, et l'enregistrement aussi. Elles viennent de `rfd` 0.18.0, licence MIT, sans ses fonctions optionnelles.
- **Les onglets** sont dans une rangée à nous, sous la barre de titre de Windows. La rangée est posée sur le plan : la montrer ne déplace pas le schéma.
- **Les touches des fichiers** passent avant tout, même dans un champ, sauf pendant un geste ou une question.
- **Une question attend un moment libre**, comme un refus ou la reprise : ni geste, ni câble en main, ni menu, ni recherche en cours, et rien de tapé depuis une seconde (trois dans un champ). Une touche destinée à autre chose y répondrait. Après dix secondes sans rien toucher, elle vient quand même ; ce que l'on vient de demander, comme Ctrl+S, et la fermeture ont la leur tout de suite.
- **Derrière une question**, rien ne répond, pas même à un lecteur d'écran, et le clavier revient au bouton qui répond à Entrée.
- **La reprise** se remet au lancement suivant avec Échap. Un travail fermé exprès ne se propose que lorsque son fichier s'ouvre.
- **Pendant un geste**, les réponses du disque se lisent, sauf celles qui montreraient un autre schéma.
- **Un bandeau décale la vue** du nécessaire, et seulement s'il cache un équipement, et la rend en partant, sauf si l'utilisateur l'a bougée entre-temps.
- **Un autre lancement** confie ses fichiers à la fenêtre ouverte (décision 10), qui les ouvre comme ceux que l'on dépose. Elle écoute une fois prête, et ne cesse qu'une fois tout gardé : un appel arrivé à cet instant la retient ouverte.
- **Passer devant** ne se demande à Windows qu'une fois par appel, avec le droit que donne le programme que l'on vient de lancer. S'il refuse, la fenêtre clignote dans la barre des tâches.
- **Un nom avec « : »** ne va pas au disque : il désigne un contenu caché dans un fichier.

**Écarté.**

- Les fenêtres de Windows appelées directement : une centaine de lignes `unsafe` de plus à tenir.
- Une barre de titre à nous dès maintenant : elle change la fenêtre entière, et viendra seule. La décision 17 la reprend.
- La commande de mise au premier plan d'egui : elle simule un appui sur Alt, et prend le clavier même au milieu d'une frappe ailleurs.
- Demander à la fermeture s'il faut enregistrer : tout est déjà gardé.

**Ce qu'on y perd.** Si Windows ne donne ni dossier ni fil, kyfTopo s'ouvre quand même, mais rien ne se garde : le bandeau rouge le dit après la première modification.
