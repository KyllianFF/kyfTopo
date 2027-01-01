# Journal des changements

Format : [Keep a Changelog](https://keepachangelog.com/fr/1.1.0/). Versions : [SemVer](https://semver.org/lang/fr/).

## [Non publié]

### Ajouté

- Règles du projet, licence et premières décisions.
- Les avis de licence de tout ce que contient le programme Windows, dans `docs/AVIS-DE-LICENCE.txt`. La CI contrôle qu'ils sont à jour.
- Fenêtre d'essai : un schéma d'exemple, les cinq modèles de kyfRev et trois réseaux inventés de 50, 500 et 2 000 équipements ; déplacement, zoom, recherche, thèmes clair et foncé, mesures de fluidité (F12).
- Câbles dessinés comme dans kyfRev : droits, à angle, courbes ou en peigne, coins arrondis, ponts aux croisements, câbles parallèles écartés, agrégats entourés d'une ellipse, une couleur et des tirets par famille de support. Le câble AOC a ses propres tirets : kyfRev le dessine comme le DAC.
- Survol et choix en relief : l'icône se soulève, ses câbles s'épaississent, ses voisins ont un fin liseré, et le reste du plan pâlit au survol. Un câble et un agrégat se survolent aussi.
- Choisir et déplacer : un clic choisit un équipement ou un câble, Ctrl ou Maj en ajoute, glisser dans le vide trace un cadre, Ctrl+A prend tout. Les câbles suivent l'équipement déplacé, qui s'aligne sur la grille et sur ses voisins ; Alt l'en empêche.
- Ajouter un équipement : le catalogue des 52 types (A) se cherche et se range par familles ; on clique une tuile puis le plan, ou on la glisse. Maj pose tout de suite et garde le catalogue ouvert. « / » insère sous le pointeur, S pose un switch et F un pare-feu.
- Poser et relier d'un seul geste : quand un équipement est choisi, « / » puis Ctrl+Entrée pose le nouveau et le relie à lui, avec les deux ports annoncés avant. Tant que Ctrl est tenu, ou au survol de la ligne, un aperçu en tirets montre où il ira. Le suivant se relie au même équipement, et un seul Ctrl+Z retire tout. Entrée pose toujours seul.
- Copier, coller et dupliquer (Ctrl+C, Ctrl+V, Ctrl+D), aussi d'un schéma à l'autre, avec les câbles qui relient les équipements copiés. Les copies n'ont pas les adresses de l'original. Une copie double se pose à une place libre, d'abord à droite, et reste à l'écran.
- Renommer sur place : F2, un double clic, ou la petite barre près de l'équipement choisi. Sur le plan, Tab passe au nom suivant.
- Tirer un câble : « Connecter » (C) en prend un, automatique ou d'un type choisi, puis un clic sur un équipement ouvre la liste de ses ports. Un port est proposé ; un port pris dit vers qui il va ; un port peut aussi s'ajouter. Cliquer ensuite le second équipement prend ce port et ouvre la liste du second : Entrée suffit. La pastille « + » d'un équipement survolé tire un câble de lui, comme « Connecter » dans sa petite barre et son clic droit. Échap repose tout. Au clavier, C puis Entrée reprennent de l'équipement qui vient d'être branché.
- Rebrancher un câble en prenant l'un de ses bouts, dès qu'il est assez grand à l'écran : de loin, un clic prend toujours l'équipement. Près du câble choisi, une petite barre change son type, le coude ou le retire. Elle ne cache jamais ses bouts, et s'écarte des équipements et de leurs noms ; dans une petite fenêtre, elle passe sur deux rangées et en cache le moins possible.
- La barre d'un câble choisi montre le port de ses deux bouts. Un clic sur l'un d'eux ouvre les ports de son équipement : on en change sans refaire le câble, et un seul Ctrl+Z défait. Le type et le tracé restent. Un port libre sans VLAN reprend ceux du port quitté ; sinon, si les VLAN du câble changent, le message le dit. Si le port quitté est dans un agrégat, le nouveau y prend sa place.
- La barre d'un faisceau a un bouton « 2 câbles » : il ouvre la liste de ses ports, une ligne par câble. Chaque bout y change de port. Le nouveau port entre dans l'agrégat, l'ancien en sort, et les VLAN de l'agrégat restent les siens.
- Glisser un bout de câble dans un agrégat, ou hors d'un agrégat, le dit et le nomme.
- Le menu des ports ne coupe plus la barre du câble en deux : elle se cache le temps qu'il reste ouvert. La bulle d'un port pris se pose au-dessus de lui, sans couvrir « Ajouter un port et y brancher ». « 26 ports libres sur 28 » remplace « 26 interfaces libres sur 28 ».
- En petite fenêtre, la barre du câble ne change plus de forme d'un cran de zoom à l'autre pour un gain minime.
- Enregistrer (Ctrl+S) et « Enregistrer sous… » (Ctrl+Maj+S) dans un fichier `.kyftopo`. Ensuite, kyfTopo enregistre tout seul. Entre deux, et pour un schéma sans fichier, un brouillon garde le travail sur ce poste.
- Ouvrir (Ctrl+O) : plusieurs fichiers à la fois, chacun dans son onglet ; ou les déposer sur la fenêtre, ou les donner au lancement. Un fichier qui ne s'ouvre pas dit pourquoi.
- Une barre de titre à nous, sous Windows : l'accueil, les onglets, la recherche, « ··· » et les trois boutons de la fenêtre sur une seule rangée. Le plan y gagne de la place, surtout dans une petite fenêtre. Le vide de la barre déplace la fenêtre, un double clic l'agrandit, un clic droit ouvre le menu de Windows, et Windows propose ses dispositions sur « Agrandir ». Fermer vite plusieurs onglets n'agrandit pas la fenêtre. Pendant une question, la fenêtre se déplace et se réduit encore. Agrandie, elle laisse remonter une barre des tâches qui se cache.
- Les propriétés d'un équipement s'ouvrent dans un tiroir, à droite du plan, ou en bas d'une fenêtre étroite : son nom, sa taille, son adresse de gestion et les adresses de ses ports. Un clic suffit quand il y a la place ; sinon, Alt+Entrée ou le clic droit. Une adresse déjà prise ailleurs est signalée, jamais refusée. Ce qui se tape est gardé avant d'enregistrer, de changer d'onglet ou de fermer.
- L'onglet « Ports » du tiroir : la façade de l'équipement, impairs en haut et pairs en bas comme sur l'appareil, et la liste de ses ports, avec leur mode, leurs VLAN, leur débit et l'autre bout de leur câble, où un clic mène. Une ligne se déplie pour changer le nom du port, son débit, son mode et ses VLAN, le désactiver, ou le retirer s'il est libre ; sinon, la raison est écrite. « Ajouter un port » continue la série des noms. Plusieurs ports cochés se règlent ensemble. Un VLAN que le schéma ne déclare pas est signalé, et se déclare là, avec son nom et sa couleur : un seul Ctrl+Z défait le tout. Les VLAN d'un port d'agrégat s'écrivent sur l'agrégat, et c'est dit. La liste se filtre et reste fluide avec 4 096 ports.
- Ouvrir les propriétés d'un équipement sorti de la vue l'y ramène.
- La page « Paramètres » (Ctrl+virgule, « ··· », ou la roue de l'accueil) : le thème, la taille du texte, les animations, la grille, l'aimantation, la forme des câbles et les étiquettes des nouveaux schémas, le dossier par défaut, le nombre de versions gardées, ce qui se masque d'office à l'export, la liste des raccourcis, la version et les licences. Un champ y cherche un réglage. « ← » ou Échap ramènent au plan, au même endroit et au même zoom. Tout prend effet tout de suite et se garde.
- « Effacer des versions… », dans les paramètres, libère la place des versions précédentes. Il demande d'abord, et laisse à chaque schéma sa dernière version.
- Si ce qui se masque d'office à l'export n'a pas pu être relu, kyfTopo masque tout et le dit, tant que vous n'avez pas choisi. Si c'est le nombre de versions, il n'en efface aucune tout seul. Avec plusieurs fenêtres, le plus grand nombre demandé l'emporte.
- Un réglage que le disque refuse ne se perd pas sans un mot : kyfTopo le dit et réessaie. Choisi juste avant de fermer, il s'écrit même sur un disque lent, sans retenir la fenêtre.
- Sur l'accueil et les pages qui couvrent le plan, le message d'une suppression ne propose plus un « Annuler » qui ne faisait rien. Il le retrouve sur le plan.
- L'écran « Revue » liste les points à vérifier : une adresse en double, des VLAN différents aux deux bouts d'un câble, un équipement dont la panne coupe le réseau. Il prend la place des propriétés, et la leur rend. Choisir un point choisit son câble ou ses équipements, et le plan y va s'ils ne se voient pas. Rien n'est corrigé tout seul, et la liste suit chaque changement. Chaque point a un numéro, et le plan porte les mêmes à côté de ce qui est en cause : un clic sur l'un d'eux choisit son point. Ils ne sortent jamais dans un export. Ce qu'un point choisit se montre avec son nom, même de loin, sans petite barre ni poignées : un clic sur le plan les rend. S'il n'a pas pu vérifier les pannes, il le dit. Au clavier : Haut et Bas, puis Échap. Sous 620 pixels, « Revue » est dans « ··· » et montre un point à la fois.
- Le thème choisi dans « ··· » est gardé d'un lancement à l'autre. « Suivre le thème de Windows » y revient ; c'est le réglage de départ.
- Chercher un équipement : la loupe de la barre de titre, ou Ctrl+F. Le champ s'ouvre dessous, avec l'adresse de chaque équipement trouvé. Échap ou un clic ailleurs le ferme et le vide.
- Un écran d'accueil, au lancement et par le signe de kyfTopo, en haut à gauche : les schémas récents, à épingler et à chercher par nom ou par dossier, et les six modèles. Une demi-seconde sur une ligne montre le schéma sans l'ouvrir, d'après une image gardée sur ce poste : ni le fichier ni le partage ne sont lus.
- L'accueil montre aussi les travaux sans fichier, et ceux que leur fichier n'a pas en entier ou plus du tout. Suppr retire une ligne de la liste sans toucher au fichier, et « Annuler » la rend, où que l'on soit.
- « Versions précédentes… » : les anciens états d'un schéma, gardés sur ce poste. On les regarde sans rien changer, puis on ouvre l'un d'eux à côté ou on y revient ; l'état que l'on quitte est gardé aussi. Elles suivent un fichier retrouvé par « Chercher le fichier… ».
- Dans le menu d'un schéma récent, « Mettre à la Corbeille » envoie le fichier dans celle de Windows, et « Annuler » le rend, pendant dix secondes. « Supprimer pour de bon… » demande d'abord, puis efface le fichier et tout ce que ce poste en garde. Pour un fichier déjà parti, « Effacer ce que ce poste garde… ». Dans le doute, kyfTopo garde les versions et le dit. Seulement sous Windows.
- Des onglets dans la barre de titre : nouveau (Ctrl+N), fermer (Ctrl+W ou clic du milieu), rouvrir (Ctrl+Maj+T), suivant (Ctrl+Tab), et glisser pour les ranger. Ceux qui n'ont pas la place sont dans une liste.
- Chaque onglet dit si quelque chose ne va pas : lecture seule, occupé, introuvable, changé ailleurs, disque plein. Un bandeau l'explique et propose quoi faire.
- En lecture seule, rien ne propose plus de modifier : ni petite barre ni « + » sur un équipement choisi, et « Ajouter », « Connecter », « Annuler » et le clic droit se grisent en disant pourquoi. La barre d'un câble se lit : ses deux ports et son type, et la liste des ports d'un faisceau. Choisir, chercher, copier, lire les propriétés, relire avec « Revue » et exporter restent possibles.
- La fenêtre se ferme sans question : tout est gardé. Elle n'en pose une que si ni le fichier ni le brouillon n'ont pu s'écrire. Un schéma sans fichier revient au lancement suivant.
- Après un arrêt brutal, kyfTopo propose de reprendre le travail, de le voir à côté du fichier, ou de l'écarter. Un travail écarté va dans les versions précédentes.
- Un fichier changé ailleurs demande quoi garder : la vôtre à côté, la vôtre, ou celle du disque. Celle qui n'est pas gardée va dans les versions précédentes.
- Un fichier abîmé propose la dernière version gardée sur ce poste, avec son image. Elle s'ouvre à côté : le fichier ne change pas.
- Copier un schéma chiffré par Windows là où la copie ne le serait pas se demande d'abord.
- La fenêtre peut changer de taille : « Tout voir » recadre le plan tant que la vue et le schéma n'ont pas changé ; sinon le centre reste au centre, au même zoom. L'écran n'est jamais vide.
- « Tout voir » s'approche jusqu'à 200 % d'un petit schéma sur un grand écran.
- Le cadre du clavier entoure l'équipement et son nom, sans barrer le texte.
- Pendant que l'on tire un câble, l'équipement que l'on branche se soulève, celui sous le pointeur aussi, et rien ne pâlit. Une étiquette dit le port de départ (« Départ 1/5 »). En contraste élevé, quatre coins épais entourent l'équipement.
- La liste des ports ne cache plus l'équipement, ni son nom, ni l'autre bout du câble : elle se pose à côté, reliée par un petit trait. S'il n'y a pas la place, le plan glisse juste assez, puis revient, même si la fenêtre a changé de taille entre-temps. Si vous l'avez bougé vous-même, il reste où il est. Dans une petite fenêtre, elle se pose en bas, sur toute la largeur.
- Le port proposé a un bord épais. Le cadre du clavier n'apparaît qu'après une flèche ou Tab, dans la liste comme sur le plan ; Entrée branche dès l'ouverture. Sur l'équipement de départ, il n'entoure que l'étiquette « Départ ».
- Le câble que l'on tire se lit aussi par-dessus un câble déjà là.
- Dans la barre du bas, seul l'outil en main est mis en avant : « Ajouter » n'est plus plein quand on tient « Connecter » ou la main.
- Un bandeau qui arrive ne cache pas un équipement : le plan descend, puis reprend sa place.
- Un schéma vide propose six modèles en image, d'ouvrir un fichier, et les schémas fermés sans fichier.
- Une question venue du disque attend que vous ayez fini d'écrire ou de déplacer. Un brouillon laissé en fermant un onglet se propose quand son fichier s'ouvre.
- Une seule fenêtre : ouvrir un schéma quand kyfTopo tourne déjà l'ajoute à la fenêtre ouverte, qui passe devant ou clignote dans la barre des tâches. Une question en cours passe d'abord.
- La bulle d'un onglet sans fichier permet de l'enregistrer.
- Un modèle ou un exemple s'ouvre dans un nouvel onglet, depuis l'accueil et son menu « ··· », ou depuis un schéma vide, dont il prend la place.
- Supprimer (Suppr), annuler (Ctrl+Z) et rétablir (Ctrl+Y). Une suppression se dit en bas du plan, avec un bouton « Annuler ».
- Le plan se déplace avec la main (H), en tenant Espace, ou avec le bouton du milieu. Le bouton gauche ne le déplace plus.
- Tout au clavier, sauf rebrancher un bout : Tab passe d'un objet à l'autre, Entrée choisit, les flèches déplacent. Clic droit ou touche Menu : le menu de ce qui est choisi.
- Barres d'outils en haut et en bas. Ce qui n'existe pas encore est grisé, à sa place. Dans une petite fenêtre, la vue, la revue, « Présenter » et « Exporter… » passent sous le « ··· » de la barre de titre.
- Un lecteur d'écran trouve chaque équipement visible, et tout ce qu'il a sous le doigt ou le pointeur.
- Le contraste élevé de Windows est suivi.
- Noms posés à côté ou au-dessous des équipements, jamais l'un sur l'autre. Un nom long sans place s'écrit sur deux lignes, sinon coupé au milieu (« Switch du…, étage 2 »), jamais au milieu d'un emoji ; il se complète en s'approchant et se lit en entier au survol. De loin, un nom ou une adresse peut encore attendre qu'on s'approche.
- VLAN écrits sur les câbles, dans la couleur du VLAN : courts de loin, entiers de près. Une seule étiquette pour un agrégat, une par configuration pour des câbles parallèles.
- Ports et débits au bout de chaque câble à partir de 150 %.
- Le survol montre les étiquettes qui attendaient leur place, et une bulle donne la liste entière des VLAN quand elle est abrégée.
- La recherche trouve aussi un équipement par son adresse. Entrée le choisit et lui donne le clavier : les flèches et Suppr agissent sur lui.
- Lecture des schémas de kyfRev (équipements et câbles de la première page), avec le compte de ce qui n'est pas repris.
- Lecture des interfaces, débits, VLAN et adresses d'un schéma, et textes de ses étiquettes comme dans kyfRev : plages d'interfaces, agrégats, câbles parallèles, VLAN en version entière et courte.
- Lecture des dessins draw.io, en clair ou compressés, page par page : équipements reconnus à leur icône, câbles, ports, VLAN et adresses quand le dessin les dit sans doute. Tout ce qui est approché ou laissé est compté, avec sa raison.
- Lecture des dessins Visio (`.vsdx`), avec les mêmes règles et le même compte rendu : équipements reconnus au nom de leur forme, câbles collés ou posés, textes, adresses. Les fichiers avec macros et les anciens `.vsd` sont refusés, avec la marche à suivre. Aucune formule n'est évaluée. Pas encore essayée sur un vrai fichier de Visio.
- « Importer un schéma… », « Ouvrir… », le dépôt sur la fenêtre et le lancement lisent aussi les schémas de kyfRev (`.json`, export « Modèle complet ») : chaque page devient un schéma. Le compte rendu nomme ce qui n'est pas repris : zones, notes, relations, câbles d'une page à une autre, et les informations comme le fabricant, le site ou les adresses MAC, sans jamais montrer leur valeur. Un câble vers un équipement absent est laissé, un support inconnu devient du cuivre, une page en double est réunie à l'autre : le compte rendu le dit.
- « Importer un schéma… » lit les dessins draw.io et Visio : on dépose le fichier ou on le choisit, puis un compte rendu dit ce qui est repris, approché et laissé, avec le type de chaque forme inconnue à confirmer. Rien n'est posé avant « Garder », et le fichier d'origine ne change pas. Un fichier Visio à macros, protégé ou trop ancien dit comment en faire un fichier qui se lit.
- Écriture d'un schéma en dessin draw.io, tel qu'il se voit : icônes, noms, adresses, câbles avec leurs coudes, étiquettes de ports et de VLAN, en clair ou en foncé. Noms et adresses peuvent être masqués, et ce que le schéma cache n'est pas dans le fichier. Pas encore ouvert dans draw.io.
- Écriture d'un schéma en dessin Visio (`.vsdx`), avec les mêmes règles, le même masquage et le même compte rendu : icônes en tracés nets, câbles collés à leurs équipements, étiquettes, légende, en clair ou en foncé. Expérimental : jamais ouvert dans Visio.
- « Affichage » : ce qui s'écrit sur le plan, en trois niveaux (les noms ; les adresses et les VLAN ; tout), et la forme des câbles : droits, à angle ou courbes. Le menu reste ouvert pour comparer, et chaque choix s'annule d'un Ctrl+Z. Un câble réglé à part garde son réglage, et un mélange venu d'un fichier garde sa ligne. Cela change le plan, pas ce que le fichier contient : « Exporter… » le rappelle.
- « Réorganiser » range les équipements choisis : les aligner en ligne, les aligner en colonne, ou les espacer également. Les mêmes lignes sont au clic droit. Un équipement verrouillé ne bouge jamais, et rien ne se pose sur un autre : sinon, rien ne change et une phrase dit pourquoi. Tout s'annule d'un seul Ctrl+Z.
- Une légende sur le plan, à cocher en bas du menu « Affichage » : les supports des câbles du schéma, les VLAN que ses câbles portent, par numéro, et le sens de « T » et « U ». Au-delà de dix VLAN, « et 7 autres » ouvre toute la liste. Elle se plie d'un clic sur son titre, arrive pliée dans une fenêtre étroite, laisse sa place aux propriétés quand il en manque, et « Tout voir » la laisse libre quand il y a la place. Fermée au départ, elle ne change ni le schéma ni son fichier, et s'ouvre aussi en lecture seule. Elle n'est pas dans les exports.
- « Exporter… » écrit le schéma ouvert en `.kyftopo`, en dessin draw.io, en dessin Visio (expérimental), ou en image SVG ou PNG. La fenêtre dit d'abord ce qui change dans ce format, montre l'aperçu et compte les adresses et les noms. « Masquer » les remplace dans tout le fichier, son nom compris (« Équipement 3 », « Adresse 2 »), quelle que soit la façon de les écrire, et la fenêtre dit d'abord ce qui y ressemble encore : un nom trop court, une partie de nom même collée à un mot, un long nombre, un début d'adresse. Les adresses viennent en premier, et toute la liste s'ouvre. Sous les cases, une phrase dit ce qui reste lisible : le titre, le nom du fichier, les noms de ports et de VLAN, les numéros de VLAN. Le schéma, son fichier et l'historique ne changent pas. Le fichier d'un schéma ouvert ou que l'on peut rouvrir, ou le dessin d'où il vient, ne se remplace jamais. Une image montre tout le plan à 100 %, sur un fond clair, comme à l'écran ou transparent, et l'aperçu est l'image elle-même. La fenêtre dit sa taille, si elle a été réduite, et ce qui n'y est pas, noms coupés compris ; une grande image se prépare sans rien figer et s'abandonne. Le PDF, le cartouche et la légende viendront plus tard.
- Textes lus nettoyés : une seule espace entre deux mots, ni signe invisible ni changement de sens d'écriture.
- Rendu d'un schéma en SVG et en PNG : le plan entier à 100 %, en clair, dans un autre thème ou sans fond. Le SVG garde ses textes et joint ses polices ; le PNG a deux pixels pour un, 8 000 de côté au plus. Noms et adresses se masquent avant le dessin, et le fichier n'a ni titre, ni date, ni lien.
- Suivre un VLAN : le menu « Physique » liste les VLAN du schéma. Le plan pâlit là où le VLAN choisi ne passe pas, et un câble où il n'est que d'un côté le dit. Un bandeau mène au précédent et au suivant, et les images exportées suivent la vue. Un port coupé ou un VLAN natif différent se dit aussi.
- Le format `.kyftopo` accepte plusieurs pages : un équipement peut être sur plusieurs, avec une place sur chacune, et un câble y a son propre tracé. Un schéma d'une seule page s'écrit comme avant ; à partir de deux, une version plus ancienne l'ouvre en lecture seule.
- Un schéma de plusieurs pages s'ouvre pour l'instant en lecture seule, sur sa première page. Un bandeau et l'export disent combien il en a, même s'il vient d'une version plus récente. Le fichier ne change pas.
- `docs/format` annonce les champs à venir : zones, notes, images, relations et informations détaillées.
- Le format `.kyftopo` accepte des zones, des textes, des formes, des images et des relations entre équipements. kyfTopo les garde sans les montrer encore. Un schéma qui a des relations s'ouvre en lecture seule pour l'instant.
- Un export dit quand des zones, des notes ou des relations n'y sont pas. Masqué, il remplace aussi les noms et les adresses écrits dedans, et n'emporte pas les images.
- Le format `.kyftopo` garde les détails des équipements, des ports, des câbles et des VLAN, la description du schéma et les points de la Revue ignorés. Rien ne les montre encore.
- Masquer les noms ou les adresses à l'export vaut aussi pour ces détails.
- `kyftopo.exe` a son icône, sa version et son manifeste ; la fenêtre et la barre des tâches montrent la même icône.
- Un câble choisi s'ouvre dans le tiroir : ses deux bouts, ses VLAN, son support, son débit et son tracé.
- Deux câbles ou plus entre les deux mêmes équipements se réunissent en agrégat, depuis le plan, le clic droit ou les ports. L'agrégat dit comment il se négocie : LACP actif, LACP passif ou statique. Un port qui change de VLAN en y entrant est annoncé.
- L'onglet « Ports » montre les agrégats : leur nom et leurs ports se changent, et ils se défont.
- « VLAN du schéma… » : déclarer, nommer, colorer et retirer les VLAN, depuis un câble ou un port. Ceux qu'un câble porte sans être déclarés y sont listés, et se déclarent d'un geste.
- « Voir où il passe », dans « VLAN du schéma… », montre un VLAN sur le plan ; le menu des vues ouvre cette liste. Le VLAN voix y compte.
- « Présenter » (touche P) montre le plan seul, en plein écran, page après page. Échap rend la fenêtre comme avant. Pendant ce temps rien ne se modifie, et l'enregistrement continue.
- En présentant, « Masquer les adresses » retire du plan les adresses IP et MAC, dans leurs écritures courantes. La barre s'efface après trois secondes. Les messages, les questions et les fichiers déposés attendent la sortie. Un schéma changé ailleurs et relu se cadre de nouveau en entier.

### Corrigé

- « Annuler » pendant que l'on renomme un équipement ne défait que ce nom, même vidé. Si rien n'y a changé, le clic défait le pas d'avant, comme dans les propriétés. Coller un texte énorme dans une recherche ne fige plus la fenêtre.
- En agrandissant la fenêtre, la partie découverte a la couleur du plan au lieu de rester noire.
- Quand la largeur de la fenêtre change la longueur de la barre du bas, celle-ci est au milieu dès la première image, et y reste.
- Câbles en tirets : les ponts et les coins ne sont plus coupés, et deux câbles superposés ont les mêmes tirets.
- Un câble en tirets ou en points va jusqu'à l'équipement, comme un câble plein. Il s'arrêtait jusqu'à 24 pixels avant, à 200 %, et ne se voyait parfois plus du tout entre deux équipements très proches. À l'écran, en SVG et en PNG.
- À l'accueil, une ligne ne change plus de place sous la souris : la liste se range quand elle en sort. Appuyer sur une ligne et relâcher sur une autre n'ouvre rien, un double clic ne traverse plus un menu, un message ou une question (sur « Supprimer pour de bon… », il pouvait y répondre), et le clavier ne passe plus à la ligne voisine quand la sienne s'en va d'elle-même.
- Un onglet rouvert ou repris dont le fichier est déjà ouvert dans un autre onglet le laisse à celui-ci et devient « A (reprise) ». Le message dit que son brouillon est gardé, quand il l'est, et propose « Enregistrer sous… » au lieu de demander un autre nom.
- Une question dont une réponse efface, remplace ou jette quelque chose, ou enregistre sans protection, ne répond à aucun clic pendant sa première demi-seconde, le temps de la lire : un clic fait ailleurs quand elle arrive ne fait plus rien.
- Un geste rapide n'est plus perdu quand l'image est lente à venir : un double clic pour renommer, une tuile tirée du catalogue.
- Ctrl+V colle aussi quand le presse-papiers n'a ni texte ni image.
- Dans « Exporter… », un lecteur d'écran peut choisir un format placé plus haut dans la liste.
- Un dessin draw.io ou Visio repris n'a plus de « ? » à la place des ports qu'il ne nomme pas.
- En contraste élevé, un texte choisi dans un champ se lit.
- À l'accueil, garder Entrée ou Espace enfoncée sur « Supprimer pour de bon… » n'ouvre plus le fichier et ne retarde plus la question. Rien n'était supprimé.
- À l'accueil, l'aperçu d'un schéma fermé juste après un changement a ses câbles à leur place. Ils restaient là où ils étaient avant.
- « Connecter » dit qu'un câble entre dans un agrégat : le menu des ports écrit le nom de l'agrégat sous le port, au lieu de « libre », et le message le répète (« Câble branché : il entre dans l'agrégat Po1. »). Le câble en prenait les VLAN sans que rien ne le dise.
- La première ligne du menu « ··· », qui dit où en est le fichier, se lit en entier, sur deux lignes s'il le faut.
- La recherche ouverte, Échap la ferme d'abord, même si le clavier en est sorti, sauf si l'on écrit dans les propriétés. Il pouvait désélectionner, reposer le câble ou fermer le catalogue à sa place.
- Après « Tout voir », réduire la fenêtre recadre encore le plan quand un câble a été posé entre-temps.
- L'étiquette « Départ » d'un câble en main ne couvre plus les VLAN écrits sur les câbles voisins.
- Dans le filtre des ports, Ctrl+Y remet ce que Ctrl+Z vient d'y défaire. S'il est vide et n'a rien à remettre, Ctrl+Y rétablit le dernier changement du schéma.
- À l'accueil, le cadre du clavier s'en va au premier clic. Une touche le ramène, au même endroit.
- En contraste élevé, le cadre de plusieurs équipements choisis ne passe plus sur leur nom.
- Exporter en masquant les noms ou les adresses masque aussi ceux des pages que l'on ne voit pas.
- Un équipement posé, relié, collé ou dupliqué ne recouvre plus un autre équipement ni son nom : il va à la place libre la plus proche, et la vue le suit si l'écran est plein.
- Revue : un double clic sur un numéro du plan n'ouvre plus le nom d'un équipement voisin, et le plan se déplace aussi en partant d'un numéro.

### Sécurité

- kyfTopo ne charge les bibliothèques demandées par leur nom que depuis le dossier système de Windows : une DLL posée à côté d'un schéma reçu ne peut plus être prise à leur place. Il n'a plus besoin de `VCRUNTIME140.dll`.
