# 15. Écrire un dessin Visio : le même plan que pour draw.io, en formes

**Statut :** accepté, 31 décembre 2026. « Exporter… » s'en sert. **L'ouverture dans Visio n'est pas prouvée** : aucun fichier n'y a été ouvert. À faire à la main avant de publier une version ; il reste expérimental.

**Décision.** `kyf_exchange::to_visio` écrit un schéma dans un fichier `.vsdx`, à partir du document et de son tracé. Ce qui s'écrit, ce qui se tait, ce qui se masque et ce qui se compte viennent du même code que pour draw.io (`to_drawio/cells.rs`, `said.rs`, `leaks.rs`, décision 13) : chaque format ne fait que dessiner. Une règle changée l'est donc pour les deux.

| Sur le plan | Dans Visio |
|---|---|
| Équipement | Une forme par type et par taille, faite des tracés de notre icône : nette à toute taille, sans image jointe |
| Câble | Un connecteur collé à un point de ses deux équipements, avec ses coudes, que Visio ne retrace pas de lui-même |
| Étiquettes de ports et de VLAN | Des textes posés sur la page |
| Agrégat | Son ellipse, et un trait par interface |
| VLAN | Une légende sous le plan, si elle est demandée |
| Fond clair ou foncé | Un rectangle, sur un calque verrouillé |

**Rien de caché.** Comme pour draw.io, et le même essai au hasard le vérifie sur tous les fichiers de l'archive. Pas de fichier de propriétés, donc ni auteur ni date ; l'archive porte partout le 1er janvier 1980, et le même plan donne toujours le même fichier. Aucun chemin, aucun lien vers l'extérieur.

**Relire.** Notre lecture rend les mêmes équipements, câbles, ports et VLAN montrés, à un décalage de page près. Une ligne `kyfTopo` marque nos formes : elle dit que leurs données parlent pour elles, ou quel décor elles sont. Une forme sans cette marque se lit comme avant. Un nom corrigé dans Visio se relit dans le texte de la forme. Pour une adresse, un port ou un VLAN, c'est la donnée de forme qui compte, comme dans draw.io : corriger la seule étiquette ne suffit pas.

La marque ne fait rien taire. Une donnée ou un lien ajouté à l'une de nos formes est cité comme ailleurs, et une couleur de câble changée est comptée. Un décor ne se lit pas : la marque n'en fait un que pour les quatre sortes que nous écrivons, et jamais d'une forme qui a un maître, un type ou un câble collé. Un type que contredit le maître est à confirmer.

**Ce que Visio ne porte pas**, et que le compte rendu dit en plus de ce qui manque déjà à draw.io

- Une étiquette ne suit pas son câble : un connecteur n'a qu'un texte, et un câble a souvent plusieurs étiquettes.
- Les tirets sont ceux de Visio, les plus proches des nôtres.
- Le nom d'une page s'arrête à 31 caractères : un titre plus long est coupé.

**Plusieurs pages** (1er janvier 2027). Comme pour draw.io (décision 13). Un lien de Visio ne connaît une page que par son nom : deux noms pareils reçoivent un numéro, un nom trop long est coupé, et chaque changement est compté. Le lien d'un renvoi est une ligne `kyfTopo` de la section « Hyperlink » : notre lecture ne la compte pas, et compte toujours celles que quelqu'un ajoute. Le trait d'un renvoi n'est collé qu'à son équipement ; le cadre ne le suit pas.

**Choix faits au plus prudent**

- La police est Arial : la nôtre n'est pas sur le poste de celui qui ouvre. La place d'un texte est élargie d'un tiers pour qu'il ne passe pas à la ligne.
- Un dégradé d'icône devient sa couleur moyenne.
- Mêmes limites que la lecture : un fichier de plus de 32 Mo, une de ses parties aussi, ou plus de 400 000 éléments, ne s'écrit pas.

**Vérifié sans Visio.** Chaque partie est du XML valable, chaque lien mène à une partie du fichier, chaque bout collé est exactement sur le point qu'il cite, et chaque câble passe où il passe à l'écran.

**Écarté.** Les gabarits de Microsoft : ils ne sont pas à nous. Une image par équipement : floue en grand, et plus lourde. Laisser Visio tracer les câbles : ils passeraient ailleurs.
