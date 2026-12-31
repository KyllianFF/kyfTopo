# 8. Le fichier : tout se relit, rien ne se perd

**Statut :** accepté, 31 décembre 2026. Précise la [décision 2](0002-format.md). Le format lui-même est décrit dans [docs/format](../format/README.md).

**Décision.** Un schéma s'ouvre en entier, ou il est refusé avec un code. Ce que cette version ne connaît pas est gardé et réécrit. Tout ce qui s'ouvre en écriture peut se réécrire.

**Un crate sans disque.** `kyf_format` va des octets au document et retour. Il n'a ni chemin, ni date, ni nom d'utilisateur : il ne peut donc pas en mettre dans un fichier. Il ne connaît pas non plus le tracé : ses routes sont un type neutre, que `kyf_app` traduit.

**L'inconnu à part.** Il n'est pas dans le document, mais dans une table, `Kept`, rangée par identifiant. Aucune commande n'a donc à y penser. Supprimer un équipement ne l'enlève pas de la table : annuler le rend entier. Il ne s'écrit que si son objet est là. Une copie, qui a un autre identifiant, ne l'emporte pas.

C'est pourquoi un VLAN a maintenant un identifiant : deux VLAN peuvent avoir le même numéro.

**Lecture seule** quand réécrire ferait perdre quelque chose : format plus récent, fonction inconnue dans `requires`, trop d'inconnu pour être gardé. La session refuse alors toute commande, et `kyf_format` refuse d'écrire, même si l'on oublie de le demander.

**Les bornes.** Une seule règle : ce qui s'ouvre en écriture s'écrit encore, même si l'utilisateur remplit ensuite son schéma jusqu'à la limite.

- Le document porte sa propre taille : `Document::size()`, une borne haute de ce qu'il occupera une fois écrit, calculée sans rien écrire. Au-delà de 64 Mo, aucun document ne peut exister ; une commande de trop est refusée, et le schéma reste.
- L'inconnu a les siennes : 8 Mo de champs, 48 Mo d'entrées. Au-delà, lecture seule.
- Les bornes du fichier sont **la somme** : 72 Mo pour `document.json`, 128 Mo décompressés, 136 Mo pour le fichier et les titres de ses entrées. Une première version du plan arrêtait le fichier à 64 Mo. Un fichier de 60 Mo, presque tout en images inconnues, se serait ouvert, puis six mégaoctets de texte ajoutés l'auraient rendu impossible à enregistrer, copie de reprise comprise.
- Une entrée qui grossirait en se compressant est écrite telle quelle. Sinon, 48 Mo déjà compressés en feraient davantage.
- Il n'y a pas de limite au rapport de compression, comme cent pour un : un grand schéma très répétitif peut la dépasser sans malice. Ce qui protège est le compte de ce qui sort, arrêté à la taille annoncée, elle-même bornée.

Un essai ouvre un fichier à toutes ces limites à la fois, remplit le document jusqu'à la sienne, enregistre une copie de reprise et la rouvre.

**`recovery.json` est réservé.** Une copie de reprise doit dire d'où elle vient, donc porter un chemin. Gardé comme une entrée inconnue, ce chemin serait passé dans le fichier de l'utilisateur. Il est rendu à part, ne se garde jamais, et ne s'écrit que si on le demande. `Recovery.json` est refusé : pris pour une entrée inconnue, il aurait laissé passer ce chemin. Trouvé dans un fichier ordinaire, il ne change rien à l'ouverture, même illisible, et rien ne doit suivre ce qu'il dit : n'importe qui a pu l'écrire.

**Un lecteur de ZIP à nous.** Il n'accepte que ce que nous écrivons, et ce qu'en fait un outil courant qui recompresse le fichier. Il refuse ce qu'un autre lecteur pourrait comprendre autrement : deux entrées du même nom, des octets partagés ou que rien n'annonce, un chiffrement, un nom qui ressemble à un chemin, une annonce, un volume ou un dossier qui contredit la table. Les noms sont en ASCII : c'est le seul moyen simple que deux noms différents le soient pour tous les systèmes. Pour la même raison, une clé JSON en double est refusée partout.

**Le témoin.** `testdata/format/format-1.kyftopo` ne se réécrit jamais. Un essai le compare champ par champ : changer un mot du format, même par erreur, le fait échouer.

**Un nouveau format.** `format` n'augmente que si un ancien lecteur se tromperait. Un ajout garde le numéro ; un ajout qu'il serait faux d'ignorer s'annonce dans `requires`. Relever une borne ou élargir une valeur connue s'y annonce aussi : sinon, un ancien lecteur dirait le fichier abîmé. `mimetype` et `manifest.json` se lisent avant de juger le reste, et ne changeront jamais. Un ancien format monte une marche à la fois, sur le JSON, avant d'être lu.

**Les routes sont écrites, les étiquettes non.** Sans ses routes, un schéma travaillé se rouvre avec d'autres tracés : après 100 déplacements, 239 câbles sur 784 à 500 équipements. Elles pèsent 7 % du fichier. Les étiquettes se déduisent du document et des routes.

- Seules s'écrivent les routes des câbles dont les deux équipements sont encore où elles ont été choisies : le dessin peut avoir du retard sur le document.
- Si le tracé a dû simplifier, sur un schéma démesuré, aucune ne s'écrit : mieux vaut choisir de nouveau à l'ouverture.
- **Rien ne vérifie à l'ouverture qu'une route évite les équipements.** La promesse est de rouvrir le schéma tel qu'on l'a laissé. Or un câble peut passer sur un équipement faute de mieux, et y rester tant que rien ne bouge près de lui ; une vérification le déplacerait. Mesuré après 100 déplacements, en câbles dessinés autrement à la réouverture :

| Schéma | Avec vérification | Sans |
|---|---|---|
| Les cinq modèles, le siège, les faisceaux | 0 | 0 |
| 50 équipements, en peigne | 2 sur 81 | 0 |
| 500 équipements | 19 sur 784 | 0 |
| 2 000 équipements | 40 sur 3 115 | 0 |

Le prix : dans un fichier retouché à la main, ou après un changement du moteur, un câble peut passer sur un équipement jusqu'à ce qu'on déplace un de ses bouts. C'est une gêne de dessin, sans danger. Une route illisible, hors bornes ou d'une forme inconnue reste ignorée.

Suite possible, sans changer de format : une marque de plus sur ces routes, « vue ainsi à l'écran ». Celles qui ne l'ont pas pourraient alors être vérifiées. Il faudrait un contrôle à chaque enregistrement.

**Écarté.**

- Le paquet `zip` : ces contrôles restaient à écrire autour, et il en fait bien plus qu'il n'en faut.
- Les images et l'aperçu annoncés par la décision 2 : aucun écran ne s'en sert encore. Une entrée inconnue étant gardée, ils s'ajouteront sans changer de format.
- Une valeur illisible remplacée par la valeur par défaut, comme à l'import de kyfRev : à l'enregistrement, l'original serait perdu.

**Ce qu'on y perd.** Un fichier abîmé ne s'ouvre pas à moitié : ce sont les copies et les versions qui le rattrapent. Et choisir d'emblée la valeur par défaut à la place d'un mot inconnu ne l'efface pas : à l'écran, rien n'a changé, et il n'y a rien à annuler. Tout autre choix l'oublie ; il ne revient qu'avec « Annuler », car c'est le pas de l'historique qui le garde.
