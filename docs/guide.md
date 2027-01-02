# Guide de kyfTopo 0.1.0

kyfTopo dessine des schémas de réseau sous Windows. Il marche sans Internet, et chaque schéma est un fichier à vous. Ce guide se lit en une dizaine de minutes ; les réseaux des exemples sont inventés.

[Où est quoi](#où-est-quoi) · [Installer](#installer-et-retirer) · [Premier schéma](#un-premier-schéma-en-cinq-gestes) · [Équipements et câbles](#équipements-câbles-ports-et-vlan) · [Adressage](#adressage) · [Pages](#pages) · [Zones, notes et relations](#zones-textes-notes-et-relations) · [Ranger](#ranger) · [Revue](#revue) · [Présenter](#présenter) · [Importer et exporter](#importer-et-exporter) · [Partager](#partager-sans-montrer-noms-ni-adresses) · [Fichiers](#fichiers-brouillons-versions-corbeille) · [Raccourcis](#raccourcis-clavier) · [Réglages](#réglages) · [Problèmes](#problèmes-courants) · [Limites](#ce-que-kyftopo-ne-fait-pas)

## Où est quoi

- **En haut, le fichier.** « kyfTopo » ouvre le menu : ouvrir, importer, enregistrer, versions, paramètres, thème. Puis « Mes schémas », les schémas ouverts, « + », annuler et rétablir, la recherche, « Adresses », « Revue », « Exporter » et « Présenter ». Le vide et « Enregistré à… » déplacent la fenêtre.
- **Sur le plan**, les sept outils : sélection, déplacement, « Ajouter », « Connecter », « Relation », « Zone » et « Texte ».
- **En bas, la page et la façon de la regarder.** Les pages, « + », « Réorganiser », la vue (« Physique » ou un VLAN), « Voisinage », « Légende », « Affichage », le zoom et « Tout voir ».

Dans une fenêtre étroite, des boutons perdent leur mot. Plus étroite encore, ceux du haut passent dans le menu « kyfTopo », « Légende » dans « Affichage », « Nouvelle page » dans la liste des pages, et le pourcentage ouvre le zoom.

`F6` mène du haut au plan, puis au panneau ouvert et au pied.

## Installer et retirer

Il faut Windows 10 ou 11, en 64 bits. Ni mot de passe administrateur, ni connexion pendant l'installation.

La 0.1.0 n'est pas encore publiée : ces étapes vaudront dès sa sortie.

1. Téléchargez `kyfTopo-0.1.0-installateur.exe` sur la [page des versions](https://github.com/KyllianFF/kyfTopo/releases), et nulle part ailleurs.
2. Vérifiez son empreinte (ci-dessous).
3. Ouvrez-le d'un double clic, puis « Installer ». « Personnaliser… » change le dossier, les raccourcis et les types de fichiers.

Ne le lancez pas « en tant qu'administrateur » : il refuse, car il installe kyfTopo pour vous seul.

### L'avertissement de Windows

L'installateur n'est **pas signé**. Windows ne peut donc pas dire qui l'a fait, et SmartScreen affiche souvent « Windows a protégé votre ordinateur ». Ce message ne dit pas que le fichier est dangereux, ni qu'il est sûr. À vous de vérifier que c'est le bon. Dans PowerShell, depuis le dossier du téléchargement :

```powershell
Get-FileHash .\kyfTopo-0.1.0-installateur.exe -Algorithm SHA256
```

Comparez le résultat à l'empreinte publiée à côté du fichier, sur la page des versions.

- **Elle est différente** : n'ouvrez pas le fichier. Supprimez-le et téléchargez-le de nouveau.
- **Elle est la même** : le fichier est arrivé entier, tel qu'il a été publié. Vous pouvez choisir « Informations complémentaires », puis « Exécuter quand même ». L'empreinte ne prouve rien de plus : elle vient de la même page que le fichier.

Si Windows bloque sans proposer de continuer (Contrôle intelligent des applications, antivirus, règle de votre entreprise), **ne coupez pas cette protection pour kyfTopo**. Sur un poste professionnel, demandez à votre service informatique.

### Mettre à jour, retirer

- **Mettre à jour** : lancez l'installateur de la nouvelle version. Vos schémas et vos réglages ne changent pas. kyfTopo ne se connecte à rien : il ne vous préviendra pas d'une nouvelle version.
- **Réparer** : relancez l'installateur de la même version, puis « Réparer ».
- **Retirer** : Paramètres de Windows, « Applications installées », kyfTopo. Vos schémas ne sont jamais supprimés. Vos réglages, versions et brouillons restent aussi, sauf si vous décochez « Garder mes réglages, mes versions et mes brouillons ».
- **Sur un parc de postes** : [installer et retirer sans fenêtre](installation-silencieuse.md).

## Un premier schéma en cinq gestes

1. **Ouvrir un plan.** Sur l'accueil, prenez un modèle (« Petit bureau », par exemple) ou « Nouveau schéma » (`Ctrl+N`).
2. **Poser.** `A` ouvre le catalogue. Cliquez « Switch administrable », puis le plan. Faites de même avec un poste.
3. **Relier.** Cliquez dans le vide pour ne rien choisir, puis `C`. Cliquez le switch, `Entrée` pour le port proposé, cliquez le poste, `Entrée`.
4. **Nommer.** Un double clic sur un équipement change son nom. Un clic ouvre ses propriétés : son adresse est dans l'onglet « Réseau ».
5. **Enregistrer.** `Ctrl+S` une fois. Ensuite, kyfTopo enregistre tout seul.

Une erreur ? `Ctrl+Z`. Pour se déplacer : la molette zoome, le bouton du milieu (ou `Espace` maintenu) fait glisser le plan, `Ctrl+1` montre tout.

## Équipements, câbles, ports et VLAN

**Ajouter plus vite.** `/` cherche un équipement et le pose sous le pointeur. Si un équipement est choisi, `Ctrl+Entrée` pose le nouveau **et** le relie. Quand rien n'est choisi, `S` pose un switch et `F` un pare-feu. Dans le catalogue, `Maj` et un clic posent tout de suite et le laissent ouvert.

**Choisir.** Un clic ; `Ctrl` ou `Maj` en ajoute ; glisser dans le vide trace un cadre. `Ctrl+F` trouve un équipement par son nom ou son adresse. Une copie ne reprend ni les adresses, ni les numéros de série et d'inventaire, ni le nom d'hôte.

**Relier.** La flèche de « Connecter » choisit le type de câble ; sinon, il se règle d'après les ports. Près d'un câble choisi, une petite barre change ses ports ou son type, et le retire. Ses deux bouts se reprennent à la souris.

**Propriétés.** Le tiroir s'ouvre d'un clic s'il a la place, sinon avec `Alt+Entrée`. Déplacer un équipement ne l'ouvre pas.

| Onglet | Ce qu'on y règle |
|---|---|
| Général | nom, description, statut (en service, prévu, en maintenance, hors service), criticité, câbles, relations, taille sur le plan |
| Ports | la façade et la liste : nom, débit, description, mode, VLAN, VLAN voix, port désactivé, agrégats |
| Réseau | l'adresse de gestion et la prochaine libre, la passerelle, les serveurs DNS, les VLAN de ses ports, les adresses des ports |
| Inventaire | emplacement, fabricant, modèle, numéros, fin de garantie, notes techniques |

Plusieurs équipements choisis se règlent ensemble.

**VLAN.** Un port est en « Accès », « Trunk » ou « Hybride ». Les VLAN tagués s'écrivent `10,20,30-40`. Cochez plusieurs ports pour les régler d'un coup ; sur la façade, `Ctrl`+clic ou `Maj`+clic les choisit, et un clic seul ouvre ce port et replie les autres. Dans la liste, on en déplie autant que l'on veut ; la façade grise et souligne ceux qui le sont. Changer de filtre les replie tous. Dans « Réseau », donnez un VLAN à une suite de ports : `1/21-1/24, 1/28`. Un clic sur l'un des VLAN n'y montre que ses ports ; sa croix, dans « Ports », les montre tous de nouveau. Depuis un câble, « VLAN du schéma… » donne à chaque VLAN un nom, des sous-réseaux et une couleur. Sur le plan, `T` veut dire tagué et `U` non tagué.

**Agrégats.** Choisissez au moins deux câbles entre les deux mêmes équipements, puis clic droit, « Réunir en agrégat… ». Sa négociation se choisit : LACP actif, LACP passif ou statique.

**Suivre un VLAN.** La liste « Physique », en bas, contient les VLAN du schéma. Le plan pâlit là où celui que vous choisissez ne passe pas. Son nom prend la place de « Physique », avec deux flèches pour passer au précédent ou au suivant, et une croix pour revenir. Si la place le permet, le pied dit combien de câbles le portent, et combien d'un seul côté.

**Voisinage** (`N`). Choisissez un équipement, puis « Voisinage », en bas. Le plan ne montre plus que lui et ceux qu'un câble relie directement à lui sur cette page. Rien ne bouge. « + 4 » à côté d'un voisin compte ses câbles cachés : un clic passe à son voisinage. `N` de nouveau rend la page, au même endroit. Aller à un équipement caché, par la recherche ou la Revue, la rend aussi. Tout se modifie pendant ce temps, et ce que vous ajoutez reste visible. Retirer un voisin retire aussi ses câbles cachés : le message le dit. Une zone se voit, mais ne se choisit pas. Images, PDF et « Présenter » gardent la page entière.

**Ce que le plan écrit.** L'œil, en bas (« Affichage »), montre « Noms », « Adresses et VLAN » ou « Tout », change la forme des câbles, et montre ou cache les relations. « Légende », à côté (`L`), montre ou cache la légende. Les ports s'écrivent à partir de 150 %.

## Adressage

« Adresses », en haut à droite, ouvre le panneau « Adressage » ; « Adressage… », dans l'onglet « Réseau », aussi. Il lit les adresses de toutes les pages et les range par plage : passerelle, adresses prises et libres, prochaine libre, doublons, adresses hors de leur plage. Un clic sur une plage donne son détail. « Chercher une adresse, un nom » dit si une adresse est prise, et par qui.

**D'où viennent les plages.** Du champ « Sous-réseaux » de chaque VLAN, dans « VLAN du schéma… » (liste « Physique »). On peut en écrire plusieurs, en IPv4 ou en IPv6, séparés par une virgule : `10.0.20.0/24, 2001:db8:20::/64`. Sinon, d'une adresse écrite avec son masque, comme `10.0.10.21/24` : la plage est alors « Pas déclarée ».

**Prendre une adresse.** La « Prochaine libre » de chaque plage se copie. Dans l'onglet « Réseau », kyfTopo la propose aussi à un équipement dont l'adresse est en double, et « La donner à… » l'écrit. Si le VLAN a sa plage, il la propose de même quand l'adresse manque ou n'est pas dans la bonne. `Ctrl+Z` annule.

**« Libre » veut dire libre sur ce schéma.** Une adresse donnée par DHCP, ou jamais notée, n'y est pas : vérifiez sur le réseau avant de la prendre. Une adresse écrite dans un nom, une description, une note, une zone ou une relation n'est pas proposée : elle est « À vérifier ».

**Une suite écrite en clair compte en entier.** Avec « 10.0.10.100 à 150 réservées », aucune adresse de 100 à 150 n'est proposée. Un lien entre deux réseaux, comme « 10.0.10.1 - 192.168.1.1 », ne retient que ses deux bouts. Une formule que kyfTopo ne comprend pas ne retient que les adresses écrites : relisez la ligne « À vérifier ».

« Copier le tableau » copie les plages pour un tableur. Pour une ligne par adresse prise, exportez en « Tableau (.csv) », contenu « Adressage ».

## Pages

Les pages sont en bas à gauche, une par onglet. Un clic y va ; un clic droit les renomme, les duplique, les range ou les retire ; un double clic les renomme. « + » en ajoute une. Un clic sur la page que vous regardez ouvre la liste de toutes. `Ctrl+Page préc.` et `Ctrl+Page suiv.` passent de l'une à l'autre.

- **Un équipement sur plusieurs pages** : clic droit, « Montrer aussi sur… ». C'est le même partout, avec une place sur chaque page.
- **Un câble vers une autre page** finit par un renvoi. Un clic y mène.
- **Retirer** : « Retirer de cette page » le laisse sur les autres, « Retirer du schéma » l'enlève partout.

## Zones, textes, notes et relations

**Zone** (`Z`) : un site, un bâtiment, une salle ou une zone. Tracez le cadre, ou choisissez d'abord des équipements pour les entourer. Une zone se prend par son bord ou son titre, et emporte ce qu'elle contient. Avec `Alt`, elle bouge seule. La retirer laisse ses équipements.

**Texte** (`T`) : un texte simple, ou une note « Info », « Attention » ou « Routage ». Cliquez, écrivez, puis `Ctrl+Entrée` ou un clic ailleurs. `Échap` renonce. 4 000 signes au plus. Une note reste un texte : « Routage » n'est lu par aucun calcul.

**Relation** (`R`) : ce qui lie deux équipements sans câble, comme « SRV-Web utilise SRV-Base ». Choisissez la sorte, puis cliquez les deux équipements. Il y en a quinze, dont « Flux vers », « Sauvegarde vers », « Surveille » et « Tunnel VPN avec ». Le nom est facultatif. Elle se dessine en arc fin et en tirets. kyfTopo ne vérifie pas qu'elle existe, et la Revue ne lit que les câbles.

« Affichage » les montre « Toutes », « Du choisi » ou « Aucune ». À partir de 21 sur une page, seules celles de l'équipement choisi se montrent au départ. « Relations du schéma… », au bas du menu « Relation », les liste et les cherche.

## Ranger

« Réorganiser », en bas, ouvre :

- « Aligner en ligne », « Aligner en colonne », « Espacer également », pour les équipements choisis ;
- « Redresser… » met en ligne ce qui l'est presque, sans changer la forme du plan ;
- « Ranger par rôle… » met Internet en haut, puis les pare-feu et les routeurs, le cœur, les switchs, et les serveurs et les postes en bas.

Les deux derniers montrent un aperçu : rien ne change avant « Garder ». Ils touchent la page affichée, ou seulement les équipements choisis. Un équipement ou une zone verrouillés ne bougent pas. kyfTopo peut répondre « Rien de mieux trouvé. »

Une zone suit ses équipements. Si elle devait en couvrir d'autres, elle reste en place. Une note suit l'équipement dont elle est tout près, ou reste dans sa zone. L'aperçu compte les notes qui suivent et celles qui restent à part. Dans une zone très serrée, une note peut encore en sortir : regardez l'aperçu.

## Revue

« Revue », en haut à droite, liste des points à vérifier. Un clic sur un point le montre sur le plan. Elle cherche **quatre choses, et rien d'autre** :

- deux équipements avec la même adresse ;
- des VLAN différents aux deux bouts d'un câble ;
- deux bouts d'un agrégat qui ne s'accordent pas ;
- un équipement dont la panne coupe plusieurs parties du réseau.

« Ignorer » met de côté un point accepté, et « Rétablir » le ramène. Il revient seul si ce qu'il signale change.

Le nombre à côté de « Revue » compte les points de tout le schéma, sans ceux que vous ignorez. Il suit vos changements après une seconde ; en attendant, l'ancien nombre reste, en gris. Au-delà de 99, « 99+ » : la bulle donne le vrai nombre.

**Pour les pannes**, le plan doit contenir l'équipement « Internet », relié au reste. kyfTopo cherche alors les points uniques de panne d'après les câbles de la page affichée. Il ne simule pas une panne, et ne connaît ni spanning tree, ni bascule, ni routage.

Une Revue vide ne prouve pas que le réseau est juste. Rien n'est lu sur vos appareils, et rien n'est corrigé tout seul.

## Présenter

`P` montre le plan seul, en plein écran. `←` et `→` changent de page, `L` ouvre la légende, `Échap` quitte. La barre s'efface après trois secondes. Rien ne se modifie pendant ce temps, et vos messages attendent la fin.

« Masquer les adresses » retire du plan les adresses IP et MAC. Les noms restent. Une adresse MAC faite de douze chiffres collés peut rester lisible, et des nombres qui ressemblent à une adresse peuvent disparaître.

## Importer et exporter

### Importer

« Importer un schéma… » est sur l'accueil et dans le menu « kyfTopo », en haut à gauche. Un compte rendu dit ce qui est repris, approché et laissé. Rien n'est posé avant « Garder », et votre fichier d'origine ne change pas.

| Depuis | Repris | Perdu ou approché |
|---|---|---|
| kyfRev (`.json`, export « Modèle complet ») | pages, équipements, câbles, ports, VLAN, agrégats, adresses, inventaire, zones, notes ; flux, haute disponibilité et tunnels | modèles de matériel ; les autres relations ; agrégats « statiques » notés « Non précisé » |
| draw.io (`.drawio`, `.xml`) | pages, équipements reconnus à leur icône, câbles, ports, VLAN et adresses écrits sans ambiguïté, cadres, textes | couleurs, images, liens, formes libres, relations, câbles dont un bout n'est relié à rien |
| Visio (`.vsdx`) | les mêmes choses | les mêmes, et les pages d'arrière-plan. **Pas encore essayé sur un vrai fichier de Visio.** |

Les anciens `.vsd`, les fichiers à macros et les fichiers protégés sont refusés. Le message dit quoi faire dans Visio.

### Exporter

« Exporter » est en haut à droite. La fenêtre dit d'abord ce qui change dans le format choisi, puis montre l'aperçu. Votre schéma ne change pas. **Pour continuer à travailler, gardez toujours le `.kyftopo`.**

| Format | Pages | Gardé | Perdu |
|---|---|---|---|
| kyfTopo (`.kyftopo`) | toutes | tout, sauf les versions précédentes, qui restent sur votre poste | rien, si rien n'est masqué |
| kyfRev (`.json`) | toutes | équipements, câbles, ports, VLAN, inventaire, zones, notes, flux, haute disponibilité et tunnels | points ignorés de la Revue, les autres relations ; « Sauvegarde vers » et « Surveille » deviennent des flux. Toujours un nouveau fichier. **Pas encore ouvert dans kyfRev.** |
| draw.io | au choix | le plan tel qu'il se voit : icônes, noms, adresses, câbles et coudes, ports, VLAN, zones, notes, relations, renvois, et une légende des VLAN | inventaire, descriptions, VLAN voix des ports, négociation des agrégats, adresses des ports, ports sans câble, verrous. **À plusieurs pages, pas encore ouvert dans draw.io.** |
| Visio (`.vsdx`), expérimental | au choix | comme draw.io | comme draw.io ; en plus, les étiquettes ne suivent pas leur câble, et un nom de page est coupé à 31 caractères. **Pas encore ouvert dans Visio.** |
| Image SVG ou PNG | celle que vous regardez | le plan à 100 %, avec zones, notes et relations | ports et débits au bout des câbles, légende, inventaire, descriptions. Un PNG a 8 000 pixels de côté au plus. |
| PDF | au choix, une par feuille A4 ou A3 | le plan, la légende, et un cartouche : titre, date, auteur si vous l'écrivez | comme une image, sauf la légende |
| Tableau (`.csv`) | toutes | au choix : une ligne par équipement (nom, type, adresse, statut, inventaire, description, pages), ou une par adresse prise (VLAN, plage, passerelle, adresse, équipement, port, page) | câbles, agrégats, zones, notes, relations ; ports et VLAN si vous listez les équipements. Dans l'adressage, les équipements sans adresse, et les adresses sans masque que rien ne situe. |

Une image, un PDF, draw.io et Visio ont les relations que l'écran montre : avec « Aucune » ou « Du choisi », elles n'y sont pas, et la fenêtre le dit.

Pour imprimer, exportez en PDF. Dans un tableur, importez en texte les colonnes que la fenêtre nomme, sinon il enlève les zéros du début.

## Partager sans montrer noms ni adresses

Dans « Exporter… », cochez « Masquer » à droite des adresses, des noms, ou des deux. Ils sont remplacés dans tout le fichier : « Équipement 3 », « Adresse 2 ». Les numéros de série et d'inventaire sont alors masqués aussi.

Les adresses MAC sont masquées avec les adresses IP. Les noms et les adresses écrits dans les zones, les notes et les relations le sont aussi.

**Ce qui reste lisible**, et que la fenêtre vous rappelle :

- le titre et le nom du fichier ;
- les noms des pages, des ports, des agrégats, des VLAN et des zones, et les numéros de VLAN ;
- le reste du texte des notes ;
- les descriptions, les notes des équipements, les contacts, les liens, les modèles, les systèmes et les lieux, si le format les contient ;
- l'auteur écrit dans le cartouche d'un PDF ;
- la forme du réseau elle-même : combien d'équipements, de quel type, reliés comment.

**Ce que kyfTopo peut manquer** dans ces textes : un nom abrégé ou mal écrit, un nom de moins de trois signes (« R1 ») ou un mot courant (« Core »), un nombre de trois chiffres ou moins, une adresse écrite en un seul nombre. Une adresse MAC écrite en douze chiffres collés, sans lettre ni séparateur, reste lisible si rien ne la désigne : ni le mot « MAC » à côté, ni un port du schéma, ni un fabricant courant. Une adresse MAC coupée en trois lignes peut aussi rester lisible. « À vérifier » liste ce qui ressemble encore à une valeur masquée, mais ne voit pas tout.

Avant d'envoyer :

1. lisez « À vérifier » et la phrase sous les cases ;
2. changez le titre, le nom du fichier et les noms de VLAN s'ils parlent trop ;
3. ouvrez le fichier exporté et relisez-le.

Envoyez le fichier **exporté**, jamais votre `.kyftopo` de travail. Masquer ne se défait pas dans le fichier exporté.

## Fichiers, brouillons, versions, Corbeille

**Le fichier.** Un `.kyftopo` est un fichier ordinaire, rangé où vous voulez. Après le premier `Ctrl+S`, kyfTopo enregistre tout seul. Il n'est **pas chiffré** : qui peut l'ouvrir peut tout lire.

**Le brouillon.** Un schéma sans fichier est gardé sur ce poste et revient au lancement suivant. Après un arrêt brutal, vous perdez dix secondes de travail au plus, et kyfTopo propose « Reprendre », « Voir les deux » ou « Écarter ».

**Changé ailleurs.** Si un autre poste ou un dossier synchronisé a changé le fichier, kyfTopo demande laquelle garder : « Enregistrer la mienne à côté », « Garder la mienne » ou « Prendre celle du disque ». L'autre va dans les versions précédentes. Deux personnes ne travaillent pas en même temps sur un schéma.

**Les versions.** Menu « kyfTopo », « Versions précédentes… » : les 50 dernières, puis une par jour pendant 30 jours, dans la limite d'environ 500 Mo pour tous vos schémas. On en ouvre une à côté, ou on y revient. Elles sont **sur ce poste seulement** : ce n'est pas une sauvegarde. Si vous déplacez un fichier, retrouvez-le par « Chercher le fichier… », sur l'accueil : il garde alors ses versions.

**Supprimer.** Clic droit sur un schéma de l'accueil :

- « Retirer de la liste » ne touche pas au fichier ;
- « Mettre à la Corbeille » l'envoie dans celle de Windows, et « Annuler » le rend pendant dix secondes. Ses versions restent sur ce poste ;
- « Supprimer pour de bon… » efface le fichier et ce que ce poste en garde. Un nuage ou une sauvegarde peut en avoir une copie.

## Raccourcis clavier

La liste complète se cherche dans « Paramètres », « Raccourcis ».

| Touche | Effet |
|---|---|
| `A` · `/` | ouvrir le catalogue · insérer sous le pointeur |
| `S` · `F` | poser un switch · un pare-feu, quand rien n'est choisi |
| `C` | connecter |
| `Z` · `T` | zone · texte |
| `R` | relation |
| `V` · `H` | sélection · déplacer le plan (ou `Espace` maintenu) |
| `F2` · `Alt+Entrée` | renommer · propriétés |
| `Suppr` | retirer ce qui est choisi ; après un clic dans le tiroir, rien, tant que l'on ne revient pas au plan |
| `Ctrl+Z` · `Ctrl+Y` | annuler · rétablir |
| `Ctrl+C` · `Ctrl+V` · `Ctrl+D` | copier · coller · dupliquer |
| `Ctrl+A` · `Ctrl+F` | tout choisir, ou tous les ports montrés dans l'onglet « Ports » · chercher un équipement |
| Flèches | déplacer ce qui est choisi, ou le plan ; avec `Maj`, au plus juste |
| `Ctrl` et flèches | changer la taille d'une zone ou d'une note |
| `Tab` · `Entrée` | passer d'un objet à l'autre · le choisir |
| `Menu` ou `Maj+F10` | le menu du clic droit |
| `+` · `-` · `Ctrl+0` · `Ctrl+1` | zoom avant · arrière · 100 % · tout voir |
| `Ctrl+Page préc.` · `Ctrl+Page suiv.` | page précédente · suivante |
| `N` · `L` | voisinage de l'équipement choisi · légende |
| `F6` · `Maj+F6` | partie suivante · précédente : en-tête, plan, panneau, pied |
| `P` | présenter |
| `Ctrl+N` · `Ctrl+O` · `Ctrl+S` · `Ctrl+Maj+S` | nouveau · ouvrir · enregistrer · enregistrer sous |
| `Ctrl+W` · `Ctrl+Maj+T` · `Ctrl+Tab` | fermer l'onglet · rouvrir le dernier · onglet suivant |
| `Ctrl+,` | paramètres |
| `Échap` | renoncer, fermer |

## Réglages

`Ctrl+,`, ou menu « kyfTopo », « Paramètres ». Tout prend effet tout de suite.

- **Apparence** : thème, taille du texte de 90 à 150 %, animations. Le contraste élevé suit Windows.
- **Plan** : grille, aimantation (`Alt` maintenu l'évite), forme des câbles et étiquettes des **nouveaux** schémas.
- **Fichiers et sécurité** : dossier par défaut, versions gardées (50, 100 ou 200), « Effacer des versions… », et ce qui se masque d'office à l'export.

Les réglages, les brouillons et les versions sont dans `%LOCALAPPDATA%\kyfTopo`.

## Problèmes courants

| Ce que vous voyez | Quoi faire |
|---|---|
| « Lecture seule » | Lisez la raison dans le bandeau : fichier protégé, droits de Windows, ou version plus récente de kyfTopo. « Enregistrer une copie… » permet de modifier. |
| « Occupé par un autre programme » | Attendez : kyfTopo réessaie toutes les deux secondes. Votre travail est dans un brouillon. |
| « Fichier introuvable » | Il a été déplacé ou renommé : « Chercher le fichier… ». |
| Un fichier abîmé | kyfTopo propose la dernière version gardée sur ce poste, s'il y en a une. Le fichier ne change pas. |
| « Windows refuse l'écriture » | Enregistrez dans un autre dossier. Si c'est « Accès contrôlé aux dossiers », laissez-le actif. |
| La Revue dit « Pannes : pas vérifiées. » | Ajoutez l'équipement « Internet » et reliez-le. |
| Des noms ou des ports ne s'écrivent pas | Approchez-vous, ou regardez « Affichage ». |
| « Adresses », « Revue », « Présenter » ou « Exporter » ont disparu | La fenêtre est étroite : ils sont dans le menu « kyfTopo », en haut à gauche. |
| Un câble entre deux pages ne se dessine pas | C'est normal : il finit par un renvoi. |

Un défaut se signale [sur GitHub](https://github.com/KyllianFF/kyfTopo/issues). N'y joignez **jamais** un vrai schéma : refaites le cas avec un réseau inventé. La version se copie dans « Paramètres », « À propos ».

## Ce que kyfTopo ne fait pas

- Il ne découvre pas un réseau, ne lit aucun appareil et n'en configure aucun.
- Il ne vérifie ni le routage, ni les règles de pare-feu.
- Il ne lit pas les adresses de votre serveur DHCP ou DNS.
- Il ne simule pas une panne ni le trajet d'un paquet.
- Il n'écrit pas de configuration.
- Il n'imprime pas directement : passez par le PDF.
- Il ne chiffre pas vos fichiers, et ne se partage pas à plusieurs en direct.
- Il ne se met pas à jour tout seul.
- Il n'existe que pour Windows, et en français.

La simulation, le routage et les configurations sont prévus, sans date.
