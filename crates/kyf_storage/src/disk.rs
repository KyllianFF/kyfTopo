//! Ce qu'on demande à un disque. Les essais en ont un en mémoire, qui tombe en panne où ils veulent.

use crate::{Cause, Fault};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Un disque. Chaque appel est une opération entière : une coupure tombe entre deux, ou au milieu d'une écriture.
pub trait Disk {
    /// Un temporaire en cours d'écriture, ouvert à nous seuls.
    type File;
    /// Tant qu'il vit, aucun autre programme ne peut écrire dans le fichier lu. Il peut encore le lire ou le remplacer.
    type Guard;
    /// Ce qu'un fichier porte en plus de son contenu : droits, attributs, marques.
    type Dress: PartialEq;
    /// Le verrou d'une fenêtre. Le système le rend si le programme meurt.
    type Lock: std::fmt::Debug;

    /// Le vrai chemin d'un fichier ou d'un dossier qui existe : liens suivis, casse du disque.
    ///
    /// # Errors
    /// Il n'existe pas, ou ne se laisse pas trouver.
    fn resolve(&self, path: &Path) -> Result<PathBuf, Fault>;

    /// Ce que porte un fichier où l'on a le droit d'écrire.
    ///
    /// # Errors
    /// Il est absent ou tenu ; ou bien [`Cause::Refused`] : y écrire est interdit, même si son dossier permet de le remplacer.
    fn dress_of(&self, path: &Path) -> Result<Self::Dress, Fault>;

    /// Ce qui interdit de remplacer ce fichier : il est en lecture seule, ou chiffré pour d'autres comptes que le nôtre.
    fn obstacle(&self, dress: &Self::Dress) -> Option<Cause>;

    /// Si le système chiffre ce fichier.
    fn secrecy(&self, dress: &Self::Dress) -> Secrecy;

    /// Crée un fichier vide, seulement si personne ne porte ce nom. Le chiffrement se demande ici : ajouté après coup, il laisserait
    /// une trace en clair.
    ///
    /// # Errors
    /// [`Cause::Exists`] si le nom est pris, [`Cause::RightsLost`] si ce disque ne chiffre pas ; sinon, le dossier refuse. Rien n'est
    /// créé.
    fn create(&self, path: &Path, secrecy: Secrecy) -> Result<Self::File, Fault>;

    /// Donne à un fichier encore vide ce que porte l'autre.
    ///
    /// # Errors
    /// [`Cause::RightsLost`] si les droits ne sont pas les mêmes ensuite.
    fn put_on(&self, file: &mut Self::File, path: &Path, dress: &Self::Dress) -> Result<(), Fault>;

    /// Écrit tout le contenu.
    ///
    /// # Errors
    /// Une partie peut être écrite.
    fn write(&self, file: &mut Self::File, bytes: &[u8]) -> Result<(), Fault>;

    /// Attend que le contenu soit sur le disque.
    ///
    /// # Errors
    /// Il n'y est peut-être pas.
    fn flush(&self, file: &mut Self::File) -> Result<(), Fault>;

    /// Lit un fichier entier, au plus [`crate::MAX_FILE`] octets, quelle que soit la taille annoncée.
    ///
    /// # Errors
    /// [`Cause::TooLarge`] au-delà. [`Cause::Held`] si un autre programme est en train d'y écrire.
    fn read(&self, path: &Path) -> Result<(Vec<u8>, Self::Guard), Fault>;

    /// Vrai si ce chemin mène encore au fichier lu. La garde interdit d'y écrire, pas de le remplacer en entier. Un disque qui ne sait
    /// pas le dire répond oui.
    ///
    /// # Errors
    /// Le chemin ne mène plus à rien.
    fn is_still(&self, path: &Path, guard: &Self::Guard) -> Result<bool, Fault>;

    /// Met un fichier à la place d'un autre, même ouvert, ou à un nom libre, d'un seul coup. Au retour, c'est sur le disque.
    ///
    /// # Errors
    /// Rien n'a bougé, sauf si le réseau s'est coupé : on ne peut alors pas savoir. Si ce disque ne sait pas remplacer un fichier ouvert,
    /// [`Fault::is_unknown`] le dit.
    fn replace(&self, from: &Path, to: &Path) -> Result<(), Fault>;

    /// Pareil, pour un disque qui ne sait pas remplacer un fichier ouvert. Personne ne doit tenir l'ancien, pas même nous.
    ///
    /// # Errors
    /// Comme [`Disk::replace`].
    fn replace_closed(&self, from: &Path, to: &Path) -> Result<(), Fault>;

    /// Pareil, seulement si personne ne porte ce nom.
    ///
    /// # Errors
    /// [`Cause::Exists`] si le nom est pris.
    fn place(&self, from: &Path, to: &Path) -> Result<(), Fault>;

    /// Retire un fichier. Un lien est retiré lui-même, jamais ce qu'il désigne.
    ///
    /// # Errors
    /// Il est toujours là.
    fn remove(&self, path: &Path) -> Result<(), Fault>;

    /// Met un seul fichier dans la Corbeille du système, sans rien demander. `known` : ce qu'il est, relu juste avant : un autre fichier du
    /// même nom n'est pas touché, un dossier ou un lien non plus. `None` : pas de Corbeille à cet endroit, et rien n'est effacé.
    ///
    /// # Errors
    /// Il est toujours là.
    fn recycle(&self, path: &Path, known: Identity) -> Result<Option<Binned>, Fault>;

    /// Sort un fichier de la Corbeille et le remet à ce chemin.
    ///
    /// # Errors
    /// [`Cause::Exists`] si le nom est pris, [`Cause::Missing`] si la Corbeille a été vidée, même si un autre fichier y a pris sa place.
    /// Rien n'a bougé.
    fn restore(&self, binned: &Binned, path: &Path) -> Result<(), Fault>;

    /// Efface un seul fichier, sans Corbeille, s'il est encore celui-là. Un disque qui ne sait pas dire lequel c'est n'efface rien. Faux s'il
    /// n'est plus comme `seen` : un autre programme y a écrit, et il reste. Entre cette vérification et l'effacement, personne n'y écrit.
    ///
    /// # Errors
    /// Il est toujours là.
    fn erase(&self, path: &Path, known: Identity, seen: Look) -> Result<bool, Fault>;

    /// Vrai si ce fichier existe encore, où qu'il soit sur le disque fixe de `place`, Corbeille comprise.
    ///
    /// # Errors
    /// On ne le sait pas : ce n'est pas un disque fixe, ce n'est plus le même, ou il ne sait pas répondre.
    fn is_alive(&self, place: &Path, known: Identity) -> Result<bool, Fault>;

    /// Vrai si un autre programme tient ce fichier ouvert. Sert à lire le code 5, que Windows rend aussi dans ce cas.
    fn is_held(&self, path: &Path) -> bool;

    /// La taille et la date d'un fichier, sans l'ouvrir.
    ///
    /// # Errors
    /// Il est absent ou interdit.
    fn look(&self, path: &Path) -> Result<Look, Fault>;

    /// Ce qui désigne un fichier par tous ses chemins, jusqu'à ce qu'il soit remplacé.
    ///
    /// # Errors
    /// Il est absent, ou ce disque ne sait pas le dire.
    fn identity(&self, path: &Path) -> Result<Identity, Fault>;

    /// Vrai si le même fichier porte aussi un autre nom : effacer celui-ci laisse son contenu. Faux si ce disque ne sait pas le dire.
    fn has_other_name(&self, path: &Path) -> bool;

    /// Ce que contient un dossier, sans suivre aucun lien.
    ///
    /// # Errors
    /// Le dossier est absent ou interdit.
    fn list(&self, folder: &Path) -> Result<Vec<Entry>, Fault>;

    /// Crée un dossier, et ceux qui le contiennent. S'il existe déjà, rien ne change.
    ///
    /// # Errors
    /// Le dossier n'a pas pu être créé.
    fn make_folder(&self, folder: &Path) -> Result<(), Fault>;

    /// Retire un dossier vide.
    ///
    /// # Errors
    /// Il est toujours là, parce qu'il n'est pas vide par exemple.
    fn remove_folder(&self, folder: &Path) -> Result<(), Fault>;

    /// Vrai si c'est un vrai dossier où seuls ce compte, le système et les administrateurs ont accès.
    ///
    /// # Errors
    /// Il est absent, ou ne se laisse pas lire.
    fn is_private(&self, folder: &Path) -> Result<bool, Fault>;

    /// Ce que l'on sait de la place d'un fichier sans rien attendre. Ni un partage, ni un lecteur amovible, ni le but d'un lien n'est
    /// touché pour le dire.
    fn whereabouts(&self, path: &Path) -> Whereabouts;

    /// Vrai si lire ce fichier n'attend personne : voir [`Whereabouts::Here`]. Faux au moindre doute.
    fn is_at_hand(&self, path: &Path) -> bool {
        self.whereabouts(path) == Whereabouts::Here
    }

    /// Prend un verrou, posé sur un fichier vide ; `make` le crée s'il manque. `None` : un autre l'a.
    ///
    /// # Errors
    /// Le fichier manque, ou ce disque ne connaît pas les verrous.
    fn lock(&self, path: &Path, make: bool) -> Result<Option<Self::Lock>, Fault>;

    /// Attend.
    fn wait(&self, time: Duration);

    /// L'heure, depuis le 1er janvier 1970.
    fn now(&self) -> Duration;
}

/// La place d'un fichier, vue sans rien attendre.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Whereabouts {
    /// Il est là, sur un disque fixe de ce poste, sans lien sur son chemin, et son contenu aussi.
    Here,
    /// Pareil, mais son contenu est en ligne : le lire le ferait venir.
    Online,
    /// Ce disque fixe est là, pas lui. Vrai si son dossier manque aussi.
    Missing(bool),
    /// Il est sur un partage.
    Far,
    /// On ne sait pas : un lecteur amovible, un lien, un refus.
    Unsure,
}

/// Ce qu'on voit d'un fichier sans l'ouvrir.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    /// Sa taille, en octets.
    pub size: u64,
    /// Sa dernière modification, depuis le 1er janvier 1970.
    pub modified: Duration,
    /// Si le système le chiffre.
    pub secrecy: Secrecy,
}

/// Si le système chiffre un fichier pour son compte (EFS, sous Windows). Une copie ne l'est jamais moins que son original.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Secrecy {
    /// Un fichier ordinaire. Ses droits seuls le protègent.
    #[default]
    Ordinary,
    /// Un fichier que le système chiffre.
    Encrypted,
}

/// Le volume d'un fichier, et son numéro dans ce volume.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Identity {
    /// Le volume.
    pub volume: u64,
    /// Le numéro, en octets : personne ne compte avec.
    pub file: [u8; 16],
}

/// Un fichier dans la Corbeille du système.
#[derive(Clone, PartialEq, Eq)]
pub struct Binned {
    place: PathBuf,
    identity: Identity,
}

impl Binned {
    /// Celui qui est là, dans la Corbeille. Il garde le numéro qu'il avait : un autre peut un jour prendre sa place.
    pub fn new(place: PathBuf, identity: Identity) -> Self {
        Self { place, identity }
    }

    /// Lequel c'est.
    pub fn identity(&self) -> Identity {
        self.identity
    }

    /// Où il est, dans la Corbeille.
    pub fn place(&self) -> &Path {
        &self.place
    }
}

/// Sans son chemin : il porte l'identifiant du compte.
impl std::fmt::Debug for Binned {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Binned(…)")
    }
}

/// Une ligne d'un dossier.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// Son nom. Un nom illisible n'est pas à nous : il est approché, donc jamais pris pour l'un des nôtres.
    pub name: String,
    /// Sa nature.
    pub kind: Kind,
    /// Sa taille et sa date.
    pub look: Look,
}

/// La nature d'une ligne d'un dossier.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Un fichier ordinaire.
    File,
    /// Un vrai dossier.
    Folder,
    /// Un lien, une jonction, ou autre chose. On n'y touche pas.
    Other,
}
