# 28. Présenter un schéma

**Statut :** accepté, 1er janvier 2027.

**Décision.** « Présenter » montre **sa propre session, verrouillée**, à la place de toute la fenêtre. Elle partage le plan déjà calculé du schéma ouvert, mais pas sa vue, ni son choix, ni son historique. Rien de ce qui se fait en présentant ne peut donc toucher au schéma, et il n'y a rien à rendre en sortant : la page, le zoom et le choix n'ont pas bougé.

**Seules les touches de la présentation sont lues.** L'image de la présentation remplace celle du plan avant que les raccourcis soient écoutés. Un raccourci ajouté plus tard n'y entre pas par mégarde.

**Les adresses se masquent dans le document, pas à l'affichage.** La page est recalculée depuis un schéma sans adresses, par le même masque que l'export. Le plan, les bulles, la légende et le lecteur d'écran n'ont alors rien à cacher. Une adresse MAC s'efface dans ses écritures courantes. D'un seul tenant, elle ressemble à un mot ou à un numéro : elle se reconnaît si elle mêle lettres et chiffres, commence comme celles d'un fabricant courant ou a « MAC » près d'elle. Coupée par un retour à la ligne, ou avec des séparateurs mêlés, elle se masque aussi ; si elle n'a que des chiffres et aucun indice, un export l'annonce et une présentation l'efface, sauf si l'une de ses lignes se lit comme une date ou comme une suite de VLAN annoncée. Il en va de même pour un morceau d'adresse (« 3c:5a:b4 »). Un export les reconnaît de la même façon, et les remplace. Le bouton ne s'enclenche que quand la page masquée est à l'écran.

**Un indice ne sert qu'une fois, et pour sa ligne.** « MAC », « BSSID » et les autres désignent une seule adresse : la première qui les suit sur leur ligne, sinon celle qui les précède de peu. Un indice qui ferme une parenthèse ou une phrase regarde d'abord derrière lui. La ligne d'après se lit seule : sous « Filtrage MAC », « VLAN 10 20 30 40 50 60 » reste, et une adresse se masque à sa propre forme. Douze chiffres au début de cette ligne sont un doute : un export l'annonce, une présentation l'efface. Une adresse MAC ou IP coupée par un retour à la ligne, préfixe et masque compris, est une seule adresse : son remplaçant se pose où elle commence. « 7.2. », puis « 4.1 », est plutôt une version : c'est un doute aussi. De même quand le retour coupe un nombre en deux : « 192.168.1 », puis « 0.5 ». « 10.10.20 » est une date, sauf si un point puis un nombre à la ligne la suivent. Aucun retour à la ligne ne disparaît, et une ligne où rien n'est masqué ne change pas.

**Une suite de VLAN ou de ports n'est pas une adresse MAC.** « VLAN 10 20 30 40 50 60 » et « Ports 01-02-03-04-05-06 » restent : leurs nombres montent, et un mot les annonce, ou des espaces séparent au moins six nombres. Une suite finit avec sa ligne : elle ne protège pas la suivante. Des numéros de baie (« A1 A2 B1 »), des dates et des heures restent aussi, sauf si un indice les désigne. Tout le reste est un doute, et un doute se masque, car une fuite est pire qu'un mot masqué en trop : une suite en désordre, qui commence par zéro, séparée par des points ou des deux-points, suivie d'un mot comme « de » qui en ferait six paires, ou quatre à cinq nombres à tirets d'écarts inégaux (« vlan-10-20-35-40 » peut être une adresse IP). Une seule exception : douze chiffres sans séparateur, que rien ne désigne comme une adresse, restent lisibles. Ils ressemblent trop à un numéro de client, à une date ou à un téléphone ; si le schéma a cette adresse sur un port, ils se masquent.

**Le disque continue, la parole attend.** L'enregistrement et les copies de reprise ne s'arrêtent pas. Les messages et les questions viennent à la sortie. Un fichier déposé sur la fenêtre s'ouvre à la sortie, comme celui d'un second lancement. Une seule phrase se montre : le fichier a changé ailleurs. Relu sans question, le schéma garde la vue choisie tant que le milieu d'un équipement s'y voit ; sinon, il se cadre de nouveau en entier. Masquer ne change pas le cadrage. Fermer la fenêtre quitte d'abord la présentation.

**Le plein écran passe par les commandes de fenêtre d'egui**, sur l'écran où elle est. Une fenêtre agrandie est d'abord rendue à sa taille, sinon elle laisserait la place de la barre des tâches ; elle est agrandie de nouveau à la sortie.

**Écarté.**

- Cacher les barres de l'éditeur : chaque geste et chaque raccourci devrait savoir que l'on présente, et un oubli modifierait le schéma devant un public.
- Une seconde fenêtre pour le public : elle demande de choisir un écran, et deux vues à tenir ensemble.

**Ce qu'on y perd.** Masquer les adresses recalcule la page : un grand schéma met un instant. L'écran peut se mettre en veille, comme pour toute application.
