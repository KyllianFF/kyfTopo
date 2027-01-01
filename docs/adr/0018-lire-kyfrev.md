# 18. Lire un schéma de kyfRev : toutes ses pages, et dire le reste

**Statut :** accepté, 31 décembre 2026. « Importer un schéma… » s'en sert.

**Décision.** Un schéma de kyfRev (`.json`) passe par le même écran que draw.io et Visio : même compte rendu, mêmes brouillons, fichier d'origine jamais changé. `kyf_exchange::kyfrev::read_with` lit les formats 1 à 4 et rend une page par schéma. `read`, qui ne lit que la première page, reste pour les modèles et les témoins.

**D'où vient le fichier.** Dans kyfRev, l'export d'un schéma propose « Modèle complet », un `.json` à réimporter. C'est aussi le format des fichiers du dossier `schemas` d'un coffre non chiffré.

**Une page, un schéma.** Un équipement dessiné sur plusieurs pages est repris sur chacune, avec le même identifiant et sa place d'ici. Un câble n'est repris que sur les pages où ses deux bouts sont dessinés, avec le tracé de cette page ; ailleurs, son port reste marqué pris. Un câble sans page en commun est laissé et compté.

**Le titre.** Celui du schéma, et non le nom du fichier : dans un coffre, le fichier n'a pour nom qu'un identifiant. Sans titre, le nom du fichier sert.

**Rien ne se perd en silence.** Chaque manque a sa phrase et son nombre. Une seconde lecture, sans rien garder en mémoire que des comptes, relève les informations remplies que kyfTopo ne porte pas (fabricant, site, adresses MAC…). Leurs noms se disent, jamais leurs valeurs. Une information que ce programme ne connaît pas se dit « autre information », à tous les étages : sur une page, un bout de câble, un point ou une adresse comme sur un équipement. Un mot inconnu (un support, un trait, un rôle) prend la valeur habituelle, comme dans kyfRev, et se compte.

**Ce qui se tait, exprès.** Ce que kyfRev écrit d'office, comme le statut « actif ». Les identifiants. Ce qui sert à refaire un nom déjà repris : le membre, le numéro, l'origine et le « nom automatique » d'un port, les groupes de ports d'un équipement. Les choix d'affichage de ce qui est compté pour lui-même : noms de câbles, notes, zones, flux. La place d'un renvoi, dont le câble est compté. L'épingle de l'accueil, et la vue d'ouverture, dont seuls les choix d'étiquettes comptent. Ce que kyfRev ignore aussi : un champ d'un autre format que celui du fichier, les VLAN tagués d'un port en mode accès. Le contenu d'une zone, d'une note, d'une relation ou d'un modèle : ils sont laissés et comptés en entier.

**LACP.** Un agrégat que le fichier dit en LACP l'est ici aussi, actif ou passif. S'il ne dit pas lequel, il est actif, comme quand on choisit « LACP » pour un nouvel agrégat : entre deux bouts passifs, rien ne se négocierait. « statique » est ce que kyfRev écrit d'office : ce n'est pas un choix, et l'agrégat reste « Non précisé ». Le compte rendu dit les deux, avec leur nombre : ce que l'on a noté à la place du fichier se vérifie. Un mot inconnu laisse aussi l'agrégat « Non précisé », et se compte ; « lacp » avec un sens illisible reste du LACP, noté actif.

**Un schéma qui ne se tient pas.** Un câble sans ses deux équipements est laissé, comme au format 1 : le reste du schéma vaut mieux qu'un refus. Une page au même identifiant qu'une autre est réunie à elle, comme dans kyfRev ; un objet d'une page inconnue va sur la première. Rien ne cite un câble ni un agrégat : sans identifiant valable, il est laissé et compté. Un équipement sans identifiant, que ses câbles ne peuvent pas nommer, fait refuser le fichier ; au format 1, où kyfRev l'accepte, il en reçoit un. Deux équipements au même identifiant font toujours refuser le fichier ; deux câbles ou deux agrégats aussi, s'ils sont repris dans le même schéma. Un VLAN au nom ou à la couleur illisible est repris sans ; il n'est laissé que s'il n'a pas de numéro.

**Un autre JSON.** Un fichier dont les champs n'ont pas la forme attendue n'est « abîmé » que s'il annonce un format de kyfRev et porte des équipements. Sinon, ce n'est pas un schéma.

**Bornes.** 32 Mo, 200 pages, 20 000 équipements et 20 000 câbles posés toutes pages réunies, et 64 Mo pour tous les schémas ensemble : un petit fichier peut poser chaque équipement sur chaque page. Rien n'est copié au-delà : une copie coupée garde la place de ce qu'elle a perdu, et 11 Mo de fichier en prenaient 8 000. Un format plus récent que 4 est refusé, avec la marche à suivre.

**À revoir** quand un document portera des pages, des zones ou des textes, et quand kyfRev passera au format 5.
