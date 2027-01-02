//! Ce que la page « Paramètres » dit, et où chaque réglage se trouve (planche 4A). Aucune bibliothèque d'interface ici.
//!
//! N'y est que ce qui a un effet aujourd'hui : une catégorie sans réglage n'existe pas.

use super::{ALL_KEPT, Change, KEPT_VERSIONS, Settings};
use crate::file_texts::{Asked, Button, Phrase, question};
use crate::shortcuts::{self, Action, Arrow, Chord, Key, Mods};
use crate::texts::count;
use kyf_model::fold;
use kyf_storage::{Erased, VERSIONS_ROOM};

pub use kyf_storage::Weight;

/// Le titre de la page.
pub const NAME: &str = "Paramètres";
/// Le bouton qui la quitte, ou qui revient aux catégories. Et sa bulle.
pub const BACK: &str = "Retour";
/// La liste de gauche, pour un lecteur d'écran.
pub const CATEGORIES: &str = "Catégories";
/// Dans le champ de recherche, puis son nom.
pub const SEARCH: &str = "Chercher un réglage";
/// Rien ne répond à ce qui est cherché.
pub const NOTHING: &str = "Aucun réglage ne correspond.";
/// Le titre de ce que la recherche a trouvé.
pub const FOUND: &str = "Résultats";

/// Une catégorie.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Category {
    /// L'interface.
    #[default]
    Look,
    /// Le plan.
    Plan,
    /// Ce que ce poste garde.
    Files,
    /// Les touches.
    Keys,
    /// L'application elle-même.
    About,
}

impl Category {
    /// Dans l'ordre de la liste.
    pub const ALL: [Self; 5] = [Self::Look, Self::Plan, Self::Files, Self::Keys, Self::About];

    /// Son nom.
    pub fn name(self) -> &'static str {
        match self {
            Self::Look => "Apparence",
            Self::Plan => "Plan",
            Self::Files => "Fichiers et sécurité",
            Self::Keys => "Raccourcis",
            Self::About => "À propos",
        }
    }

    /// Ses réglages, par blocs. Les raccourcis ont leur propre liste : [`keys`].
    pub fn blocks(self) -> &'static [&'static [Row]] {
        match self {
            Self::Look => &[&[Row::Theme, Row::Contrast], &[Row::TextSize, Row::Motion]],
            Self::Plan => &[&[Row::Grid, Row::Snap], &[Row::Shape, Row::Level]],
            Self::Files => &[
                &[Row::Folder],
                &[Row::Kept, Row::Draft, Row::Room],
                &[Row::Hidden],
            ],
            Self::Keys => &[],
            Self::About => &[&[Row::Version, Row::Licences], &[Row::Network]],
        }
    }
}

/// Une ligne de la page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Row {
    /// Le thème.
    Theme,
    /// Le contraste élevé : il se règle dans Windows.
    Contrast,
    /// La taille du texte.
    TextSize,
    /// Les animations.
    Motion,
    /// Le quadrillage.
    Grid,
    /// L'aimantation.
    Snap,
    /// La forme des câbles d'un schéma neuf.
    Shape,
    /// Ce qui s'écrit sur un schéma neuf.
    Level,
    /// Le dossier par défaut.
    Folder,
    /// Combien de versions se gardent.
    Kept,
    /// Le brouillon, toujours actif.
    Draft,
    /// La place des versions.
    Room,
    /// Ce qui se masque d'office à l'export.
    Hidden,
    /// La version de kyfTopo.
    Version,
    /// Les licences.
    Licences,
    /// Ce qui part de ce poste : rien.
    Network,
}

impl Row {
    /// Son nom, en gras.
    pub fn name(self) -> &'static str {
        match self {
            Self::Theme => "Thème",
            Self::Contrast => "Contraste élevé",
            Self::TextSize => "Taille du texte",
            Self::Motion => "Animations",
            Self::Grid => "Grille",
            Self::Snap => "Aimantation",
            Self::Shape => "Câbles",
            Self::Level => "Étiquettes",
            Self::Folder => "Dossier par défaut",
            Self::Kept => "Versions gardées",
            Self::Draft => "Brouillon",
            Self::Room => "Place prise sur ce poste",
            Self::Hidden => "Masqué d'office à l'export",
            Self::Version => "kyfTopo",
            Self::Licences => "Licences",
            Self::Network => "Réseau et mises à jour",
        }
    }

    /// La ligne dessous. Celles du dossier, de la place et de la version se lisent ailleurs : elles changent.
    pub fn text(self) -> &'static str {
        match self {
            Self::Theme => "Change tout de suite, sans redémarrer.",
            Self::Contrast => "Suit le réglage de Windows, quel que soit le thème.",
            Self::TextSize => "Toute la fenêtre suit, le plan aussi. Son zoom, lui, ne change pas.",
            Self::Motion => "Coupées si Windows le demande.",
            Self::Grid => "Un quadrillage discret, jamais dans un export.",
            Self::Snap => "Alt maintenu\u{a0}: au pixel près.",
            Self::Shape => "Pour les nouveaux schémas\u{a0}; chaque câble se règle ensuite.",
            Self::Level => "Ports, VLAN et adresses, pour les nouveaux schémas.",
            Self::Kept => "Pour chaque schéma. Et une par jour pendant 30 jours.",
            Self::Draft => "Toujours actif\u{a0}: au plus 10 secondes de travail perdues après un arrêt.",
            Self::Hidden => "Se change à chaque export.",
            Self::Licences => "Celle de l'application et celles des logiciels qu'elle utilise.",
            Self::Network => {
                "Cette version ne se connecte à rien\u{a0}: ni statistiques, ni compte, ni envoi de rapport."
            }
            Self::Folder | Self::Room | Self::Version => "",
        }
    }

    /// Ce que l'on peut aussi taper pour la trouver : ses choix, et d'autres mots pour la même chose.
    fn words(self) -> &'static str {
        match self {
            Self::Theme => "comme windows clair foncé sombre couleur",
            Self::Contrast => "accessibilité",
            Self::TextSize => "zoom police grossir 90 100 115 130 150",
            Self::Motion => "toutes essentielles aucune mouvement relief",
            Self::Grid => "quadrillage fond",
            Self::Snap => "aligner alignement magnétisme",
            Self::Shape => "liens droits à angle courbes",
            Self::Level => "labels noms adresses vlan tout ports",
            Self::Folder => "enregistrer ouvrir emplacement documents",
            Self::Kept => "historique sauvegarde 50 100 200",
            Self::Draft => "sauvegarde reprise panne",
            Self::Room => "espace disque effacer des versions nettoyer",
            Self::Hidden => "anonymiser confidentialité vie privée adresses noms cacher",
            Self::Version => "numéro application copier la version",
            Self::Licences => "mit avis open source composants lire",
            Self::Network => "internet connexion confidentialité vie privée télémétrie",
        }
    }

    /// Vrai si elle répond à ce qui est cherché, déjà replié par [`fold`].
    fn matches(self, wanted: &str) -> bool {
        let own = fold(&format!("{} {} {}", self.name(), self.text(), self.words()));
        wanted.split_whitespace().all(|word| own.contains(word))
    }
}

/// Une ligne de la liste des raccourcis : ce qu'elle fait, et ses touches, chacune sur sa puce.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyLine {
    /// Ce qu'elle fait.
    pub name: &'static str,
    /// Ses raccourcis, le plus courant d'abord, chacun en touches séparées.
    pub chords: Vec<Vec<String>>,
}

impl KeyLine {
    /// Ses touches, d'une traite : « Ctrl+Y ou Ctrl+Maj+Z ».
    pub fn spoken(&self) -> String {
        let all: Vec<String> = self.chords.iter().map(|chord| chord.join("+")).collect();
        all.join(" ou ")
    }
}

/// Les puces d'un raccourci : « Ctrl », « Maj », « Z ».
fn caps(chord: Chord) -> Vec<String> {
    let held = [
        (chord.mods.ctrl, "Ctrl"),
        (chord.mods.alt, "Alt"),
        (chord.mods.shift, "Maj"),
    ];
    let mut caps: Vec<String> = held
        .into_iter()
        .filter(|(is_held, _)| *is_held)
        .map(|(_, name)| name.to_owned())
        .collect();
    caps.push(Chord::key(chord.key).text());
    caps
}

/// Les raccourcis qui répondent à ce texte ; vide, tous. Les quatre flèches ne font qu'une ligne.
pub fn keys(text: &str) -> Vec<KeyLine> {
    let wanted = fold(text);
    let steps = KeyLine {
        name: "Déplacer ce qui est choisi, ou le plan",
        chords: Arrow::ALL
            .map(|arrow| caps(Chord::key(Key::Arrow(arrow))))
            .into_iter()
            .collect(),
    };
    let fine = KeyLine {
        name: "Déplacer au plus juste",
        chords: vec![caps(Chord::new(Mods::SHIFT, Key::Arrow(Arrow::Left)))],
    };
    let mut lines = Vec::new();
    for line in shortcuts::ALL {
        match line.action {
            Action::Step(Arrow::Left) => lines.extend([steps.clone(), fine.clone()]),
            Action::Step(_) => {}
            _ => lines.push(KeyLine {
                name: line.name.trim_end_matches('…'),
                chords: line.chords.iter().copied().map(caps).collect(),
            }),
        }
    }
    lines.retain(|line| {
        let own = fold(&format!("{} {}", line.name, line.spoken()));
        wanted.split_whitespace().all(|word| own.contains(word))
    });
    lines
}

/// Ce que la recherche trouve.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Found {
    /// Les réglages, par catégorie, dans l'ordre de la page.
    pub rows: Vec<(Category, Vec<Row>)>,
    /// Les raccourcis.
    pub keys: Vec<KeyLine>,
}

impl Found {
    /// Vrai si rien ne répond.
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty() && self.keys.is_empty()
    }

    /// Ce que dit un lecteur d'écran.
    pub fn says(&self) -> String {
        let rows = self.rows.iter().map(|(_, rows)| rows.len()).sum::<usize>();
        match rows + self.keys.len() {
            0 => NOTHING.to_owned(),
            1 => "1 résultat.".to_owned(),
            many => format!("{many} résultats."),
        }
    }
}

/// Cherche dans toute la page. `None` : rien n'est cherché.
pub fn search(text: &str) -> Option<Found> {
    let wanted = fold(text);
    if wanted.trim().is_empty() {
        return None;
    }
    let of = |category: Category| {
        // Le nom d'une catégorie la donne entière.
        let is_whole = fold(category.name()).contains(wanted.trim());
        let rows = category.blocks().iter().copied().flatten().copied();
        let rows: Vec<Row> = rows.filter(|row| is_whole || row.matches(&wanted)).collect();
        (!rows.is_empty()).then_some((category, rows))
    };
    let is_keys = fold(Category::Keys.name()).contains(wanted.trim());
    Some(Found {
        rows: Category::ALL.into_iter().filter_map(of).collect(),
        keys: keys(if is_keys { "" } else { text }),
    })
}

/// Dans le champ des raccourcis.
pub const SEARCH_KEYS: &str = "Chercher une action ou une touche";
/// Aucun raccourci ne répond.
pub const NO_KEY: &str = "Aucun raccourci ne correspond.";

/// Les boutons et les états de la page.
pub mod words {
    /// Le contraste élevé, selon Windows.
    pub const CONTRAST: [&str; 2] = ["Éteint dans Windows", "Allumé dans Windows"];
    /// Le thème.
    pub const THEMES: [&str; 3] = ["Comme Windows", "Clair", "Foncé"];
    /// Les animations.
    pub const MOTIONS: [&str; 3] = ["Toutes", "Essentielles", "Aucune"];
    /// Le brouillon.
    pub const ACTIVE: &str = "Actif";
    /// Choisir le dossier par défaut.
    pub const CHANGE: &str = "Changer…";
    /// Y revenir à celui de toujours.
    pub const USUAL: &str = "Remettre";
    /// Sa bulle.
    pub const USUAL_TIP: &str = "Revenir au dossier de départ";
    /// Le dossier de toujours.
    pub const USUAL_FOLDER: &str = r"Documents\Schémas";
    /// Effacer les versions anciennes.
    pub const ERASE: &str = "Effacer des versions…";
    /// Rien à effacer.
    pub const NO_SPARE: &str = "Chaque schéma n'a que sa dernière version.";
    /// Masquer les adresses, puis les noms.
    pub const HIDDEN: [&str; 2] = ["Adresses", "Noms"];
    /// Le choix perdu : le garder tel qu'il est montré.
    pub const KEEP_SO: &str = "Garder ainsi";
    /// Copier la version.
    pub const COPY: &str = "Copier la version";
    /// Lire les licences.
    pub const READ: &str = "Lire…";
    /// Entre deux raccourcis qui font la même chose.
    pub const OR: &str = "ou";
    /// Vide la recherche.
    pub const CLEAR: &str = "Effacer la recherche";
}

/// Ce que dit la page quand le choix de ce qui se masque est perdu.
pub const LOST: &str = "Ce choix n'a pas pu être relu. Tout se masque, tant que vous n'avez pas choisi.";

/// Le nombre de versions à garder est perdu.
pub const KEPT_LOST: &str =
    "Ce choix n'a pas pu être relu. Aucune ne s'efface toute seule, tant que vous n'avez pas choisi.";

/// Sous un réglage que le disque refuse.
pub const UNSAVED: &str = "Pas encore enregistré. kyfTopo réessaie tout seul.";

/// La même chose, une fois, où que l'on soit : un réglage qui se perd se dit avant.
pub const UNSAVED_NOTICE: &str = "Vos réglages ne s'enregistrent pas encore\u{a0}: leur fichier est retenu, ou le disque refuse. \
                                  kyfTopo réessaie. S'il se ferme avant, le dernier choix sera perdu.";

/// Après [`UNSAVED_NOTICE`], tout est écrit.
pub const SAVED_NOTICE: &str = "Vos réglages sont enregistrés.";

/// La ligne de ce choix. `None` : il se fait ailleurs, dans la fenêtre « Exporter ».
pub fn row_of(change: &Change) -> Option<Row> {
    Some(match change {
        Change::Theme(_) => Row::Theme,
        Change::TextSize(_) => Row::TextSize,
        Change::Motion(_) => Row::Motion,
        Change::Grid(_) => Row::Grid,
        Change::Snap(_) => Row::Snap,
        Change::Shape(_) => Row::Shape,
        Change::Level(_) => Row::Level,
        Change::Folder(_) => Row::Folder,
        Change::KeptVersions(_) => Row::Kept,
        Change::Hidden(_) | Change::Names(_) | Change::Addresses(_) => Row::Hidden,
        Change::Sheets(_) => return None,
    })
}

/// Le même, au lancement. `is_all` : les autres réglages aussi sont perdus.
pub fn lost_notice(is_all: bool) -> Phrase {
    let text = if is_all {
        "Vos réglages n'ont pas pu être relus\u{a0}: ceux de départ les remplacent, et tout est masqué à l'export, tant que vous \
         n'avez pas choisi."
    } else {
        "Le réglage «\u{a0}Masqué d'office à l'export\u{a0}» n'a pas pu être relu\u{a0}: tout est masqué, tant que vous \
         n'avez pas choisi."
    };
    Phrase {
        name: None,
        text: text.to_owned(),
        button: None,
    }
}

/// Les licences : la nôtre, puis celles de ce que le programme contient.
pub fn licences() -> impl Iterator<Item = &'static str> {
    let own = include_str!("../../../../LICENSE").lines();
    let others = include_str!("../../../../docs/AVIS-DE-LICENCE.txt").lines();
    own.chain(["", ""]).chain(others)
}

/// La fenêtre est trop petite pour la taille choisie : celle que l'on voit.
pub fn smaller(wanted: u16, shown: u16) -> String {
    format!(
        "Cette fenêtre est trop petite pour {wanted}\u{a0}%\u{a0}: le texte y est à {shown}\u{a0}%. Agrandissez-la pour voir votre choix."
    )
}

/// « 100 % ».
pub fn text_size(size: u16) -> String {
    format!("{size}\u{a0}%")
}

/// « Les 50 dernières ».
pub fn kept(count: usize) -> String {
    if count == ALL_KEPT {
        "Toutes".to_owned()
    } else {
        format!("Les {count} dernières")
    }
}

/// « 84 Mo ». Ce qui existe ne fait jamais zéro.
fn weight(bytes: u64) -> String {
    const KO: u64 = 1024;
    const MO: u64 = KO * KO;
    if bytes >= MO {
        format!("{}\u{a0}Mo", (bytes + MO / 2) / MO)
    } else {
        format!("{}\u{a0}Ko", bytes.div_ceil(KO))
    }
}

/// La place prise. `None` : elle se compte encore.
pub fn room(taken: Option<Weight>) -> String {
    taken.map_or_else(
        || "Versions\u{a0}: le compte est en cours.".to_owned(),
        |taken| {
            let most = VERSIONS_ROOM / 1024 / 1024;
            format!(
                "Versions de tous les schémas\u{a0}: {} sur {most}\u{a0}Mo.",
                weight(taken.bytes)
            )
        },
    )
}

/// « Effacer des versions… » : rien ne les rend.
pub fn erase(taken: Weight) -> Asked {
    let text = match taken.spare {
        1 => "1 version ancienne sera effacée de ce poste. Chaque schéma garde sa dernière version. Aucun fichier n'est touché. \
              C'est définitif."
            .to_owned(),
        many => format!(
            "{} versions anciennes seront effacées de ce poste. Chaque schéma garde sa dernière version. Aucun fichier n'est touché. \
             C'est définitif.",
            count(many)
        ),
    };
    question(
        "Effacer les versions anciennes ?",
        &text,
        &[Button::EraseVersions, Button::Cancel],
        Button::Cancel,
    )
}

/// En garder moins en effacera : aux prochains enregistrements, pour tous les schémas.
pub fn fewer(count: usize) -> Asked {
    question(
        &format!("Ne garder que les {count} dernières ?"),
        &format!(
            "Les versions plus anciennes de chaque schéma s'effaceront peu à peu, sauf une par jour pendant 30 jours. \
             Les {count} dernières restent."
        ),
        &[Button::KeepFewer(count), Button::Cancel],
        Button::Cancel,
    )
}

/// Vrai si passer de l'un à l'autre efface des versions.
pub fn is_fewer(now: &Settings, wanted: usize) -> bool {
    KEPT_VERSIONS.contains(&wanted) && wanted < now.kept_versions
}

/// Ce que l'effacement a donné.
pub fn erased(erased: Erased) -> Phrase {
    let gone = match erased.gone {
        0 => "Aucune version n'a été effacée.".to_owned(),
        1 => "1 version a été effacée.".to_owned(),
        many => format!("{} versions ont été effacées.", count(many)),
    };
    let left = match erased.left {
        0 => String::new(),
        1 => " 1 autre est encore là\u{a0}: un autre programme la retient.".to_owned(),
        many => format!(
            " {} autres sont encore là\u{a0}: un autre programme les retient.",
            count(many)
        ),
    };
    Phrase {
        name: None,
        text: gone + &left,
        button: None,
    }
}

/// « Version 0.1.0, Windows 64 bits ».
pub fn version() -> String {
    format!("Version {}, {}", env!("CARGO_PKG_VERSION"), SYSTEM)
}

/// La version est dans le presse-papiers.
pub const COPIED: &str = "Version copiée.";

/// Ce qui se copie : de quoi dire à quelqu'un ce que l'on a.
pub fn copied_version() -> String {
    format!("kyfTopo {}, {}", env!("CARGO_PKG_VERSION"), SYSTEM)
}

const SYSTEM: &str = if cfg!(all(windows, target_pointer_width = "64")) {
    "Windows 64\u{a0}bits"
} else {
    "version d'essai"
};

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn found(text: &str) -> Vec<Row> {
        let found = search(text).unwrap_or_default();
        found.rows.into_iter().flat_map(|(_, rows)| rows).collect()
    }

    #[test]
    fn chaque_reglage_est_dans_une_seule_categorie() {
        let all = Category::ALL
            .into_iter()
            .flat_map(|one| one.blocks().iter().copied().flatten());
        let all: Vec<Row> = all.copied().collect();
        assert_eq!(all.iter().collect::<HashSet<_>>().len(), all.len());
        assert_eq!(all.len(), 16);
        for row in all {
            assert!(!row.name().is_empty());
            assert!(found(row.name()).contains(&row), "{row:?}");
        }
    }

    #[test]
    fn la_recherche_ignore_les_accents_et_la_casse() {
        assert!(search("").is_none() && search("  ").is_none());
        assert_eq!(found("THEME")[0], Row::Theme);
        assert_eq!(found("foncé"), [Row::Theme]);
        assert_eq!(found("quadrillage"), [Row::Grid]);
        assert_eq!(found("texte taille"), [Row::TextSize]);
        assert!(found("vie privée").contains(&Row::Hidden));
        // Une catégorie se trouve par son nom.
        assert_eq!(found("apparence").len(), 4);
        assert!(search("zéphyr").is_some_and(|found| found.is_empty() && found.says() == NOTHING));
    }

    #[test]
    fn les_raccourcis_se_trouvent_par_l_action_ou_par_la_touche() {
        let all = keys("");
        // Les quatre flèches en font deux.
        assert_eq!(all.len(), shortcuts::ALL.len() - 2);
        let names = |text: &str| keys(text).iter().map(|line| line.name).collect::<Vec<_>>();
        assert_eq!(names("dupliquer"), ["Dupliquer"]);
        assert_eq!(names("ctrl+d"), ["Dupliquer"]);
        assert!(names("parametres").contains(&"Paramètres"));
        let redo = keys("rétablir").remove(0);
        assert_eq!(redo.spoken(), "Ctrl+Y ou Ctrl+Maj+Z");
        assert_eq!(redo.chords[1], ["Ctrl", "Maj", "Z"]);
        assert!(search("raccourcis").is_some_and(|found| found.keys.len() == all.len()));
    }

    #[test]
    fn la_place_se_dit_en_mots() {
        let taken = |bytes| {
            room(Some(Weight { bytes, spare: 0 }))
                .replace('\u{a0}', " ")
                .replace("Versions de tous les schémas : ", "")
        };
        assert_eq!(taken(0), "0 Ko sur 500 Mo.");
        assert_eq!(taken(1), "1 Ko sur 500 Mo.");
        assert_eq!(taken(84 * 1024 * 1024), "84 Mo sur 500 Mo.");
    }

    /// Ce qui efface n'est jamais le bouton d'Entrée, et la question dit que rien ne le rend.
    #[test]
    fn effacer_se_demande_toujours() {
        for spare in [1, 12] {
            let asked = erase(Weight { bytes: 1, spare });
            assert_eq!(asked.keyboard, Button::Cancel);
            assert!(asked.text.contains("définitif") && asked.text.contains(&spare.to_string()));
        }
        let asked = fewer(50);
        assert_eq!(asked.keyboard, Button::Cancel);
        assert!(asked.buttons.iter().any(|button| button.is_dangerous()));
        let settings = Settings {
            kept_versions: 100,
            ..Settings::default()
        };
        assert!(is_fewer(&settings, 50) && !is_fewer(&settings, 100) && !is_fewer(&settings, 200));
    }
}
