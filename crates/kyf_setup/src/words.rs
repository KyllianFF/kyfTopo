//! La ligne de commande des deux programmes.

use kyf_install::Order;
use std::ffi::OsString;

/// Sans fenêtre. L'entrée « Applications installées » donne déjà ce mot au désinstallateur : il ne change pas.
pub const SILENT: &str = "--silencieux";
const FOLDER: &str = "--dossier";

/// Ce que l'on demande à l'installateur.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Wanted {
    /// La fenêtre.
    Window,
    /// Installer tout de suite, sans rien montrer.
    Silent(Order),
}

/// Un mot qui n'est pas compris, et qui doit l'être : une faute de frappe installerait autre chose que ce que l'on croit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unknown(pub String);

/// Lit ce que reçoit l'installateur. Les choix ne se donnent que sans fenêtre : avec elle, ils s'y font.
///
/// # Errors
/// Un mot inconnu, répété, ou sans sa suite.
pub fn installer(words: &[OsString]) -> Result<Wanted, Unknown> {
    let Some((first, rest)) = words.split_first() else {
        return Ok(Wanted::Window);
    };
    let unknown = |word: &OsString| Unknown(word.to_string_lossy().into_owned());
    if first != SILENT {
        return Err(unknown(first));
    }
    let mut order = Order::default();
    let mut seen = Vec::new();
    let mut rest = rest.iter();
    while let Some(word) = rest.next() {
        let choices = &mut order.choices;
        match word.to_str() {
            _ if seen.contains(&word) => return Err(unknown(word)),
            Some(FOLDER) => {
                // Un nom que Windows admet et que ce texte ne sait pas dire ne se devine pas.
                let folder = rest.next().and_then(|folder| folder.to_str());
                let folder = folder.filter(|folder| !folder.is_empty() && !folder.starts_with("--"));
                order.folder = Some(folder.ok_or_else(|| unknown(word))?.to_owned());
            }
            Some("--bureau") => choices.desktop = true,
            Some("--sans-menu-demarrer") => choices.start_menu = false,
            Some("--sans-kyftopo") => choices.own_files = false,
            Some("--sans-drawio-vsdx") => choices.other_files = false,
            _ => return Err(unknown(word)),
        }
        seen.push(word);
    }
    Ok(Wanted::Silent(order))
}

/// Lit ce que reçoit le désinstallateur : vrai s'il travaille sans fenêtre.
///
/// # Errors
/// Un mot inconnu.
pub fn uninstaller(words: &[OsString]) -> Result<bool, Unknown> {
    match words {
        [] => Ok(false),
        [word] if word == SILENT => Ok(true),
        [word, ..] => Err(Unknown(word.to_string_lossy().into_owned())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kyf_install::Choices;

    fn read(words: &[&str]) -> Result<Wanted, Unknown> {
        installer(&words.iter().map(OsString::from).collect::<Vec<_>>())
    }

    #[test]
    fn sans_mot_la_fenetre_s_ouvre() {
        assert_eq!(read(&[]), Ok(Wanted::Window));
        assert_eq!(uninstaller(&[]), Ok(false));
        assert_eq!(uninstaller(&["--silencieux".into()]), Ok(true));
    }

    #[test]
    fn sans_fenetre_les_choix_sont_ceux_de_la_page() {
        assert_eq!(read(&["--silencieux"]), Ok(Wanted::Silent(Order::default())));
        let Ok(Wanted::Silent(order)) = read(&[
            "--silencieux",
            "--dossier",
            r"D:\Outils\kyfTopo",
            "--bureau",
            "--sans-menu-demarrer",
            "--sans-kyftopo",
            "--sans-drawio-vsdx",
        ]) else {
            panic!("compris");
        };
        assert_eq!(order.folder.as_deref(), Some(r"D:\Outils\kyfTopo"));
        let Choices {
            start_menu,
            desktop,
            own_files,
            other_files,
        } = order.choices;
        assert!(desktop && !start_menu && !own_files && !other_files);
    }

    #[test]
    fn un_mot_de_travers_n_installe_rien() {
        for words in [
            &["--silencieu"][..],
            &["--silencieux", "--bureaux"],
            &["--silencieux", "--silencieux"],
            &["--silencieux", "--bureau", "--bureau"],
            &["--silencieux", "--dossier"],
            &["--silencieux", "--dossier", ""],
            &["--silencieux", "--dossier", "--bureau"],
            &["--silencieux", "--dossier", r"C:\a", "--dossier", r"C:\b"],
            &["--bureau"],
            &["/S"],
            &[""],
        ] {
            assert!(read(words).is_err(), "{words:?}");
        }
        assert_eq!(uninstaller(&["--tout".into()]), Err(Unknown("--tout".into())));
        assert!(uninstaller(&["--silencieux".into(), "--silencieux".into()]).is_err());
    }
}
