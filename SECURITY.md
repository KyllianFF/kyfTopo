# Sécurité

Une faille se signale en privé, par [ce formulaire](https://github.com/KyllianFF/kyfTopo/security/advisories/new). N'ouvrez pas de demande publique, et ne joignez jamais un vrai schéma de réseau : refaites le cas avec des données inventées.

Aucune version n'est publiée pour l'instant : seule la branche `main` est suivie. Je réponds dès que je peux ; je suis seul sur ce projet, sans délai garanti.

## Principes

- **Vos fichiers d'abord.** Une écriture interrompue ne détruit jamais la version précédente. Supprimer passe par la Corbeille de Windows.
- **Un fichier reçu n'est pas de confiance.** Taille, profondeur et nombre d'objets sont bornés ; rien n'est exécuté, rien n'est cherché sur le réseau.
- **Aucune connexion.** L'application n'a pas de code réseau dans ses premières versions, ni de mesure d'usage.
- **Pas de droits inutiles.** L'installation se fait pour l'utilisateur, sans élévation.
- **Aucun secret dans le dépôt.** La clé de signature reste chez le propriétaire.

Ces principes guident le code à venir. Chacun aura son essai avant d'être annoncé comme tenu.
