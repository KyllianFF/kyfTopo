//! Les relations d'un équipement, et toutes celles du schéma, rangées par sorte : ce que lisent le tiroir et le panneau.

use super::{OTHERS, WORDS, Word, counted, line, word_of};
use crate::session::Session;
use crate::texts::{count, named};
use kyf_edit::{Related, RelationSetting, page_name, relation_refusal};
use kyf_model::{Document, ObjectId, Relation, RelationKind, fold, one_line};
use std::collections::HashSet;
use std::ops::Range;

/// Le titre du panneau.
pub const ALL: &str = "Relations du schéma";
/// Ce qui l'ouvre.
pub const OPEN_ALL: &str = "Relations du schéma…";
/// Sa croix.
pub const CLOSE_ALL: &str = "Fermer les relations du schéma";
/// Le bouton qui en prend une en main.
pub const ADD_ONE: &str = "Ajouter une relation";
/// Le champ d'un équipement à relier.
pub const SEEK: &str = "Chercher dans toutes les pages";
/// Son champ.
pub const FIND: &str = "Chercher un équipement, un nom";
/// Le choix d'une sorte, et celui qui les montre toutes.
pub const FILTER: &str = "Sorte";
/// Toutes se montrent.
pub const EVERY: &str = "Toutes les sortes";
/// Quand la recherche ne trouve rien.
pub const NONE_FOUND: &str = "Aucune relation ne correspond.";
/// Quand il n'y en a pas.
pub const EMPTY: &str =
    "Une relation lie deux équipements sans câble : l'un utilise l'autre, le sauvegarde ou le surveille.";
/// Celles dont le fichier dit une sorte que cette version ne connaît pas.
const NEWER: &str = "Sorte inconnue";

/// Le sens d'une relation, vue d'un équipement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// Elle part de lui : il a besoin de l'autre.
    Out,
    /// Elle se lit pareil des deux côtés.
    Both,
    /// Elle vient à lui.
    In,
}

/// Une relation d'un équipement.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Held {
    /// La relation.
    pub id: ObjectId,
    /// Son sens.
    pub side: Side,
    /// L'autre équipement.
    pub other: String,
    /// « utilise · SQL ».
    pub what: String,
    /// La page de l'autre, s'il n'est pas sur celle que l'on regarde.
    pub page: Option<String>,
    /// Ce qu'en dit le lecteur d'écran.
    pub spoken: String,
}

/// Les relations de cet équipement : ce dont il a besoin, puis celles sans sens, puis ce qui vient à lui.
pub fn of_device(session: &Session, device: &ObjectId) -> Vec<Held> {
    let document = session.document();
    let own = document
        .relations()
        .iter()
        .filter(|own| own.a == *device || own.b == *device);
    let mut all: Vec<Held> = own.map(|own| held(session, device, own)).collect();
    all.sort_by_key(|own| own.side as u8);
    all
}

/// Celles-ci, et ce qu'elles ont en commun : « entre SRV-Web et SRV-Base », ou rien.
pub fn among(session: &Session, ids: &[ObjectId]) -> (Vec<Held>, String) {
    let chosen: HashSet<&ObjectId> = ids.iter().collect();
    let document = session.document();
    let all = document.relations().iter().filter(|own| chosen.contains(&own.id));
    let all: Vec<&Relation> = all.collect();
    let Some(first) = all.first() else {
        return (Vec::new(), String::new());
    };
    let pair = [&first.a, &first.b];
    if all
        .iter()
        .all(|own| pair.contains(&&own.a) && pair.contains(&&own.b))
    {
        let mut held: Vec<Held> = all.iter().map(|own| held(session, &first.a, own)).collect();
        held.sort_by_key(|own| own.side as u8);
        let [a, b] = pair.map(|end| name(document, end));
        return (held, format!("Entre {a} et {b}"));
    }
    let whole = all.iter().map(|own| Held {
        other: line(document, own, session.has_newer_kind(&own.id)),
        what: one_line(&own.name),
        side: Side::Both,
        ..held(session, &own.a, own)
    });
    (whole.collect(), String::new())
}

fn held(session: &Session, device: &ObjectId, own: &Relation) -> Held {
    let document = session.document();
    let is_newer = session.has_newer_kind(&own.id);
    let (side, other) = match (own.kind.is_mutual() || is_newer, own.a == *device) {
        (true, true) => (Side::Both, &own.b),
        (true, false) => (Side::Both, &own.a),
        (false, true) => (Side::Out, &own.b),
        (false, false) => (Side::In, &own.a),
    };
    let is_away = session.sheet().rank(other).is_none();
    let page = is_away.then(|| session.page_with(other)).flatten();
    let page = page.map(|page| page_name(document, page).to_string());
    let kind = if is_newer {
        "sorte inconnue"
    } else {
        super::kind(own.kind)
    };
    let what = [kind.to_owned(), one_line(&own.name)];
    let what: Vec<&str> = what
        .iter()
        .map(|text| &**text)
        .filter(|text| !text.is_empty())
        .collect();
    let mut spoken = super::spoken(session, &own.id).unwrap_or_default();
    if let Some(page) = &page {
        spoken.push_str(&format!(" Sur une autre page, {page}."));
    }
    Held {
        id: own.id.clone(),
        side,
        other: name(document, other),
        what: what.join(" · "),
        page,
        spoken,
    }
}

fn name(document: &Document, id: &ObjectId) -> String {
    named(document.device(id).map_or("", |own| &own.name)).to_owned()
}

/// Une ligne de « Relations du schéma ».
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    /// La relation.
    pub id: ObjectId,
    /// Ses deux équipements, du premier au second.
    pub ends: [String; 2],
    /// Son nom, et son état s'il n'est pas « en service ». Vide s'il n'y a ni l'un ni l'autre.
    pub note: String,
    /// Elle n'a pas de sens.
    pub is_mutual: bool,
    /// Ce qu'en dit le lecteur d'écran.
    pub spoken: String,
    /// Ce où l'on cherche.
    folded: String,
}

/// Celles d'une sorte.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    /// La sorte, comme dans le menu : « Utilise ».
    pub title: &'static str,
    /// Leurs lignes.
    rows: Range<usize>,
}

/// Toutes les relations du schéma, rangées par sorte.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Listing {
    rows: Vec<Row>,
    groups: Vec<Group>,
    pages: usize,
}

/// Une ligne à montrer : le titre d'une sorte et leur nombre, ou une relation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Entry<'a> {
    /// Le titre d'une sorte, et combien suivent.
    Head(&'static str, usize),
    /// Une relation.
    Row(&'a Row),
}

/// Les sortes dans l'ordre du menu, puis l'inconnue.
fn place_of(kind: Option<RelationKind>) -> usize {
    let all = WORDS.iter().chain(OTHERS);
    let mut all = all.filter(|own| own.name.is_empty());
    let count = WORDS.len() + OTHERS.len();
    kind.and_then(|kind| all.position(|own| own.kind == kind))
        .unwrap_or(count)
}

/// Le titre de cette sorte.
fn title_of(kind: Option<RelationKind>) -> &'static str {
    let word = kind.and_then(|kind| word_of(kind, ""));
    word.map_or(NEWER, |word| word.text)
}

/// Les range.
pub fn listing(session: &Session) -> Listing {
    let document = session.document();
    let mut all: Vec<(usize, Option<RelationKind>, &Relation)> = document
        .relations()
        .iter()
        .map(|own| {
            let kind = (!session.has_newer_kind(&own.id)).then_some(own.kind);
            (place_of(kind), kind, own)
        })
        .collect();
    all.sort_by_key(|(place, ..)| *place);
    let mut groups: Vec<Group> = Vec::new();
    for (rank, (_, kind, _)) in all.iter().enumerate() {
        let title = title_of(*kind);
        match groups.last_mut().filter(|last| last.title == title) {
            Some(last) => last.rows.end = rank + 1,
            None => groups.push(Group {
                title,
                rows: rank..rank + 1,
            }),
        }
    }
    let rows = all.iter().map(|(_, kind, own)| row(document, *kind, own));
    Listing {
        rows: rows.collect(),
        groups,
        pages: document.page_count(),
    }
}

fn row(document: &Document, kind: Option<RelationKind>, own: &Relation) -> Row {
    let ends = [name(document, &own.a), name(document, &own.b)];
    let note = [
        one_line(&own.name),
        super::status(own.status).unwrap_or_default().to_owned(),
    ];
    let note: Vec<&str> = note
        .iter()
        .map(|text| &**text)
        .filter(|text| !text.is_empty())
        .collect();
    let note = note.join(", ");
    let said = line(document, own, kind.is_none());
    let spoken = if note.is_empty() {
        said
    } else {
        format!("{said}, {note}")
    };
    Row {
        id: own.id.clone(),
        folded: fold(&format!("{}\n{}\n{note}", ends[0], ends[1])),
        ends,
        note,
        is_mutual: kind.is_none_or(RelationKind::is_mutual),
        spoken,
    }
}

impl Listing {
    /// « 213 relations · 2 pages ».
    pub fn summary(&self) -> String {
        let all = match self.rows.len() {
            0 => "Aucune relation".to_owned(),
            number => counted(number),
        };
        if self.pages > 1 {
            format!("{all} · {} pages", count(self.pages))
        } else {
            all
        }
    }

    /// Vrai s'il n'y en a pas.
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// Ses sortes, et combien de relations a chacune.
    pub fn kinds(&self) -> impl Iterator<Item = (&'static str, usize)> + '_ {
        self.groups.iter().map(|group| (group.title, group.rows.len()))
    }

    /// Celles qui ont ce texte dans un nom, et cette sorte s'il y en a une, chacune sous son titre.
    pub fn find(&self, text: &str, kind: Option<&str>) -> Vec<Entry<'_>> {
        let wanted = fold(text.trim());
        let groups = self.groups.iter();
        let mut found = Vec::new();
        for group in groups.filter(|group| kind.is_none_or(|kind| kind == group.title)) {
            let rows = self.rows.get(group.rows.clone()).unwrap_or_default().iter();
            let start = found.len();
            found.push(Entry::Head(group.title, 0));
            found.extend(rows.filter(|row| row.folded.contains(&wanted)).map(Entry::Row));
            let number = found.len() - start - 1;
            if number == 0 {
                found.truncate(start);
            } else {
                found[start] = Entry::Head(group.title, number);
            }
        }
        found
    }
}

/// Ce que veut dire cette relation, en une phrase simple, pour ses deux équipements. Rien pour une sorte que cette version ne connaît pas.
pub fn explained(document: &Document, own: &Relation, is_newer: bool) -> Option<String> {
    if is_newer {
        return None;
    }
    let (a, b) = (name(document, &own.a), name(document, &own.b));
    let word = word_of(own.kind, &own.name);
    let is_named = word.is_some_and(|word| !word.name.is_empty());
    Some(match own.kind {
        RelationKind::Dependency => format!("Si {b} s'arrête, {a} ne marche plus, ou moins bien."),
        RelationKind::Hosting => format!("{b} tourne sur {a}. Si {a} s'arrête, {b} s'arrête aussi."),
        RelationKind::Storage => format!("Les données de {a} sont sur {b}."),
        RelationKind::Volume => format!("{a} se sert d'un disque que {b} partage."),
        RelationKind::DataFlow if is_named => {
            format!(
                "{a} garde une copie de ses données sur {b}. C'est ce que vous notez : rien n'est vérifié."
            )
        }
        RelationKind::DataFlow => format!(
            "{a} ouvre des échanges vers {b}. C'est ce que vous notez : rien n'est vérifié sur le réseau."
        ),
        RelationKind::Management if is_named => format!("{a} regarde si {b} marche."),
        RelationKind::Management => format!("On règle {b} depuis {a}."),
        RelationKind::Authentication => format!("{a} demande à {b} qui a le droit d'entrer."),
        RelationKind::Cluster => format!("{a} et {b} font le même travail ensemble."),
        RelationKind::HighAvailability => "Si l'un s'arrête, l'autre prend sa place.".to_owned(),
        RelationKind::Wifi => format!("{a} et {b} se parlent sans fil."),
        RelationKind::Vpn => format!("{a} et {b} se parlent par un tunnel chiffré."),
        RelationKind::Carrier => format!("Un opérateur relie {a} et {b}."),
        RelationKind::ContainerNetwork => {
            format!("Les conteneurs de {a} et de {b} sont sur le même réseau.")
        }
    })
}

/// Le réglage qui donne cette sorte à une relation. « Sauvegarde vers » écrit son nom ; en quitter une qui l'a écrit l'efface ; un nom tapé
/// reste.
pub fn becomes(own: &Relation, word: &'static Word) -> RelationSetting {
    let name = one_line(&own.name);
    let was_given = WORDS.iter().any(|one| !one.name.is_empty() && one.name == name);
    if !word.name.is_empty() || was_given {
        RelationSetting::Word(word.kind, word.name.to_owned())
    } else {
        RelationSetting::Kind(word.kind)
    }
}

/// Pourquoi cette relation ne peut pas encore se noter, pour le formulaire : « SRV-Web utilise déjà SRV-Base. Donnez un nom pour les
/// distinguer. » `None` : elle le peut.
pub fn refused(document: &Document, ends: [&ObjectId; 2], word: &Word, name: &str) -> Option<String> {
    let refusal = relation_refusal(document, ends, word.kind, name)?;
    super::refusal(&refusal).map(|notice| notice.to_string())
}

/// Ce que dit une relation, au-dessus de son tiroir : « SRV-Web utilise SRV-Base ».
pub fn title(session: &Session, own: &Relation) -> String {
    line(session.document(), own, session.has_newer_kind(&own.id))
}

/// Les noms de ses deux équipements.
pub fn ends(document: &Document, own: &Relation) -> [String; 2] {
    Related::of(document, own)
        .devices
        .map(|name| named(&name).to_owned())
}
