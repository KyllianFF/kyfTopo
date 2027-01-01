//! L'inventaire, à côté du programme : ce qui a été posé, et avec quels choix.
//!
//! Il ne commande rien. Un nom hors de [`Item::ALL`], une clé hors de [`KEYS`] ou un chemin n'y sont pas lus : changé par quelqu'un, il ne
//! fait ni écrire ni effacer autre chose. Il peut seulement faire laisser un fichier de plus.

use crate::entries::KEYS;
use crate::package::Item;
use crate::{Object, Scope, Version};
use kyf_storage::{Fingerprint, is_temporary, temporary};
use std::fmt::Write;

/// Son nom.
pub(crate) const INVENTORY: &str = "installation.txt";
/// Ce qui précède le nom d'un fichier qui n'est pas à nous, gardé à côté : `mis-de-cote-a1b2c3-kyftopo.exe`.
const ASIDE: &str = "mis-de-cote-";
const FIRST: &str = "kyfTopo, inventaire 1";
/// Bien plus que le nôtre.
pub(crate) const LARGEST: u64 = 64 * 1024;

/// Vrai si c'est un des noms que nous posons, comme Windows le lit.
pub(crate) fn is_ours(name: &str) -> bool {
    let mut names = Item::ALL.into_iter().map(Item::name).chain([INVENTORY]);
    names.any(|ours| ours.eq_ignore_ascii_case(name))
}

/// Le nom sous lequel garder un fichier qui porte l'un des nôtres.
pub(crate) fn aside(name: &str) -> String {
    format!("{ASIDE}{}-{name}", drawn())
}

/// Ce que gardait ce nom. `None` : ce n'est pas celui d'un fichier gardé à côté.
pub(crate) fn aside_object(name: &str) -> Option<Object> {
    let (drawn, name) = name.strip_prefix(ASIDE)?.split_once('-')?;
    let is_drawn = drawn.len() == 6 && drawn.bytes().all(|one| one.is_ascii_alphanumeric());
    let item = Item::ALL
        .into_iter()
        .find(|item| item.name().eq_ignore_ascii_case(name));
    let object = item.map(Object::File);
    let object = object.or_else(|| name.eq_ignore_ascii_case(INVENTORY).then_some(Object::Inventory));
    object.filter(|_| is_drawn)
}

/// Six signes tirés au sort.
pub(crate) fn drawn() -> String {
    temporary().chars().skip(".ecriture-".len()).take(6).collect()
}

/// Ce que l'utilisateur a choisi, à part le dossier.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Choices {
    /// Un raccourci dans le menu Démarrer.
    pub start_menu: bool,
    /// Un raccourci sur le Bureau.
    pub desktop: bool,
    /// Ouvrir les fichiers `.kyftopo` avec kyfTopo.
    pub own_files: bool,
    /// Proposer kyfTopo pour `.drawio` et `.vsdx`.
    pub other_files: bool,
}

/// Ceux de la planche.
impl Default for Choices {
    fn default() -> Self {
        Self {
            start_menu: true,
            desktop: false,
            own_files: true,
            other_files: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Inventory {
    pub scope: Scope,
    pub version: Version,
    /// Faux : une installation ou un retrait s'est arrêté au milieu.
    pub is_finished: bool,
    pub choices: Choices,
    /// Le nom des temporaires de cette installation hors de son dossier.
    pub temporary: Option<String>,
    /// Ce que chaque fichier peut contenir : l'ancien et le nouveau, tant que tout n'est pas en place.
    pub files: Vec<(Item, String)>,
    /// Les clés du registre qui n'existaient pas avant nous.
    pub keys: Vec<&'static str>,
}

const CHOICES: [&str; 4] = ["menu-demarrer", "bureau", "kyftopo", "drawio-vsdx"];

impl Inventory {
    pub fn write(&self) -> String {
        let choices = &self.choices;
        let chosen = [
            choices.start_menu,
            choices.desktop,
            choices.own_files,
            choices.other_files,
        ];
        let mut text = format!(
            "{FIRST}\nportee {}\nversion {}\n",
            self.scope.word(),
            self.version
        );
        text.push_str(if self.is_finished {
            "etat fini\n"
        } else {
            "etat en-cours\n"
        });
        // Écrire dans un texte ne peut pas échouer.
        for (word, chosen) in CHOICES.iter().zip(chosen) {
            let _ = writeln!(text, "choix {word} {}", if chosen { "oui" } else { "non" });
        }
        if let Some(name) = &self.temporary {
            let _ = writeln!(text, "temporaire {name}");
        }
        for (item, print) in &self.files {
            let _ = writeln!(text, "fichier {print} {}", item.name());
        }
        for key in &self.keys {
            let _ = writeln!(text, "cle {key}");
        }
        text
    }

    /// `None` : ce n'est pas un inventaire de kyfTopo.
    pub fn read(bytes: &[u8]) -> Option<Self> {
        let mut lines = std::str::from_utf8(bytes).ok()?.lines();
        if lines.next()? != FIRST {
            return None;
        }
        let (mut scope, mut version, mut is_finished) = (None, None, None);
        let (mut chosen, mut temporary) = ([None; 4], None);
        let (mut files, mut keys) = (Vec::new(), Vec::new());
        for line in lines {
            let (word, rest) = line.split_once(' ')?;
            match word {
                "portee" => scope = Some(Scope::named(rest)?),
                "version" => version = Some(rest.parse().ok()?),
                "etat" => is_finished = Some(rest == "fini"),
                "choix" => {
                    let (name, answer) = rest.split_once(' ')?;
                    let rank = CHOICES.iter().position(|word| *word == name)?;
                    *chosen.get_mut(rank)? = Some(answer == "oui");
                }
                "temporaire" => temporary = Some(rest).filter(|name| is_temporary(name)).map(str::to_owned),
                // Un nom ou une clé hors de la liste ne compte pas.
                "fichier" => {
                    let (print, name) = rest.split_once(' ')?;
                    files.extend(Item::named(name).map(|item| (item, print.to_owned())));
                }
                "cle" => keys.extend(KEYS.into_iter().find(|key| *key == rest)),
                _ => {}
            }
        }
        let [start_menu, desktop, own_files, other_files] = chosen;
        Some(Self {
            scope: scope?,
            version: version?,
            is_finished: is_finished?,
            choices: Choices {
                start_menu: start_menu?,
                desktop: desktop?,
                own_files: own_files?,
                other_files: other_files?,
            },
            temporary,
            files,
            keys,
        })
    }

    /// Vrai si ce contenu est celui que nous avons posé sous ce nom.
    pub fn knows(&self, item: Item, bytes: &[u8]) -> bool {
        let print = Fingerprint::of(bytes).to_string();
        self.files
            .iter()
            .any(|(one, known)| *one == item && *known == print)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inventory() -> Inventory {
        Inventory {
            scope: Scope::Me,
            version: Version(0, 1, 0),
            is_finished: false,
            choices: Choices::default(),
            temporary: Some(".ecriture-abc123.tmp".into()),
            files: vec![(Item::Program, Fingerprint::of(b"a").to_string())],
            keys: vec![KEYS[1], KEYS[16]],
        }
    }

    #[test]
    fn un_inventaire_se_relit() {
        let inventory = inventory();
        assert_eq!(Inventory::read(inventory.write().as_bytes()), Some(inventory));
    }

    #[test]
    fn un_inventaire_change_n_ajoute_rien() {
        let print = Fingerprint::of(b"b").to_string();
        let more = format!(
            "fichier {print} ..\\..\\schema.kyftopo\nfichier {print} notes.txt\nfichier {print} C:\\a\\kyftopo.exe\n\
             cle Software\\Microsoft\ncle ..\ntemporaire ..\\a.tmp\n"
        );
        let found = Inventory::read((inventory().write() + &more).as_bytes()).unwrap();
        assert_eq!((found.files, found.keys), (inventory().files, inventory().keys));
        assert_eq!(found.temporary, None);
    }

    #[test]
    fn un_fichier_garde_a_cote_se_reconnait() {
        let name = aside("kyftopo.exe");
        assert_eq!(aside_object(&name), Some(Object::File(Item::Program)));
        assert!(!is_ours(&name) && is_ours("KYFTOPO.exe"));
        for name in [
            "mis-de-cote-a1b2c3-notes.txt",
            "mis-de-cote-a1b2-kyftopo.exe",
            "kyftopo.exe",
            "mis-de-cote-",
        ] {
            assert_eq!(aside_object(name), None, "{name}");
        }
    }

    #[test]
    fn un_autre_fichier_n_est_pas_un_inventaire() {
        let whole = inventory().write();
        for bytes in [
            "",
            "notes",
            "kyfTopo, inventaire 2\n",
            "kyfTopo, inventaire 1\n",
            &whole[..60],
        ] {
            assert_eq!(Inventory::read(bytes.as_bytes()), None, "{bytes}");
        }
        assert_eq!(Inventory::read(b"\xff\xfe"), None);
    }
}
