//! Les phrases de l'export. « Ceci change » vient du compte rendu de ce qui écrit : ce qui n'arrive pas ne se dit pas.

use super::mask::{Hidden, Left};
use super::{Format, MAX_SIDE, Unmade, Unwritten};
use crate::file_texts::{self, Asked, Button, Phrase};
use crate::files::{Failure, shown_name};
use crate::texts::{Notice, count};
use kyf_exchange::to_drawio::{Loss, Report, WriteError};
use kyf_model::VlanId;
use std::path::Path;

/// Le titre.
pub const TITLE: &str = "Exporter le schéma";
/// Au-dessus des formats.
pub const FORMAT: &str = "Format";
/// Au-dessus de l'image.
pub const PREVIEW: &str = "Aperçu";
/// Au-dessus des valeurs que l'on peut masquer. Un fichier de kyfTopo a aussi ce que son plan ne montre pas.
pub fn shows(format: Format) -> &'static str {
    match format {
        Format::Kyftopo => "Ce fichier contient",
        _ => "Ce fichier montre",
    }
}
/// Dans « Dans ce fichier », en premier, quand son plan cache des adresses.
pub const HIDDEN: &str = "les adresses, que le plan ne montre pas";
/// La case de chacune.
pub const HIDE: &str = "Masquer";
/// Continuer.
pub const CHOOSE: &str = "Choisir le dossier…";
/// Renoncer.
pub const CANCEL: &str = "Annuler";
/// Dans le message de la fin.
pub const REVEAL: &str = "Ouvrir le dossier";
/// Devant les fonds d'une image.
pub const BACKDROP: &str = "Fond";
/// Ce qu'une image portera plus tard.
pub const LATER: [&str; 2] = ["Cartouche", "Légende"];
/// Pendant qu'une grande image se dessine.
pub const PREPARING: &str = "Préparation…";
/// Pendant l'écriture.
pub const WRITING: &str = "Écriture du fichier…";
/// Le bouton qui montre tout dans l'image.
pub const WHOLE: &str = "Vue physique";

/// Ce que dit la fenêtre quand l'image suit un VLAN.
pub fn following(vlan: VlanId) -> String {
    format!("Vue VLAN {vlan}\u{a0}: le reste est pâli.")
}

/// Au-dessus de l'image, quand le plan n'y tient pas.
pub const PART: &str = "Une partie du plan, à faire glisser";
/// Quand rien ne se masque.
pub const NOTHING: &str = "Ni adresse, ni nom d'équipement.";
/// Dans un dessin d'un autre programme, quand des objets ont des détails.
pub const NO_DETAILS: &str = "les descriptions, les numéros de série et les autres détails n'y sont pas";
/// Un autre nom.
const OTHER_NAME: Button = Button::SaveAs("Choisir un autre nom…");
/// Les noms que l'on cite, au plus : les autres se comptent.
pub const CITED: usize = 3;
/// Longueur d'un nom ou d'un exemple cité, au plus.
const QUOTED: usize = 40;

/// Un format de la liste : son nom, ce qu'il permet, et lequel c'est. `None` : pas encore.
pub const FORMATS: [(&str, &str, Option<Format>); 6] = [
    (
        "kyfTopo (.kyftopo)",
        "Tout, pour le rouvrir ici.",
        Some(Format::Kyftopo),
    ),
    ("draw.io", "À retoucher dans draw.io.", Some(Format::DrawIo)),
    (
        "Visio (.vsdx)",
        "Expérimental. À retoucher dans Visio.",
        Some(Format::Visio),
    ),
    ("Image SVG", "Nette à toute taille.", Some(Format::Svg)),
    ("Image PNG", "Pour un message ou un document.", Some(Format::Png)),
    ("PDF", "Une page par feuille.", None),
];

/// « Dans Visio, ceci change : ».
pub fn change(format: Format) -> &'static str {
    match format {
        Format::Kyftopo => "Dans ce fichier\u{a0}:",
        Format::DrawIo => "Dans draw.io, ceci change\u{a0}:",
        Format::Visio => "Dans Visio, ceci change\u{a0}:",
        Format::Svg | Format::Png => "Dans cette image\u{a0}:",
    }
}

/// Sous le titre de la fenêtre.
pub fn subject(name: &str) -> String {
    format!("«\u{a0}{name}\u{a0}»")
}

/// Le singulier pour un seul, sinon le pluriel, après leur nombre.
fn many(number: usize, one: &str, several: &str) -> String {
    let words = if number < 2 { one } else { several };
    format!("{} {words}", count(number))
}

/// « 42 adresses IP ».
pub fn addresses(number: usize) -> String {
    many(number, "adresse IP", "adresses IP")
}

/// « 28 noms d'équipements ».
pub fn names(number: usize) -> String {
    many(number, "nom d'équipement", "noms d'équipements")
}

/// Ce qu'il faut savoir d'un fichier de kyfTopo. `hides` : il a des adresses que son plan ne montre pas.
/// `has_images` : ses notes ont des images.
pub(super) fn kept(is_masked: bool, has_more: bool, hides: bool, has_images: bool) -> Vec<String> {
    let mut all = Vec::new();
    if hides {
        all.push(HIDDEN.to_owned());
    }
    if is_masked {
        all.push(
            "les valeurs masquées sont remplacées pour de bon\u{a0}: le rouvrir ne les rend pas".to_owned(),
        );
        if has_more {
            all.push("ce qu'une version plus récente de kyfTopo y a ajouté n'est pas repris".to_owned());
        }
        if has_images {
            all.push("les images n'y sont pas\u{a0}: elles peuvent montrer ce que vous masquez".to_owned());
        }
    } else {
        all.push("rien ne se perd".to_owned());
    }
    all.push("les versions précédentes restent sur ce poste".to_owned());
    all
}

/// Ce qui change dans un dessin, d'après ce qui l'a écrit.
pub(super) fn changes(report: &Report) -> Vec<String> {
    let mut all = Vec::new();
    let shown = &report.shown;
    if shown.ports + shown.port_vlans > 0 {
        all.push("les réglages de port et de VLAN deviennent du texte".to_owned());
    }
    let off = [
        (Loss::AddressOff, "adresses"),
        (Loss::PortOff, "ports"),
        (Loss::VlanOff, "VLAN"),
        (Loss::ModeOff, "modes"),
        (Loss::SpeedOff, "débits"),
    ];
    let off: Vec<&str> = off
        .iter()
        .filter(|(loss, _)| report.count(*loss) > 0)
        .map(|(_, name)| *name)
        .collect();
    if !off.is_empty() {
        all.push(format!(
            "ce que les étiquettes du plan ne disent pas n'y est pas ({})",
            off.join(", ")
        ));
    }
    let own = report
        .losses()
        .iter()
        .filter_map(|(loss, number)| said(*loss, *number));
    all.extend(own);
    if shown.vlans > 0 {
        all.push("une légende des VLAN s'ajoute sous le plan".to_owned());
    }
    all
}

/// Les agrégats dont la négociation vient d'une version plus récente : un dessin ne la porte pas.
pub(super) fn newer_negotiations(number: usize) -> Option<String> {
    (number > 0).then(|| {
        many(
            number,
            "agrégat perd sa négociation, écrite par une version plus récente",
            "agrégats perdent leur négociation, écrite par une version plus récente",
        )
    })
}

/// Ce qu'il faut savoir d'une image. `pixels` : la taille d'un PNG, et vrai si elle a été réduite. `waiting` : les étiquettes qui n'ont pas
/// trouvé leur place. `cut` : les noms d'équipements coupés, que rien n'y montre en entier : une image n'a pas de survol.
pub(super) fn pictured(
    pixels: Option<((u32, u32), bool)>,
    is_readable: bool,
    has_ports: bool,
    waiting: usize,
    cut: usize,
) -> Vec<String> {
    let mut all = Vec::new();
    match pixels {
        Some(((width, height), is_reduced)) => {
            let size = format!("{} × {} pixels", count(width as usize), count(height as usize));
            all.push(if is_reduced {
                format!(
                    "{size}\u{a0}: réduite pour tenir dans {} de côté",
                    count(MAX_SIDE as usize)
                )
            } else {
                size
            });
        }
        None => all.push("les textes se cherchent et se copient".to_owned()),
    }
    if !is_readable {
        all.push("à cette taille, les noms ne se liront pas\u{a0}: l'image SVG reste nette".to_owned());
    }
    if has_ports {
        all.push("ni ports ni débits, que le plan écrit dès 150\u{a0}%".to_owned());
    }
    if waiting > 0 {
        all.push(many(
            waiting,
            "étiquette sans place sur le plan n'y est pas",
            "étiquettes sans place sur le plan n'y sont pas",
        ));
    }
    if cut > 0 {
        all.push(many(
            cut,
            "nom coupé, entier dans draw.io et Visio",
            "noms coupés, entiers dans draw.io et Visio",
        ));
    }
    all
}

fn said(loss: Loss, number: usize) -> Option<String> {
    let all = |one: &str, several: &str| Some(many(number, one, several));
    match loss {
        // Dits ensemble, plus haut.
        Loss::AddressOff | Loss::PortOff | Loss::VlanOff | Loss::ModeOff | Loss::SpeedOff => None,
        Loss::PortAddress => all("adresse de port n'y est pas", "adresses de ports n'y sont pas"),
        Loss::SparePort => all("port sans câble n'y est pas", "ports sans câble n'y sont pas"),
        Loss::PortDetail => all(
            "port perd son rôle, son genre ou sa coupure",
            "ports perdent leur rôle, leur genre ou leur coupure",
        ),
        Loss::TwinPort => all(
            "port porte le nom d'un autre\u{a0}: réimportés, ils n'en feront qu'un",
            "ports portent le nom d'un autre\u{a0}: réimportés, ils n'en feront qu'un",
        ),
        Loss::Aggregate => all(
            "agrégat devient un dessin et du texte",
            "agrégats deviennent un dessin et du texte",
        ),
        Loss::Negotiation => all(
            "agrégat n'y dit plus s'il est en LACP ou statique",
            "agrégats n'y disent plus s'ils sont en LACP ou statiques",
        ),
        Loss::WaitingLabel => all(
            "étiquette sans place sur le plan ne se voit pas, mais reste dans les données du câble",
            "étiquettes sans place sur le plan ne se voient pas, mais restent dans les données des câbles",
        ),
        Loss::UnknownKind => all(
            "équipement d'un type inconnu prend le dessin général",
            "équipements d'un type inconnu prennent le dessin général",
        ),
        Loss::LoopCable => all(
            "câble d'un équipement à lui-même ne s'y voit pas",
            "câbles d'un équipement à lui-même ne s'y voient pas",
        ),
        Loss::FixedRoute => all(
            "câble garde les coudes d'aujourd'hui\u{a0}: ils ne se calculent plus",
            "câbles gardent les coudes d'aujourd'hui\u{a0}: ils ne se calculent plus",
        ),
        Loss::Lock => all(
            "équipement verrouillé ne l'est plus",
            "équipements verrouillés ne le sont plus",
        ),
        Loss::PlainIcon => all(
            "équipement devient un carré de couleur\u{a0}: avec les dessins, le fichier serait trop gros",
            "équipements deviennent des carrés de couleur\u{a0}: avec les dessins, le fichier serait trop gros",
        ),
        Loss::LooseLabel => all(
            "étiquette de câble devient du texte simple, qui ne suit pas son câble",
            "étiquettes de câble deviennent du texte simple, qui ne suit pas les câbles",
        ),
        Loss::Dash => all(
            "câble en tirets prend ceux de Visio, un peu différents",
            "câbles en tirets prennent ceux de Visio, un peu différents",
        ),
        Loss::Title => Some("le nom de la page est coupé à 31 caractères".to_owned()),
        Loss::Vlan => all(
            "VLAN manque à la légende\u{a0}: un autre a le même numéro",
            "VLAN manquent à la légende\u{a0}: d'autres ont les mêmes numéros",
        ),
    }
}

/// Ce texte, coupé s'il est trop long pour une citation.
fn quoted(text: &str) -> String {
    if text.chars().nth(QUOTED).is_none() {
        return text.to_owned();
    }
    let start: String = text.chars().take(QUOTED - 1).collect();
    format!("{}…", start.trim_end())
}

/// Les `cited` premières choses qui ressemblent encore à une valeur masquée, une par ligne.
pub fn left(all: &[Left], cited: usize) -> Vec<String> {
    all.iter()
        .take(cited)
        .map(|left| {
            format!(
                "«\u{a0}{}\u{a0}» reste dans {}, comme «\u{a0}{}\u{a0}»",
                quoted(&left.text),
                many(left.count, "texte", "textes"),
                quoted(&left.example)
            )
        })
        .collect()
}

/// Le bouton qui montre celles que l'on ne cite pas : « et 4 autres ».
pub fn others(number: usize) -> String {
    format!("et {}", many(number, "autre", "autres"))
}

/// Celui qui les cache de nouveau.
pub const FEWER: &str = "Voir moins";

/// Au-dessus de ces lignes.
pub const LEFT: &str = "À vérifier\u{a0}: ceci ressemble encore à ce que vous masquez.";

/// Le même avis, dit par le lecteur d'écran quand il arrive. Vide s'il n'y en a pas.
pub fn left_aloud(all: &[Left]) -> String {
    if all.is_empty() {
        return String::new();
    }
    let mut lines = left(all, CITED);
    if all.len() > CITED {
        lines.push(others(all.len() - CITED));
    }
    format!("{LEFT} {}", lines.join(". "))
}

/// Sous les cases, dès que l'une est cochée : ce qui n'est pas masqué. `names` : de quoi des noms restent, « de ports ».
/// `has_notes` et `has_details` : il a des notes ou des détails, dont le texte se lit encore, valeurs masquées à part.
pub(super) fn stays(
    title: &str,
    names: &[&str],
    (has_notes, has_details): (bool, bool),
    has_numbers: bool,
    has_addresses: bool,
) -> String {
    let title = title.trim();
    let mut all = Vec::new();
    if !title.is_empty() {
        all.push(format!("le titre «\u{a0}{}\u{a0}»", quoted(title)));
    }
    all.push("le nom du fichier".to_owned());
    if !names.is_empty() {
        all.push(format!("les noms {}", listed(names, true)));
    }
    if has_notes {
        all.push("les textes des notes".to_owned());
    }
    if has_details {
        let details = ["les descriptions", "les numéros de série", "les autres détails"];
        all.extend(details.map(str::to_owned));
    }
    if has_numbers {
        all.push("les numéros de VLAN".to_owned());
    }
    if has_addresses {
        all.push("les adresses IP".to_owned());
    }
    let start = if all.len() > 1 {
        "Restent lisibles"
    } else {
        "Reste lisible"
    };
    // Un seul « et » par phrase.
    format!("{start}\u{a0}: {}.", listed(&all, names.len() < 2))
}

/// « a, b et c », ou sans son « et ».
fn listed(all: &[impl AsRef<str>], has_and: bool) -> String {
    let mut text = String::new();
    for (rank, one) in all.iter().enumerate() {
        let is_last = rank + 1 == all.len();
        text.push_str(match rank {
            0 => "",
            _ if is_last && has_and => " et ",
            _ => ", ",
        });
        text.push_str(one.as_ref());
    }
    text
}

/// Pourquoi rien n'est prêt.
pub fn unmade(why: &Unmade) -> String {
    let code = match why {
        Unmade::Write(WriteError::TooLarge) => {
            return "Ce schéma est trop gros pour ce format.".to_owned();
        }
        Unmade::Write(error) => error.code(),
        Unmade::Format(error) => error.code(),
        Unmade::Model(error) => error.code(),
        Unmade::Empty => return "Rien à exporter\u{a0}: le schéma est vide.".to_owned(),
        Unmade::Image(code) => code,
        // Personne ne l'attend plus.
        Unmade::Stopped => return String::new(),
        Unmade::Crash => Failure::Crash.code(),
    };
    format!("Ce schéma ne peut pas s'exporter dans ce format ({code}). Il n'a pas changé.")
}

/// Le message de la fin. `left` : combien de noms, puis d'adresses, se lisent peut-être encore.
pub fn done(path: &Path, hidden: Hidden, left: (usize, usize)) -> Phrase {
    let masked = match (hidden.addresses, hidden.names) {
        (true, true) => ", adresses IP et noms d'équipements masqués",
        (true, false) => ", adresses IP masquées",
        (false, true) => ", noms d'équipements masqués",
        (false, false) => "",
    };
    let names = many(left.0, "nom", "noms");
    let addresses = many(left.1, "adresse", "adresses");
    let left = match left {
        (0, 0) => String::new(),
        (_, 0) => format!(", sauf {names}"),
        (0, _) => format!(", sauf {addresses}"),
        _ => format!(", sauf {names} et {addresses}"),
    };
    Phrase {
        name: Some(subject(&whole(path))),
        text: format!(" exporté{masked}{left}."),
        button: None,
    }
}

/// L'écriture a échoué alors que sa fenêtre était déjà fermée.
pub fn lost(path: &Path) -> Notice {
    Notice {
        name: Some(subject(&whole(path))),
        text: " n'a pas pu s'écrire. Votre schéma n'a pas changé.".to_owned(),
        undoes: None,
        removes: false,
    }
}

fn whole(path: &Path) -> String {
    let name = path.file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

/// Rien n'est écrit : ce que l'on en dit, et ce que l'on propose.
pub fn unwritten(path: &Path, why: &Unwritten) -> Asked {
    let ask = |title: String, text: String, buttons: &[Button]| Asked {
        title,
        text,
        buttons: buttons.to_vec(),
        keyboard: OTHER_NAME,
        help: None,
    };
    let not_written = || format!("«\u{a0}{}\u{a0}» n'est pas écrit", whole(path));
    let other = [Button::Cancel, OTHER_NAME];
    match why {
        Unwritten::Exists => file_texts::replace(path),
        Unwritten::Open => ask(
            not_written(),
            format!(
                "C'est le fichier de «\u{a0}{}\u{a0}», un schéma ouvert ou fermé depuis peu. L'export ne prend jamais sa place\u{a0}: choisissez un autre nom.",
                shown_name(path)
            ),
            &other,
        ),
        Unwritten::Imported => ask(
            not_written(),
            "Un schéma ouvert vient de ce dessin. L'export ne prend jamais sa place\u{a0}: choisissez un autre nom.".to_owned(),
            &other,
        ),
        Unwritten::Unprotected => ask(
            "Le fichier ne sera pas protégé".to_owned(),
            "Windows réserve ce schéma à certaines personnes. Il ne protégera pas ce fichier. D'autres personnes pourraient le lire."
                .to_owned(),
            &[Button::InClear, Button::Cancel, OTHER_NAME],
        ),
        Unwritten::Storage(error) => ask(
            not_written(),
            file_texts::why(&Failure::Storage(*error)),
            &other,
        ),
        Unwritten::Crash => ask(
            not_written(),
            file_texts::why(&Failure::Crash),
            &other,
        ),
    }
}
