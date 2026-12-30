# Le format `.kyftopo`, version 1

Cette page suffit pour écrire un programme qui lit ou qui écrit un schéma de kyfTopo. Les raisons des choix sont dans la [décision 8](../adr/0008-fichier.md).

## L'archive

Un fichier `.kyftopo` est une archive ZIP. Renommé en `.zip`, il s'ouvre avec n'importe quel outil.

| Entrée | Contenu |
|---|---|
| `mimetype` | `application/x-kyftopo`, sans fin de ligne |
| `manifest.json` | La version du format |
| `document.json` | Le schéma |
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
| `requires` | Les fonctions sans lesquelles le schéma se lirait mal. Aucune n'existe en version 1 |
| `writer` | La version de kyfTopo qui a écrit le fichier. Pour information |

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
- **Un mot inconnu** dans une liste fermée, comme `medium`, vaut la valeur par défaut à l'écran. Le mot demeure dans le fichier tant que l'utilisateur ne change pas ce champ. Une fois remplacé, il ne revient pas, même si l'utilisateur choisit ensuite la valeur par défaut ; annuler ce choix le rend.
- **Une clé en double** dans un objet est une erreur, même dans un champ inconnu.
- **Une valeur connue qui ne se lit pas, ou qui sort de ses bornes, est une erreur.** Le fichier est refusé en entier : rien n'est coupé. Seule exception, `route`.
- L'ordre des listes compte : c'est celui du dessin et des menus. L'ordre des champs ne compte pas.
- kyfTopo n'écrit pas les valeurs par défaut, et met un objet par ligne.

### Mesures

Les longueurs sont dans l'unité du plan, un pixel à 100 %. L'axe des abscisses va vers la droite, celui des ordonnées **vers le bas**. Une place est un tableau `[x, y]`. Celle d'un équipement est le centre de son dessin.

### Identifiants

Un texte de 1 à 64 octets, sans caractère de contrôle, comparé à l'octet près. Les équipements, les câbles, les agrégats et les VLAN partagent le même ensemble : deux d'entre eux n'ont jamais le même. L'identifiant d'une interface n'est unique que dans son équipement.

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
| `vlans`, `devices`, `links`, `aggregates` | `[]` | Voir les tableaux suivants |

### `devices[]`

| Champ | Défaut | Sens |
|---|---|---|
| `id`, `kind`, `at` | obligatoires | `kind` : la clé du type, 64 caractères au plus. Un type que kyfTopo ne connaît pas est accepté et gardé |
| `name` | `""` | 120 caractères au plus |
| `size` | `normal` | `small`, `normal`, `large` |
| `address` | | 80 caractères au plus, sans contrôle de forme |
| `locked` | `false` | Ne se déplace ni ne se supprime |
| `interfaces` | `[]` | 4 096 au plus |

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

### `vlans` d'une interface ou d'un agrégat

| Champ | Défaut | Sens |
|---|---|---|
| `mode` | `access` | `access`, `trunk`, `hybrid` |
| `untagged` | | Le VLAN sans étiquette, de 1 à 4 094 |
| `tagged` | | Les VLAN étiquetés, en texte : `"20,30-40"`. De 1 à 500 morceaux, séparés par `,`, `;` ou des espaces ; kyfTopo écrit des virgules. Un texte vide est une erreur : sans VLAN étiqueté, le champ est absent |

### `links[]`

| Champ | Défaut | Sens |
|---|---|---|
| `id` | obligatoire | |
| `a`, `b` | obligatoires | `[équipement]` ou `[équipement, interface]` |
| `medium` | `copper` | `copper`, `singleModeFiber`, `multiModeFiber`, `dac`, `aoc`, `radio`, `cellular`, `fibreChannel`, `usb`, `console`, `virtual`, `wan`, `highAvailability`, `custom` |
| `style` | celui du support | `dashed`, `dotted` |
| `shape` | celle du schéma | `straight`, `angled`, `curved` |
| `points` | `[]` | Les points de passage, de `a` à `b`, 64 au plus |
| `landing` | | Le palier, placé à la main : `{"horizontal": y}` ou `{"vertical": x}`, de -1 000 000 à 1 000 000, jamais les deux |
| `bend` | | La courbure, de -2 000 à 2 000 |
| `speed` | | Comme une interface |
| `showsPorts` | celui du schéma | `true` ou `false` |
| `route` | | Voir plus bas |

Les équipements cités doivent exister. Une interface citée peut manquer : le câble tient alors à l'équipement.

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

### `vlans[]` à la racine

| Champ | Défaut | Sens |
|---|---|---|
| `id`, `number` | obligatoires | `number` de 1 à 4 094 |
| `name` | `""` | 80 caractères au plus |
| `color` | | `#rrggbb` |

## Bornes

| Quoi | Au plus | Au-delà |
|---|---|---|
| Équipements ; câbles ; agrégats | 20 000 de chaque | Refus |
| VLAN | 4 094 | Refus |
| Interfaces en tout | 500 000 | Refus |
| Points de passage en tout | 200 000 | Refus |
| Coordonnées d'un équipement ou d'un point de passage | 100 000 de chaque côté de zéro | Refus |
| Champs d'un même objet JSON, connus ou non | 10 000 | Refus |
| Objets et tableaux les uns dans les autres, dans la valeur d'un champ inconnu | 127 | Refus |
| Le schéma écrit, sans l'inconnu | 64 Mo | Refus |
| Champs inconnus de `document.json` | 8 Mo | Lecture seule |
| Champs inconnus de `manifest.json` | 32 Ko | Lecture seule |
| Entrées inconnues, décompressées | 48 Mo et 9 000 entrées | Lecture seule |
| `document.json` | 72 Mo | Refus |
| `manifest.json` | 64 Ko | Refus |
| `recovery.json` | 64 Ko | Ignoré |
| Toute l'archive décompressée | 128 Mo et 10 000 entrées | Refus |
| Le fichier | 136 Mo | Refus |

Un Ko vaut ici 1 024 octets, et un Mo 1 048 576.

## La copie de reprise

`recovery.json` est réservé aux copies de reprise, que kyfTopo garde dans ses propres dossiers. Il dit d'où vient le schéma. Il ne passe jamais dans un fichier enregistré, et kyfTopo n'en tient pas compte dans un fichier ordinaire : un autre programme n'a pas à l'écrire, ni à suivre ce qu'il dit.

## Exemples

`testdata/format/format-1.kyftopo` a chaque champ et chaque mot de ce format, et de l'inconnu à chaque niveau. `mots-inconnus.kyftopo`, à côté, a un mot inconnu dans chaque liste fermée.
