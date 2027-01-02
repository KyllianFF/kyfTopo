//! Les phrases de l'export. « Ceci change » vient du compte rendu de ce qui écrit : ce qui n'arrive pas ne se dit pas.

use super::mask::Left;
use super::picture::Told;
use super::sheets::{PageLine, Paper, Remedy};
use super::table::Listing;
use super::{Done, Format, MAX_SIDE, Unmade, Unwritten};
use crate::file_texts::{self, Asked, Button, Phrase};
use crate::files::{Failure, shown_name};
use crate::texts::{Notice, count};
use kyf_exchange::to_drawio::{Loss, Place};
use kyf_model::VlanId;
use kyf_storage::Cause;
use std::collections::BTreeSet;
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
        Format::Kyftopo | Format::KyfRev => "Ce fichier contient",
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
/// Pendant qu'une grande image se dessine.
pub const PREPARING: &str = "Préparation…";
/// Pendant l'écriture.
pub const WRITING: &str = "Écriture du fichier…";
/// Le bouton qui montre tout dans l'image ou le PDF.
pub const WHOLE: &str = "Vue physique";

/// Ce que dit la fenêtre quand l'image ou le PDF suit un VLAN.
pub fn following(vlan: VlanId) -> String {
    format!("Vue VLAN {vlan}\u{a0}: le reste est pâli.")
}

/// Au-dessus de l'image, quand le plan n'y tient pas.
pub const PART: &str = "Une partie du plan, à faire glisser";
/// À droite de « Aperçu » : la page qu'il montre, son rang à partir de 0 puis combien sortent, et vrai si elle n'y tient pas.
pub fn shown_page(page: Option<(usize, usize)>, is_part: bool) -> String {
    let Some((rank, count)) = page else {
        return if is_part { PART.to_owned() } else { String::new() };
    };
    let slides = if is_part { ", à faire glisser" } else { "" };
    format!("Page {} sur {}{slides}", rank + 1, self::count(count))
}

/// Quand rien ne se masque.
pub const NOTHING: &str = "Ni adresse, ni nom d'équipement.";
/// Dans un dessin d'un autre programme, quand des objets ont des détails.
pub const NO_DETAILS: &str = "les descriptions, les numéros de série et les autres détails n'y sont pas";
/// La même chose, pour les ports qui portent la voix.
pub const NO_VOICE: &str = "les VLAN voix des ports n'y sont pas";
/// Quand l'étiquette d'un câble en dit un : aucune donnée ne les porte, et l'import ne les rend pas.
pub const VOICE_ON_PLAN: &str = "les VLAN voix n'y sont que dans les étiquettes des câbles";
/// Un autre nom.
const OTHER_NAME: Button = Button::SaveAs("Choisir un autre nom…");
/// Les noms que l'on cite, au plus : les autres se comptent.
pub const CITED: usize = 3;
/// Longueur d'un nom ou d'un exemple cité, au plus.
const QUOTED: usize = 40;

/// Un format de la liste : son nom, ce qu'il permet, et lequel c'est.
pub const FORMATS: [(&str, &str, Format); 8] = [
    (
        "kyfTopo (.kyftopo)",
        "Tout, pour le rouvrir ici.",
        Format::Kyftopo,
    ),
    ("kyfRev (.json)", "Pour le rouvrir dans kyfRev.", Format::KyfRev),
    ("draw.io", "À retoucher dans draw.io.", Format::DrawIo),
    (
        "Visio (.vsdx)",
        "Expérimental. À retoucher dans Visio.",
        Format::Visio,
    ),
    ("Image SVG", "Nette à toute taille.", Format::Svg),
    ("Image PNG", "Pour un message ou un document.", Format::Png),
    (
        "PDF",
        "Une page par feuille. À imprimer, à archiver.",
        Format::Pdf,
    ),
    (
        "Tableau (.csv)",
        "Les équipements ou l'adressage, pour un tableur.",
        Format::Csv,
    ),
];

/// Ce que dit un format dans une colonne étroite, s'il y a plus court.
pub fn short(format: Format) -> Option<&'static str> {
    match format {
        Format::Pdf => Some("Une page par feuille."),
        Format::Csv => Some("Pour un tableur."),
        _ => None,
    }
}

/// « Dans Visio, ceci change : ».
pub fn change(format: Format) -> &'static str {
    match format {
        Format::Kyftopo => "Dans ce fichier\u{a0}:",
        Format::KyfRev => "Dans kyfRev, ceci change\u{a0}:",
        Format::DrawIo => "Dans draw.io, ceci change\u{a0}:",
        Format::Visio => "Dans Visio, ceci change\u{a0}:",
        Format::Svg | Format::Png => "Dans cette image\u{a0}:",
        Format::Pdf => "Dans ce PDF\u{a0}:",
        Format::Csv => "Dans ce tableau\u{a0}:",
    }
}

/// Sous le titre de la fenêtre.
pub fn subject(name: &str) -> String {
    format!("«\u{a0}{name}\u{a0}»")
}

/// Le singulier pour un seul, sinon le pluriel, après leur nombre.
pub(super) fn many(number: usize, one: &str, several: &str) -> String {
    let words = if number < 2 { one } else { several };
    format!("{} {words}", count(number))
}

/// « 42 adresses IP et MAC ».
pub fn addresses(number: usize) -> String {
    many(number, "adresse IP ou MAC", "adresses IP et MAC")
}

/// « 28 noms d'équipements ».
pub fn names(number: usize) -> String {
    many(number, "nom d'équipement", "noms d'équipements")
}

/// « 3 numéros de série et d'inventaire ».
pub fn numbers(number: usize) -> String {
    many(
        number,
        "numéro de série ou d'inventaire",
        "numéros de série et d'inventaire",
    )
}

/// Dans un tableau.
pub(super) const LISTED: &str = "une ligne par équipement, toutes pages confondues";

/// Le choix de ce qu'il liste.
pub const CONTENT: &str = "Contenu";
/// Ce choix.
pub const LISTINGS: [(&str, Listing); 2] = [
    ("Équipements", Listing::Devices),
    ("Adressage", Listing::Addresses),
];

/// Dans un tableau de l'adressage : ce qu'est une ligne, puis ce qui n'y est pas.
pub(super) fn ranges(devices: usize, uncounted: usize, bare: usize) -> Vec<String> {
    let mut all = vec![
        "une ligne par adresse prise\u{a0}: VLAN, nom, plage, passerelle, adresse, équipement, port, page"
            .to_owned(),
    ];
    if bare > 0 {
        let own = many(bare, "plage n'a", "plages n'ont");
        let why = if bare > 1 {
            "vides, ou déjà listées"
        } else {
            "vide, ou déjà listée"
        };
        all.push(format!(
            "{own} qu'une ligne, sans adresse\u{a0}: {why} pour un autre VLAN"
        ));
    }
    if devices > 0 {
        let own = many(devices, "équipement n'y est pas", "équipements n'y sont pas");
        all.push(format!("{own}\u{a0}: sans adresse qui compte dans une plage"));
    }
    if uncounted > 0 {
        let own = many(uncounted, "adresse n'y est pas", "adresses n'y sont pas");
        all.push(format!("{own}\u{a0}: DHCP, sans masque ou illisible"));
    }
    all
}

/// Ce qu'un tableur changerait dans ces colonnes, et comment l'éviter. `None` s'il n'y a rien à craindre.
pub(super) fn risky((columns, [cuts, rounds]): (Vec<&'static str>, [bool; 2])) -> Option<String> {
    let does = match (cuts, rounds) {
        (true, false) => "enlève les zéros du début",
        (false, true) => "arrondit les longs numéros",
        (true, true) => "enlève les zéros du début et arrondit les longs numéros",
        (false, false) => return None,
    };
    let names: Vec<String> = columns
        .iter()
        .map(|name| format!("«\u{a0}{name}\u{a0}»"))
        .collect();
    Some(format!(
        "un tableur {does}\u{a0}: importez {} en texte",
        listed(&names, true)
    ))
}

/// Au-dessus d'un tableau : « 8 lignes, 18 colonnes, à faire glisser ».
pub fn listed_size(rows: usize, columns: usize) -> String {
    format!(
        "{}, {}, à faire glisser",
        many(rows, "ligne", "lignes"),
        many(columns, "colonne", "colonnes")
    )
}

/// Entre les deux flèches de l'aperçu. `rank` : à partir de 0.
pub fn sheet(rank: usize, count: usize) -> String {
    format!("Feuille {} sur {}", rank + 1, self::count(count))
}

/// Les deux flèches, pour le lecteur d'écran.
pub const TURN: [&str; 2] = ["Feuille précédente", "Feuille suivante"];
/// Le nom de l'aperçu, une fois la feuille à l'écran.
pub fn shown_sheet(rank: usize, count: usize) -> String {
    format!("{PREVIEW}, feuille {} sur {}", rank + 1, self::count(count))
}

/// À la place de la feuille, quand son dessin a échoué.
pub const LOST_SHEET: &str = "Cette feuille ne s'affiche pas. Le PDF, lui, est prêt.";

/// Le nombre d'équipements d'une page, à droite de son nom.
pub fn devices(number: usize) -> String {
    count(number)
}

/// Une page de la liste, pour le lecteur d'écran. `devices` : combien d'équipements.
pub fn page_aloud(name: &str, devices: &str) -> String {
    let words = if matches!(devices, "0" | "1") {
        "équipement"
    } else {
        "équipements"
    };
    format!("{name}, {devices} {words}")
}

/// Devant les pages que l'on imprime.
pub const PAGES: &str = "Pages";
/// La dernière page cochée, quand on la presse.
pub const LAST_PAGE: &str = "Il faut au moins une page.";
/// Devant le papier.
pub const PAPER: &str = "Feuille";
/// Le papier.
pub const PAPERS: [(&str, Paper); 2] = [("A4", Paper::A4), ("A3", Paper::A3)];
/// Le groupe de ces deux cases, pour le lecteur d'écran.
pub const EACH: &str = "Sur chaque feuille";
/// Ce que porte chaque feuille.
pub const PARTS: [&str; 2] = ["Cartouche", "Légende"];
/// Le jour, tel que le cartouche l'écrit : « 01/01/2027 ».
pub fn day(now: file_texts::Moment) -> String {
    format!("{:02}/{:02}/{}", now.day, now.month, now.year)
}

/// Les champs du cartouche.
pub const FIELDS: [&str; 3] = ["Titre", "Auteur (facultatif)", "Date"];

/// Toutes les pages : « Les 4 pages ».
pub fn all_pages(count: usize) -> String {
    format!("Les {} pages", self::count(count))
}

/// Ce que dit le bouton des pages : « Les 4 pages », « 3 pages », ou le nom de la seule.
pub fn chosen_pages(pages: &[PageLine], apart: &BTreeSet<usize>) -> String {
    let chosen = pages.iter().enumerate().filter(|(rank, _)| !apart.contains(rank));
    let chosen: Vec<&PageLine> = chosen.map(|(_, page)| page).collect();
    match chosen[..] {
        [one] => one.name.clone(),
        _ if chosen.len() == pages.len() => all_pages(pages.len()),
        _ => format!("{} pages", count(chosen.len())),
    }
}

/// Le bouton d'un avis.
pub fn remedy(remedy: Remedy) -> &'static str {
    match remedy {
        Remedy::Larger => "Passer en A3",
        Remedy::Leave(_) => "La retirer",
    }
}

/// Des noms trop petits. `page` : la seule page en cause ; `None` : il y en a `count`, ou le schéma n'en a qu'une.
pub(super) fn tiny(page: Option<&str>, count: usize, is_small: bool) -> String {
    let names = match page {
        Some(page) => format!("les noms de {}", quoted(page)),
        None if count > 1 => format!("les noms de {} pages", self::count(count)),
        None => "les noms".to_owned(),
    };
    if is_small {
        // La phrase commence par là.
        return format!("L{} seront illisibles en A4.", &names[1..]);
    }
    let them = if count > 1 { "les" } else { "le" };
    format!("Même en A3, {names} seront illisibles. Mieux vaut {them} découper en plusieurs pages.")
}

/// Une page sans rien.
pub(super) fn bare(page: &str) -> String {
    format!("{} est vide\u{a0}: sa feuille le sera aussi.", quoted(page))
}

/// Une légende trop longue pour la bande. `sheets` : combien de feuilles elle prend.
pub(super) fn long_legend(lines: usize, sheets: usize) -> String {
    let lines = many(lines, "ligne", "lignes");
    if sheets > 1 {
        return format!(
            "La légende a {lines}\u{a0}: elle prend {} feuilles à elle, à la fin.",
            count(sheets)
        );
    }
    format!("La légende a {lines}\u{a0}: elle prend une feuille à elle, à la fin.")
}

/// Sous les cases d'un PDF, dès que l'une est cochée. `said` : ce que dit le cartouche, le nom des pages, le titre et l'auteur. Ce qui a sa
/// propre case ne se répète pas.
pub(super) fn stays_printed([has_pages, has_title, has_author]: [bool; 3], told: &Told) -> String {
    let has = |place: Place| told.places.contains(&place);
    let names = [
        (has(Place::PortName), "de ports"),
        (has(Place::AggregateName), "d'agrégats"),
        (has(Place::VlanName), "de VLAN"),
        (has(Place::AreaName), "de zones"),
    ];
    let names: Vec<&str> = names.iter().filter(|(is, _)| *is).map(|(_, own)| *own).collect();
    let named = format!("les noms {}", listed(&names, true));
    let all = [
        (has_pages, "les noms des pages"),
        (has_title, "le titre"),
        (has_author, "l'auteur"),
        (!names.is_empty(), &*named),
        (has(Place::NoteText), "les textes des notes"),
        (told.has_numbers, "les numéros de VLAN"),
    ];
    let all: Vec<&str> = all.iter().filter(|(is, _)| *is).map(|(_, own)| *own).collect();
    if all.is_empty() {
        return String::new();
    }
    let start = if all.len() > 1 {
        "Restent lisibles"
    } else {
        "Reste lisible"
    };
    // Un seul « et » par phrase.
    format!("{start}\u{a0}: {}.", listed(&all, names.len() < 2))
}

/// Dans un fichier que l'on rouvre, quand des valeurs y sont masquées.
pub(super) const REPLACED: &str =
    "les valeurs masquées sont remplacées pour de bon\u{a0}: le rouvrir ne les rend pas";

/// Ce qu'il faut savoir d'un fichier de kyfTopo. `hides` : il a des adresses que son plan ne montre pas.
/// `has_images` : ses notes ont des images. `has_ignored` : on y ignore des points de la Revue. `pages` : combien il en a.
pub(super) fn kept(
    is_masked: bool,
    has_more: bool,
    hides: bool,
    has_images: bool,
    has_ignored: bool,
    pages: usize,
) -> Vec<String> {
    let mut all = Vec::new();
    // En premier : plus bas, la ligne pourrait se replier.
    if pages > 1 {
        all.push(EVERY_PAGE.to_owned());
    }
    if hides {
        all.push(HIDDEN.to_owned());
    }
    if is_masked {
        all.push(REPLACED.to_owned());
        if has_more {
            all.push("ce qu'une version plus récente de kyfTopo y a ajouté n'est pas repris".to_owned());
        }
        if has_images {
            all.push("les images n'y sont pas\u{a0}: elles peuvent montrer ce que vous masquez".to_owned());
        }
        if has_ignored {
            all.push("les points ignorés de la Revue n'y sont pas".to_owned());
        }
    } else {
        all.push("rien ne se perd".to_owned());
    }
    all.push("les versions précédentes restent sur ce poste".to_owned());
    all
}

/// Ce qu'une image prend d'un schéma de plusieurs pages.
pub(super) fn one_page(name: &str) -> String {
    format!("seule la page «\u{a0}{name}\u{a0}» est reprise")
}

/// Les ports et leurs VLAN, dans un dessin.
pub(super) const AS_TEXT: &str = "les réglages de port et de VLAN deviennent du texte";
/// Ce qu'un dessin a de plus que le plan.
pub(super) const WITH_LEGEND: &str = "une légende des VLAN s'ajoute sous le plan";
/// Le fichier de kyfTopo ou pour kyfRev d'un schéma de plusieurs pages : il ne s'en laisse aucune.
pub const EVERY_PAGE: &str = "toutes les pages y sont";

/// Ce que les étiquettes ne disent pas, et qui manque donc à un dessin.
pub(super) fn off(names: &[&str]) -> String {
    format!(
        "ce que les étiquettes du plan ne disent pas n'y est pas ({})",
        names.join(", ")
    )
}

/// Les renvois qui nomment une page que ce fichier n'a pas, avec son équipement. `is_picture` : l'image n'a pas de case à cocher.
pub(super) fn named_apart(number: usize, is_picture: bool) -> Option<String> {
    let (one, several) = if is_picture {
        ("renvoi nomme une autre page", "renvois nomment d'autres pages")
    } else {
        (
            "renvoi nomme une page non cochée",
            "renvois nomment des pages non cochées",
        )
    };
    (number > 0).then(|| many(number, one, several))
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
/// trouvé leur place. `cut` : les noms coupés, d'équipements et de zones, que rien n'y montre en entier : une image n'a pas de survol.
pub(super) fn pictured(
    pixels: Option<((u32, u32), bool)>,
    is_readable: bool,
    waiting: usize,
    cut: usize,
) -> Vec<String> {
    // Ce que l'image n'a pas passe avant ce qu'elle est.
    let mut all = lacking(waiting, cut);
    if !is_readable {
        all.push("à cette taille, les noms ne se liront pas\u{a0}: l'image SVG reste nette".to_owned());
    }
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
    all
}

/// Ce que le plan n'a pas pu écrire, ou pas en entier.
pub(super) fn lacking(waiting: usize, cut: usize) -> Vec<String> {
    let mut all = Vec::new();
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

pub(super) fn said(loss: Loss, number: usize) -> Option<String> {
    let all = |one: &str, several: &str| Some(many(number, one, several));
    match loss {
        // Dits ensemble : voir [`off`].
        Loss::AddressOff | Loss::PortOff | Loss::VlanOff | Loss::ModeOff | Loss::SpeedOff => None,
        // Dit en premier, et seulement si des noms sortent : voir [`named_apart`].
        Loss::DeadExit => None,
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
        Loss::Exit => all(
            "câble entre deux pages n'y est qu'un renvoi",
            "câbles entre deux pages n'y sont que des renvois",
        ),
        Loss::SharedDevice => all(
            "équipement est sur plusieurs pages\u{a0}: réimporté, il y en aura un par page",
            "équipements sont sur plusieurs pages\u{a0}: réimportés, il y en aura un par page",
        ),
        Loss::TitleOff => Some("le titre du schéma n'y est pas\u{a0}: chaque page porte son nom".to_owned()),
        Loss::PageName => all(
            "nom de page change\u{a0}: Visio les veut différents, et de 31 caractères au plus",
            "noms de pages changent\u{a0}: Visio les veut différents, et de 31 caractères au plus",
        ),
        Loss::Title => Some("le nom de la page est coupé à 31 caractères".to_owned()),
        Loss::Vlan => all(
            "VLAN manque à la légende\u{a0}: un autre a le même numéro",
            "VLAN manquent à la légende\u{a0}: d'autres ont les mêmes numéros",
        ),
    }
}

/// Ce texte, coupé s'il est trop long pour une citation.
pub(super) fn quoted(text: &str) -> String {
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

/// Le bouton qui montre la suite d'un avertissement replié : « Voir les 8 autres ».
pub fn more(number: usize) -> String {
    if number == 1 {
        "Voir l'autre".to_owned()
    } else {
        format!("Voir les {} autres", count(number))
    }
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
/// `has_notes` et `details` : il a des notes, et ces sortes de détails, dont le texte se lit encore, valeurs masquées à part.
pub(super) fn stays(
    title: &str,
    names: &[&str],
    (has_notes, details): (bool, &[String]),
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
    all.extend_from_slice(details);
    if has_numbers {
        all.push("les numéros de VLAN".to_owned());
    }
    if has_addresses {
        all.push("les adresses".to_owned());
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
        Unmade::TooLarge(format, pages) => return too_large(*format, *pages),
        Unmade::TooManyRelations(format, number) => return too_many(*format, *number),
        Unmade::Write(error) => error.code(),
        Unmade::KyfRev(why) => return super::back::refused(why),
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

/// Le bouton qui refait un dessin sans ses relations, puis celui qui montre celles que l'écran cache.
pub const WITHOUT_RELATIONS: &str = "Exporter sans elles";
/// Voir [`WITHOUT_RELATIONS`].
pub const WITH_RELATIONS: &str = "Les montrer";

/// Un dessin que ses relations rendent trop gros : pourquoi, et quoi faire.
fn too_many(format: Format, number: usize) -> String {
    format!(
        "{} rendent ce dessin trop gros pour {}. Exportez-le sans elles, ou choisissez un autre format.",
        crate::relations::counted(number),
        program(format)
    )
}

fn program(format: Format) -> &'static str {
    if format == Format::Visio {
        "Visio"
    } else {
        "draw.io"
    }
}

/// Un dessin trop gros : pourquoi, et quoi faire. `pages` : combien il en aurait.
fn too_large(format: Format, pages: usize) -> String {
    let name = program(format);
    if pages > 1 {
        return format!(
            "Ces {} pages sont trop grosses pour un seul fichier {name}. Décochez-en une partie, exportez, puis exportez les autres dans un \
             deuxième fichier.",
            count(pages)
        );
    }
    format!(
        "Cette page est trop grosse pour un fichier {name}. Partagez ses équipements entre plusieurs pages, puis exportez-les en plusieurs \
         fichiers."
    )
}

/// Le message de la fin.
pub fn done(path: &Path, done: &Done) -> Phrase {
    let Done {
        hidden,
        hides_numbers,
        left,
        sheets,
    } = *done;
    let masked = [
        (hidden.addresses, "adresses"),
        (hidden.names, "noms d'équipements"),
        (hides_numbers, "numéros de série et d'inventaire"),
    ];
    let masked: Vec<&str> = masked.iter().filter(|(is, _)| *is).map(|(_, own)| *own).collect();
    let masked = match masked[..] {
        [] => String::new(),
        ["adresses"] => ", adresses masquées".to_owned(),
        _ => format!(", {} masqués", listed(&masked, true)),
    };
    let written = if sheets == 0 {
        "exporté".to_owned()
    } else {
        format!("écrit, {}", many(sheets, "feuille", "feuilles"))
    };
    let left = [
        (left[0], "nom", "noms"),
        (left[1], "adresse", "adresses"),
        (left[2], "numéro", "numéros"),
    ];
    let left = left.iter().filter(|(count, ..)| *count > 0);
    let left: Vec<String> = left
        .map(|(count, one, several)| many(*count, one, several))
        .collect();
    let left = if left.is_empty() {
        String::new()
    } else {
        format!(", sauf {}", listed(&left, true))
    };
    Phrase {
        name: Some(subject(&whole(path))),
        text: format!(" {written}{masked}{left}."),
        button: None,
    }
}

/// L'écriture a échoué alors que sa fenêtre était déjà fermée.
pub fn lost(path: &Path) -> Notice {
    Notice {
        before: "",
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
        Unwritten::Taken => ask(
            not_written(),
            "Un fichier porte déjà ce nom. L'export pour kyfRev est toujours un nouveau fichier\u{a0}: choisissez un autre nom.".to_owned(),
            &other,
        ),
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
        // Un tableur ou un lecteur de PDF garde souvent le fichier que l'on refait.
        Unwritten::Storage(error) if error.cause == Cause::Held => Asked {
            keyboard: Button::Retry,
            ..ask(
                format!("«\u{a0}{}\u{a0}» est ouvert dans un autre programme", whole(path)),
                "Rien n'est écrit. Fermez-le dans ce programme, puis réessayez.".to_owned(),
                &[Button::Cancel, Button::SaveAs("Autre nom…"), Button::Retry],
            )
        },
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
