# Journal des changements

Format : [Keep a Changelog](https://keepachangelog.com/fr/1.1.0/). Versions : [SemVer](https://semver.org/lang/fr/).

## [Non publié]

### Ajouté

- Règles du projet, licence et premières décisions.
- Fenêtre d'essai : un schéma d'exemple, les cinq modèles de kyfRev et trois réseaux inventés de 50, 500 et 2 000 équipements ; déplacement, zoom, recherche, thèmes clair et foncé, mesures de fluidité (F12).
- Câbles dessinés comme dans kyfRev : droits, à angle, courbes ou en peigne, coins arrondis, ponts aux croisements, câbles parallèles écartés, agrégats entourés d'une ellipse, une couleur et des tirets par famille de support.
- Survol et choix en relief : l'icône se soulève, ses câbles s'épaississent, ses voisins ont un fin liseré, et le reste du plan pâlit au survol. Un câble et un agrégat se survolent aussi.
- Choisir et déplacer : un clic choisit un équipement ou un câble, Ctrl ou Maj en ajoute, glisser dans le vide trace un cadre, Ctrl+A prend tout. Les câbles suivent l'équipement déplacé, qui s'aligne sur la grille et sur ses voisins ; Alt l'en empêche.
- Supprimer (Suppr), annuler (Ctrl+Z) et rétablir (Ctrl+Y). Une suppression se dit en bas du plan, avec un bouton « Annuler ».
- Le plan se déplace avec la main (H), en tenant Espace, ou avec le bouton du milieu. Le bouton gauche ne le déplace plus.
- Tout au clavier : Tab passe d'un objet à l'autre, Entrée choisit, les flèches déplacent. Clic droit ou touche Menu : le menu de ce qui est choisi.
- Barres d'outils en haut et en bas. Ce qui n'existe pas encore est grisé, à sa place. Dans une petite fenêtre, une partie passe sous « ··· ».
- Changer de schéma garde ses modifications tant que kyfTopo est ouvert. Rien ne s'enregistre encore : à la fermeture, une question prévient de ce qui serait perdu.
- Le contraste élevé de Windows est suivi.
- Noms posés à côté ou au-dessous des équipements, jamais l'un sur l'autre ; un nom ou une adresse sans place attend qu'on s'approche.
- VLAN écrits sur les câbles, dans la couleur du VLAN : courts de loin, entiers de près. Une seule étiquette pour un agrégat, une par configuration pour des câbles parallèles.
- Ports et débits au bout de chaque câble à partir de 150 %.
- Le survol montre les étiquettes qui attendaient leur place, et une bulle donne la liste entière des VLAN quand elle est abrégée.
- La recherche trouve aussi un équipement par son adresse. Entrée le choisit et lui donne le clavier : les flèches et Suppr agissent sur lui.
- Lecture des schémas de kyfRev (équipements et câbles de la première page), avec le compte de ce qui n'est pas repris.
- Lecture des interfaces, débits, VLAN et adresses d'un schéma, et textes de ses étiquettes comme dans kyfRev : plages d'interfaces, agrégats, câbles parallèles, VLAN en version entière et courte.
- Textes lus nettoyés : une seule espace entre deux mots, ni signe invisible ni changement de sens d'écriture.
- Rendu d'un schéma en SVG et en PNG.

### Corrigé

- En agrandissant la fenêtre, la partie découverte a la couleur du plan au lieu de rester noire.
- Câbles en tirets : les ponts et les coins ne sont plus coupés, et deux câbles superposés ont les mêmes tirets.
