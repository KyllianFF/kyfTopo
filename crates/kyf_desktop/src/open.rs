//! Les schémas ouverts, leur disque et l'heure, pour la fenêtre.

use crate::store::Store;
use eframe::egui::Context;
use kyf_app::clipboard::Clipboard;
use kyf_app::file_texts::{Clock, Moment};
use kyf_app::files::{FileReply, RecoveryReply, Reply, ShelfReply, Work};
use kyf_app::model::Document;
use kyf_app::session::Session;
use kyf_app::tabs::{Tab, Tabs};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Les onglets, et de quoi les faire vivre.
pub struct Open {
    /// Les onglets.
    pub tabs: Tabs,
    /// Leur disque.
    pub store: Box<dyn Store>,
    /// Ce qui se voit quand il n'y a aucun onglet : personne n'y touche, et un onglet arrive dès l'image suivante.
    none: (Session, Clipboard),
    /// Le départ de l'horloge. `None` pendant un essai : l'heure est alors celle d'egui, qui avance image par image.
    pub start: Option<Instant>,
    /// La date du jour, pour un essai.
    pub today: Option<Duration>,
}

impl Open {
    /// Aucun onglet encore.
    pub fn new(store: Box<dyn Store>) -> Self {
        let mut tabs = Tabs::new();
        tabs.set_local(local);
        Self {
            tabs,
            store,
            none: (Session::new(Document::default()), Clipboard::default()),
            start: None,
            today: None,
        }
    }

    /// L'heure, pour les onglets.
    pub fn now(&self, ctx: &Context) -> Duration {
        match self.start {
            Some(start) => start.elapsed(),
            None => Duration::try_from_secs_f64(ctx.input(|input| input.time)).unwrap_or_default(),
        }
    }

    /// L'heure, depuis le 1er janvier 1970.
    pub fn date(&self) -> Duration {
        let read = || SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
        self.today.unwrap_or_else(read)
    }

    /// Fait écrire des dates.
    pub fn dated<R>(&self, write: impl FnOnce(Clock<'_>) -> R) -> R {
        let local: &dyn Fn(Duration) -> Moment = if self.today.is_some() {
            &Moment::utc
        } else {
            &local
        };
        write(Clock {
            now: local(self.date()),
            local,
        })
    }

    /// Le schéma que l'on regarde.
    pub fn session(&self) -> &Session {
        self.tabs.shown().map_or(&self.none.0, Tab::session)
    }

    /// Le même, pour le changer.
    pub fn session_mut(&mut self) -> &mut Session {
        self.desk().0
    }

    /// Le même, avec la copie.
    pub fn desk(&mut self) -> (&mut Session, &mut Clipboard) {
        match self.tabs.desk() {
            Some(desk) => desk,
            None => (&mut self.none.0, &mut self.none.1),
        }
    }

    /// L'onglet que l'on regarde.
    pub fn shown(&self) -> Option<Work> {
        self.tabs.shown().map(Tab::work)
    }

    /// Vrai si cette réponse peut montrer un autre schéma : un fichier qui s'ouvre, un travail qui revient.
    pub fn brings(&self, reply: &Reply) -> bool {
        match reply {
            // L'écriture d'un onglet déjà fermé ne montre rien de neuf, sauf si elle le ramène avec une question. Un fichier refusé non
            // plus.
            Reply::File(errand, reply) => {
                let is_done = matches!(
                    reply,
                    FileReply::Saved(..) | FileReply::Confirmed(_) | FileReply::Own | FileReply::NotOpened(_)
                );
                !is_done && self.tabs.get(errand.work()).is_none()
            }
            // Un travail qui a un fichier ne revient pas seul : il se demande.
            Reply::Recovery(_, RecoveryReply::Leftovers(found, _)) => {
                let mut notes = found.iter().map(|left| &left.note);
                notes.any(|note| note.path.is_none() && !note.closed)
            }
            Reply::Recovery(..) | Reply::Shelf(_) => false,
        }
    }

    /// Vrai si cette réponse peut changer le schéma que l'on regarde, ou en montrer un autre.
    pub fn disturbs(&self, reply: &Reply) -> bool {
        let is_known = |work| self.tabs.get(work).is_some();
        match reply {
            Reply::File(errand, reply) => match reply {
                FileReply::Saved(..) | FileReply::Confirmed(_) | FileReply::Own => false,
                // Un onglet fermé peut revenir avec sa question.
                FileReply::Failed(_)
                | FileReply::Changed(..)
                | FileReply::Outside(_)
                | FileReply::Unprotected(_)
                | FileReply::Exists(..) => !is_known(errand.work()),
                _ => true,
            },
            Reply::Recovery(work, RecoveryReply::Written(_, Err(_))) => !is_known(*work),
            Reply::Recovery(_, reply) => matches!(reply, RecoveryReply::Leftovers(..)),
            // Une version prend la place du schéma que l'on regarde.
            Reply::Shelf(reply) => matches!(reply, ShelfReply::Looked(_, _, Ok(_))),
        }
    }
}

/// L'heure du calendrier de ce poste.
/// Ce jour, à l'heure de la machine.
pub fn today() -> Option<kyf_app::details::Day> {
    let now = local(SystemTime::now().duration_since(UNIX_EPOCH).ok()?);
    kyf_app::details::Day::new(now.year, now.month, now.day)
}

fn local(time: Duration) -> Moment {
    #[cfg(windows)]
    if let Some([year, month, day, hour, minute]) = kyf_windows::local_time(time) {
        let small = |part: u16| u8::try_from(part).unwrap_or_default();
        return Moment {
            year,
            month: small(month),
            day: small(day),
            hour: small(hour),
            minute: small(minute),
        };
    }
    Moment::utc(time)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Nowhere;
    use kyf_app::files::{Demand, ShelfJob};

    /// Les versions se gardent par jour : ce sont les jours de ce poste, pas ceux de Greenwich.
    #[test]
    fn les_jours_sont_ceux_du_poste() {
        let mut open = Open::new(Box::new(Nowhere::new(false)));
        open.tabs.seek_recents();
        let mut demands = open.tabs.tick(Duration::ZERO).into_iter();
        let given = demands.find_map(|demand| match demand {
            Demand::Shelf(ShelfJob::Trim(_, given)) => Some(given),
            _ => None,
        });
        let own: fn(Duration) -> Moment = local;
        assert!(given.is_some_and(|given| std::ptr::fn_addr_eq(given, own)));
    }
}
