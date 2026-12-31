//! La Corbeille de Windows, et l'effacement d'un fichier désigné par ce qu'il est, pas seulement par son nom.

use std::io;
use std::path::{Path, PathBuf};

/// Met un seul fichier à la Corbeille, sans rien demander à l'utilisateur. `identity` : son volume et son numéro, relus juste avant ; un
/// autre fichier du même nom n'est pas touché, un dossier ou un lien non plus. Rend où il est dans la Corbeille. `None` : il n'y a pas de Corbeille à cet endroit, et
/// rien n'est effacé.
///
/// # Errors
/// Rien n'a bougé.
pub fn recycle(path: &Path, identity: (u64, [u8; 16])) -> io::Result<Option<PathBuf>> {
    // En attendant le corps : comme un endroit sans Corbeille. Rien n'est effacé.
    let _ = (path, identity);
    Ok(None)
}

/// Sort un fichier de la Corbeille et le remet à ce chemin. Il ne remplace jamais rien.
///
/// # Errors
/// Il est toujours dans la Corbeille, ou n'y est plus.
pub fn restore(binned: &Path, path: &Path) -> io::Result<()> {
    let _ = (binned, path);
    Err(io::ErrorKind::Unsupported.into())
}

/// Efface un seul fichier, sans passer par la Corbeille. L'identité se lit sur le fichier ouvert, et c'est lui qui s'efface : aucun
/// autre ne peut prendre son nom entre les deux.
///
/// # Errors
/// Il est toujours là.
pub fn erase_file(path: &Path, identity: (u64, [u8; 16])) -> io::Result<()> {
    let _ = (path, identity);
    Err(io::ErrorKind::Unsupported.into())
}

/// Montre un fichier dans l'Explorateur. N'attend pas : un partage muet retient un fil à part.
///
/// # Errors
/// Le système ne donne pas de fil.
pub fn show_in_folder(path: &Path) -> io::Result<()> {
    let _ = path;
    Err(io::ErrorKind::Unsupported.into())
}
