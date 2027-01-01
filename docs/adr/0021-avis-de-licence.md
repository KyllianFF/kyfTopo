# 21. Les avis de licence

**Statut :** accepté, 1er janvier 2027.

**Décision.** `cargo xtask licences` écrit [docs/AVIS-DE-LICENCE.txt](../AVIS-DE-LICENCE.txt) : tout ce que contient le programme Windows, avec sa licence et le texte entier. Le programme ne se distribue pas sans lui. La CI le refait et échoue s'il a changé.

- **Les paquets sont ceux de `cargo tree`** pour le programme et Windows, sans ceux des essais. Les générateurs de code y restent : ce qu'ils écrivent est dans le programme.
- **La bibliothèque standard de Rust en fait partie**, et cargo ne la nomme pas. Ses avis viennent de Rust, qui les livre avec le compilateur ; on n'en garde que les paquets liés sous Windows. La CI contrôle donc sous Windows.
- **Un texte se reconnaît à ce qu'il dit**, pas au nom de son fichier : « voir LICENSE-MIT » n'est pas un texte.
- **Entre plusieurs licences, MIT d'abord.** Si le paquet n'en joint pas le texte, une autre qu'il propose.
- **Rien n'est deviné.** Un paquet sans texte arrête la tâche. On le nomme alors dans `BY_HAND`, avec une licence dont le texte est le même pour tous, rangé dans `docs/licences/`. Pour douze paquets, dont egui et AccessKit, c'est Apache-2.0 : le texte de MIT porte un nom et une date que leur paquet ne donne pas. Une ligne devenue inutile arrête aussi la tâche.
- **Une source reprise d'ailleurs apporte sa licence.** AccessKit cite un fichier `LICENSE.chromium` qu'il ne joint pas : la licence de Chromium s'ajoute, avec les droits écrits dans ses sources (2018 et 2021). L'année 2015 et la formule viennent du fichier `LICENSE.chromium` du dépôt d'AccessKit.
- **Un paquet recopié dans le dépôt reste celui d'un autre.** Seuls les crates de `crates/` s'en passent. De même, chaque police et chaque icône de `assets/` doit être rattachée à une licence.

**Écarté.** `cargo-about` : un outil de plus à installer, qui complète lui-même les textes absents. Écrire la liste à la main.

**Ce qu'on y perd.** Changer une dépendance, ou la version de Rust, demande de refaire le fichier.
