# Sécurité

Une faille se signale en privé, par [ce formulaire](https://github.com/KyllianFF/kyfTopo/security/advisories/new). N'ouvrez pas de demande publique, et ne joignez jamais un vrai schéma de réseau : refaites le cas avec des données inventées.

Je corrige la dernière version publiée et la branche `main`, pas les versions plus anciennes. Je réponds dès que je peux ; je suis seul sur ce projet, sans délai garanti.

## Principes

- **Vos fichiers d'abord.** Une écriture interrompue ne détruit jamais la version précédente. Supprimer un schéma passe par la Corbeille de Windows, sauf « Supprimer pour de bon… », qui pose d'abord la question.
- **Un fichier reçu n'est pas de confiance.** Taille, profondeur et nombre d'objets sont bornés ; rien n'est exécuté, rien n'est cherché sur le réseau.
- **Aucune connexion.** L'application n'a ni code réseau, ni mise à jour automatique, ni mesure d'usage.
- **Pas de droits inutiles.** L'installation se fait pour votre compte, sans mot de passe administrateur.
- **Aucun secret dans le dépôt.**

## Ce que kyfTopo ne fait pas

- **Un schéma n'est pas chiffré.** Qui ouvre le fichier lit tout : gardez-le où vous gardez vos documents sensibles. N'y écrivez jamais de mot de passe.
- **Le masquage n'est pas une garantie.** Il remplace ce qu'il reconnaît. Relisez un fichier avant de l'envoyer.
- **Les programmes ne sont pas signés.** Windows peut demander une confirmation. Téléchargez-les seulement depuis ce dépôt.
