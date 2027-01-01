# 14. Lire un dessin Visio : les mêmes règles que pour draw.io

**Statut :** accepté, 31 décembre 2026. Revu le 1er janvier 2027 : un dessin donne un seul schéma, avec toutes ses pages. « Importer un schéma… » s'en sert. **Aucun vrai fichier de Visio n'a encore été lu.**

**Décision.** `kyf_exchange::visio` lit un fichier `.vsdx` en mémoire et en fait un schéma, avec toutes ses pages. Il ne fait que mettre à plat ce que Visio range à sa façon : archive, maîtres, groupes, unités. Tout le reste est le lecteur de draw.io (décision 12) : ce qui devient un équipement, les câbles, les textes, les bornes, le budget de travail et le compte rendu. Une règle changée d'un côté l'est de l'autre, et les essais de draw.io n'ont pas bougé.

**Ce que Visio dit autrement**

- **Pouces, axe vertical qui monte.** Toute longueur du fichier est en pouces, quelle que soit l'unité affichée. Un pouce fait 96 unités du plan. Un plan à l'échelle est ramené à la taille du papier.
- **Maîtres.** Une forme ne garde que ce qui diffère de son maître ; le lecteur complète. Seuls les maîtres employés sont ouverts.
- **Groupes.** Chaque forme prend la place, la rotation et le retournement que son groupe lui donne. Les morceaux d'une icône disparaissent avec elle.
- **Collages.** La liste `Connects` dit à quoi chaque bout tient, même si c'est à un morceau d'icône. À défaut, la place, comme pour draw.io.
- **Types.** Le nom du maître (gabarits réseau et Cisco, en anglais et en français). Un nom approchant propose un type, à confirmer.

**Choix faits au plus prudent**

| Cas | Choix |
|---|---|
| Maître inconnu au bout d'un câble | Équipement générique, ou du type que son étiquette propose ; compté |
| Maître inconnu sans câble | Un dessin : laissé et compté |
| Groupe fait à la main au bout d'un câble | Un équipement générique, s'il n'en contient aucun de connu |
| Texte d'un câble | Il parle d'un bout s'il est dans le premier ou le dernier quart du tracé, sinon du câble |
| Pont au-dessus d'un autre câble, coin arrondi | Retiré du tracé : ce n'est pas un coude |
| Poignées d'un réseau en barre ou en anneau | Comptées : ce ne sont pas des câbles |
| Pages d'arrière-plan | Laissées et comptées : elles ne deviennent pas des pages |
| Page dont le fichier manque ou est abîmé | Laissée et nommée ; les autres sont reprises |
| Rotation d'un équipement | Non reprise |
| Données de forme | L'adresse et le nom sont repris s'ils se lisent. Les autres : leur nom, jamais leur valeur |

**Un fichier dont on se méfie**

- `.vsdm`, `.vstm`, `.vssm`, et tout projet VBA que son nom, son type déclaré ou un lien trahit, même sous un autre nom : refusés, avec la marche à suivre. Un projet que rien n'annonce n'est pas cherché dans les octets ; il ne serait de toute façon jamais lu ni lancé. `.vsd`, `.vdx` et les fichiers protégés de même. Gabarits (`.vssx`) et modèles (`.vstx`) : refusés aussi, ce ne sont pas des dessins.
- **Une formule n'est jamais regardée.** Seule compte la valeur que Visio a gardée à côté.
- Objets d'autres logiciels, contrôles et connexions de données : jamais ouverts, comptés. Images, dont EMF et WMF : jamais décodées.
- Un lien vers l'extérieur n'est jamais suivi. Un nom de fichier de l'archive ne sert qu'à chercher dans l'archive, et rien n'est écrit sur le disque.
- Un maître se recopie dans chaque forme : ces copies sont comptées dans tout le fichier, et trop de copies le font refuser. Les lignes de toutes les étiquettes aussi, un million au plus, pour draw.io comme pour Visio : une ligne d'une lettre coûte vingt fois son texte. Un petit fichier n'en fait donc pas un énorme.
- Un identifiant ou un nom de fichier de l'archive tient en 200 octets, sinon le fichier est refusé ; la valeur d'une cellule se coupe à 256 octets, sauf les données de forme. Ce qui se répète d'une forme à l'autre est emprunté, jamais recopié.
- Les octets décompressés se comptent à la sortie, contre 32 Mo par fichier et 128 Mo en tout. Une archive dans l'archive n'est jamais ouverte. Noms en double, fichiers qui se recouvrent, noms qui sortent de leur dossier : refusés.

**Un second lecteur d'archive.** Celui de `.kyftopo` ne convient pas : il n'accepte que ce que kyfTopo écrit, et les échanges ne dépendent pas de cette couche. Celui-ci fait deux cents lignes, avec `flate2` et `crc32fast`, déjà dans le programme : aucun paquet de plus. Les deux restent séparés exprès, et leurs essais refusent la même liste d'archives piégées, `testdata/archives/pieges.txt`.

**Ce qu'aucun essai ne prouve.** L'exemple est écrit à la main d'après la description publique du format (`[MS-VSDX]`). Restent à voir sur de vrais dessins :

- les noms des maîtres, surtout français et Cisco ;
- les tracés que Visio écrit vraiment, avec leurs ponts et leurs courbes ;
- la place des textes quand le fichier ne la donne pas ;
- les archives d'autres logiciels, dont les très grandes (ZIP64), refusées ici ;
- la borne de 400 000 éléments : les icônes de Visio sont lourdes, un très grand dessin pourrait la dépasser.

L'interface dira donc « Ouvre les dessins Visio (.vsdx) et reprend équipements, câbles, textes et adresses », pas plus.

**Écarté.** Visio ou un autre logiciel pour convertir ; évaluer les formules ; lire `.vsd` ; reprendre les pages d'arrière-plan sur chaque page.
