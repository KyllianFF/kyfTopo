# 17. Une barre de titre à nous

**Statut :** accepté, 31 décembre 2026. Remplace le point de la décision 11 qui l'écartait. L'application s'en sert ; la barre suit la planche 2U, et mesure 40 px.

**Décision.** Sous Windows, la fenêtre s'ouvre sans décorations, et kyfTopo dessine sa barre. Un écouteur, dans `kyf_windows`, répond à Windows quand il demande ce qui est sous la souris : un bord, la barre, Agrandir, ou le contenu. Windows redimensionne, déplace, range contre un bord et propose ses dispositions lui-même.

- **L'écouteur ne rappelle jamais l'application.** Elle pose ses zones, il les lit. Il note ce qui arrive à Agrandir, demande une image, et elle le relève.
- **Les bords passent avant les onglets et les boutons.** Agrandie, la fenêtre n'en a plus.
- **Agrandir est à Windows, son clic à nous.** Windows y montre ses dispositions, mais ne reçoit ni l'appui ni le relâchement : il dessinerait son propre bouton. Relâché ailleurs, l'appui ne fait rien.
- **Il vient après AccessKit, et part avant lui**, dans `on_exit`. Dans l'autre ordre, rien ne casse, mais il n'entend plus. Si la fenêtre part la première, il se retire à son dernier message.
- **Tout autre message passe à la suite**, et une panique ne remonte pas dans Windows.
- **Si Windows refuse l'écouteur**, la fenêtre reprend la barre de Windows : sans lui, une fenêtre sans décorations ne se déplace plus. La nôtre reste dessous, sans ses trois boutons. Hors de Windows, c'est toujours ainsi.
- **Seul le vide de la barre est à Windows**, 48 px au moins à toutes les largeurs, avec « Enregistré à… » quand il se montre : c'est un texte, pas un bouton. Il revient à l'application tant qu'un menu ou la recherche est ouvert, pour qu'un clic le ferme, et autour du dernier clic pendant une demi-seconde : l'onglet que l'on ferme laisse le vide sous la souris, et un second clic agrandirait la fenêtre. Le délai et la distance sont ceux de `echo.rs`.
- **Une question ne prend pas la barre.** La fenêtre se déplace et ses trois boutons répondent ; les onglets et les autres boutons attendent.
- **Alt+Espace ouvre le menu de Windows** : winit garde cette touche, l'application le demande donc elle-même.
- **Le clic droit dans le vide ouvre ce même menu**, sous la souris, au relâchement. Windows ne le fait pas pour une barre qui n'est pas la sienne ; Terminal, de Microsoft, l'ouvre lui aussi lui-même. L'écouteur garde l'appui et le relâchement. Rien ne s'ouvre sur Agrandir ni sur les bords ; ailleurs, le clic va au contenu.
- **Agrandie, la fenêtre laisse deux pixels à une barre des tâches cachée**, sur le seul bord où elle se cache. winit donne tout l'écran au contenu, et Windows ne la fait alors plus remonter. L'écouteur laisse winit répondre, puis retire ces deux pixels, le même nombre que Terminal. Sans barre cachée, rien ne change.
- **Le coin reste à la croix.** Avec une barre cachée en haut ou à droite, ces deux pixels sont hors du contenu, mais les nôtres y répondent encore : la croix, Agrandir et le vide de la barre. Si la barre des tâches remonte sous la souris, elle passe devant, comme pour les autres fenêtres.
- **Le réglage peut changer pendant que la fenêtre est agrandie** : Windows annonce que la place du bureau a changé, et la fenêtre recompte son contenu juste après.

**Écarté.**

- Le déplacement et le redimensionnement demandés par egui : ni les dispositions de Windows, ni le double clic, ni le clic droit de la barre.
- Étendre le cadre de Windows dans le contenu, ou une fenêtre transparente : Windows peut alors dessiner ses boutons dans le contenu, et l'image traîne derrière la fenêtre pendant un redimensionnement (note de winit).
- Recalculer nous-mêmes la place du contenu : winit le fait déjà.

**Contrôlé dans une vraie fenêtre**, par l'essai `bureau`, chez GitHub seulement : un vrai clic droit sur la barre de Windows, puis sur la nôtre, ouvre un menu près de la souris, et aucun à côté de la barre. La barre des tâches est cachée pendant que la fenêtre est agrandie, puis remise : le contenu laisse le bord, puis le reprend. Si la machine n'en cache pas, l'essai le dit et passe. Il dit aussi où est la barre quand la souris est au bord, sans en faire une faute. Une barre en haut, à gauche ou à droite n'est essayée qu'avec des fenêtres jamais montrées.

**Ce qu'on y perd.**

- Windows garde la première ligne de la fenêtre pour son contour, translucide, et notre contenu commence juste dessous. Mesuré sur Windows Server 2022 et 2025 : c'est la même ligne, de la même couleur, que sur une fenêtre ordinaire qui a le clavier ; agrandie, il n'y en a plus. Windows 11 n'a pas été mesuré. On n'y touche pas : l'enlever ou la teinter nous éloignerait des autres fenêtres. Sur 2022, sans le clavier, notre fenêtre n'a plus de contour, alors qu'une fenêtre ordinaire en garde un. L'essai `bureau` compare les deux contours en trois points, devant le même fond uni, sur les fenêtres qui ont le clavier, et contrôle que notre contenu commence une ligne sous le haut de la fenêtre. Il ne contrôle ni la fenêtre sans le clavier, ni les autres versions de Windows.
- Windows ne dit plus que la souris est sur Agrandir : la barre le demande à l'écouteur. Un lecteur d'écran, lui, passe par le bouton d'egui, comme pour les autres.
- Un double clic réglé dans Windows plus lent qu'une demi-seconde peut encore agrandir la fenêtre après la fermeture d'un onglet.
- Du code `unsafe` de plus, tenu dans un seul fichier.
