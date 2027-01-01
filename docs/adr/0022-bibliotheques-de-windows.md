# 22. Les bibliothèques de Windows, et elles seules

**Statut :** accepté, 1er janvier 2027.

**Décision.** kyfTopo ne charge une bibliothèque (DLL) demandée par son nom que depuis System32, et contient son moteur C. Son exécutable porte son icône, sa version et son manifeste.

- **Le risque.** wgpu, laissé libre, demande `dxcompiler.dll` par son seul nom. Windows ne l'a pas : il le cherche à côté du programme, puis dans le dossier courant, puis dans le PATH. Ouvrir un schéma reçu avec une telle DLL à côté de lui pouvait donc la lancer.
- **Quatre protections, chacune pour un chemin.**
  - Le compilateur de dessins est celui de Windows (`Fxc`). C'était déjà lui qui servait, faute de l'autre : le rendu ne change pas. Aucune variable `WGPU_DX12_*` n'en désigne un autre.
  - `SetDefaultDllDirectories`, première ligne de `main` : tout ce que le programme et ses paquets demandent ensuite par un nom.
  - `/DEPENDENTLOADFLAG:0x800`, à l'édition de liens : ce que Windows charge avant `main`.
  - Le moteur C en statique (`crt-static`) : `VCRUNTIME140.dll` n'est plus demandée. Un Windows neuf peut ne pas l'avoir, et kyfTopo ne s'y ouvrirait pas.
- **Si Windows refuse la deuxième**, kyfTopo ne s'ouvre pas.
- **Ces options ne se perdent pas en silence.** `crt-static` est dans `.cargo/config.toml`, qu'une variable `RUSTFLAGS` remplace : le programme refuse alors de se compiler pour livrer. Les autres viennent de `build.rs`. L'essai `programme` lit l'exécutable fini.
- **Icône, version et manifeste** viennent d'un fichier `.res` que `build.rs` écrit lui-même. L'icône se refait avec `cargo xtask icone`, d'après les trois dessins de `assets/app`. La fenêtre prend la même.
- **Le manifeste** ne demande aucun droit de plus (`asInvoker`) et reprend le réglage des écrans que winit fait déjà.

**Écarté.**

- Livrer `dxcompiler.dll` avec kyfTopo : une DLL de plus à suivre et à mettre à jour.
- Un paquet ou un outil de ressources : deux cents lignes simples le remplacent.

**Contrôlé** par l'essai `programme`. Des copies de bibliothèques de Windows sont posées à côté du programme, dans le dossier courant et dans le PATH, et l'on suit tout ce qui se charge. Une copie de l'essai, sans fenêtre, les charge avant la protection et plus après. kyfTopo lui-même, fenêtre ouverte, n'est essayé que chez GitHub, et c'est l'exécutable livré : celui que les essais compilent n'a pas les mêmes options de ses paquets.

**Ce qu'on y perd.**

- Une faille du moteur C se corrige en publiant kyfTopo, plus par Windows Update.
- Une extension de l'Explorateur qui cherche ses propres bibliothèques par leur seul nom peut manquer dans les fenêtres « Ouvrir » et « Enregistrer sous ». De même pour un clavier ou un lecteur d'écran d'un autre éditeur.

**Ce que cela ne ferme pas.** Une bibliothèque qu'un autre programme installé désigne par son chemin complet se charge toujours, comme dans toute application Windows.
