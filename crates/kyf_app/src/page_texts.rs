//! Les phrases d'un schéma de plusieurs pages.

use crate::plan::Version;
use crate::texts::{Notice, count, named, removed};
use kyf_edit::{Paged, Refusal, Report};
use kyf_model::MAX_PAGE_NAME;

/// Pourquoi la seule page d'un schéma ne se retire pas.
pub const LAST: &str = "Un schéma garde au moins une page.";

/// Une phrase que « Annuler » défait.
fn undone(name: Option<&str>, text: String, now: Version, removes: bool) -> Notice {
    Notice {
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

/// « 4 équipements n'étaient que là : ils quittent le schéma, avec 4 câbles. »
fn only_there(devices: usize, links: usize, what: &str) -> String {
    let with = match links {
        0 => String::new(),
        links => format!(", avec {}", cables(links)),
    };
    match devices {
        1 => format!("1 {what}n'était que là : il quitte le schéma{with}."),
        _ => format!(
            "{} {what}n'étaient que là : ils quittent le schéma{with}.",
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
                gone => only_there(gone, report.links.len(), ""),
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
    let locked = Report {
        locked: report.locked.clone(),
        ..Report::default()
    };
    if let Some(locked) = removed(&locked, now) {
        notice.text += &format!(" {locked}");
    }
    Some(notice)
}

/// Une page retirée.
pub fn page_removed(report: &Report, now: Version) -> Option<Notice> {
    let paged = report.paged.as_ref()?;
    let mut text = format!("Page {} retirée.", paged.page);
    if !report.devices.is_empty() {
        text.push(' ');
        text += &only_there(
            report.devices.len(),
            report.links.len(),
            match report.devices.len() {
                1 => "équipement ",
                _ => "équipements ",
            },
        );
    }
    Some(undone(None, text, now, true))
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
