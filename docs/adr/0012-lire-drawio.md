# 12. Lire un dessin draw.io : reprendre ce qui est sûr, dire le reste

**Statut :** accepté, 31 décembre 2026. Revu le 1er janvier 2027 : un dessin donne un seul schéma, avec toutes ses pages. « Importer un schéma… » s'en sert.

**Décision.** `kyf_exchange::drawio` lit un fichier `.drawio` ou `.xml` en mémoire et en fait un schéma. Un dessin ne dit pas ce qu'est un réseau ; il le montre. Le lecteur ne reprend donc que ce qui ne laisse pas de doute, et range tout le reste dans un compte rendu : **repris, approché, laissé**, avec la raison et les objets concernés. Un câble n'est jamais complété.

**Un dessin, un schéma.** Chaque page du dessin est une page du schéma. Un équipement de draw.io n'est que sur une page : deux formes du même nom sur deux pages restent deux équipements, et rien ne les réunit. Un même numéro de VLAN ne fait qu'un VLAN : parmi les pages gardées, le premier nom sert et les autres sont comptés. Rien de ce que seule une page décochée dit n'entre dans le schéma ni dans le compte rendu : ni un nom ou une couleur de VLAN, ni la forme habituelle des câbles, qui se décide d'après les câbles gardés. Dans le compte rendu, chaque page se coche ; voir la décision 18.

**Ce qui devient une zone ou un texte.** Un cadre, et un rectangle droit, sans câble, qui entoure au moins un équipement, sont des zones. Un texte posé à part est une note, avec ses lignes. Une forme tournée, une ellipse, une image, un dessin qui n'entoure rien : laissés et comptés.

**Ce qui devient un équipement**

- Une icône d'une bibliothèque connue (Cisco, réseau, baies, grands nuages, images de draw.io). Une icône de matériel inconnue donne le type générique ; elle est comptée, avec le type que son nom ou son étiquette propose, s'il y en a un.
- Une forme simple où un câble est relié : au bout d'un câble, un rectangle est un équipement. Sans câble, c'est un dessin.
- Un cadre qui ne contient que des ports.

Une icône qui en contient d'autres, sans câble à elle, est un cadre : une baie, un site.

**Ce qui se lit dans un texte.** Une ligne entière, ou rien : une adresse, un port (`Gi1/0/24`), des VLAN (« Trunk 10,20 natif 99 »), un support et un débit (« Fibre 10G »). « Bureau 12 » reste un texte. Un port ne se lit qu'au bout d'un câble, jamais au milieu : rien ne dirait à qui il est.

**Choix faits au plus prudent**

| Cas | Choix |
|---|---|
| Bout de câble posé sans être collé | Relié si une seule forme est dessous ou à moins de 5 unités. Dit « approché » |
| Câble collé à un groupe | Relié à son équipement, s'il n'y en a qu'un. Dit « approché » |
| Formes et calques cachés | Laissés et comptés |
| Groupes repliés | Leur contenu est repris, déplié |
| « Fibre » sans dire laquelle | Multimode, comme kyfRev. Dit « approché » |
| VLAN écrit sur un câble sans nom de port | Un port sans nom le porte, à chaque bout. Le plan ne l'écrit pas : un « ? » n'y reste que pour porter un débit, ou pour garder son rang dans une pile dont un autre port a un nom |
| Deux câbles au même port | Un seul port, partagé |
| Une page abîmée | Elle est laissée et nommée, et les autres sont reprises. Si aucune ne se lit, le fichier est refusé |
| Schéma que kyfRev joint à son export draw.io | Laissé et compté : c'est le dessin qui se lit, peut-être retouché depuis |
| Couleurs, polices, épaisseurs des formes | Jamais reprises. C'est vrai de tout fichier : ce n'est pas compté forme par forme |

**Un fichier dont on se méfie**

- Rien ne s'ouvre : ni image, ni lien, ni fichier. Une définition de document (DTD) fait refuser le fichier, donc aucune entité ne se développe.
- Les bornes sont celles du dossier de sécurité : 32 Mo, 200 pages, 20 000 équipements et 20 000 câbles dans tout le fichier, 400 000 éléments, 128 niveaux, 128 Mo décompressés, et cent octets pour un au plus.
- Un premier passage compte les éléments, les niveaux et les attributs avant le vrai lecteur, `roxmltree`, qui compare chaque attribut d'un élément à tous les autres.
- Les parents d'une forme se suivent sans récursion, et une boucle se voit. Les comparaisons entre formes sont comptées : au-delà d'un milliard, le fichier est refusé. Pendant une page longue, l'utilisateur peut arrêter.
- Un repère comme `%nom%` recopie une donnée dans une étiquette : tous ensemble, ils ajoutent 8 Mo au plus. Les étiquettes de tout le fichier tiennent en un million de lignes.
- Une erreur de XML donne sa sorte, sa ligne et sa colonne, sans un mot du fichier.
- Les données ajoutées à une forme peuvent être des secrets. Le compte rendu cite leur nom, jamais leur valeur ; ni l'adresse d'un lien, ni celle d'une image.

Vingt mille éléments se lisent en un dixième de seconde.

**La bibliothèque.** `roxmltree` 0.21 (MIT ou Apache-2.0), avec `flate2` et `base64`. Les trois étaient déjà dans le programme : aucun paquet de plus.

**Écarté.** Un serveur ou draw.io lui-même pour convertir ; deviner un câble d'après deux formes proches ; lire un port au milieu d'un câble.

**Ce qu'on y perd.** Un dessin très libre donne un schéma maigre et un long compte rendu. C'est voulu : un faux câble se voit moins qu'un câble absent.
