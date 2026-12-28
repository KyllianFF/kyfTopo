# 3. Architecture en couches

**Statut :** accepté, 28 décembre 2026.

**Décision.** Le cœur (modèle, scène, format, règles, échanges) ne connaît ni l'interface ni Windows. Une dépendance va toujours vers une couche plus basse, et un contrôle automatique refusera les autres.

Formats, règles, dispositions et sorties s'ajoutent par des registres ; les équipements sont des données. Toute modification passe par une commande, donc s'annule.

Un crate n'est créé que lorsqu'un lot en a besoin. Les greffons sont remis à plus tard.
