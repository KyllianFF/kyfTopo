//! Une seule fenêtre par séance : ouvrir un schéma alors que kyfTopo tourne déjà l'envoie à la fenêtre ouverte.
//!
//! La première tient un verrou dans un dossier de ce compte, et relève les messages que les suivantes y laissent. Ni réseau, ni canal
//! ouvert à d'autres. Au moindre doute, une nouvelle fenêtre s'ouvre : rien de ce qui a été demandé ne se perd.

use crate::files::Folders;
use kyf_storage::{Disk, Post, PostEntry, SystemDisk};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::io;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

/// Les fichiers d'un appel, au plus. Au-delà, le lancement ouvre sa propre fenêtre.
pub const MAX_PATHS: usize = 256;
/// Ce qu'un lancement attend de la fenêtre ouverte avant d'ouvrir la sienne.
const ANSWER: Duration = Duration::from_secs(3);
/// Entre deux regards de la fenêtre ouverte sur ses messages.
const GLANCE: Duration = Duration::from_millis(500);
/// Ce qu'une fenêtre qui se ferme attend de messages en train d'être pris.
const TAKING: Duration = Duration::from_secs(30);
/// La forme du message. Une autre version de kyfTopo qui en a une autre ne le prend pas, et le lancement ouvre sa fenêtre.
const FORM: u32 = 1;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Message {
    form: u32,
    paths: Vec<PathBuf>,
}

/// Ce qu'un autre lancement demande.
#[derive(Clone, PartialEq, Eq)]
pub struct Call {
    /// Les fichiers à ouvrir, à donner à [`crate::tabs::Tabs::open`] : ils n'ont pas été vérifiés autrement. Vide : l'utilisateur a
    /// relancé kyfTopo, et la fenêtre ne fait que passer devant.
    pub paths: Vec<PathBuf>,
}

/// Sans chemin : il porte le nom de l'utilisateur.
impl fmt::Debug for Call {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Call({})", self.paths.len())
    }
}

/// Ce que devient un lancement.
pub enum Launch<D: Disk = SystemDisk> {
    /// La fenêtre ouverte s'en charge : ce programme n'a plus qu'à s'arrêter.
    Handed,
    /// Aucune autre fenêtre : ouvrir la sienne, puis écouter les lancements suivants.
    First(Place<D>),
    /// La fenêtre ouverte n'a pas répondu, ou ce compte ne permet pas de lui parler : ouvrir la sienne, sans rien écouter.
    Alone,
}

impl<D: Disk> fmt::Debug for Launch<D> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Handed => "Handed",
            Self::First(_) => "First",
            Self::Alone => "Alone",
        })
    }
}

impl Launch {
    /// Au démarrage, avant toute fenêtre, avec les fichiers donnés au programme. Attend trois secondes au plus, et seulement si une
    /// autre fenêtre est ouverte.
    pub fn start(folders: &Folders, paths: &[PathBuf]) -> Self {
        Self::with(SystemDisk, folders, paths, ANSWER)
    }
}

impl<D: Disk> Launch<D> {
    /// Avec un autre disque et une autre attente, pour les essais.
    pub fn with(disk: D, folders: &Folders, paths: &[PathBuf], limit: Duration) -> Self {
        let (Some(folder), Some(message)) = (&folders.calls, written(paths)) else {
            return Self::Alone;
        };
        match Post::enter(&disk, folder, &message, limit) {
            PostEntry::First(post) => Self::First(Place { disk, post }),
            PostEntry::Delivered => Self::Handed,
            PostEntry::Alone(_) => Self::Alone,
        }
    }
}

/// Le message, ou `None` si ces fichiers ne peuvent pas s'y dire. Leurs chemins y sont entiers : l'autre fenêtre n'a pas le même
/// dossier courant.
fn written(paths: &[PathBuf]) -> Option<Vec<u8>> {
    if paths.len() > MAX_PATHS {
        return None;
    }
    let paths = paths
        .iter()
        .map(std::path::absolute)
        .collect::<Result<_, _>>()
        .ok()?;
    serde_json::to_vec(&Message { form: FORM, paths }).ok()
}

/// L'appel que dit ce message, ou `None` s'il n'est pas de ceux que nous écrivons.
fn read(bytes: &[u8]) -> Option<Call> {
    let Message { form, paths } = serde_json::from_slice(bytes).ok()?;
    let is_whole = |path: &PathBuf| path.is_absolute() && !path.to_string_lossy().contains('\0');
    let is_ours = form == FORM && paths.len() <= MAX_PATHS && paths.iter().all(is_whole);
    is_ours.then_some(Call { paths })
}

/// La place de la première fenêtre. Tant qu'elle n'écoute pas, les autres lancements attendent, puis ouvrent la leur.
pub struct Place<D: Disk = SystemDisk> {
    disk: D,
    post: Post<D>,
}

impl<D: Disk> fmt::Debug for Place<D> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Place")
    }
}

impl<D: Disk<Lock: Send> + Send + 'static> Place<D> {
    /// Écoute, sur un fil à part. `wake` est appelée à chaque appel arrivé, depuis ce fil : elle réveille la fenêtre.
    ///
    /// # Errors
    /// Le système ne donne pas de fil. La place est rendue.
    pub fn listen(self, wake: impl Fn() + Send + 'static) -> io::Result<Door> {
        let (sender, calls) = channel();
        let state = Arc::new(State::default());
        let end = End(Arc::clone(&state));
        thread::Builder::new().name("appels".to_owned()).spawn(move || {
            // La place est rendue avant de dire que c'est fini, même sur une faute.
            let end = end;
            let place = self;
            place.serve(&end.0, &sender, &wake);
        })?;
        Ok(Door { state, calls })
    }

    fn serve(&self, state: &State, sender: &Sender<Call>, wake: &dyn Fn()) {
        while !state.wait(GLANCE, |stage| stage.is_closed) {
            if !self.post.is_waiting(&self.disk) || !state.takes() {
                continue;
            }
            let calls = self.post.take(&self.disk, read);
            let is_any = !calls.is_empty();
            for call in calls {
                let _ = sender.send(call);
            }
            state.change(|stage| stage.is_taking = false);
            if is_any {
                wake();
            }
        }
    }
}

#[derive(Default)]
struct Stage {
    is_closed: bool,
    /// Des messages sont peut-être pris, et pas encore rendus : leurs lancements comptent sur nous.
    is_taking: bool,
    is_done: bool,
}

#[derive(Default)]
struct State {
    stage: Mutex<Stage>,
    changed: Condvar,
}

impl State {
    fn change(&self, change: impl FnOnce(&mut Stage)) {
        change(&mut self.stage.lock().unwrap_or_else(PoisonError::into_inner));
        self.changed.notify_all();
    }

    /// Annonce que des messages vont être pris. Faux si la fenêtre se ferme : ils ne le seront pas.
    fn takes(&self) -> bool {
        let mut stage = self.stage.lock().unwrap_or_else(PoisonError::into_inner);
        stage.is_taking = !stage.is_closed;
        stage.is_taking
    }

    /// Attend que ce soit vrai, `limit` au plus. Dit si ce l'est.
    fn wait(&self, limit: Duration, is_true: impl Fn(&Stage) -> bool) -> bool {
        let until = Instant::now() + limit;
        let mut stage = self.stage.lock().unwrap_or_else(PoisonError::into_inner);
        while !is_true(&stage) {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return false;
            }
            let woken = self.changed.wait_timeout(stage, left);
            stage = woken.unwrap_or_else(PoisonError::into_inner).0;
        }
        true
    }
}

/// Dit que le fil s'est arrêté, même sur une faute.
struct End(Arc<State>);

impl Drop for End {
    fn drop(&mut self) {
        self.0.change(|stage| stage.is_done = true);
    }
}

/// Les appels des autres lancements. La lâcher rend la place.
pub struct Door {
    state: Arc<State>,
    calls: Receiver<Call>,
}

impl fmt::Debug for Door {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Door")
    }
}

impl Door {
    /// L'appel suivant, s'il y en a un. N'attend jamais.
    pub fn receive(&self) -> Option<Call> {
        self.calls.try_recv().ok()
    }

    /// La fenêtre va se fermer : rend la place, puis les appels arrivés juste avant. S'il y en a, leurs lancements se sont déjà arrêtés
    /// et comptent sur cette fenêtre : elle reste ouverte et les sert, après un nouveau [`Launch::start`] sans fichier.
    ///
    /// À appeler quand [`crate::tabs::Tabs::is_ready_to_quit`] est vrai, avant [`crate::files::Disks::finish`]. N'attend que si des
    /// messages sont en train d'être pris, et trente secondes au plus si le disque de ce poste ne répond plus.
    #[must_use = "ces fichiers ont été demandés, et personne d'autre ne les ouvrira"]
    pub fn close(self) -> Vec<Call> {
        self.state.change(|stage| stage.is_closed = true);
        // La place d'abord, pour la reprendre aussitôt s'il le faut.
        if !self.state.wait(Duration::from_secs(1), |stage| stage.is_done) {
            self.state.wait(TAKING, |stage| stage.is_done || !stage.is_taking);
        }
        self.calls.try_iter().collect()
    }
}

impl Drop for Door {
    fn drop(&mut self) {
        self.state.change(|stage| stage.is_closed = true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_message_se_relit_et_ses_chemins_sont_entiers() {
        let found = read(&written(&["a b.kyftopo".into(), "é.kyftopo".into()]).unwrap()).unwrap();
        assert!(found.paths.iter().all(|path| path.is_absolute()));
        assert!(found.paths[1].ends_with("é.kyftopo"));
        assert_eq!(read(&written(&[]).unwrap()).unwrap().paths, Vec::<PathBuf>::new());
        assert!(written(&vec![PathBuf::from("a"); MAX_PATHS]).is_some());
        assert!(written(&vec![PathBuf::from("a"); MAX_PATHS + 1]).is_none());
        assert_eq!(format!("{found:?}"), "Call(2)");
    }

    #[test]
    fn un_message_qui_n_est_pas_a_nous_reste_a_qui_l_a_envoye() {
        let whole = std::path::absolute("a.kyftopo").unwrap();
        let message = |form, paths: Vec<PathBuf>| serde_json::to_vec(&Message { form, paths }).unwrap();
        assert!(read(&message(FORM, vec![whole.clone()])).is_some());
        for bad in [
            message(FORM + 1, vec![whole.clone()]),
            message(FORM, vec!["a.kyftopo".into()]),
            message(FORM, vec![whole.with_file_name("a\0b.kyftopo")]),
            message(FORM, vec![whole.clone(); MAX_PATHS + 1]),
            br#"{"form":1,"paths":[],"autre":0}"#.to_vec(),
            b"{\"form\":1".to_vec(),
            Vec::new(),
        ] {
            assert_eq!(read(&bad), None);
        }
    }
}
