# 7. Modifier : des différences, et un seul document partagé

**Statut :** accepté, 30 décembre 2026.

**Décision.** Le document ne change jamais en place. Une commande dit ce qui est voulu ; `kyf_edit` en tire une différence ; `Document::apply` rend un nouveau document.

- **Une différence** donne, pour chaque objet touché, son contenu et son rang avant et après. Le rang compte : l'ordre du document décide du dessin et du choix des routes. Un objet rendu en fin de liste changerait le plan après « Annuler ».
- **Tout ou rien.** Le nouveau document passe par les mêmes contrôles qu'à la lecture. S'ils échouent, l'ancien est intact.
- **Le bon document.** L'objet d'avant doit être à sa place et égal, sinon la différence est refusée.
- **Annuler** applique la différence retournée ; **Rétablir** l'applique à nouveau. Une flèche tenue ne fait qu'un pas.
- **Bornes** : 200 pas, et 256 Mo estimés. Les plus anciens partent ; le dernier reste toujours.
- **Un refus** est un code et ses paramètres, jamais une phrase.

**Un seul `Arc<Document>`.** Le plan d'origine partageait chaque objet. La session, le calcul en arrière-plan et l'écran partagent plutôt le document entier. Tout reconstruire à 2 000 équipements prend 1,2 ms ; un partage objet par objet en gagnerait moins d'une, et changerait les listes que lisent quatre crates.

**Un plan ne change jamais.** Tracés, scène, index et étiquettes d'un document forment un `Plan`, calculé à part et remplacé d'un coup. Entre une action et son plan, l'écran montre encore l'ancien, et tous les rangs sont ceux de l'ancien document : la session retrouve chaque objet par son identifiant, et ne laisse plus viser ce qui est parti. Un état a un numéro que rien d'autre ne porte ; un plan calculé pour un autre état est jeté.

**Annuler rend aussi le même dessin.** Chaque pas garde, dans les deux sens, les routes de câbles qu'il a fait changer. Elles ne sont connues qu'à l'arrivée du plan : les deux pas voisins sont alors refaits. Un plan sauté, quand les actions vont plus vite que lui, ne fait donc rien perdre.

**Le choix courant demeure.** Après « Annuler » ou « Rétablir », la sélection reste ce qu'elle était, moins ce qui a disparu ; ce qui revient n'est pas choisi. C'est la règle de kyfRev. Rendre la sélection du pas changeait le choix sans qu'on le demande : Suppr, juste après, retirait autre chose que l'objet qu'on venait de choisir..

**Un câble compté est un câble du document.** Un agrégat de quatre câbles se choisit d'un clic et se dessine d'un trait, mais il compte pour quatre, dans le message de suppression comme dans « 4 éléments ». La spécification du lot le comptait pour un ; le nombre dit plutôt ce qui disparaît du schéma.

La mémoire d'un état dit aussi où étaient les équipements quand ses routes ont été choisies. Revenir à un état la rend telle quelle : l'action suivante sait donc ce qui a bougé, et un câble sur lequel un équipement vient de se poser s'écarte, plan attendu ou non. Une seule route échappe à ce contrôle, celle de la dernière image d'un geste, et seulement tant que rien d'autre ne change.

**Au lâcher, le plan reprend la dernière image.** Deux exceptions. Au-delà de 1 000 câbles à router pendant le geste, l'image prend la route habituelle sans chercher, et le plan choisit ensuite : à 2 000 équipements dont un sur deux se déplace, 1 438 câbles sur 2 486 changent alors de route. Et si le décalage n'est pas entier, un câble dont les deux bouts bougent se recale d'une unité environ.

**Ajouter ne casse rien.** Ce qui arrive se place après le reste, sous des identifiants tirés au hasard et comparés à ceux des équipements, des câbles et des agrégats du schéma. Un collage évite aussi tous ceux de l'original. Une interface n'est unique que dans son équipement.

- **Les bornes sont celles de la lecture** : 20 000 équipements, câbles ou agrégats, 500 000 interfaces, 200 000 points de passage. Au-delà, la commande est refusée en entier, avant tout travail : le schéma ne se rouvrirait pas. Elles ont une seule source, `kyf_model`. La taille du schéma écrit en est une autre, de 64 Mo : voir la [décision 8](0008-fichier.md).
- **Une copie ne dépend de rien.** Elle laisse les adresses et le verrou, et ne cite que ce qu'elle porte. Un câble dont l'interface manquait déjà est gardé sans interface ; kyfRev le perdait.
- **La copie d'une copie** s'appelle « SW 1 copie 2 », pas « SW 1 copie copie ». Un nom trop long est coupé avant « copie ».
- **Les noms des VLAN ne suivent pas** d'un schéma à l'autre : seuls leurs numéros sont dans les interfaces.
- **Une copie double se voit toujours** : elle va à droite et en bas, sinon vers le premier des trois autres coins où elle tient dans le plan sans tomber exactement sur un équipement. Une cinquième copie du même original n'a plus de coin libre et recouvre la première. Au bord du plan, un collage décalé part de l'autre côté.
- **Un nom** est nettoyé comme à la lecture : une ligne, aucun signe invisible, sauf ceux qui tiennent un emoji. Un signe invisible ou de sens d'écriture s'en va sans laisser d'espace ; une fin de ligne, un caractère de contrôle et l'espace sans largeur en laissent une. Un accent écrit à part se joint à sa lettre, de À à ž, et pour ș et ț : « Réseau » n'a donc qu'une écriture. Restent deux écritures pour une lettre à deux accents, comme en vietnamien, et pour les autres alphabets : une table complète demanderait une dépendance. Un drapeau de région, comme celui de l'Écosse, redevient un drapeau noir. Le verrou tient la place d'un équipement, pas son nom, comme dans kyfRev.
- **Un type inconnu** est refusé. kyfRev posait un « Générique » à la place, sans le dire.

**Relier.** Un câble et les ports ajoutés pour lui arrivent en un seul pas : renoncer ne laisse rien.

- **Un port est libre, ou dit pourquoi il ne l'est pas** : déjà un câble, câblé sur une autre page, agrégat déjà câblé, radio, interface logique. La lecture ne reprend qu'une page : elle note sur le port le câble qu'elle écarte. Le menu et la commande posent la même question à la même fonction.
- **Le port proposé** suit kyfRev : ni console, ni USB, ni radio, ni port coupé ; la gestion et les ports déjà réglés en dernier. Viennent dans l'ordre le genre du support, celui du port de l'autre bout, puis un genre compatible.
- **« Automatique » propose toujours un port libre** s'il en reste un à proposer, même d'un genre qui ne va pas avec le premier. C'est un écart à la règle 5 de la partie 4.2 de la spécification, et à kyfRev, qui ajouteraient un port : d'un switch vers un cœur tout en fibre, un port de plus serait faux, et changer le premier port, déjà choisi, se ferait dans le dos de l'utilisateur.
- **Un schéma du format 1** ne dit pas ses interfaces : elles viennent du catalogue, comme dans kyfRev. Un câble y prend le port qu'il nomme, sinon le premier libre du bon genre, sinon un port ajouté.
- **Rebrancher un bout** ne touche ni à l'autre, ni au support, ni au débit, ni au tracé, ni aux agrégats, comme dans kyfRev. Les ports du câble en main sont libres pour lui.
- **Changer le port d'un bout** depuis la barre, sur le même équipement, garde le câble dans son agrégat : le nouveau port y prend la place de l'ancien, dans le même pas. L'agrégat ne se vide donc jamais et garde ses VLAN. Un port partagé où passe un autre câble n'y entre pas, et n'en sort pas : cet autre câble changerait de VLAN.
- **Régler des câbles** se fait d'un pas pour toute une sélection : un agrégat de quatre câbles se choisit d'un clic. Un câble qui a déjà la forme voulue par le schéma continue de le suivre.
- **Un port se retire s'il ne sert à rien** : ni câble, ni câble d'une autre page, ni agrégat. Le retirer avec son câble effacerait un lien que l'on ne voit pas dans la liste. Celui que l'on ajoute est le dernier, et son nom suit celui du dernier port numéroté.
- **Déclarer un VLAN** se joint au pas qui vient de l'écrire sur un port, tant que rien d'autre n'a changé : un seul Ctrl+Z défait les deux. Un seul pas change donc après coup, et seulement dans les réglages du schéma. Déclarer un numéro déjà déclaré ne fait rien.
- **Un support qui ne va pas au port** est accepté, comme dans kyfRev : la revue le dira. Le refuser empêcherait de dessiner un réseau tel qu'il est.
- **Un équipement relié à lui-même** est refusé : la lecture écarte déjà ces câbles.
- **Ce qui arrive ne recouvre rien.** Posé, relié, collé ou dupliqué, un équipement ne touche ni un autre équipement ni ce qui s'écrit à côté de lui. La place visée se prend telle quelle si elle est libre ; sinon `kyf_app` cherche la meilleure, parce que `kyf_edit` ne sait pas où s'écrivent les noms : à l'écran d'abord, près, aérée, alignée, et de préférence pas sur un câble. Si l'écran est plein, elle est juste après, et la vue suit. Un groupe se cherche case par case ; s'il y faut trop de comparaisons, il se pose comme un seul rectangle, toujours au plus près. L'aperçu demande cette place à la même fonction. Empiler deux équipements reste possible en les déplaçant.
- **Poser et relier** est une seule commande : l'équipement, son câble et le port ajouté arrivent en un pas, ou rien n'arrive. Les ports sont ceux que « Connecter » proposerait, et la ligne « / » les demande à la même fonction que la commande : elle n'annonce rien d'autre que ce qui se fera. Seule différence avec « Connecter », qui montre tous les ports : un port d'agrégat n'est jamais pris, même sans câble. S'il ne reste que ceux-là, un port s'ajoute.
- **L'ordre du menu** : les séries de ports gardent l'ordre de l'équipement ; dans chacune, 1/2 vient avant 1/10.
- **Un mot inconnu** dans le genre, la nature ou le rôle d'une interface vaut un mot absent, comme dans kyfRev : le fichier s'ouvre.

**Un lecteur d'écran voit tous les équipements à l'écran.** Tab n'en atteint que trois à la fois, le précédent, le courant et le suivant : avec 2 000 équipements, il faudrait autant de touches pour en sortir. Un lecteur d'écran explore aussi au doigt et par listes : il reçoit un nœud par équipement visible, avec sa place, un clic et le clavier. Une image entière à 2 000 équipements prend alors 2,3 ms, et rien de tout cela ne se calcule sans lecteur d'écran. Les câbles, eux, ne s'atteignent que par Tab : leur boîte couvrirait les équipements qu'ils contournent. Un panneau a une place, et ce qui a défilé hors de lui n'en a plus : sinon l'un ou l'autre cacherait ce qui est à côté.

**Écarté.**

- Une commande inverse, écrite à la main : il en faudrait une par commande, donc une occasion d'erreur par commande.
- Une copie entière par pas : trop de mémoire, et le journal du lot 4 a besoin de différences.
- Garder toutes les routes à chaque pas : une centaine de mégaoctets à 2 000 équipements, au lieu des seules routes changées.
- Modifier en place : un échec au milieu laisserait un document à moitié changé.

**Les références absentes.** Un vieux fichier peut citer une interface qui n'existe pas. Le refuser empêcherait de l'ouvrir : `Document::dangling` les liste, et un essai vérifie qu'aucune commande n'en ajoute.

**Ce qu'on y perd.** Déplacer 2 000 équipements d'un coup garde 2,6 Mo par pas : la borne ne laisse alors qu'une centaine de pas. Un déplacement ordinaire en prend moins de 3 Ko. Une différence porte des équipements, des câbles et des agrégats ; les réglages du schéma, VLAN compris, y entrent en entier quand une commande les change.
