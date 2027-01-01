//! Un chemin de Windows, lu comme un texte : hors de Windows, où tournent aussi les essais, `Path` ne coupe pas aux « \ ».

use std::path::Path;

const BARS: [char; 2] = ['\\', '/'];

/// Ce chemin sans `\\?\`, que Windows met devant les siens.
fn bare(path: &str) -> &str {
    let inside = path.strip_prefix(r"\\?\UNC\");
    inside.unwrap_or_else(|| path.strip_prefix(r"\\?\").unwrap_or(path))
}

/// Ce qui suit ce dossier dans ce chemin. Vide : c'est le dossier lui-même. `None` : il est ailleurs. Chaque nom se compare entier, sans
/// regarder les majuscules ni le sens des barres.
pub fn below<'a>(path: &'a str, folder: &str) -> Option<&'a str> {
    let mut rest = bare(path).trim_start_matches(BARS);
    let mut names = bare(folder)
        .split(BARS)
        .filter(|name| !name.is_empty())
        .peekable();
    names.peek()?;
    for name in names {
        let end = rest.find(BARS).unwrap_or(rest.len());
        let (first, after) = rest.split_at(end);
        if first.to_lowercase() != name.to_lowercase() {
            return None;
        }
        rest = after.trim_start_matches(BARS);
    }
    Some(rest)
}

/// Le dossier, puis le nom de ce fichier.
fn cut(path: &Path) -> Option<(&str, &str)> {
    let path = path.to_str()?;
    let bar = path.rfind(BARS)?;
    // « D:\ » garde sa barre : « D: » est autre chose.
    let end = match &path[..bar] {
        "" => bar + 1,
        drive if drive.ends_with(':') => bar + 1,
        _ => bar,
    };
    Some((&path[..end], &path[bar + 1..]))
}

/// Le dossier de ce fichier.
pub fn folder(path: &Path) -> Option<&Path> {
    cut(path).map(|(folder, _)| Path::new(folder))
}

/// Son nom.
pub fn name(path: &Path) -> Option<&str> {
    cut(path).map(|(_, name)| name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_dossier_se_reconnait_a_ses_noms_entiers() {
        for (path, folder, rest) in [
            (r"C:\Users\Essai\a\b", r"C:\Users\Essai", Some(r"a\b")),
            (r"C:\Users\Essai", r"C:\Users\Essai\", Some("")),
            ("c:/users//ESSAI/Été", r"C:\Users\Essai", Some("Été")),
            (r"C:\Users\ÉCOLE\a", r"C:\Users\école", Some("a")),
            (r"\\?\C:\Users\Essai\a", r"C:\Users\Essai", Some("a")),
            (r"\\?\UNC\serveur\essai\a", r"\\serveur\essai", Some("a")),
            (r"C:\Users\Essai2\a", r"C:\Users\Essai", None),
            (r"C:\Users", r"C:\Users\Essai", None),
            (r"D:\a", "", None),
        ] {
            assert_eq!(below(path, folder), rest, "{path} dans {folder}");
        }
    }

    #[test]
    fn un_fichier_se_coupe_en_dossier_et_nom() {
        for (path, parts) in [
            (
                r"D:\Réseaux\Siège.kyftopo",
                Some((r"D:\Réseaux", "Siège.kyftopo")),
            ),
            ("C:/a/un.kyftopo", Some(("C:/a", "un.kyftopo"))),
            (r"D:\un.kyftopo", Some((r"D:\", "un.kyftopo"))),
            ("un.kyftopo", None),
        ] {
            assert_eq!(cut(Path::new(path)), parts);
        }
    }
}
