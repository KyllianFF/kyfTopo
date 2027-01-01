# 28. Présenter un schéma

**Statut :** accepté, 1er janvier 2027.

**Décision.** « Présenter » montre **sa propre session, verrouillée**, à la place de toute la fenêtre. Elle partage le plan déjà calculé du schéma ouvert, mais pas sa vue, ni son choix, ni son historique. Rien de ce qui se fait en présentant ne peut donc toucher au schéma, et il n'y a rien à rendre en sortant : la page, le zoom et le choix n'ont pas bougé.

**Seules les touches de la présentation sont lues.** L'image de la présentation remplace celle du plan avant que les raccourcis soient écoutés. Un raccourci ajouté plus tard n'y entre pas par mégarde.

**Les adresses se masquent dans le document, pas à l'affichage.** La page est recalculée depuis un schéma sans adresses, par le même masque que l'export. Le plan, les bulles, la légende et le lecteur d'écran n'ont alors rien à cacher. Une adresse MAC s'efface dans ses écritures courantes. D'un seul tenant, elle ressemble à un mot ou à un numéro : elle se reconnaît si elle mêle lettres et chiffres, commence comme celles d'un fabricant courant ou suit « MAC ». Dans le doute, elle s'efface. Un export, lui, garde les adresses MAC. Le bouton ne s'enclenche que quand la page masquée est à l'écran.

**Le disque continue, la parole attend.** L'enregistrement et les copies de reprise ne s'arrêtent pas. Les messages et les questions viennent à la sortie. Un fichier déposé sur la fenêtre s'ouvre à la sortie, comme celui d'un second lancement. Une seule phrase se montre : le fichier a changé ailleurs. Relu sans question, le schéma se cadre de nouveau en entier : rien ne serait peut-être plus à l'écran. Masquer ne change pas le cadrage. Fermer la fenêtre quitte d'abord la présentation.

**Le plein écran passe par les commandes de fenêtre d'egui**, sur l'écran où elle est. Une fenêtre agrandie est d'abord rendue à sa taille, sinon elle laisserait la place de la barre des tâches ; elle est agrandie de nouveau à la sortie.

**Écarté.**

- Cacher les barres de l'éditeur : chaque geste et chaque raccourci devrait savoir que l'on présente, et un oubli modifierait le schéma devant un public.
- Une seconde fenêtre pour le public : elle demande de choisir un écran, et deux vues à tenir ensemble.

**Ce qu'on y perd.** Masquer les adresses recalcule la page : un grand schéma met un instant. L'écran peut se mettre en veille, comme pour toute application.
