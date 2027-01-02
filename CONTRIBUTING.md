# Contribuer

## Mise en route

1. Installer Rust avec [rustup](https://rustup.rs). La version est fixée dans `rust-toolchain.toml`.
2. Installer [gitleaks](https://github.com/gitleaks/gitleaks), qui cherche les secrets avant chaque commit.
3. Activer les crochets : `git config core.hooksPath .githooks`

## Règles

- **Une branche par sujet**, courte, puis une PR. `main` reste toujours en état de marche. Seul le commit de départ y est posé directement.
- **Français** pour ce qui se lit : interface, documentation, commits. **Anglais** pour ce qui ne change plus : noms du code, crates, clés du format.
- **Rien de visible sans maquette validée.**
- **Données inventées seulement.** Adresses : privées et inventées (`10.0.10.0/24`), ou réservées aux exemples (`192.0.2.0/24`, `198.51.100.0/24`, `203.0.113.0/24`, `2001:db8::/32`). Jamais une vraie adresse publique.
- **Un exécutable ne se partage pas depuis un poste** : une compilation locale contient les chemins de son auteur. Les programmes à télécharger viennent des contrôles de GitHub, avec toutes leurs licences.
- **Une dépendance de plus se justifie** dans la PR : rôle, licence, entretien. Puis `cargo xtask licences` refait les avis de licence, et la CI contrôle qu'ils sont à jour.
- Pas de `unsafe` dans le cœur. Un seul crate en contient, `kyf_windows`, réservé à Windows, chaque bloc expliqué.
- Une décision qui engage la suite s'écrit en une page dans `docs/adr/`.

Avant une PR : `cargo fmt --check`, `cargo clippy -- -D warnings`, `cargo test`, `cargo xtask architecture`.

L'essai `bureau` ouvre la vraie fenêtre et lit l'écran ; `vrai_installateur` installe et retire vraiment kyfTopo. Ils ne tournent que dans la CI, jamais sur un poste. `tools/gestes/gestes.ps1` non plus : il prend la souris et le clavier, et ne tourne que par le workflow « Gestes réels », à la demande : `gh workflow run gestes.yml --ref BRANCHE`. À lancer avant de fusionner ce qui change la souris, le clavier, le presse-papiers ou l'arbre d'accessibilité.

Les essais de `kyf_storage` et `kyf_windows` écrivent sur le vrai disque, dans un dossier qu'ils créent et retirent. Ils refusent un dossier synchronisé. `KYFTOPO_ESSAI_DISQUE` en désigne un autre que le dossier temporaire du système.
