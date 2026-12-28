# kyfTopo

Un éditeur de schémas réseau pour Windows, écrit en Rust. Il fonctionne hors ligne et enregistre chaque schéma dans un fichier `.kyftopo`.

**État : préparation.** Rien ne s'installe encore. Le dépôt contient les règles du projet et ses premières décisions ; le code arrive avec le lot 1.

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

Voir [CONTRIBUTING.md](CONTRIBUTING.md). Une faille se signale comme l'explique [SECURITY.md](SECURITY.md).

## Licence

[MIT](LICENSE). Les icônes au trait viendront de Lucide, sous licence ISC, en partie issue de Feather (MIT).

Projet indépendant, sans lien avec Cisco, Microsoft ni draw.io.
