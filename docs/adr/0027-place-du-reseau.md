# 27. Une place pour le réseau, et dire ce que l'on ne sait pas

**Statut :** accepté, 1er janvier 2027. Précise les décisions [2](0002-format.md) et [8](0008-fichier.md). Les champs sont dans [docs/format](../format/README.md).

**Pourquoi maintenant.** Les protocoles, les routes et la simulation viendront après la version 0.1.0. Mais cette version restera sur des postes, et des fichiers seront écrits avec elle. Ce qui suit ne se rattrape pas après coup.

**Le nom `network` est réservé** à la racine, sur un équipement, une interface, un agrégat, un câble, une relation et un VLAN, et comme mot de `requires`. Rien ne s'y écrit encore : des champs vides, dessinés d'avance, le seraient mal et pour toujours. Un autre programme qui a besoin de ses propres champs les nomme en `x-`.

- Un objet à part, et non des champs à plat : un témoin porte déjà `mtu` ou `hash` comme champs inconnus, et leur donner un sens le ferait échouer.
- Chaque réglage vivra sur l'objet qu'il règle. Une liste à part, qui citerait des objets, mentirait dès qu'une version d'avant en supprime un.
- `network` ne s'annonce pas dans `requires` : rien de ce que montre la 0.1.0 ne devient faux sans lui, et elle doit pouvoir corriger un nom.

**Une version d'avant ne perd rien de `network`** quand elle renomme, déplace, supprime un autre objet, annule ou réécrit. Il part avec l'objet que l'on supprime, et revient avec « Annuler ». Une copie ne l'a pas. Un témoin et des essais le prouvent avec les gestes de la session. Une relation a son propre témoin : un schéma qui en a une s'ouvre encore en lecture seule, et le fichier demeure alors tel quel. Les commandes et l'écriture la gardent déjà. Son contenu a des noms en `x-`, pour rester valable quand `network` aura un sens.

**Un tunnel n'est pas un câble.** Il s'écrit en relation, et ses réglages iront dans le `network` de celle-ci ou de ses équipements. Écrit dans `links`, une version d'avant le prendrait pour un chemin de secours, et sa revue tairait une vraie coupure.

**Le champ `vxlan` d'un VLAN n'aura jamais de sens.** Le témoin `format-1-details` l'emploie comme champ inconnu, et un témoin ne se refait pas. Le VNI ira dans le `network` de l'équipement : deux équipements peuvent en donner un différent au même VLAN.

**La négociation d'un agrégat a quatre réponses** : LACP actif, LACP passif, statique, et « Non précisé ». Jusqu'ici, « statique » et « on ne sait pas » s'écrivaient pareil : rien. Le mot `static` les sépare, et l'absence veut dire « pas dit ». Un fichier déjà écrit s'ouvre donc comme « Non précisé », et se réécrit à l'identique. « Statique » se dit seulement si quelqu'un l'a choisi.

Un mot qu'une version plus récente écrirait n'est pas une absence : l'écran le dit, ne retient aucun choix, et le garde tant que l'on n'en fait pas un. Un dessin ou une copie masquée, qui le perdent, le disent.

Un nouvel agrégat est « Non précisé » tant que rien n'est choisi. « LACP » était proposé d'office : un choix que personne n'avait fait passait pour un fait, et un calcul s'y serait fié.

**Le VLAN d'une interface se dit toujours au même endroit.** Une interface de VLAN a le sien dans `vlans.untagged`. Une sous-interface a un seul numéro dans `vlans.tagged`, en mode `trunk`, car une liste étiquetée ne compte pas en mode accès. Ce n'est qu'une convention : le code ne la contrôle pas, et l'import de kyfRev reprend ce que le fichier dit. Une sous-interface que kyfRev donne en mode accès arrive donc en `untagged`. À reprendre quand un calcul s'en servira.

**Aucun écran ne modifie `details.members`**, les membres d'une pile, tant qu'un membre n'a pas de numéro pour le reconnaître. Un membre modifié perdrait ses champs inconnus, comme le dit le format : une version d'avant effacerait ainsi, en corrigeant un numéro de série, ce qu'une plus récente a noté de ce membre. La première version qui les modifie ajoute d'abord `number`. Seul un export masqué y touche aujourd'hui, et il écarte déjà tout l'inconnu. Les `members` d'un agrégat, eux, sont de simples identifiants : ils se modifient.

**Écarté.**

- Garder l'absence pour « statique » et ajouter un mot pour « pas dit » : tous les fichiers déjà écrits affirmeraient ce que personne n'a dit.
- Mettre `network` dans `requires` dès maintenant : un fichier s'ouvrirait en lecture seule sans raison.

**Ce qu'on y perd.** Un agrégat que son auteur savait statique, enregistré avant ce mot, redevient « Non précisé ». Il suffit de le redire.
