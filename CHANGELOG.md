# Journal des changements

Format : [Keep a Changelog](https://keepachangelog.com/fr/1.1.0/). Versions : [SemVer](https://semver.org/lang/fr/).

## [Non publié]

### Ajouté

- Règles du projet, licence et premières décisions.
- Fenêtre d'essai : un schéma d'exemple, les cinq modèles de kyfRev et trois réseaux inventés de 50, 500 et 2 000 équipements ; déplacement, zoom, recherche, thèmes clair et foncé, mesures de fluidité (F12).
- Câbles dessinés comme dans kyfRev : droits, à angle, courbes ou en peigne, coins arrondis, ponts aux croisements, câbles parallèles écartés, agrégats entourés d'une ellipse, une couleur et des tirets par famille de support. Le câble AOC a ses propres tirets : kyfRev le dessine comme le DAC.
- Survol et choix en relief : l'icône se soulève, ses câbles s'épaississent, ses voisins ont un fin liseré, et le reste du plan pâlit au survol. Un câble et un agrégat se survolent aussi.
- Choisir et déplacer : un clic choisit un équipement ou un câble, Ctrl ou Maj en ajoute, glisser dans le vide trace un cadre, Ctrl+A prend tout. Les câbles suivent l'équipement déplacé, qui s'aligne sur la grille et sur ses voisins ; Alt l'en empêche.
- Ajouter un équipement : le catalogue des 52 types (A) se cherche et se range par familles ; on clique une tuile puis le plan, ou on la glisse. Maj pose tout de suite et garde le catalogue ouvert. « / » insère sous le pointeur, S pose un switch et F un pare-feu.
- Copier, coller et dupliquer (Ctrl+C, Ctrl+V, Ctrl+D), aussi d'un schéma à l'autre, avec les câbles qui relient les équipements copiés. Les copies n'ont pas les adresses de l'original.
- Renommer sur place : F2, un double clic, ou la petite barre près de l'équipement choisi. Sur le plan, Tab passe au nom suivant.
- Tirer un câble : « Connecter » (C) en prend un, automatique ou d'un type choisi, puis un clic sur un équipement ouvre la liste de ses ports. Un port est proposé ; un port pris dit vers qui il va ; un port peut aussi s'ajouter. La pastille « + » d'un équipement survolé tire un câble de lui, comme « Connecter » dans sa petite barre et son clic droit. Échap repose tout. Au clavier, C puis Entrée reprennent de l'équipement qui vient d'être branché.
- Rebrancher un câble en prenant l'un de ses bouts, dès qu'il est assez grand à l'écran : de loin, un clic prend toujours l'équipement. Près du câble choisi, une petite barre change son type, le coude ou le retire ; elle s'écarte pour ne cacher ni ses bouts ni un nom.
- Un « Schéma vide » dans la liste, pour partir de zéro.
- Supprimer (Suppr), annuler (Ctrl+Z) et rétablir (Ctrl+Y). Une suppression se dit en bas du plan, avec un bouton « Annuler ».
- Le plan se déplace avec la main (H), en tenant Espace, ou avec le bouton du milieu. Le bouton gauche ne le déplace plus.
- Tout au clavier, sauf rebrancher un bout : Tab passe d'un objet à l'autre, Entrée choisit, les flèches déplacent. Clic droit ou touche Menu : le menu de ce qui est choisi.
- Barres d'outils en haut et en bas. Ce qui n'existe pas encore est grisé, à sa place. Dans une petite fenêtre, une partie passe sous « ··· ».
- Changer de schéma garde ses modifications tant que kyfTopo est ouvert. Rien ne s'enregistre encore : à la fermeture, une question prévient de ce qui serait perdu.
- Un lecteur d'écran trouve chaque équipement visible, et tout ce qu'il a sous le doigt ou le pointeur.
- Le contraste élevé de Windows est suivi.
- Noms posés à côté ou au-dessous des équipements, jamais l'un sur l'autre ; un nom ou une adresse sans place attend qu'on s'approche.
- VLAN écrits sur les câbles, dans la couleur du VLAN : courts de loin, entiers de près. Une seule étiquette pour un agrégat, une par configuration pour des câbles parallèles.
- Ports et débits au bout de chaque câble à partir de 150 %.
- Le survol montre les étiquettes qui attendaient leur place, et une bulle donne la liste entière des VLAN quand elle est abrégée.
- La recherche trouve aussi un équipement par son adresse. Entrée le choisit et lui donne le clavier : les flèches et Suppr agissent sur lui.
- Lecture des schémas de kyfRev (équipements et câbles de la première page), avec le compte de ce qui n'est pas repris.
- Lecture des interfaces, débits, VLAN et adresses d'un schéma, et textes de ses étiquettes comme dans kyfRev : plages d'interfaces, agrégats, câbles parallèles, VLAN en version entière et courte.
- Lecture des dessins draw.io, en clair ou compressés, page par page : équipements reconnus à leur icône, câbles, ports, VLAN et adresses quand le dessin les dit sans doute. Tout ce qui est approché ou laissé est compté, avec sa raison. Aucun écran ne s'en sert encore.
- Lecture des dessins Visio (`.vsdx`), avec les mêmes règles et le même compte rendu : équipements reconnus au nom de leur forme, câbles collés ou posés, textes, adresses. Les fichiers avec macros et les anciens `.vsd` sont refusés, avec la marche à suivre. Aucune formule n'est évaluée. Pas encore essayée sur un vrai fichier de Visio, et aucun écran ne s'en sert.
- Écriture d'un schéma en dessin draw.io, tel qu'il se voit : icônes, noms, adresses, câbles avec leurs coudes, étiquettes de ports et de VLAN, en clair ou en foncé. Noms et adresses peuvent être masqués, et ce que le schéma cache n'est pas dans le fichier. Aucun écran ne s'en sert encore.
- Écriture d'un schéma en dessin Visio (`.vsdx`), avec les mêmes règles, le même masquage et le même compte rendu : icônes en tracés nets, câbles collés à leurs équipements, étiquettes, légende, en clair ou en foncé. Expérimental : jamais ouvert dans Visio, et aucun écran ne s'en sert.
- Textes lus nettoyés : une seule espace entre deux mots, ni signe invisible ni changement de sens d'écriture.
- Rendu d'un schéma en SVG et en PNG.

### Corrigé

- En agrandissant la fenêtre, la partie découverte a la couleur du plan au lieu de rester noire.
- Câbles en tirets : les ponts et les coins ne sont plus coupés, et deux câbles superposés ont les mêmes tirets.
- Un geste rapide n'est plus perdu quand l'image est lente à venir : un double clic pour renommer, une tuile tirée du catalogue.
- Ctrl+V colle aussi quand le presse-papiers n'a ni texte ni image.
