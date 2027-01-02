//! Les phrases de l'import : la lecture, le compte rendu et les refus. Une raison qui n'a servi à rien ne se dit pas.

use super::{CITED, Draft, Line, Page, Program, Refused, Seen, Shape};
use crate::file_texts::{self, Button, Clock};
use crate::files::{NotOpened, Unopened};
use crate::texts::{count, named};
use kyf_exchange::drawio::{Detailed, ImportError, MAX_BYTES, MAX_PAGES, Progress, Reason};
use kyf_exchange::{kyfrev, visio};
use kyf_model::{Counted, MAX_OBJECTS, ModelError};
use kyf_storage::Cause;
use std::path::Path;

/// Le titre de la première étape.
pub const TITLE: &str = "Importer un schéma";
/// Dessous.
pub const PROMISE: &str = "Il arrive dans un nouveau schéma. Votre fichier n'est pas modifié.";
/// Dans le cadre.
pub const DROP: &str = "Déposez un fichier ici";
/// Entre le dépôt et le bouton.
pub const OR: &str = "ou";
/// Le bouton du cadre.
pub const CHOOSE: &str = "Choisir le fichier…";
/// Ce qui se lit.
pub const FORMATS: [&str; 3] = [
    "kyfRev\u{a0}: .json",
    "draw.io\u{a0}: .drawio, .xml",
    "Visio\u{a0}: .vsdx",
];
/// Ce qui ne se lit pas, et quoi faire.
pub const OLD: &str = "Un ancien fichier Visio (.vsd) ne se lit pas\u{a0}: dans Visio, «\u{a0}Enregistrer sous\u{a0}», type «\u{a0}Dessin \
                       Visio (*.vsdx)\u{a0}».";
/// Arrêter la lecture.
pub const STOP: &str = "Arrêter";
/// Le titre du compte rendu.
pub const REPORT: &str = "Avant de garder";
/// Au-dessus des pages.
pub const PAGES: &str = "Les pages cochées arrivent dans un seul schéma.";
/// Regarder une ligne sur le plan.
pub const SEE: &str = "Voir";
/// Regarder les formes à confirmer.
pub const SEE_ALL: &str = "Les voir sur le plan";
/// Quitter le plan.
pub const GO_BACK: &str = "Revenir au compte rendu";
/// Le plan que l'on regarde, pour un lecteur d'écran.
pub const PLAN: &str = "Plan importé";
/// D'un objet à l'autre.
pub const AROUND: [&str; 2] = ["Précédent", "Suivant"];
/// Le bouton qui coche toutes les pages.
pub const KEEP_ALL: &str = "Tout cocher";
/// Ce qui est repris.
pub const TAKEN: &str = "Repris";
/// Ce qui l'est à peu près.
pub const APPROXIMATE: &str = "Approché";
/// Ce qui ne l'est pas.
pub const LEFT: &str = "Laissé";

/// Les colonnes des formes à confirmer.
pub fn columns(program: Program) -> [&'static str; 3] {
    let first = match program {
        Program::KyfRev => "Type dans kyfRev",
        Program::DrawIo => "Forme dans draw.io",
        Program::Visio => "Forme dans Visio",
    };
    [first, "Sur le plan", "Devient"]
}

/// Un type que la lecture a deviné.
pub const PROPOSED: &str = "proposé";
/// Renoncer.
pub const GIVE_UP: &str = "Annuler l'import";
/// Garder.
pub const KEEP: &str = "Garder";
/// Pourquoi « Garder » est grisé.
pub const NO_PAGE: &str = "Cochez au moins une page.";

/// Le singulier pour un seul, sinon le pluriel, après leur nombre.
fn many(number: usize, one: &str, several: &str) -> String {
    let words = if number < 2 { one } else { several };
    format!("{} {words}", count(number))
}

/// « Lecture de « Agence nord.drawio » ».
pub fn reading(path: &Path) -> String {
    format!("Lecture de «\u{a0}{}\u{a0}»", file_name(path))
}

/// Le titre de l'attente, quand le schéma des pages cochées se refait.
pub fn making(path: &Path) -> String {
    format!("Préparation de «\u{a0}{}\u{a0}»", file_name(path))
}
/// Sous ce titre.
pub const MAKING: &str = "Les pages cochées se réunissent. «\u{a0}Arrêter\u{a0}» revient au compte rendu.";

/// « Page 2 sur 3 : Étage 1 ». Rien tant que le disque n'a pas répondu.
pub fn page(progress: Option<&Progress>) -> String {
    progress.map_or_else(String::new, |now| {
        format!("Page {} sur {}\u{a0}: {}", now.page, now.pages, now.name)
    })
}

/// Ce qui est entouré sur le plan d'une page. `line` : la phrase du compte rendu, s'il s'agit d'une raison.
pub fn circled(number: usize, line: Option<&str>) -> String {
    line.map_or_else(
        || {
            format!(
                "{}, à confirmer ici",
                many(number, "forme entourée", "formes entourées")
            )
        },
        |line| format!("{line}. {}", many(number, "entouré ici", "entourés ici")),
    )
}

/// « PC-1 : 2 sur 5 ».
pub fn rank(name: &str, rank: usize, count_all: usize) -> String {
    let place = format!("{} sur {}", count(rank + 1), count(count_all));
    if name.is_empty() {
        place
    } else {
        format!("{name}\u{a0}: {place}")
    }
}

/// Ce qui est déjà lu.
pub fn so_far(progress: Option<&Progress>) -> String {
    const PROMISE: &str = "Rien n'est gardé avant que vous ayez vu le compte rendu.";
    match progress.map_or(0, |now| now.shapes) {
        0 => PROMISE.to_owned(),
        shapes => format!("{}. {PROMISE}", many(shapes, "forme lue", "formes lues")),
    }
}

fn file_name(path: &Path) -> String {
    let name = path.file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

/// Sous le titre du compte rendu.
pub fn origin(draft: &Draft) -> String {
    let pages = many(draft.pages.len(), "page", "pages");
    format!("«\u{a0}{}\u{a0}» · {pages}", file_name(&draft.path))
}

/// Ce qu'une page sans équipement ne donne pas : « 2 textes et 1 zone laissés ». Rien si elle est vide.
fn left_there(page: &Page) -> String {
    let number = |reason| page.report.note(reason).map_or(0, |note| note.count);
    let (zones, all) = (
        number(Reason::Zone),
        [Reason::FreeText, Reason::Drawing, Reason::Picture],
    );
    let [texts, drawings, pictures] = all.map(number);
    let parts = [
        (texts, "texte", "textes"),
        (drawings, "dessin", "dessins"),
        (pictures, "image", "images"),
        (zones, "zone", "zones"),
    ];
    let parts = parts.into_iter().filter(|(number, ..)| *number > 0);
    let mut parts: Vec<_> = parts
        .map(|(number, one, several)| many(number, one, several))
        .collect();
    let Some(last) = parts.pop() else {
        return String::new();
    };
    let list = if parts.is_empty() {
        last
    } else {
        format!("{} et {last}", parts.join(", "))
    };
    let left = match (texts + drawings, pictures + zones) {
        (0, 1) => "laissée",
        (0, _) => "laissées",
        (1, 0) => "laissé",
        _ => "laissés",
    };
    format!("{list} {left}")
}

/// Des fichiers demandés avec celui que l'on vient d'arrêter.
pub fn unread(number: usize) -> String {
    if number == 1 {
        "1 autre fichier n'a pas été lu.".to_owned()
    } else {
        format!("{} autres fichiers n'ont pas été lus.", count(number))
    }
}

/// Les comptes d'une page.
pub fn holds(page: &Page) -> String {
    let taken = page.report.taken;
    let mut parts = if taken.devices == 0 {
        vec!["Aucun équipement".to_owned()]
    } else {
        let devices = many(taken.devices, "équipement", "équipements");
        vec![devices, many(taken.links, "câble", "câbles")]
    };
    for (number, one, several) in [
        (taken.relations, "relation", "relations"),
        (taken.areas, "zone", "zones"),
        (taken.notes, "texte", "textes"),
    ] {
        if number > 0 {
            parts.push(many(number, one, several));
        }
    }
    let gap = if parts.len() == 1 { "\u{a0}: " } else { "\u{a0}; " };
    let all = parts.join(", ");
    let left = left_there(page);
    if taken.devices > 0 || left.is_empty() {
        return all;
    }
    format!("{all}{gap}{left}")
}

/// « 24 équipements, 31 câbles, 18 adresses, 12 noms de ports, 4 VLAN. »
pub fn taken(draft: &Draft) -> String {
    let taken = draft.taken();
    let all = [
        (taken.devices, "équipement", "équipements"),
        (taken.links, "câble", "câbles"),
        (taken.relations, "relation", "relations"),
        (taken.areas, "zone", "zones"),
        (taken.notes, "texte", "textes"),
        (taken.addresses, "adresse", "adresses"),
        (taken.ports, "nom de port", "noms de ports"),
        (taken.vlans, "VLAN", "VLAN"),
    ];
    let all = all.iter().filter(|(number, ..)| *number > 0);
    let all: Vec<String> = all
        .map(|(number, one, several)| many(*number, one, several))
        .collect();
    if all.is_empty() {
        return "Rien.".to_owned();
    }
    format!("{}.", all.join(", "))
}

/// « À choisir : 3 formes à confirmer, 9 sur le plan ».
pub fn to_choose(shapes: &[Shape]) -> String {
    let devices: usize = shapes.iter().map(|shape| shape.count).sum();
    let forms = many(shapes.len(), "forme à confirmer", "formes à confirmer");
    format!("À choisir\u{a0}: {forms}, {} sur le plan", count(devices))
}

/// « Borne-1, Borne-2 et 1 autre » : les équipements d'une forme.
pub fn cited(shape: &Shape) -> String {
    let names: Vec<&str> = shape.devices.iter().take(CITED).map(|name| named(name)).collect();
    listed(&names, shape.count.saturating_sub(names.len()))
}

/// « A, B et C », ou « A, B et 4 autres ».
fn listed(texts: &[&str], others: usize) -> String {
    match (texts, others) {
        ([], _) => String::new(),
        ([one], 0) => (*one).to_owned(),
        ([first @ .., last], 0) => format!("{} et {last}", first.join(", ")),
        (all, others) => {
            let word = if others == 1 { "autre" } else { "autres" };
            format!("{} et {} {word}", all.join(", "), count(others))
        }
    }
}

/// « 10, 20 et 30 » : les premiers, et combien d'autres.
fn first_of(texts: &[&str]) -> String {
    let shown = &texts[..texts.len().min(NAMED)];
    listed(shown, texts.len() - shown.len())
}

/// « : « Étage 1 », « Baie » et 4 autres ».
fn examples(texts: &[&str]) -> String {
    if texts.is_empty() {
        return String::new();
    }
    let quoted: Vec<String> = texts
        .iter()
        .take(3)
        .map(|text| format!("«\u{a0}{text}\u{a0}»"))
        .collect();
    let quoted: Vec<&str> = quoted.iter().map(|text| &**text).collect();
    format!("\u{a0}: {}", listed(&quoted, texts.len() - quoted.len()))
}

/// Les raisons, dans l'ordre où elles se lisent.
pub(super) const APPROXIMATED: [Reason; 24] = [
    Reason::TouchingCable,
    Reason::GroupedCable,
    Reason::Arrow,
    Reason::CableColor,
    Reason::ShortenedRoute,
    Reason::GuessedFiber,
    Reason::SharedPort,
    Reason::UnnamedDevice,
    Reason::ShortenedText,
    Reason::ShortenedList,
    Reason::MovedObject,
    Reason::FoldedGroup,
    Reason::PlacedLabel,
    Reason::PlacedName,
    Reason::ShortenedAggregate,
    Reason::GuessedNegotiation,
    Reason::UnsaidNegotiation,
    Reason::UnknownMedium,
    Reason::StrayObject,
    Reason::MergedPage,
    Reason::HalfReadVlan,
    Reason::OtherVlanName,
    Reason::TwinVlan,
    Reason::UnusedVlan,
];
pub(super) const LEFT_OUT: [Reason; 43] = [
    Reason::UnreadPage,
    Reason::LooseCable,
    Reason::CableToDrawing,
    Reason::CableToOtherPage,
    Reason::RelationToOtherPage,
    Reason::VlanOfOtherPage,
    Reason::LoopCable,
    Reason::Relation,
    Reason::CableText,
    Reason::ExtraPort,
    Reason::EmptyAggregate,
    Reason::LostMember,
    Reason::StrayPlace,
    Reason::StrayRoute,
    Reason::Nameless,
    Reason::UnreadVlan,
    Reason::UnreadValue,
    Reason::Details(Detailed::Devices),
    Reason::Details(Detailed::Ports),
    Reason::Details(Detailed::Links),
    Reason::Details(Detailed::Vlans),
    Reason::Details(Detailed::Aggregates),
    Reason::Details(Detailed::Areas),
    Reason::Details(Detailed::Notes),
    Reason::Details(Detailed::Relations),
    Reason::Details(Detailed::Pages),
    Reason::Details(Detailed::Schema),
    Reason::HardwareModel,
    Reason::Zone,
    Reason::FreeText,
    Reason::DeviceText,
    Reason::Drawing,
    Reason::Picture,
    Reason::Hidden,
    Reason::Grouping,
    Reason::Properties,
    Reason::Hyperlink,
    Reason::BackgroundPage,
    Reason::EmbeddedObject,
    Reason::DataConnection,
    Reason::LostShape,
    Reason::Unknown,
    Reason::KyfrevExtra,
];

/// Ce qui est repris à peu près, une phrase par raison.
pub(super) fn approximate(draft: &Draft) -> Vec<Line> {
    told(draft, &APPROXIMATED)
}

/// Ce qui reste dans le fichier.
pub(super) fn left(draft: &Draft) -> Vec<Line> {
    told(draft, &LEFT_OUT)
}

/// « 5 approchés, 4 laissés ». `None` : tout est repris.
pub fn apart(draft: &Draft) -> Option<String> {
    let sum = |lines: &[Line]| lines.iter().map(|line| line.number).sum::<usize>();
    let parts = [
        (sum(draft.approximate()), "approché", "approchés"),
        (sum(draft.left()), "laissé", "laissés"),
    ];
    let parts = parts.into_iter().filter(|(number, ..)| *number > 0);
    let parts: Vec<_> = parts
        .map(|(number, one, several)| many(number, one, several))
        .collect();
    (!parts.is_empty()).then(|| parts.join(", "))
}

fn told(draft: &Draft, reasons: &[Reason]) -> Vec<Line> {
    let told = reasons.iter().map(|reason| (*reason, draft.tally(*reason)));
    let told = told.filter(|(_, (number, _))| *number > 0);
    let told = told.map(|(reason, (number, texts))| Line {
        reason,
        text: line(reason, number, &texts),
        number,
        is_shown: !draft.stops(Seen::Reason(reason)).is_empty(),
    });
    told.collect()
}

/// Informations nommées dans une phrase, au plus.
const NAMED: usize = 6;

pub(super) fn line(reason: Reason, number: usize, texts: &[&str]) -> String {
    let (one, several) = match reason {
        Reason::TouchingCable => (
            "câble posé sans être collé, relié à l'équipement qu'il touche",
            "câbles posés sans être collés, reliés à l'équipement qu'ils touchent",
        ),
        Reason::GroupedCable => (
            "câble collé à un groupe, relié au seul équipement du groupe",
            "câbles collés à un groupe, reliés au seul équipement du groupe",
        ),
        Reason::Arrow => (
            "câble à flèche, repris sans la flèche",
            "câbles à flèche, repris sans la flèche",
        ),
        Reason::CableColor => (
            "câble de couleur, repris avec la couleur de son support",
            "câbles de couleur, repris avec la couleur de leur support",
        ),
        Reason::ShortenedRoute => (
            "câble trop sinueux, au tracé simplifié",
            "câbles trop sinueux, au tracé simplifié",
        ),
        Reason::GuessedFiber => (
            "fibre sans précision, prise pour de la multimode",
            "fibres sans précision, prises pour de la multimode",
        ),
        Reason::SharedPort => (
            "port écrit sur plusieurs câbles, partagé entre eux",
            "ports écrits sur plusieurs câbles, partagés entre eux",
        ),
        Reason::UnnamedDevice => (
            "équipement sans nom, nommé d'après son type",
            "équipements sans nom, nommés d'après leur type",
        ),
        Reason::ShortenedText => ("texte trop long, raccourci", "textes trop longs, raccourcis"),
        Reason::ShortenedList => (
            "liste trop longue, raccourcie",
            "listes trop longues, raccourcies",
        ),
        Reason::MovedObject => (
            "objet hors du plan, ramené dedans",
            "objets hors du plan, ramenés dedans",
        ),
        Reason::FoldedGroup => ("groupe replié, repris déplié", "groupes repliés, repris dépliés"),
        Reason::PlacedLabel => (
            "étiquette de câble placée à la main, remise à sa place habituelle",
            "étiquettes de câbles placées à la main, remises à leur place habituelle",
        ),
        Reason::PlacedName => (
            "nom placé à la main, remis sous son équipement",
            "noms placés à la main, remis sous leur équipement",
        ),
        Reason::ShortenedAggregate => (
            "agrégat de trop de ports, raccourci",
            "agrégats de trop de ports, raccourcis",
        ),
        Reason::GuessedNegotiation => (
            "agrégat en LACP sans sens précisé\u{a0}: noté actif. À vérifier.",
            "agrégats en LACP sans sens précisé\u{a0}: notés actifs. À vérifier.",
        ),
        Reason::UnsaidNegotiation => (
            "agrégat «\u{a0}statique\u{a0}», ce que kyfRev écrit d'office\u{a0}: noté «\u{a0}Non précisé\u{a0}»",
            "agrégats «\u{a0}statiques\u{a0}», ce que kyfRev écrit d'office\u{a0}: notés «\u{a0}Non précisé\u{a0}»",
        ),
        Reason::UnknownMedium => (
            "câble d'un support inconnu, repris en cuivre",
            "câbles d'un support inconnu, repris en cuivre",
        ),
        Reason::StrayObject => (
            "objet d'une page inconnue, posé sur la première",
            "objets d'une page inconnue, posés sur la première",
        ),
        Reason::MergedPage => (
            "page au même identifiant qu'une autre, réunie à elle",
            "pages au même identifiant qu'une autre, réunies à elle",
        ),
        Reason::LostMember => (
            "port d'agrégat inconnu ou en double",
            "ports d'agrégats inconnus ou en double",
        ),
        Reason::StrayPlace => (
            "place ou tracé sans page connue, ou en double",
            "places ou tracés sans page connue, ou en double",
        ),
        Reason::CableToOtherPage => (
            "câble d'un équipement gardé, sur une page non cochée",
            "câbles d'équipements gardés, sur une page non cochée",
        ),
        Reason::RelationToOtherPage => (
            "relation d'un équipement gardé, sur une page non cochée",
            "relations d'équipements gardés, sur une page non cochée",
        ),
        Reason::VlanOfOtherPage => (
            "VLAN qui ne sert qu'à une page non cochée",
            "VLAN qui ne servent qu'à des pages non cochées",
        ),
        // Le nom d'un VLAN gardé dans le doute se lira dans le schéma : la phrase le dit.
        Reason::TwinVlan => {
            let kept = if number < 2 {
                "gardé avec tous ses noms"
            } else {
                "gardés avec tous leurs noms"
            };
            let numbers = first_of(texts);
            return format!(
                "VLAN {numbers}, plusieurs fois dans le fichier\u{a0}: {kept}, rien ne dit lequel sert à quelle page"
            );
        }
        Reason::UnusedVlan => (
            "VLAN sans usage, gardé avec son nom",
            "VLAN sans usage, gardés avec leurs noms",
        ),
        Reason::UnreadPage => ("page illisible", "pages illisibles"),
        Reason::OtherVlanName => (
            "VLAN nommé autrement sur une autre page, repris sous le premier nom",
            "VLAN nommés autrement sur une autre page, repris sous leur premier nom",
        ),
        Reason::EmptyAggregate => (
            "agrégat sans équipement ou sans port connu",
            "agrégats sans équipement ou sans port connu",
        ),
        Reason::StrayRoute => (
            "tracé de câble sur une page où ce câble n'est pas dessiné",
            "tracés de câbles sur une page où ces câbles ne sont pas dessinés",
        ),
        Reason::Nameless => (
            "câble ou agrégat sans identifiant valable",
            "câbles ou agrégats sans identifiant valable",
        ),
        Reason::HalfReadVlan => (
            "VLAN au nom ou à la couleur illisible, repris sans",
            "VLAN au nom ou à la couleur illisibles, repris sans",
        ),
        Reason::UnreadVlan => ("VLAN illisible ou de trop", "VLAN illisibles ou de trop"),
        Reason::UnreadValue => (
            "objet avec une valeur illisible",
            "objets avec une valeur illisible",
        ),
        Reason::HardwareModel => ("modèle de matériel", "modèles de matériel"),
        Reason::Details(detailed) => {
            let what = match detailed {
                Detailed::Devices => many(number, "équipement", "équipements"),
                Detailed::Ports => many(number, "port", "ports"),
                Detailed::Links => many(number, "câble", "câbles"),
                Detailed::Vlans => many(number, "VLAN", "VLAN"),
                Detailed::Aggregates => many(number, "agrégat", "agrégats"),
                Detailed::Areas => many(number, "zone", "zones"),
                Detailed::Notes => many(number, "texte", "textes"),
                Detailed::Relations => many(number, "relation", "relations"),
                Detailed::Pages => many(number, "page", "pages"),
                Detailed::Schema => "le schéma".to_owned(),
            };
            // Ces noms sont les nôtres, pas des textes de l'utilisateur : ils se lisent sans guillemets.
            let cited = &texts[..texts.len().min(NAMED)];
            let names = listed(cited, texts.len() - cited.len());
            return format!("Informations sur {what}\u{a0}: {names}");
        }
        Reason::LooseCable => (
            "câble dont un bout n'est relié à rien",
            "câbles dont un bout n'est relié à rien",
        ),
        Reason::CableToDrawing => (
            "câble qui mène à une zone, à un texte ou à un trait",
            "câbles qui mènent à une zone, à un texte ou à un trait",
        ),
        Reason::LoopCable => (
            "câble qui part et revient au même équipement",
            "câbles qui partent et reviennent au même équipement",
        ),
        Reason::Relation => (
            "relation qui n'a pas pu être reprise",
            "relations qui n'ont pas pu être reprises",
        ),
        Reason::CableText => (
            "texte de câble au sens incertain",
            "textes de câble au sens incertain",
        ),
        Reason::ExtraPort => (
            "port en double, illisible ou de trop",
            "ports en double, illisibles ou de trop",
        ),
        Reason::BackgroundPage => ("page d'arrière-plan", "pages d'arrière-plan"),
        Reason::EmbeddedObject => (
            "objet d'un autre logiciel, jamais ouvert",
            "objets d'un autre logiciel, jamais ouverts",
        ),
        Reason::DataConnection => (
            "connexion à des données, jamais ouverte",
            "connexions à des données, jamais ouvertes",
        ),
        Reason::Zone => ("zone", "zones"),
        Reason::FreeText => ("texte libre", "textes libres"),
        Reason::DeviceText => (
            "texte en plus sur un équipement",
            "textes en plus sur un équipement",
        ),
        Reason::Drawing => ("dessin", "dessins"),
        Reason::Picture => ("image, jamais ouverte", "images, jamais ouvertes"),
        Reason::Hidden => ("objet caché dans le dessin", "objets cachés dans le dessin"),
        Reason::Grouping => (
            "calque ou groupe\u{a0}; son contenu est repris",
            "calques ou groupes\u{a0}; leur contenu est repris",
        ),
        Reason::Hyperlink => ("lien, jamais suivi", "liens, jamais suivis"),
        Reason::LostShape => (
            "forme mal rangée dans le fichier",
            "formes mal rangées dans le fichier",
        ),
        Reason::Unknown => (
            "objet que kyfTopo ne connaît pas",
            "objets que kyfTopo ne connaît pas",
        ),
        Reason::Properties => {
            let shapes = many(number, "forme", "formes");
            let names = examples(texts);
            return format!("Données ajoutées à {shapes}{names}. Leurs valeurs ne sont pas montrées.");
        }
        Reason::KyfrevExtra => return "Des repères ajoutés par kyfRev ou kyfTopo".to_owned(),
    };
    let examples = match reason {
        Reason::Zone
        | Reason::CableText
        | Reason::BackgroundPage
        | Reason::MergedPage
        | Reason::UnreadPage
        | Reason::OtherVlanName => examples(texts),
        Reason::UnusedVlan => format!("\u{a0}: {}", first_of(texts)),
        _ => String::new(),
    };
    format!("{}{examples}", many(number, one, several))
}

/// Un dessin qui ne s'importe pas.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal {
    /// Le titre.
    pub title: String,
    /// Pourquoi, et ce qu'on peut faire.
    pub text: Vec<String>,
    /// Ce que contient un dessin sans équipement.
    pub left: Vec<String>,
    /// Vrai si réessayer le même fichier peut suffire.
    pub retries: bool,
}

/// Le refus d'un dessin. `None` : l'utilisateur l'a arrêté lui-même.
pub fn refusal(path: &Path, refused: &Refused, clock: Clock<'_>) -> Option<Refusal> {
    const NOT_ONE: &str = "Ce n'est ni un schéma de kyfRev, ni un dessin de draw.io ou de Visio.";
    const UNREADABLE: &str = "kyfTopo n'a pas pu lire ce fichier. Il n'a pas été changé.";
    const BROKEN: &str = "Le fichier est abîmé ou incomplet. Il n'a pas été changé.";
    let name = file_name(path);
    let mut title = format!("«\u{a0}{name}\u{a0}» ne s'ouvre pas");
    let mut left = Vec::new();
    let mut retries = false;
    let text = match refused {
        Refused::Content(_, ImportError::Stopped) => return None,
        Refused::Storage(error) if error.cause == Cause::TooLarge => vec![too_large(Program::named(path))],
        Refused::Storage(error) => {
            // Les mêmes mots que pour un fichier de kyfTopo.
            let why = Unopened::Storage(*error);
            let own = file_texts::refusal(path, &NotOpened { why, spare: None }, clock);
            retries = own.buttons.contains(&Button::Retry);
            own.text
        }
        Refused::Picture => vec![format!(
            "{NOT_ONE} Dans draw.io, enregistrez le dessin en .drawio."
        )],
        Refused::Crash => vec![UNREADABLE.to_owned()],
        Refused::Empty(draft) => {
            title = format!("Aucun équipement dans «\u{a0}{name}\u{a0}»");
            left = draft.left().iter().map(|line| line.text.clone()).collect();
            Vec::new()
        }
        Refused::Locked => {
            title = "Ce fichier est protégé".to_owned();
            vec![
                format!("«\u{a0}{name}\u{a0}» n'a pas été ouvert\u{a0}: Office a chiffré son contenu."),
                "S'il vient de Visio, enregistrez-en là-bas une copie sans protection, puis importez-la.".to_owned(),
            ]
        }
        Refused::KyfRev(error) => vec![match error {
            kyfrev::ImportError::TooRecent(_) => {
                "Il vient d'une version plus récente de kyfRev. Mettez kyfTopo à jour pour l'importer.".to_owned()
            }
            kyfrev::ImportError::NotASchema => NOT_ONE.to_owned(),
            kyfrev::ImportError::TooManyObjects(_) => format!(
                "Il dépasse ce que kyfTopo accepte\u{a0}: {} équipements et autant de câbles au plus, toutes pages réunies.",
                count(MAX_OBJECTS)
            ),
            kyfrev::ImportError::Model(ModelError::TooMany(_) | ModelError::TooLarge) => {
                "Ce schéma est trop chargé pour être lu ici. Dans kyfRev, séparez-le en plusieurs schémas.".to_owned()
            }
            _ => BROKEN.to_owned(),
        }],
        Refused::Visio(visio::ImportError::Macros) => {
            title = "Ce fichier contient des macros".to_owned();
            let why = format!(
                "«\u{a0}{name}\u{a0}» n'a pas été ouvert\u{a0}: des macros peuvent lancer des programmes."
            );
            let mut text = steps(why, "Ouvrez-le dans Visio.");
            text.push("Rien n'a été exécuté.".to_owned());
            text
        }
        Refused::Visio(visio::ImportError::OldVisio) => {
            title = "Format Visio trop ancien".to_owned();
            let why = format!("«\u{a0}{name}\u{a0}»\u{a0}: ce format ne se lit pas ici.");
            steps(why, "Ouvrez-le dans Visio 2013 ou plus récent.")
        }
        Refused::Visio(error) => vec![match error {
            visio::ImportError::NotADrawing => {
                "C'est un gabarit ou un modèle de Visio, pas un dessin. Dans Visio, créez-en un dessin et enregistrez-le \
                 en .vsdx."
                    .to_owned()
            }
            visio::ImportError::Unsupported => {
                "Il est chiffré, ou rangé d'une façon que kyfTopo ne lit pas. Dans Visio, enregistrez-le de nouveau."
                    .to_owned()
            }
            visio::ImportError::Trapped => {
                "Par sécurité, kyfTopo ne le lit pas\u{a0}: les noms ou les places de ses parties sont trompeurs. Dans \
                 Visio, enregistrez-le de nouveau."
                    .to_owned()
            }
            visio::ImportError::NotVisio => NOT_ONE.to_owned(),
            _ => BROKEN.to_owned(),
        }],
        Refused::Content(program, error) => vec![match error {
            ImportError::TooLarge => too_large(*program),
            ImportError::TooMany(counted) => {
                let what = match counted {
                    Counted::Devices => "équipements",
                    Counted::Links => "câbles",
                    Counted::Aggregates => "agrégats",
                    Counted::Interfaces => "ports",
                    Counted::Waypoints => "coudes de câbles",
                    Counted::Pages => "pages",
                    Counted::Presences => "équipements, comptés sur chaque page,",
                    Counted::Traces => "tracés de câbles hors de leur page",
                    Counted::Areas => "zones",
                    Counted::Notes => "textes et notes",
                    Counted::Relations => "relations",
                };
                let most = count(counted.most());
                format!(
                    "Il dépasse ce que kyfTopo accepte\u{a0}: {most} {what} au plus, toutes pages réunies."
                )
            }
            ImportError::TooManyPages(_) => {
                format!("Il dépasse ce que kyfTopo accepte\u{a0}: {MAX_PAGES} pages au plus.")
            }
            ImportError::TooComplex | ImportError::TooMuchUnpacked | ImportError::Model(_) => {
                format!(
                    "Ce dessin est trop chargé pour être lu ici. Dans {}, séparez-le en plusieurs fichiers.",
                    program.name()
                )
            }
            ImportError::BrokenPage(page) | ImportError::Unreadable { page: Some(page), .. } => format!(
                "La page {page} est abîmée. Dans {}, supprimez-la ou réparez-la, puis réessayez.",
                program.name()
            ),
            ImportError::Unreadable { page: None, .. } | ImportError::Stopped => BROKEN.to_owned(),
            ImportError::Doctype => format!(
                "Ce fichier contient des instructions que kyfTopo ne lit pas, par sécurité. Dans {}, enregistrez-le de \
                 nouveau.",
                program.name()
            ),
            ImportError::Library => "C'est une bibliothèque de formes, pas un dessin.".to_owned(),
            ImportError::NotADrawing => NOT_ONE.to_owned(),
        }],
    };
    Some(Refusal {
        title,
        text,
        left,
        retries,
    })
}

/// Pourquoi, puis comment en faire un fichier qui se lit.
fn steps(why: String, first: &str) -> Vec<String> {
    vec![
        why,
        format!("1. {first}"),
        "2. Choisissez «\u{a0}Enregistrer sous\u{a0}», type «\u{a0}Dessin Visio (*.vsdx)\u{a0}».".to_owned(),
        "3. Importez le nouveau fichier.".to_owned(),
    ]
}

fn too_large(program: Program) -> String {
    let (most, name) = (MAX_BYTES / 1024 / 1024, program.name());
    let what = if program == Program::KyfRev {
        "schéma"
    } else {
        "dessin"
    };
    format!(
        "Il est trop gros\u{a0}: {most} Mo au plus pour un {what} {name}. Dans {name}, enlevez des images ou séparez les \
         pages."
    )
}

impl Program {
    /// Son nom, dans une phrase.
    pub fn name(self) -> &'static str {
        match self {
            Self::KyfRev => "kyfRev",
            Self::DrawIo => "draw.io",
            Self::Visio => "Visio",
        }
    }
}
