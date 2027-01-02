# Le format `.kyftopo`, version 1

Cette page suffit pour écrire un programme qui lit ou qui écrit un schéma de kyfTopo. Les raisons des choix sont dans la [décision 8](../adr/0008-fichier.md).

## L'archive

Un fichier `.kyftopo` est une archive ZIP. Renommé en `.zip`, il s'ouvre avec n'importe quel outil.

| Entrée | Contenu |
|---|---|
| `mimetype` | `application/x-kyftopo`, sans fin de ligne |
| `manifest.json` | La version du format |
| `document.json` | Le schéma |
| `images/…` | Les images que des notes montrent. Voir `notes[]` |
| `recovery.json` | Seulement dans une copie de reprise. Voir plus bas |

Les fichiers JSON sont en UTF-8, sans marque d'ordre des octets.

**Pour qu'un fichier s'ouvre dans kyfTopo :**

- entrées sans compression (méthode 0) ou en Deflate (méthode 8) ; ni chiffrement, ni ZIP64, ni archive en plusieurs volumes, ni commentaire à la fin, ni octet après la table ;
- les entrées se suivent depuis le premier octet, sans chevauchement ni octet entre elles ; leur ordre est libre ;
- ce que l'archive dit deux fois est pareil : le titre d'une entrée, la table, et l'annonce qui suit parfois les données. Seule exception, ce titre peut laisser à zéro la somme de contrôle et les tailles si l'annonce les donne ;
- **un nom d'entrée est en ASCII**, de l'espace au `~`, sans `\ : * ? " < > |`, et tient en 200 octets. Un accent ou un signe invisible s'écrit de plusieurs façons, que deux systèmes ne comparent pas pareil. Le nom qu'une personne a donné, celui d'une image par exemple, a sa place dans le JSON ;
- les morceaux d'un nom sont séparés par `/`. Aucun n'est vide, ni ne finit par un point ou une espace, ni n'est un nom que Windows réserve : `CON`, `PRN`, `AUX`, `NUL`, `CONIN$`, `CONOUT$`, `COM0` à `COM9`, `LPT0` à `LPT9`, avec ou sans extension ;
- deux noms qui ne diffèrent que par la casse sont le même nom. Les quatre noms du tableau s'écrivent exactement ainsi, et aucun n'est un dossier : `Recovery.json` est refusé ;
- une entrée de dossier est acceptée et oubliée. Elle ne porte pas de données.

kyfTopo écrit `mimetype` en premier et sans compression : les octets 30 à 58 du fichier disent alors ce qu'il est. Il met toutes les dates au 1er janvier 1980. Un fichier ne dit ni quand, ni par qui, ni où il a été écrit.

Un fichier dont `mimetype` contient `application/x-kyftopo-protected` est protégé par un mot de passe. Ce contenu n'est pas encore défini : la version 1 le reconnaît et le refuse.

**Ce qui ne changera jamais**, dans aucun format, protégé ou non :

- l'enveloppe : une archive ZIP selon les règles ci-dessus. Seuls pourront changer la compression et le chiffrement des autres entrées, les signes permis dans leurs noms, leur nombre et les tailles ;
- `mimetype` : son nom, et son contenu, de 30 octets au plus ;
- `manifest.json`, sauf dans un fichier protégé : son nom, un objet JSON de 64 Ko au plus, et le sens de `format` et de `requires` ;
- ces deux entrées ne sont pas chiffrées, et sont sans compression ou en Deflate.

Un lecteur commence par elles, avant de juger le reste. Même devant un contenu qu'il ne sait pas lire, il peut alors dire « version plus récente » ou « protégé », et non « abîmé ».

## Le manifeste

```json
{"format":1,"requires":[],"writer":"0.1.0"}
```

| Champ | Sens |
|---|---|
| `format` | Obligatoire. Un entier, à partir de 1 |
| `requires` | Les fonctions sans lesquelles le schéma se lirait mal. Voir ci-dessous |
| `writer` | La version de kyfTopo qui a écrit le fichier. Pour information |

| `requires` | Quand l'écrire | Sans elle |
|---|---|---|
| `pages` | Dès deux pages | Toutes les pages se dessineraient l'une sur l'autre |
| `relations` | Dès une relation | Un lien entre deux équipements manquerait sans que rien ne le dise |

`network` est réservé, comme le champ du même nom : voir « [Réservé](#réservé) ».

Un schéma d'une seule page, sans relation, ne demande rien : une version de kyfTopo d'avant les pages l'ouvre et le modifie. S'il a des zones, des notes ou des images, elle les garde sans les montrer.


`format` ne change que si un ancien lecteur se tromperait. Un simple ajout garde le numéro.

**Relever une borne, ou élargir ce qu'une valeur connue accepte, passe par `requires`.** Un ancien lecteur refuserait la valeur sans dire pourquoi. Avec un nom dans `requires`, il répond « version plus récente ». Seuls les fichiers qui s'en servent portent ce nom. Un mot de plus dans une liste fermée n'en a pas besoin : il est gardé.

**Un `format` plus grand que le sien, ou un `requires` inconnu : ne jamais réécrire le fichier.** kyfTopo montre ce qu'il comprend, en lecture seule.

## Le schéma

```json
{
"title":"Agence","cabling":{"shape":"angled"},"vlans":[
{"id":"v1","number":10,"name":"Voix","color":"#a35a00"}
],"devices":[
{"id":"d1","kind":"switch","name":"SW 1","at":[0,0],"interfaces":[
{"id":"i1","name":"1/0/1","speed":1000,"vlans":{"mode":"trunk","untagged":10,"tagged":"20,30-40"}}
]},
{"id":"d2","kind":"routeur","name":"R 1","at":[300,-120.5],"address":"192.0.2.1/24"}
],"links":[
{"id":"l1","a":["d1","i1"],"b":["d2"],"medium":"singleModeFiber","speed":1000,"route":["verticalZ",0,12,0]}
]
}
```

### Règles

- **Un champ absent vaut sa valeur par défaut.** `null` n'est pas une façon de dire « absent » : c'est une erreur dans un champ connu.
- **Un champ inconnu se garde**, à tous les niveaux, avec l'objet qui le porte. Une entrée inconnue de l'archive aussi. Un autre programme doit faire de même : sinon, il efface ce qu'une version plus récente a ajouté.
- **Un programme qui ajoute ses propres champs fait commencer leur nom par `x-`** : `x-inventaire`, par exemple. kyfTopo n'emploiera jamais un tel nom. Un autre pourrait un jour prendre un sens ici, et le fichier serait alors refusé.
- **Un mot inconnu** dans une liste fermée, comme `medium`, vaut la valeur par défaut à l'écran. Le mot demeure dans le fichier tant que l'utilisateur ne change pas ce champ. Une fois remplacé, il ne revient pas, même si l'utilisateur choisit ensuite la valeur par défaut ; annuler ce choix le rend. Une exception, `lacp` : la valeur inconnue se dit, rien n'est retenu, et choisir « Non précisé » la remplace aussi.
- **Les objets sans identifiant**, ceux de `members`, `properties` et `reviewIgnored`, ne se reconnaissent qu'à ce qu'ils disent. kyfTopo garde leurs champs inconnus tant qu'ils ne changent pas. Modifié, un tel objet les perd ; annuler la modification les rend.
- **Une clé en double** dans un objet est une erreur, même dans un champ inconnu.
- **Une valeur connue qui ne se lit pas, ou qui sort de ses bornes, est une erreur.** Le fichier est refusé en entier : rien n'est coupé. Seule exception, `route`.
- L'ordre des listes compte : c'est celui du dessin et des menus. L'ordre des champs ne compte pas.
- kyfTopo n'écrit pas les valeurs par défaut, et met un objet par ligne.
- **La forme d'un détail ne se contrôle pas** : une adresse MAC, une passerelle ou un numéro de série est un texte libre. Un détail vide vaut un détail absent, et ne s'écrit pas.

### Mesures

Les longueurs sont dans l'unité du plan, un pixel à 100 %. L'axe des abscisses va vers la droite, celui des ordonnées **vers le bas**. Une place est un tableau `[x, y]`. Celle d'un équipement est le centre de son dessin.

### Identifiants

Un texte de 1 à 64 octets, sans caractère de contrôle, comparé à l'octet près. Les pages, les équipements, les câbles, les agrégats, les VLAN, les zones, les notes et les relations partagent le même ensemble : deux d'entre eux n'ont jamais le même. L'identifiant d'une interface n'est unique que dans son équipement.

### À la racine

| Champ | Défaut | Sens |
|---|---|---|
| `title` | `""` | 200 caractères au plus |
| `cabling.shape` | `straight` | La forme des câbles qui n'ont pas la leur : `straight`, `angled`, `curved` |
| `cabling.combed` | `false` | Les câbles à angle rangés en peigne |
| `labels.ports` | `true` | Écrire les ports |
| `labels.vlans` | `modes` | `hidden`, `modes`, `all` |
| `labels.addresses` | `true` | Écrire les adresses |
| `labels.bundleSpeeds` | `false` | Écrire le débit total des agrégats |
| `labels.compact` | `false` | Des étiquettes courtes |
| `pages`, `vlans`, `devices`, `links`, `aggregates`, `areas`, `notes`, `relations` | `[]` | Voir les tableaux suivants |
| `description` | `""` | 4 000 caractères au plus. Ses lignes sont séparées par U+000A |
| `view` | `physical` | La vue choisie : `physical`, `logical`, `virtualization`, `storage`, `simple` |
| `reviewIgnored` | `[]` | Les points de la revue à ne plus dire, 200 au plus. Voir `reviewIgnored[]` |

### `pages[]`

| Champ | Défaut | Sens |
|---|---|---|
| `id` | obligatoire | |
| `name` | `""` | 80 caractères au plus |

Leur ordre est celui des onglets. 200 au plus. Sans `pages`, le schéma a une page sans nom.

**Dès deux pages, chaque objet qui a une page la dit** : un équipement, un câble, une zone, une note, une relation. Changer l'ordre des pages ne déplace alors rien. Avec une seule page, `page` est facultatif.

Un objet qui ne la dit pas est lu sur la première. Un programme qui change l'ordre des pages d'un tel fichier écrit d'abord `page` dans ce qui n'en a pas.

Un équipement est sur sa page, et sur celles de son `elsewhere`. C'est le même partout : seule sa place change. Un câble se dessine sur chaque page où ses deux bouts sont. Une page citée doit exister.

### `devices[]`

| Champ | Défaut | Sens |
|---|---|---|
| `id`, `kind`, `at` | obligatoires | `kind` : la clé du type, 64 caractères au plus. Un type que kyfTopo ne connaît pas est accepté et gardé |
| `name` | `""` | 120 caractères au plus |
| `size` | `normal` | `small`, `normal`, `large` |
| `address` | | 80 caractères au plus, sans contrôle de forme |
| `locked` | `false` | Ne se déplace ni ne se supprime |
| `interfaces` | `[]` | 4 096 au plus |
| `page` | la première | Sa page, où `at` donne sa place |
| `elsewhere` | `[]` | Sa place sur d'autres pages : `{"page": page, "at": [x, y]}`. Chaque page une fois au plus, jamais la sienne |
| `group` | | Un texte de 1 à 64 octets, sans caractère de contrôle. Ce qui porte le même se choisit ensemble : équipements, zones et notes |
| `details` | `{}` | Voir plus bas |

### `devices[].interfaces[]`

| Champ | Défaut | Sens |
|---|---|---|
| `id` | obligatoire | |
| `name` | `""` | 80 caractères au plus |
| `kind` | `copper` | `copper`, `fiber`, `radio`, `virtual`, `console`, `storage`, `usb`, `other` |
| `nature` | `physical` | `physical`, `subInterface`, `vlan`, `virtual`, `loopback` |
| `role` | | `access`, `uplink`, `management`, `wan`, `lan`, `storage`, `console` |
| `speed` | | Mbit/s, un entier de 1 à 10 000 000 |
| `shared` | `false` | Accepte plusieurs câbles, comme une radio |
| `disabled` | `false` | Coupée |
| `wiredElsewhere` | `false` | Un câble la prend déjà, hors de ce schéma |
| `address` | | 80 caractères au plus |
| `vlans` | | Voir plus bas |
| `description` | `""` | 300 caractères au plus |
| `macs` | `[]` | Ses adresses MAC, 16 au plus, de 80 caractères |
| `moreAddresses` | `[]` | D'autres adresses que `address`, 16 au plus, de 80 caractères |
| `parent` | | L'identifiant d'une interface du même équipement, pour une sous-interface. Peut manquer |
| `poe` | `""` | L'alimentation par le câble, en texte libre : `"PoE+, 30 W"`. 80 caractères au plus |

### `devices[].details`

Ce que l'on note d'un équipement. Chaque champ est un texte de 300 caractères au plus, sauf indication.

| Champ | Sens |
|---|---|
| `hostname`, `role`, `vendor`, `model`, `serial`, `assetTag` | Qui il est |
| `site`, `room`, `rack`, `rackUnit` | Où il est |
| `system`, `contact`, `documentation`, `warranty` | Son système, qui le suit, où lire, jusqu'à quand |
| `gateway`, `dns`, `vrf` | Son réseau |
| `status` | `active` (défaut), `planned`, `maintenance`, `down` |
| `criticality` | `normal`, `important`, `critical`. Absent : elle n'est pas dite |
| `description`, `notes` | 4 000 caractères au plus. Leurs lignes sont séparées par U+000A |
| `tags` | Une liste de 20 mots au plus, de 40 caractères |
| `members` | Les membres d'une pile, 16 au plus, dans l'ordre : `{"name": texte, "model": texte, "serial": texte}`. Chaque champ est facultatif, et a 300 caractères au plus |
| `properties` | D'autres champs, nommés par l'utilisateur, 100 au plus, dans l'ordre : `{"name": texte, "value": texte}`. Le nom est obligatoire et a de 1 à 80 caractères, la valeur 300 au plus. Deux champs peuvent porter le même nom |

### `vlans` d'une interface ou d'un agrégat

| Champ | Défaut | Sens |
|---|---|---|
| `mode` | `access` | `access`, `trunk`, `hybrid` |
| `untagged` | | Le VLAN sans étiquette, de 1 à 4 094 |
| `tagged` | | Les VLAN étiquetés, en texte : `"20,30-40"`. De 1 à 500 morceaux, séparés par `,`, `;` ou des espaces ; kyfTopo écrit des virgules. Un texte vide est une erreur : sans VLAN étiqueté, le champ est absent |
| `voice` | | Le VLAN de la voix, de 1 à 4 094 |

**Une interface de VLAN et une sous-interface** disent leur VLAN au même endroit que les autres :

| `nature` | Son VLAN | Exemple |
|---|---|---|
| `vlan` : l'adresse de l'équipement dans un VLAN | `untagged`, et rien d'autre | `{"untagged":10}` |
| `subInterface` : une part d'un port, avec son étiquette | `tagged`, avec un seul numéro, en mode `trunk` | `{"mode":"trunk","tagged":"20"}` |
| `subInterface` : la part sans étiquette du port | `untagged` | `{"untagged":1}` |

- Le mode `trunk` compte : en `access`, `tagged` ne compte pas. kyfTopo le garde, et le dit dans le tiroir.
- Le VLAN ne se lit pas dans le nom : `Vlan10` ou `1/0/1.20` ne disent rien à un programme. Une interface sans `vlans` n'a pas de VLAN dit.
- `parent` nomme le port d'une sous-interface.
- Ce que le fichier dit autrement s'ouvre et se garde. Un programme n'y devine rien. À l'import, kyfTopo reprend les VLAN de kyfRev tels que le fichier les donne. Il n'en déduit pas d'un dessin draw.io ou Visio.

### `links[]`

| Champ | Défaut | Sens |
|---|---|---|
| `id` | obligatoire | |
| `a`, `b` | obligatoires | `[équipement]` ou `[équipement, interface]` |
| `medium` | `copper` | `copper`, `singleModeFiber`, `multiModeFiber`, `dac`, `aoc`, `radio`, `cellular`, `fibreChannel`, `usb`, `console`, `virtual`, `wan`, `highAvailability`, `custom` |
| `style` | celui du support | `dashed`, `dotted` |
| `shape` | celle du schéma | `straight`, `angled`, `curved` |
| `page` | la première | Celle où `points`, `landing`, `bend` et `route` valent |
| `points` | `[]` | Les points de passage, de `a` à `b`, 64 au plus |
| `landing` | | Le palier, placé à la main : `{"horizontal": y}` ou `{"vertical": x}`, de -1 000 000 à 1 000 000, jamais les deux |
| `bend` | | La courbure, de -2 000 à 2 000 |
| `speed` | | Comme une interface |
| `showsPorts` | celui du schéma | `true` ou `false` |
| `route` | | Voir plus bas |
| `elsewhere` | `[]` | Son tracé sur d'autres pages : `{"page": page}`, avec `points`, `landing`, `bend` et `route`. Chaque page une fois au plus, jamais la sienne |
| `details` | `{}` | `name`, `category`, `technology`, `medium`, `description` : 300 caractères au plus ; `notes` : 4 000 ; `status` : comme un équipement ; `lengthM` : la longueur en mètres, un nombre de 0 à 10 000 000. Ce `medium`-ci est un texte libre, à côté du mot du câble |

Les équipements cités doivent exister. Une interface citée peut manquer : le câble tient alors à l'équipement.

**En déplaçant un objet d'une page à l'autre**, un programme peut perdre les champs inconnus de la place ou du tracé qu'il avait sur sa nouvelle page : ils étaient dans `elsewhere`, et cette ligne n'existe plus. kyfTopo accepte cette perte. Ceux de l'objet lui-même restent. Un `landing` d'une sorte inconnue n'est pas dans ce cas : il suit le tracé, comme un palier connu.

**Un câble ne dit pas où il se dessine** : ses deux bouts en décident. Sur une page dont il ne parle pas, il choisit son chemin. Un tracé pour une page où il ne se dessine pas est permis, et attend.

### `route` : un souvenir du dessin

`[forme, départ, arrivée, milieu]` ou `[forme, départ, arrivée, milieu, palier]`. La forme est `verticalZ`, `horizontalZ`, `verticalL` ou `horizontalL` ; les nombres sont des décalages par rapport à la route la plus simple, et `palier` une place.

C'est le chemin que kyfTopo a choisi pour un câble à angle. Il le redessine tel quel, même s'il passe sur un équipement. **Un programme qui écrit un schéma n'a pas à donner ce champ, et doit l'ôter s'il déplace un équipement que le câble touche ou frôle.** Le câble choisit alors son chemin.

Une route absente, illisible, hors de ses bornes ou d'une forme inconnue est ignorée, et le schéma s'ouvre. Il n'y en a pas pour un câble qui a `points` ou `landing`.

### `aggregates[]`

| Champ | Défaut | Sens |
|---|---|---|
| `id`, `device` | obligatoires | |
| `name` | `""` | 80 caractères au plus |
| `members` | obligatoire | Les identifiants de ses interfaces, de 1 à 64 |
| `vlans` | | Comme une interface |
| `lacp` | | Comment il se négocie. `active` ou `passive` : en LACP. `static` : sans négociation. **Absent : ce n'est pas dit**, et non « statique » |

### `vlans[]` à la racine

| Champ | Défaut | Sens |
|---|---|---|
| `id`, `number` | obligatoires | `number` de 1 à 4 094 |
| `name` | `""` | 80 caractères au plus |
| `color` | | `#rrggbb` |
| `subnets` | `[]` | 16 au plus, de 80 caractères |
| `description` | `""` | 300 caractères au plus |
| `usage` | `""` | À quoi il sert : `servers`, `users`, `voice`, `wifi`, `guests`, `management`, `storage`, `dmz`, `security`, `interconnect`. Ce n'est pas une liste fermée : un autre mot, de 40 caractères au plus, se garde et se montre tel quel |

### `areas[]` : les zones

| Champ | Défaut | Sens |
|---|---|---|
| `id`, `at`, `size` | obligatoires | `at` : le centre. `size` : `[largeur, hauteur]`, chacune de 1 à 200 000 |
| `page` | la première | |
| `kind` | `zone` | `zone`, `site`, `building`, `room`, `group` |
| `shape` | `rectangle` | `rectangle`, ou `rounded` : un rectangle aux coins ronds |
| `name` | `""` | 120 caractères au plus |
| `color` | celle de sa sorte | `#rrggbb` |
| `locked` | `false` | |
| `group` | | Comme un équipement |

Une zone n'a pas de liste : elle contient ce dont le centre est dedans.

### `notes[]` : les textes, les formes et les images

| Champ | Défaut | Sens |
|---|---|---|
| `id`, `at` | obligatoires | `at` : le coin en haut à gauche, avant de tourner ; le départ d'une flèche |
| `page` | la première | |
| `kind` | `text` | `text`, `note`, `info`, `warning`, `routing`, `rectangle`, `ellipse`, `cloud`, `cylinder`, `arrow`, `image` |
| `text` | `""` | 4 000 caractères au plus. Ses lignes sont séparées par U+000A |
| `size` | celle de sa sorte | `[largeur, hauteur]`, chacune de 1 à 200 000. La hauteur d'un texte suit ce qu'il dit : celle du fichier n'est qu'une indication |
| `to` | | La pointe d'une flèche : une place de la page, comme `at`, et non un décalage |
| `angle` | `0` | En degrés, dans le sens des aiguilles d'une montre, autour du centre. De -360 à 360. Sans effet sur une flèche |
| `color` | | `#rrggbb` |
| `image` | | Le nom de l'entrée de l'archive : `images/`, l'empreinte SHA-256 du contenu, puis `.png` ou `.jpg`. Peut manquer |
| `group` | | Comme un équipement |

L'empreinte s'écrit en 64 chiffres hexadécimaux minuscules. Une image absente, trop grande, ou dont le contenu n'est pas celui que son nom annonce, ne se montre pas : le schéma s'ouvre, et l'entrée se garde. Plusieurs notes peuvent montrer la même image, écrite une seule fois. kyfTopo n'écrit plus celle qu'aucune note ne montre après une modification ; il garde celle qu'aucune note ne montrait déjà à l'ouverture. Un nom d'une autre forme est gardé, comme un mot inconnu.

### `relations[]`

| Champ | Défaut | Sens |
|---|---|---|
| `id`, `a`, `b` | obligatoires | `a` et `b` : deux équipements, qui doivent exister. Un simple texte, `"d1"`, et non `["d1"]` comme pour un câble |
| `kind` | `dependency` | `dependency`, `hosting`, `cluster`, `highAvailability`, `wifi`, `vpn`, `carrier`, `storage`, `volume`, `containerNetwork`, `dataFlow`, `management`, `authentication`, `backup`, `monitoring` |
| `name` | `""` | 120 caractères au plus |
| `page`, `points`, `elsewhere` | | Comme un câble : `points` vaut sur `page`, et `elsewhere` donne `points` sur d'autres pages |
| `status` | `active` | Comme un équipement |

**Un tunnel n'est pas un câble.** Un VPN, ou tout ce qui passe par-dessus d'autres liens, s'écrit en relation, `vpn` par exemple, et jamais dans `links`. Écrit en câble, il passerait pour un chemin de secours : la revue ne dirait plus qu'une panne coupe le réseau, alors que le tunnel tombe avec les câbles qui le portent.

Comme un câble, une relation se dessine sur chaque page où ses deux équipements sont. Ses points comptent avec ceux des câbles, et ses tracés hors de sa page aussi : voir les bornes. Dans `elsewhere`, une ligne sans `points` ne dit rien, et ne compte pas comme un tracé.

### `reviewIgnored[]`

| Champ | Défaut | Sens |
|---|---|---|
| `rule` | obligatoire | La règle de la revue, de 1 à 64 caractères. Une règle inconnue est gardée |
| `objects` | `[]` | Ce dont elle parle, 64 au plus : `[objet]`, ou `[équipement, interface]` pour un port, comme le bout d'un câble. Exemple : `[["d1"], ["d2", "i1"]]` |

Un objet ou un port absent est permis : le point ne s'applique plus.

kyfTopo écrit la règle, deux-points, puis ce qui la faisait parler. **Dans le doute, le point revient** : mieux vaut l'ignorer de nouveau que cacher une panne.

| `rule` | Ses objets | Il revient quand |
|---|---|---|
| `panne:12` | L'équipement | Sa panne en coupe plus de 12. Un nombre plus grand que celui des équipements du schéma ne compte pas |
| `vlan:` et 16 chiffres hexadécimaux | Le câble. Entre deux agrégats, eux deux. Entre un agrégat et des ports seuls, l'agrégat, l'équipement d'en face et le premier câble | Les VLAN d'un bout changent, ou le câble est rebranché ailleurs |
| `adresse:` et 16 chiffres hexadécimaux | Chaque endroit où l'adresse est écrite | L'adresse change, ou un autre la prend aussi |
| `negociation:` et 16 chiffres hexadécimaux | Les deux agrégats | La négociation d'un bout change |

Les chiffres sont une empreinte FNV-1a sur 64 bits. Sans rien après la règle, le point n'est pas ignoré. Un export masqué n'écrit aucun de ces points, car une empreinte laisse retrouver une adresse en les essayant toutes. Renommer, déplacer ou changer de page ne fait pas revenir un point. Ignorer ou reprendre un point enlève les lignes dont un objet n'est plus là.

## Bornes

| Quoi | Au plus | Au-delà |
|---|---|---|
| Équipements ; câbles ; agrégats | 20 000 de chaque | Refus |
| VLAN | 4 094 | Refus |
| Interfaces en tout | 500 000 | Refus |
| Pages | 200 | Refus |
| Équipements comptés sur chaque page où ils sont | 100 000 | Refus |
| Tracés de câbles et de relations hors de leur page, ensemble | 100 000 | Refus |
| Routes hors de la page de leur câble | 100 000 | Ignorées |
| Lignes de tous les `elsewhere`, même vides | 1 000 000 | Refus |
| Points de passage des câbles et des relations, sur toutes les pages | 200 000 | Refus |
| Zones ; notes ; relations | 20 000 de chaque | Refus |
| Une image | 20 Mo et 50 millions de points | L'image ne se montre pas |
| Coordonnées d'un équipement, d'une zone, d'une note ou d'un point de passage | 100 000 de chaque côté de zéro | Refus |
| Champs d'un même objet JSON, connus ou non | 10 000 | Refus |
| Objets et tableaux les uns dans les autres, dans la valeur d'un champ inconnu | 127 | Refus |
| Le schéma écrit, sans l'inconnu | 64 Mo | Refus |
| Champs inconnus de `document.json` | 8 Mo | Lecture seule |
| Champs inconnus de `manifest.json` | 32 Ko | Lecture seule |
| Images et entrées inconnues, ensemble, décompressées | 48 Mo et 9 000 entrées | Lecture seule |
| `document.json` | 72 Mo | Refus |
| `manifest.json` | 64 Ko | Refus |
| `recovery.json` | 64 Ko | Ignoré |
| Toute l'archive décompressée | 128 Mo et 10 000 entrées | Refus |
| Le fichier | 136 Mo | Refus |

Un Ko vaut ici 1 024 octets, et un Mo 1 048 576.

## La copie de reprise

`recovery.json` est réservé aux copies de reprise, que kyfTopo garde dans ses propres dossiers. Il dit d'où vient le schéma. Il ne passe jamais dans un fichier enregistré, et kyfTopo n'en tient pas compte dans un fichier ordinaire : un autre programme n'a pas à l'écrire, ni à suivre ce qu'il dit.

## Exemples

Deux pages. Le cœur est sur les deux, et le câble, tracé à la main sur la seconde, se dessine sur les deux. Le manifeste :

```json
{"format":1,"requires":["pages"],"writer":"0.1.0"}
```

Le schéma :

```json
{
"title":"Agence","pages":[
{"id":"p1","name":"Vue d'ensemble"},
{"id":"p2","name":"Étage 1"}
],"devices":[
{"id":"d1","kind":"switch","name":"SW-Coeur","page":"p1","at":[0,0],"elsewhere":[{"page":"p2","at":[0,-200]}]},
{"id":"d2","kind":"switch","name":"SW-Etage1","page":"p2","at":[0,0],"elsewhere":[{"page":"p1","at":[0,200]}]},
{"id":"d3","kind":"ordinateur","name":"PC-101","page":"p2","at":[0,200]}
],"links":[
{"id":"l1","a":["d1"],"b":["d2"],"page":"p1","elsewhere":[{"page":"p2","points":[[80,-100]]}]},
{"id":"l2","a":["d2"],"b":["d3"],"page":"p2"}
]
}
```

## Réservé

Ces noms sont pris, et pas encore définis. **Un autre programme n'écrit rien dessous**, sinon une version à venir refuserait ses fichiers.

| Nom | Où | Pour quoi |
|---|---|---|
| `network` | À la racine, sur un équipement, une interface, un agrégat, un câble, une relation et un VLAN | Le réseau lui-même : protocoles, routes, plateforme. Un objet JSON |
| `network` | Un mot de `requires` | Le jour où l'ignorer montrerait quelque chose de faux. D'ici là, aucun fichier ne le porte |
| `attachments/`, `preview.png` | Dans l'archive | |

Un lecteur qui trouve `network` le garde, comme tout champ inconnu. Il ne l'ôte pas, et ne le copie pas sur un autre objet.

**Le champ `vxlan` d'un VLAN n'aura jamais de sens.** Un témoin l'emploie comme champ inconnu : kyfTopo le garde, et n'y lira rien. Le numéro d'un réseau VXLAN (VNI) ira dans le `network` de l'équipement qui le porte, car deux équipements peuvent en donner un différent au même VLAN.

Sous `images/`, un autre programme n'écrit que les images des notes.

## Les témoins

`testdata/format/format-1.kyftopo` a chaque champ et chaque mot du format de la première version, et de l'inconnu à chaque niveau. `format-1-pages.kyftopo` a plusieurs pages. `format-1-zones.kyftopo` a des zones, des notes, une image et des relations, avec un mot inconnu dans chacune de leurs listes fermées. `format-1-details.kyftopo` a chaque champ de `details`, des VLAN enrichis et des points de la revue à ne plus dire, avec de l'inconnu à chacun de ces niveaux. `format-1-reseau-a-venir.kyftopo` a `network` à chacune de ses places, sauf sur une relation : `format-1-tunnel-a-venir.kyftopo` l'a sur un tunnel. `mots-inconnus.kyftopo` a un mot inconnu dans chaque liste fermée de la première version.
