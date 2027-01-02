//! Ce que disent l'en-tête et le pied de page (planche 2U).

use crate::texts::count;

/// L'en-tête, pour un lecteur d'écran.
pub const HEADER: &str = "En-tête";
/// Le pied, de même.
pub const FOOTER: &str = "Pied de page";
/// Les sept outils posés sur le plan.
pub const TOOLS: &str = "Outils";
/// Le programme : son nom ouvre son menu.
pub const BRAND: &str = "kyfTopo";
/// La bulle de ce nom, et ce que dit un lecteur d'écran.
pub const MENU: &str = "Menu de kyfTopo";
/// La liste des schémas.
pub const HOME: &str = "Mes schémas";
/// La bulle du bouton qui y mène.
pub const HOME_TIP: &str = "Mes schémas. Le schéma reste ouvert";
/// Ce que dit le champ vide de la recherche.
pub const SEARCH: &str = "Nom, adresse";
/// L'adressage de tout le schéma, et sa bulle.
pub const ADDRESSES: &str = "Adresses";
/// Voir [`ADDRESSES`].
pub const ADDRESSES_TIP: &str = "Adresses du schéma";
/// Donner le schéma à un autre programme, et sa bulle.
pub const EXPORT: &str = "Exporter";
/// Voir [`EXPORT`] : elle ouvre une question, comme la ligne du menu.
pub const EXPORT_LINE: &str = "Exporter…";
/// Ce que le pourcentage ouvre, quand « − » et « + » n'ont pas la place.
pub const ZOOM: &str = "Zoom";
/// Ce que dit un lecteur d'écran de la page que l'on regarde.
pub const PAGE_HINT: &str = "Entrée ouvre la liste des pages";
/// Pourquoi « Voisinage » attend encore.
pub const NOT_YET: &str = "Pas encore disponible.";

/// Au-delà, le bouton « Revue » n'écrit plus le nombre exact : sa bulle le dit.
const MOST: usize = 99;

/// Le nombre que porte « Revue ». `None` : rien à vérifier, ou pas encore su.
pub fn badge(points: Option<usize>) -> Option<String> {
    let points = points.filter(|points| *points > 0)?;
    Some(if points > MOST {
        format!("{MOST}+")
    } else {
        points.to_string()
    })
}

/// « Revue », ou « Revue, 3 points à vérifier ».
pub fn spoken_review(points: Option<usize>) -> String {
    let name = crate::review::texts::NAME;
    match points.filter(|points| *points > 0) {
        Some(points) => format!("{name}, {}", crate::review::texts::counted(points)),
        None => name.to_owned(),
    }
}

/// La bulle de « Revue » : le vrai nombre y est toujours.
pub fn review_tip(points: Option<usize>) -> String {
    match points.filter(|points| *points > 0) {
        Some(points) => format!("Revue\u{a0}: {}", crate::review::texts::counted(points)),
        None => crate::review::texts::TIP.to_owned(),
    }
}

/// « 3 points », à droite de la ligne « Revue » du menu.
pub fn points(points: Option<usize>) -> Option<String> {
    let points = points.filter(|points| *points > 0)?;
    let what = if points == 1 { "point" } else { "points" };
    Some(format!("{} {what}", count(points)))
}

/// Ce que dit un lecteur d'écran du pourcentage. `opens` : il ouvre un menu, au lieu de revenir à 100 %.
pub fn spoken_zoom(percent: &str, opens: bool) -> String {
    if opens {
        format!("{ZOOM}\u{a0}: {percent}")
    } else {
        format!("{ZOOM}\u{a0}: {percent}. Revenir à 100\u{a0}%")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_nombre_de_la_revue_se_tait_a_zero_et_s_arrete_a_99() {
        for points in [None, Some(0)] {
            assert_eq!(badge(points), None);
            assert_eq!(spoken_review(points), "Revue");
            assert_eq!(super::points(points), None);
        }
        assert_eq!(badge(Some(3)).as_deref(), Some("3"));
        assert_eq!(badge(Some(99)).as_deref(), Some("99"));
        assert_eq!(badge(Some(120)).as_deref(), Some("99+"));
        assert!(review_tip(Some(120)).contains("120 points"));
        assert_eq!(spoken_review(Some(3)), "Revue, 3 points à vérifier");
        assert_eq!(super::points(Some(1)).as_deref(), Some("1 point"));
    }
}
