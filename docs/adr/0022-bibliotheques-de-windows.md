# 22. Les bibliothèques de Windows, et elles seules

**Statut :** accepté, 1er janvier 2027.

**Décision.** kyfTopo ne charge une bibliothèque (DLL) demandée par son nom que depuis System32, et contient son moteur C. Son exécutable porte son icône, sa version et son manifeste.

- **Le risque.** wgpu, laissé libre, demande `dxcompiler.dll` par son seul nom. Windows ne l'a pas : il le cherche à côté du programme, puis dans le dossier courant, puis dans le PATH. Ouvrir un schéma reçu avec une telle DLL à côté de lui pouvait donc la lancer.
- **Quatre protections, chacune pour un chemin.**
  - Le compilateur de dessins est celui de Windows (`Fxc`). C'était déjà lui qui servait, faute de l'autre : le rendu ne change pas. Aucune variable `WGPU_DX12_*` n'en désigne un autre.
  - `SetDefaultDllDirectories`, première ligne de `main` : tout ce qui se demande ensuite par un nom, même par une bibliothèque de Windows.
  - `/DELAYLOAD`, à l'édition de liens : avant `main`, il n'y a que le cœur de Windows (`kernel32`, `ntdll`). Tout le reste attend son premier appel, donc la protection d'avant.
  - Le moteur C en statique (`crt-static`) : `VCRUNTIME140.dll` n'est plus demandée. Un Windows neuf peut ne pas l'avoir, et kyfTopo ne s'y ouvrirait pas.
- **Si Windows refuse la deuxième**, kyfTopo ne s'ouvre pas.
- **Ces options ne se perdent pas en silence.** `crt-static` est dans `.cargo/config.toml`, qu'une variable `RUSTFLAGS` remplace : `kyf_windows`, dont dépend tout programme, refuse alors de se compiler pour livrer. Les autres viennent de `crates/kyf_windows/link.rs`, que `build.rs` reprend. L'installateur et le désinstallateur font de même : `cargo xtask architecture` refuse un programme sans ces options, ou dont `main` ne commence pas par `only_system_libraries`. Le choix du compilateur de dessins est dans `kyf_ui::graphics`, pour toutes nos fenêtres. L'essai `programme` lit l'exécutable fini, et refuse toute autre bibliothèque au lancement.
- **Icône, version et manifeste** viennent d'un fichier `.res` qu'écrit `crates/kyf_windows/resources.rs`, commun aux trois programmes. L'icône se refait avec `cargo xtask icone`, d'après les trois dessins de `assets/app`. La fenêtre prend la même.
- **Le manifeste** ne demande aucun droit de plus (`asInvoker`) et reprend le réglage des écrans que winit fait déjà.

**Écarté.**

- `/DEPENDENTLOADFLAG:0x800` seul. Il ne vaut que pour ce que le programme nomme lui-même. Or `dxgi.dll` charge `powrprof.dll`, qui cherche partout `umpdc.dll` dès son arrivée : la machine de la CI l'a prise à côté de kyfTopo. Il reste, en second rideau.
- Retarder la seule `dxgi.dll` : d'une version de Windows à l'autre, la chaîne change.
- Livrer `dxcompiler.dll` avec kyfTopo : une DLL de plus à suivre et à mettre à jour.
- Un paquet ou un outil de ressources : deux cents lignes simples le remplacent.

**Contrôlé** par l'essai `programme`. Des copies de bibliothèques de Windows sont posées à côté du programme, dans le dossier courant et dans le PATH, et l'on suit tout ce qui se charge. Une copie de l'essai, sans fenêtre, les charge avant la protection et plus après. kyfTopo lui-même, fenêtre ouverte, n'est essayé que chez GitHub, et c'est l'exécutable livré : celui que les essais compilent n'a pas les mêmes options de ses paquets.

**Ce qu'on y perd.**

- Une faille du moteur C se corrige en publiant kyfTopo, plus par Windows Update.
- Une extension de l'Explorateur qui cherche ses propres bibliothèques par leur seul nom peut manquer dans les fenêtres « Ouvrir » et « Enregistrer sous ». De même pour un clavier ou un lecteur d'écran d'un autre éditeur.

**Ce que cela ne ferme pas.** Une bibliothèque qu'un autre programme installé désigne par son chemin complet se charge toujours, comme dans toute application Windows.
