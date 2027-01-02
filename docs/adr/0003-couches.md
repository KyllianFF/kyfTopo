# 3. Architecture en couches

**Statut :** accepté, 28 décembre 2026.

**Décision.** Le cœur (modèle, scène, format, règles, échanges) ne connaît ni l'interface ni Windows. Une dépendance va toujours vers une couche plus basse, et un contrôle automatique refusera les autres.

Formats, règles, dispositions et sorties s'ajoutent par des registres ; les équipements sont des données. Toute modification passe par une commande, donc s'annule.

Un crate n'est créé que lorsqu'un lot en a besoin. Les greffons sont remis à plus tard.

**L'interface, en deux étages** (1er janvier 2027). L'installateur doit ressembler à l'application sans l'embarquer.

- `kyf_ui` a l'apparence : thème, polices, tailles, boutons, champs, dessins d'équipement, fond et boutons de la barre de titre, moteur de dessin. Il ne voit que `kyf_scene` et `kyf_catalog`. Ni `kyf_app`, ni `kyf_storage`, ni aucun autre paquet qu'eframe, wgpu et resvg : rien n'y lit un fichier ni le réseau.
- `kyf_desktop` a l'application : plan, onglets, tiroirs, questions. Les onglets restent ici, car ils ne montrent que des schémas ouverts.
- egui n'est permis que dans ces deux crates, et dans `kyf_setup`, l'installateur et le désinstallateur.
- `kyf_desktop` redonne `theme`, `widgets`, `drawings` et `echo` sous leurs anciens noms.
