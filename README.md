# kyfTopo

Un éditeur de schémas réseau pour Windows, écrit en Rust. Il fonctionne hors ligne et enregistre chaque schéma dans un fichier `.kyftopo`.

**État : premier essai.** Rien ne s'installe encore. Le programme part d'un schéma vide, d'un exemple ou d'un des cinq modèles de kyfRev : on s'y déplace, on zoome, on cherche un équipement, on en ajoute, relie, copie, renomme, déplace ou supprime, et tout s'annule. Chaque schéma s'ouvre dans un onglet et s'enregistre dans son fichier. **Gardez une copie de ce qui compte** : le format peut encore changer.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/fenetre-fonce.png">
  <img alt="Un réseau d'entreprise inventé dans kyfTopo : Internet, deux pare-feu, un cœur de réseau et trois switches d'étage" src="docs/images/fenetre-clair.png">
</picture>

## Ce qui est prévu

- Dessiner un réseau : équipements, câbles, ports, VLAN, zones, plusieurs pages, plusieurs fichiers en onglets.
- Garder un plan lisible à tous les zooms, en clair, en foncé et en contraste élevé.
- Vérifier un schéma et simuler une panne.
- Lire et écrire draw.io. Lire Visio (`.vsdx`), puis l'écrire à titre expérimental. Lire les schémas de kyfRev.
- Exporter en SVG, PNG et PDF.

## Lots

1. **Voir** : ouvrir un schéma d'exemple, le déplacer, le zoomer, et mesurer la fluidité.
2. Dessin fidèle. 3. Modifier. 4. Garder. 5. Décrire. 6. Organiser. 7. Livrer. 8. Vérifier. 9. Échanger. 10. Ranger.

Les lots 1 à 3 sont faits, le lot 4 se termine, et le lot 9 est commencé. Les choix techniques et leurs raisons sont dans [docs/adr](docs/adr).

## Travailler sur le projet

`cargo run --release -p kyf_desktop` ouvre la fenêtre. F12 y montre les mesures de fluidité ([relevé du lot 1](docs/mesures/lot-1-fluidite.md)).

Voir [CONTRIBUTING.md](CONTRIBUTING.md) et [les règles de conduite](CODE_OF_CONDUCT.md). Une faille se signale comme l'explique [SECURITY.md](SECURITY.md).

## Licence

[MIT](LICENSE). Les polices Atkinson Hyperlegible Next et Mono sont sous licence OFL ([Next](assets/fonts/OFL-AtkinsonHyperlegibleNext.txt), [Mono](assets/fonts/OFL-AtkinsonHyperlegibleMono.txt)). Une partie des icônes au trait suit le dessin de [Lucide](assets/icons/ISC-Lucide.txt), sous licence ISC, en partie issu de Feather (MIT). Les licences de tout ce que contient le programme Windows sont dans [docs/AVIS-DE-LICENCE.txt](docs/AVIS-DE-LICENCE.txt).

Projet indépendant, sans lien avec Cisco, Microsoft ni draw.io.
