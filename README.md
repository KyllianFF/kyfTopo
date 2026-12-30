# kyfTopo

Un éditeur de schémas réseau pour Windows, écrit en Rust. Il fonctionne hors ligne et enregistrera chaque schéma dans un fichier `.kyftopo`.

**État : premier essai.** Rien ne s'installe encore. Le programme montre un schéma vide, un schéma d'exemple, les cinq modèles de kyfRev et trois réseaux inventés : on s'y déplace, on zoome, on cherche un équipement, on en ajoute, copie, renomme, déplace ou supprime, et tout s'annule. Les câbles ne se tracent pas encore. **Rien ne s'enregistre encore** : les changements disparaissent à la fermeture.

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
