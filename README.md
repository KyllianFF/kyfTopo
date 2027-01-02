# kyfTopo

Un éditeur de schémas réseau pour Windows, écrit en Rust et libre. Il fonctionne hors ligne, et chaque schéma est un fichier `.kyftopo` à vous.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/fenetre-fonce.png">
  <img alt="Un réseau d'entreprise inventé dans kyfTopo : Internet, deux pare-feu, un cœur de réseau, trois switchs, une zone « Salle serveurs », une note et une relation" src="docs/images/fenetre-clair.png">
</picture>

- **Dessiner** : équipements, câbles, ports, VLAN, agrégats, sur plusieurs pages.
- **Annoter** : zones, textes et notes, relations.
- **Adresser** : les plages du schéma, les adresses prises, et la prochaine libre sur ce schéma.
- **Ranger** : aligner, redresser, ou placer chaque équipement selon son rôle, avec un aperçu avant de garder.
- **Vérifier** : adresses en double, VLAN différents aux deux bouts d'un câble, agrégats qui ne s'accordent pas, points uniques de panne.
- **Montrer** : en plein écran, avec ou sans les adresses ; en image ou en PDF, avec ou sans les noms et les adresses.

## Installer

**La 0.1.0 n'est pas encore publiée.** Ce qui suit vaudra dès sa sortie.

Il faut Windows 10 ou 11, en 64 bits. Téléchargez l'installateur sur la [page des versions](https://github.com/KyllianFF/kyfTopo/releases). Il installe kyfTopo pour vous seul, sans mot de passe administrateur.

**Il n'est pas signé** : Windows peut vous avertir ou le bloquer. Avant de l'ouvrir, [vérifiez son empreinte](docs/guide.md#lavertissement-de-windows). Ne coupez aucune protection pour lui.

Pour plusieurs postes : [installer sans fenêtre](docs/installation-silencieuse.md).

## Commencer

Prenez un modèle sur l'accueil. `A` ajoute un équipement, `C` le relie à un autre, `Ctrl+S` enregistre ; ensuite, kyfTopo enregistre tout seul. Le [guide](docs/guide.md) se lit en une dizaine de minutes.

## Formats

| Format | Lire | Écrire |
|---|---|---|
| kyfTopo (`.kyftopo`) | oui | oui, tout y est |
| kyfRev (`.json`) | oui | oui, pas encore ouvert dans kyfRev |
| draw.io (`.drawio`, `.xml`) | oui | oui ; à plusieurs pages, pas encore ouvert dans draw.io |
| Visio (`.vsdx`) | oui, pas encore essayé sur un vrai fichier de Visio | expérimental, pas encore ouvert dans Visio |
| SVG, PNG, PDF | non | oui |
| Tableau (`.csv`) | non | oui, les équipements ou l'adressage |

Chaque format perd quelque chose, sauf le premier. [Ce qui est gardé et perdu](docs/guide.md#importer-et-exporter). Le format `.kyftopo` est [décrit en entier](docs/format/README.md).

## Limites

- C'est une première version : gardez une copie de ce qui compte.
- kyfTopo dessine ce que vous lui dites. Il ne découvre pas un réseau et ne se connecte à aucun appareil.
- Il ne calcule pas de routage, ne simule pas de panne et n'écrit pas de configuration.
- Les fichiers ne sont pas chiffrés.
- Il ne se connecte à rien, et ne signale donc pas les nouvelles versions.
- Il n'existe que pour Windows, et en français.

## Ensuite

Prévus, sans date : la simulation de panne, le routage et les configurations. Ce qui change à chaque version est dans le [CHANGELOG](CHANGELOG.md).

## Participer

Un défaut ou une idée se disent dans [les demandes](https://github.com/KyllianFF/kyfTopo/issues). N'y joignez jamais un vrai schéma de réseau : refaites le cas avec des données inventées. Une faille se signale en privé, comme l'explique [SECURITY.md](SECURITY.md).

Pour le code, lisez [CONTRIBUTING.md](CONTRIBUTING.md) et [les règles de conduite](CODE_OF_CONDUCT.md). `cargo run --release -p kyf_desktop` ouvre la fenêtre, et F12 y montre les mesures de fluidité ([relevé](docs/mesures/lot-1-fluidite.md)). Les choix techniques et leurs raisons sont dans [docs/adr](docs/adr).

## Licence

[MIT](LICENSE). Les polices Atkinson Hyperlegible Next et Mono sont sous licence OFL ([Next](assets/fonts/OFL-AtkinsonHyperlegibleNext.txt), [Mono](assets/fonts/OFL-AtkinsonHyperlegibleMono.txt)). Une partie des icônes au trait suit le dessin de [Lucide](assets/icons/ISC-Lucide.txt), sous licence ISC, en partie issu de Feather (MIT). Les licences de tout ce que contient le programme Windows sont dans [docs/AVIS-DE-LICENCE.txt](docs/AVIS-DE-LICENCE.txt).

Projet indépendant, sans lien avec Cisco, Microsoft ni draw.io.
