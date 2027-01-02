# 32. L'adressage, lu sur le schéma

**Statut :** accepté, 2 janvier 2027. Le panneau « Adressage », l'onglet « Réseau » et l'export en tableau s'en servent.

**Décision.** `kyf_app::addressing` lit les adresses de tout le schéma, toutes pages confondues, et rend des plages : ce qui y est pris, ce qui est libre, la prochaine libre, et ce qui est à vérifier. Rien ne s'écrit dans le fichier : le format ne change pas.

**D'où vient une plage.** Des sous-réseaux notés sur les VLAN. Dans leur champ, une virgule, un point-virgule ou un retour à la ligne collé les sépare ; entre parenthèses, « 10.0.20.0/24 (bureaux, wifi) », rien ne sépare. Sinon, d'une adresse avec son masque qui n'est dans aucune d'elles : la plage est alors « pas déclarée ». Une adresse seule (/32, /128) n'en fait pas une.

**La plus petite l'emporte.** Une adresse compte dans la plus petite plage qui la contient. L'espace d'une petite plage est retiré des libres de la grande : sinon, la grande proposerait une adresse qui est déjà à quelqu'un d'autre. Deux plages déclarées qui se recouvrent s'annoncent.

**Rien ne s'énumère.** Une plage est un intervalle, et les trous se lisent entre les adresses prises, triées. Un /8 ou un /64 coûte autant qu'un /30. Au-delà d'un million, en IPv6, le nombre exact n'aide plus : « plus d'un million ».

**Une adresse qui apparaît quelque part n'est jamais dite libre.** Dans un champ d'adresse mal écrit (« 10.0.10.1 (VIP) », « 10.0.10.1/33 », deux adresses à la suite), ou dans une passerelle, elle est tenue pour prise, et le champ s'annonce. Une adresse que son masque donne pour un réseau ou une diffusion, mais qui est au milieu de la plage déclarée, aussi. Ailleurs (un nom, une description, un DNS, une note, un sous-réseau écrit « 10.0.10.1/24 »), elle ne compte pas comme prise, mais elle est « À vérifier » : elle n'est ni proposée, ni comptée dans les libres, et la recherche dit où elle est écrite. Les écritures d'une adresse sont celles du masque des exports : mieux vaut en lire une de trop.

**Une suite, une liste, un bloc.** Ils se lisent dans tous les textes, sur une même ligne.

- « 10.0.10.1 - 10.0.10.10 », avec « – », « à », « au », « to », « .. » ou « … », espaces ou non, et « 10.0.10.1 - 10 » : rien de toute la suite ne se propose. Dans un champ d'adresse, ses deux bouts sont pris, et le milieu est « À vérifier ». Sur plusieurs plages, « 10.0.10.200 - 10.0.11.50 », elle se borne à chacune.
- Une suite compte quelle que soit sa longueur si ses deux bouts ont la même plus petite plage : « 10.20.0.50 - 10.20.15.250 » dans un /20. Elle ne retient rien dans les plages plus petites que celle-ci contient. Sinon, elle a 1 024 adresses au plus, et reste dans un seul réseau privé (10/8, 172.16/12 ou 192.168/16), ou toute publique ; en IPv6, dans un même /64. Sinon, « VPN 10.0.10.1 - 192.168.1.1 » ou « 10.0.10.1 - 10.0.20.1 » sont les deux bouts d'un lien : ils sont retenus, et rien entre. Une plage plus grande, 10.0.0.0/8, n'y change rien si l'un des bouts est dans une plage plus petite. Limite : une longue réserve DHCP à cheval sur deux plages ne retient que ses bouts.
- « 10.0.10.5 - 250 Go » : un nombre suivi d'une unité n'est pas une fin d'adresse. La liste des unités est fermée (Go, Mo, To, Ko, Gbit/s, Mbit/s, W, kW, V, A, %, m, cm, km, GHz, ms, dBm, °C, €, et leurs formes anglaises). Tout autre mot laisse la suite : « 10.0.10.100 à 150 réservées ». Dans le doute, c'est une suite.
- « 10.0.10.1/10.0.10.2 », « 10.0.10.1, .2 », « 10.0.10.1,2 », « 10.0.10.[1-5] » : chacune compte.
- « DHCP 10.0.10.128/25 » : le bloc ne se propose pas dans une plage plus grande, et il n'est pas pris. « LAN 10.0.10.0/24 » n'est que le nom de la plage : elle reste libre. Deux blocs joints, « 10.0.10.0/24 - 10.0.20.0/24 », sont un lien, pas une suite.

**La limite.** Ce que l'on ne comprend pas à côté d'une adresse (un mot, un signe inconnu) ne fait pas deviner une suite. Seules les adresses écrites sont retenues, la ligne s'affiche « À vérifier », et la réserve à côté de « Prochaine libre » couvre le reste.

**Une seule vérité.** Les doublons sont ceux de la Revue, calculés par le même code, avec les mêmes exceptions : paires en haute disponibilité, adresses virtuelles, clusters. L'adressage n'en trouve aucun de son côté. Une adresse secondaire y compte autant que la première.

**La passerelle** est celle que l'on a notée ; sinon, celle du seul équipement qui relie les réseaux par ses interfaces de VLAN ou ses sous-interfaces, dans plusieurs plages. Dans le doute, « pas notée ». Notée mais posée nulle part, elle compte comme prise.

**Hors de leur plage.** Le câble, ou l'interface, dit un VLAN ; l'adresse est dans la plage d'un autre. Un trunk en porte plusieurs et ne dit rien ; un VLAN sans plage non plus.

**Ce qui ne compte pas se dit.** DHCP, une adresse sans masque que rien ne situe, une adresse de réseau ou de diffusion sont listées à part, avec leur raison. La réserve « D'après ce schéma… » reste toujours en vue : une adresse libre ici peut être prise sur le vrai réseau.

**Le calcul se garde** tant que le schéma n'a pas changé. Il se fait sur un autre fil, après un court repos, et le tableau d'avant reste affiché en attendant. Le bouton « La donner à… » aussi : il ne part pas pour revenir, et la proposition se refait au clic. Si elle ne tient plus (adresse prise, doublon corrigé, port passé à un autre VLAN), rien ne change, et un message le dit. Les listes ne dessinent que ce qui se voit.

**Donner une adresse** est une commande ordinaire, que Ctrl+Z reprend. Elle garde le masque de la plage, et le message dit l'adresse qu'elle remplace. Elle est de la même famille : une IPv6 hors de sa plage n'est pas remplacée par une IPv4. Ce qui se tapait s'écrit d'abord ; si l'adresse n'est alors plus libre, elle ne se donne pas. En lecture seule, tout se lit et rien ne se donne.

**À l'export,** chaque plage a au moins une ligne : vide, ou déjà listée pour un autre VLAN, elle en garde une sans adresse, et l'export le dit. Le calcul se fait sur le vrai schéma, puis chaque valeur passe par le masque : une fois les adresses masquées, il n'y aurait plus de plage à trouver. Le fichier suit les règles du tableau des équipements (décision 26), formules comprises. Le tableau copié aussi.

**À revoir** si le schéma apprend un jour les étendues DHCP : la prochaine libre devra les éviter.
