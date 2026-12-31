//! Les schémas ouverts. Chacun garde ses changements, ses annulations et sa vue quand on passe à un autre. La copie est à tous.

use crate::clipboard::Clipboard;
use crate::session::Session;
use kyf_model::Document;

/// Les schémas ouverts depuis le lancement, dont un seul se voit. `K` les désigne : aujourd'hui un exemple, un fichier quand il y
/// en aura.
pub struct Workspace<K> {
    /// Dans l'ordre où ils ont été ouverts. Il y en a toujours un.
    all: Vec<(K, Session)>,
    /// Le rang de celui qui se voit.
    shown: usize,
    clipboard: Clipboard,
}

impl<K: PartialEq> Workspace<K> {
    /// Ouvre un premier schéma.
    pub fn new(key: K, session: Session) -> Self {
        Self {
            all: vec![(key, session)],
            shown: 0,
            clipboard: Clipboard::default(),
        }
    }

    /// Ce qui désigne le schéma qui se voit.
    pub fn key(&self) -> &K {
        &self.all[self.shown].0
    }

    /// Le schéma qui se voit.
    pub fn session(&self) -> &Session {
        &self.all[self.shown].1
    }

    /// Le même, pour le changer.
    pub fn session_mut(&mut self) -> &mut Session {
        &mut self.all[self.shown].1
    }

    /// Le même, avec la copie : ce qu'il faut aux outils.
    pub fn desk(&mut self) -> (&mut Session, &mut Clipboard) {
        (&mut self.all[self.shown].1, &mut self.clipboard)
    }

    /// Passe à un schéma. Déjà ouvert, il est rendu tel qu'on l'a laissé ; sinon `read` le lit. Vrai s'il vient d'être ouvert : sa
    /// vue reste à cadrer.
    ///
    /// Donner d'abord [`crate::tools::Input::FocusLost`] aux outils : leur geste appartient au schéma quitté.
    pub fn open(&mut self, key: K, read: impl FnOnce() -> Document) -> bool {
        let left = self.session_mut();
        left.cancel_drag();
        left.hover_at(None);
        let known = self.all.iter().position(|(other, _)| *other == key);
        self.shown = known.unwrap_or(self.all.len());
        if known.is_none() {
            self.all.push((key, Session::new(read())));
        }
        known.is_none()
    }

    /// Tous les schémas ouverts, dans l'ordre où ils l'ont été.
    pub fn all(&self) -> impl Iterator<Item = (&K, &Session)> {
        self.all.iter().map(|(key, session)| (key, session))
    }

    /// Ceux qui ne sont plus tels qu'on les a ouverts, pour la question à la fermeture. C'est le document qui compte : tout
    /// annuler, ou tout remettre en place à la main, et il n'y a plus rien à garder.
    pub fn changed(&self) -> impl Iterator<Item = &K> {
        let changed = self.all().filter(|(_, session)| session.is_changed());
        changed.map(|(key, _)| key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::samples;
    use kyf_edit::Command;
    use kyf_model::Position;

    fn shift(session: &mut Session, by: f64) {
        let objects = vec![session.document().devices()[0].id.clone()];
        let by = Position { x: by, y: 0.0 };
        session.play(&Command::Move { objects, by }).unwrap().unwrap();
    }

    #[test]
    fn chaque_schema_garde_ses_changements() {
        let bundles = || samples::bundles().unwrap();
        let mut space = Workspace::new("siège", Session::new(samples::siege().unwrap()));
        shift(space.session_mut(), 20.0);
        space.session_mut().zoom_to(0.5, kyf_scene::Point::default());
        assert!(space.open("faisceaux", bundles));
        assert_eq!(space.session().document(), &bundles());
        assert_eq!(space.changed().collect::<Vec<_>>(), [&"siège"]);
        shift(space.session_mut(), 20.0);
        assert_eq!(space.changed().collect::<Vec<_>>(), [&"siège", &"faisceaux"]);

        // De retour : rien n'est relu, et tout s'annule encore.
        assert!(!space.open("siège", || panic!("déjà ouvert")));
        assert_eq!((*space.key(), space.session().view().zoom), ("siège", 0.5));
        assert!(space.session_mut().undo().unwrap());
        assert_eq!(space.changed().collect::<Vec<_>>(), [&"faisceaux"]);
        assert_eq!(space.all().count(), 2);
    }

    #[test]
    fn change_se_juge_sur_le_document() {
        let mut space = Workspace::new(0, Session::new(samples::siege().unwrap()));
        assert_eq!(space.changed().count(), 0);
        shift(space.session_mut(), 20.0);
        shift(space.session_mut(), -20.0);
        // Deux pas, et pourtant rien à garder.
        assert!(space.session().can_undo());
        assert_eq!(space.changed().count(), 0);
        space.session_mut().undo().unwrap();
        assert_eq!(space.changed().count(), 1);
    }
}
