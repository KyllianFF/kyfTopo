# kyfTopo

Un éditeur de schémas réseau pour Windows, écrit en Rust. Il fonctionne hors ligne et enregistre chaque schéma dans un fichier `.kyftopo`.

**État : premier essai.** Rien ne s'installe encore. Le programme part d'un schéma vide, d'un exemple ou d'un des cinq modèles de kyfRev : on s'y déplace, on zoome, on cherche un équipement, on en ajoute, relie, copie, renomme, déplace ou supprime, et tout s'annule. Chaque schéma s'ouvre dans un onglet et s'enregistre dans son fichier. **Gardez une copie de ce qui compte** : le format peut encore changer.

## Ce qui est prévu

- Dessiner un réseau : équipements, câbles, ports, VLAN, zones, plusieurs pages, plusieurs fichiers en onglets.
- Garder un plan lisible à tous les zooms, en clair, en foncé et en contraste élevé.
- Vérifier un schéma et simuler une panne.
- Lire et écrire draw.io. Lire Visio (`.vsdx`), puis l'écrire à titre expérimental. Lire les schémas de kyfRev.
- Exporter en SVG, PNG et PDF.

## Lots

1. **Voir** : ouvrir un schéma d'exemple, le déplacer, le zoomer, et mesurer la fluidité.
2. Dessin fidèle. 3. Modifier. 4. Garder. 5. Décrire. 6. Organiser. 7. Livrer. 8. Vérifier. 9. Échanger. 10. Ranger.

Le lot 1 décide si la bibliothèque d'interface est gardée ([décision 1](docs/adr/0001-interface.md)).

## Travailler sur le projet

`cargo run --release -p kyf_desktop` ouvre la fenêtre. F12 y montre les mesures de fluidité ([relevé du lot 1](docs/mesures/lot-1-fluidite.md)).

Voir [CONTRIBUTING.md](CONTRIBUTING.md). Une faille se signale comme l'explique [SECURITY.md](SECURITY.md).

## Licence

[MIT](LICENSE). Les polices Atkinson Hyperlegible Next et Mono sont sous licence OFL ([Next](assets/fonts/OFL-AtkinsonHyperlegibleNext.txt), [Mono](assets/fonts/OFL-AtkinsonHyperlegibleMono.txt)). Une partie des icônes au trait suit le dessin de [Lucide](assets/icons/ISC-Lucide.txt), sous licence ISC, en partie issu de Feather (MIT).

Projet indépendant, sans lien avec Cisco, Microsoft ni draw.io.
