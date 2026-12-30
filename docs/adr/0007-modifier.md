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

**Le choix courant demeure.** Après « Annuler » ou « Rétablir », la sélection reste ce qu'elle était, moins ce qui a disparu ; ce qui revient n'est pas choisi. C'est la règle de kyfRev. Rendre la sélection du pas changeait le choix sans qu'on le demande : Suppr, juste après, retirait autre chose que l'objet qu'on venait de choisir. L'historique garde encore la sélection de chaque côté d'un pas ; la session ne la lit plus.

**Un câble compté est un câble du document.** Un agrégat de quatre câbles se choisit d'un clic et se dessine d'un trait, mais il compte pour quatre, dans le message de suppression comme dans « 4 éléments ». La spécification du lot le comptait pour un ; le nombre dit plutôt ce qui disparaît du schéma.

La mémoire d'un état dit aussi où étaient les équipements quand ses routes ont été choisies. Revenir à un état la rend telle quelle : l'action suivante sait donc ce qui a bougé, et un câble sur lequel un équipement vient de se poser s'écarte, plan attendu ou non. Une seule route échappe à ce contrôle, celle de la dernière image d'un geste, et seulement tant que rien d'autre ne change.

**Au lâcher, le plan reprend la dernière image.** Deux exceptions. Au-delà de 1 000 câbles à router pendant le geste, l'image prend la route habituelle sans chercher, et le plan choisit ensuite : à 2 000 équipements dont un sur deux se déplace, 1 438 câbles sur 2 486 changent alors de route. Et si le décalage n'est pas entier, un câble dont les deux bouts bougent se recale d'une unité environ.

**Écarté.**

- Une commande inverse, écrite à la main : il en faudrait une par commande, donc une occasion d'erreur par commande.
- Une copie entière par pas : trop de mémoire, et le journal du lot 4 a besoin de différences.
- Garder toutes les routes à chaque pas : une centaine de mégaoctets à 2 000 équipements, au lieu des seules routes changées.
- Modifier en place : un échec au milieu laisserait un document à moitié changé.

**Les références absentes.** Un vieux fichier peut citer une interface qui n'existe pas. Le refuser empêcherait de l'ouvrir : `Document::dangling` les liste, et un essai vérifie qu'aucune commande n'en ajoute.

**Ce qu'on y perd.** Déplacer 2 000 équipements d'un coup garde 2,6 Mo par pas : la borne ne laisse alors qu'une centaine de pas. Un déplacement ordinaire en prend moins de 3 Ko. Une différence ne porte que des équipements, des câbles et des agrégats ; le titre, les VLAN et les réglages du schéma s'y ajouteront quand une commande les changera.
