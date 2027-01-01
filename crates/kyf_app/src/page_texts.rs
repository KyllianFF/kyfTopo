//! Les phrases d'un schéma de plusieurs pages.

use crate::area_texts;
use crate::plan::Version;
use crate::texts::{Notice, count, named, removed};
use kyf_edit::{Paged, Refusal, Report, page_name};
use kyf_model::{Document, MAX_PAGE_NAME};

/// Pourquoi la seule page d'un schéma ne se retire pas.
pub const LAST: &str = "Un schéma garde au moins une page.";
/// Le nom de la liste, et sa bulle.
pub const NAME: &str = "Pages";
/// Une page de plus, dans la liste.
pub const NEW: &str = "Nouvelle page";
/// La même, sous « Montrer aussi sur… ».
pub const ONE_MORE: &str = "Une nouvelle page";
/// Pourquoi il n'y en a pas de plus : voir [`kyf_model::MAX_PAGES`].
pub const FULL: &str = "200 au plus";
/// Ce que dit le champ de la liste, et ce qui se lit s'il ne trouve rien.
pub const SEARCH: &str = "Chercher une page";
/// Aucune page ne porte ce qui est cherché.
pub const NOT_FOUND: &str = "Aucune page de ce nom.";
/// Le champ du nom d'une page.
pub const RENAMES: &str = "Nom de la page";
/// Les actions d'une page.
pub const ACTIONS: &str = "Actions de la page";
/// Une page plus tôt.
pub const EARLIER: &str = "Monter";
/// Une page plus tard.
pub const LATER: &str = "Descendre";
/// La page, et ce qui n'est que là.
pub const REMOVE: &str = "Retirer la page";
/// Le même équipement, sur une autre page.
pub const ALSO: &str = "Montrer aussi sur…";
/// La page que l'on regarde.
pub const HERE: &str = "cette page";
/// Une page où tout ce qui est choisi se voit déjà.
pub const THERE: &str = "déjà là";
/// Retirer ce qui est choisi de la page que l'on regarde.
pub const LEAVE: &str = "Retirer de cette page";
/// Le retirer de toutes.
pub const ERASE: &str = "Retirer du schéma";

/// Ce que dit un lecteur d'écran du bouton des pages : « Page Étage 1, 3 sur 4, liste ».
pub fn spoken_button(document: &Document, page: usize) -> String {
    let name = page_name(document, page);
    format!("Page {name}, {} sur {}, liste", page + 1, document.page_count())
}

/// Ce qu'il dit d'une ligne de la liste.
pub fn spoken_line(name: &str, devices: usize) -> String {
    match devices {
        0 => format!("{name}, aucun équipement"),
        1 => format!("{name}, 1 équipement"),
        _ => format!("{name}, {} équipements", count(devices)),
    }
}

/// Une phrase que « Annuler » défait.
fn undone(name: Option<&str>, text: String, now: Version, removes: bool) -> Notice {
    Notice {
        before: "",
        name: name.map(|name| named(name).to_owned()),
        text,
        undoes: Some(now),
        removes,
    }
}

/// « 1 câble », « 3 câbles ».
fn cables(number: usize) -> String {
    match number {
        1 => "1 câble".to_owned(),
        _ => format!("{} câbles", count(number)),
    }
}

/// « 4 équipements n'étaient que là, dont 2 verrouillés : ils quittent le schéma, avec 4 câbles. »
fn only_there(devices: usize, links: usize, locked: usize, what: &str) -> String {
    let with = match links {
        0 => String::new(),
        links => format!(", avec {}", cables(links)),
    };
    let among = match (devices, locked) {
        (_, 0) => String::new(),
        (1, _) => ", même verrouillé".to_owned(),
        (_, 1) => ", dont 1 verrouillé".to_owned(),
        (_, locked) => format!(", dont {} verrouillés", count(locked)),
    };
    match devices {
        1 => format!("1 {what}n'était que là : il quitte le schéma{among}{with}."),
        _ => format!(
            "{} {what}n'étaient que là{among} : ils quittent le schéma{with}.",
            count(devices)
        ),
    }
}

/// Ce qu'une suppression a fait sur la page que l'on regarde, à `now`, l'état du document qui en vient.
pub(crate) fn left(report: &Report, paged: &Paged, now: Version) -> Option<Notice> {
    let with = match report.links.len() {
        0 => String::new(),
        links => format!(", avec {}", cables(links)),
    };
    let mut notice = match (&*paged.devices, &*report.devices) {
        // Des câbles seuls, ou rien : rien ne parle de pages.
        ([], []) => {
            let plain = Report {
                paged: None,
                ..report.clone()
            };
            return removed(&plain, now);
        }
        ([name], []) => {
            let rest = match &*paged.rest {
                [page] => format!("Il reste sur {page}."),
                pages => format!("Il reste sur {} autres pages.", count(pages.len())),
            };
            undone(Some(name), format!(" retiré de cette page. {rest}"), now, true)
        }
        ([], [name]) => {
            let text = format!(" retiré du schéma{with}. C'était sa dernière page.");
            undone(Some(name), text, now, true)
        }
        ([], all) => {
            let all = count(all.len());
            let text = format!("{all} équipements retirés du schéma{with}. C'était leur dernière page.");
            undone(None, text, now, true)
        }
        (left, gone) => {
            let all = count(left.len() + gone.len());
            let rest = match gone.len() {
                0 => "Ils restent sur d'autres pages.".to_owned(),
                gone => only_there(gone, report.links.len(), 0, ""),
            };
            undone(
                None,
                format!("{all} équipements retirés de cette page. {rest}"),
                now,
                true,
            )
        }
    };
    if report.devices.is_empty() && !report.links.is_empty() {
        let leave = if report.links.len() == 1 {
            "quitte"
        } else {
            "quittent"
        };
        notice.text += &format!(" {} {leave} le schéma.", cables(report.links.len()));
    }
    notice.text += &area_texts::also(report);
    add_locked(&mut notice, report, now);
    Some(notice)
}

/// Ceux qui restent parce qu'ils sont verrouillés.
fn add_locked(notice: &mut Notice, report: &Report, now: Version) {
    let locked = Report {
        locked: report.locked.clone(),
        locked_areas: report.locked_areas,
        ..Report::default()
    };
    if let Some(locked) = removed(&locked, now) {
        notice.text += &format!(" {locked}");
    }
}

/// Une page retirée.
pub fn page_removed(report: &Report, now: Version) -> Option<Notice> {
    let paged = report.paged.as_ref()?;
    let [areas, notes] = paged.drawn;
    let drawn = [(areas, "zone", "zones"), (notes, "note", "notes")];
    let drawn = drawn.into_iter().filter(|(number, ..)| *number > 0);
    let drawn: Vec<String> = drawn
        .map(|(number, one, several)| {
            format!("{} {}", count(number), if number == 1 { one } else { several })
        })
        .collect();
    let mut text = if drawn.is_empty() {
        " retirée.".to_owned()
    } else {
        format!(" retirée, avec {}.", drawn.join(" et "))
    };
    if !report.devices.is_empty() {
        text.push(' ');
        text += &only_there(
            report.devices.len(),
            report.links.len(),
            paged.locked,
            match report.devices.len() {
                1 => "équipement ",
                _ => "équipements ",
            },
        );
    }
    Some(Notice {
        before: "Page ",
        ..undone(Some(&paged.page), text, now, true)
    })
}

/// Ce que « Retirer du schéma » a fait : de toutes les pages à la fois.
pub fn erased(report: &Report, now: Version) -> Option<Notice> {
    let (name, devices) = match &*report.devices {
        [] => return removed(report, now),
        [name] => (Some(&**name), " retiré".to_owned()),
        all => (None, format!("{} équipements retirés", count(all.len()))),
    };
    let with = match report.links.len() {
        0 => String::new(),
        links => format!(", avec {}", cables(links)),
    };
    let mut notice = undone(name, format!("{devices} du schéma{with}."), now, true);
    notice.text += &area_texts::also(report);
    add_locked(&mut notice, report, now);
    Some(notice)
}

/// Des équipements montrés sur une autre page.
pub fn also_shown(report: &Report, now: Version) -> Option<Notice> {
    let paged = report.paged.as_ref()?;
    Some(match &*paged.devices {
        [] => return None,
        [name] => undone(Some(name), format!(" est aussi sur {}.", paged.page), now, false),
        all => {
            let text = format!("{} équipements sont aussi sur {}.", count(all.len()), paged.page);
            undone(None, text, now, false)
        }
    })
}

/// Les noms dits dans la bulle d'un renvoi, au plus.
const NAMES: usize = 13;

/// « SW-Core », « 4 équipements ».
fn ends(names: &[&str]) -> String {
    match names {
        [name] => named(name).to_owned(),
        all => format!("{} équipements", count(all.len())),
    }
}

/// « Renvoi vers SW-Core, page Vue d'ensemble ».
pub(crate) fn spoken_exit(names: &[&str], page: &str, chosen: bool) -> String {
    let chosen = if chosen { ", choisi" } else { "" };
    format!("Renvoi vers {}, page {page}{chosen}", ends(names))
}

/// Ce que dit la bulle d'un renvoi : où il mène ; les noms sous cette ligne, s'il y en a plusieurs.
pub(crate) fn exit_hint(names: &[&str], page: &str) -> String {
    let mut hint = format!("Aller à {}, page {page}", ends(names));
    if names.len() < 2 {
        return hint;
    }
    // La dernière ligne dit combien manquent.
    let shown = if names.len() > NAMES { NAMES - 1 } else { NAMES };
    for name in names.iter().take(shown) {
        hint.push('\n');
        hint += named(name);
    }
    if names.len() > NAMES {
        hint += &format!("\net {} autres", count(names.len() - shown));
    }
    hint
}

/// Un refus qui parle d'une page. `None` : il n'est pas d'ici.
pub(crate) fn refusal(refusal: &Refusal) -> Option<String> {
    Some(match refusal {
        Refusal::LastPage => LAST.to_owned(),
        Refusal::PageNameTooLong => format!("Un nom de page a {MAX_PAGE_NAME} caractères au plus."),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(devices: usize, links: usize, locked: usize, [left, rest]: [&[&str]; 2]) -> Report {
        let all = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect();
        Report {
            devices: vec!["PC-101".to_owned(); devices],
            links: vec![["SW-1".to_owned(), "SW-2".to_owned()]; links],
            locked: vec!["SW-3".to_owned(); locked],
            paged: Some(Paged {
                page: "Étage 1".to_owned(),
                new: None,
                devices: all(left),
                rest: all(rest),
                ..Paged::default()
            }),
            ..Report::default()
        }
    }

    #[test]
    fn ce_qui_quitte_une_page_se_dit() {
        let one: &[&str] = &["SW-Etage1"];
        let three: &[&str] = &["A", "B", "C"];
        for (report, said) in [
            (
                report(0, 0, 0, [one, &["Étage 1"]]),
                "SW-Etage1 retiré de cette page. Il reste sur Étage 1.",
            ),
            (
                report(0, 0, 0, [one, three]),
                "SW-Etage1 retiré de cette page. Il reste sur 3 autres pages.",
            ),
            (
                report(1, 1, 0, [&[], &[]]),
                "PC-101 retiré du schéma, avec 1 câble. C'était sa dernière page.",
            ),
            (
                report(3, 0, 0, [&[], &[]]),
                "3 équipements retirés du schéma. C'était leur dernière page.",
            ),
            (
                report(2, 3, 0, [three, &[]]),
                "5 équipements retirés de cette page. 2 n'étaient que là : ils quittent le schéma, avec 3 câbles.",
            ),
            (
                report(1, 0, 0, [three, &[]]),
                "4 équipements retirés de cette page. 1 n'était que là : il quitte le schéma.",
            ),
            (
                report(0, 0, 1, [three, &[]]),
                "3 équipements retirés de cette page. Ils restent sur d'autres pages. « SW-3 » est verrouillé : il ne \
                 s'efface pas.",
            ),
            (
                report(0, 2, 0, [one, &["Étage 1"]]),
                "SW-Etage1 retiré de cette page. Il reste sur Étage 1. 2 câbles quittent le schéma.",
            ),
            (report(0, 1, 0, [&[], &[]]), "Câble entre SW-1 et SW-2 retiré."),
        ] {
            let notice = removed(&report, Version::next()).unwrap();
            assert_eq!(notice.to_string(), said);
            assert!(notice.undoes.is_some() && notice.removes);
        }
        assert_eq!(removed(&report(0, 0, 0, [&[], &[]]), Version::next()), None);
    }

    /// Les zones et les notes d'une page partent avec elle : le message les compte, sans celles des autres pages.
    #[test]
    fn une_page_retiree_cite_ses_zones_et_ses_notes() {
        use crate::session::Session;
        use kyf_edit::{Command, PageCommand};
        use kyf_model::{Area, Extent, Note, NoteKind, ObjectId, Page, Position};
        let id = |text: &str| ObjectId::new(text);
        let size = Extent {
            width: 50.0,
            height: 50.0,
        };
        let said = |areas: usize, notes: usize| {
            let page = |own: &str, name: &str| Page {
                id: id(own),
                name: name.to_owned(),
            };
            let pages = vec![page("p1", "Accueil"), page("p2", "Étage 1")];
            let on = |rank: usize, own: usize| Some(id(if rank < own { "p2" } else { "p1" }));
            let areas = (0..=areas).map(|rank| Area {
                page: on(rank, areas),
                ..Area::new(id(&format!("z{rank}")), Position::default(), size)
            });
            let notes = (0..=notes).map(|rank| Note {
                page: on(rank, notes),
                ..Note::new(
                    id(&format!("n{rank}")),
                    NoteKind::Info,
                    "À garder",
                    Position::default(),
                )
            });
            let document = Document::paged("", pages, Vec::new(), Vec::new())
                .and_then(|document| document.with_areas(areas.collect()))
                .and_then(|document| document.with_notes(notes.collect()))
                .unwrap();
            let mut session = Session::new(document);
            let report = session.play(&Command::Pages(PageCommand::Remove { page: 1 }));
            page_removed(&report.unwrap().unwrap(), session.version())
                .unwrap()
                .to_string()
        };
        assert_eq!(said(0, 0), "Page Étage 1 retirée.");
        assert_eq!(said(1, 0), "Page Étage 1 retirée, avec 1 zone.");
        assert_eq!(said(0, 2), "Page Étage 1 retirée, avec 2 notes.");
        assert_eq!(said(3, 1), "Page Étage 1 retirée, avec 3 zones et 1 note.");
    }

    #[test]
    fn une_page_retiree_et_un_equipement_montre_ailleurs_se_disent() {
        let gone = |devices, links| {
            let report = report(devices, links, 0, [&[], &[]]);
            page_removed(&report, Version::next()).unwrap().to_string()
        };
        assert_eq!(gone(0, 0), "Page Étage 1 retirée.");
        assert_eq!(
            gone(1, 1),
            "Page Étage 1 retirée. 1 équipement n'était que là : il quitte le schéma, avec 1 câble."
        );
        assert_eq!(
            gone(4, 4),
            "Page Étage 1 retirée. 4 équipements n'étaient que là : ils quittent le schéma, avec 4 câbles."
        );
        let locked = |devices, locked| {
            let mut report = report(devices, 1, 0, [&[], &[]]);
            report.paged.as_mut().unwrap().locked = locked;
            page_removed(&report, Version::next()).unwrap()
        };
        assert_eq!(
            locked(4, 2).to_string(),
            "Page Étage 1 retirée. 4 équipements n'étaient que là, dont 2 verrouillés : ils quittent le schéma, avec 1 \
             câble."
        );
        assert_eq!(
            locked(1, 1).to_string(),
            "Page Étage 1 retirée. 1 équipement n'était que là : il quitte le schéma, même verrouillé, avec 1 câble."
        );
        assert_eq!(locked(4, 2).name.as_deref(), Some("Étage 1"));
        let erased = |devices, links, locked| {
            let mut report = report(devices, links, locked, [&[], &[]]);
            report.paged = None;
            erased(&report, Version::next()).unwrap().to_string()
        };
        assert_eq!(erased(1, 3, 0), "PC-101 retiré du schéma, avec 3 câbles.");
        assert_eq!(
            erased(2, 0, 1),
            "2 équipements retirés du schéma. « SW-3 » est verrouillé : il ne s'efface pas."
        );
        let shown = |names: &[&str]| also_shown(&report(0, 0, 0, [names, &[]]), Version::next());
        assert_eq!(
            shown(&["SW-Etage1"]).unwrap().to_string(),
            "SW-Etage1 est aussi sur Étage 1."
        );
        assert_eq!(
            shown(&["A", "B"]).unwrap().to_string(),
            "2 équipements sont aussi sur Étage 1."
        );
        assert_eq!(shown(&[]), None);
    }
}
