//! Changer le port d'un bout de câble sans le prendre en main (planche 2F) : le câble reste branché et choisi pendant que son
//! équipement montre ses ports.

use super::connect::{Asked, end, other};
use crate::session::{Refused, Session};
use crate::texts::{self, NewVlans, Notice};
use kyf_edit::{Command, PlugPort, PortMenu, Refusal, Report, Side};
use kyf_model::ObjectId;

/// Le bout dont on change le port.
pub(super) struct Swap {
    link: ObjectId,
    side: Side,
    asked: Asked,
}

impl Swap {
    /// Montre les ports de ce bout. Celui où il est déjà est en évidence ; sans port, c'est celui que l'on proposerait.
    pub fn new(link: &ObjectId, side: Side, session: &Session) -> Result<Self, Refused> {
        let held = session.link(link);
        let held = held.ok_or_else(|| Refusal::UnknownObject(link.clone()))?;
        let device = &end(held, side).device;
        let mut menu = kyf_edit::port_changes(session.document(), link, side)?;
        let own = menu.ports.iter().find(|port| port.is_own);
        if let Some(own) = own.map(|port| port.id.clone()) {
            menu.proposed = Some(own);
        }
        Ok(Self {
            link: link.clone(),
            side,
            asked: Asked::new(device, menu),
        })
    }

    pub fn end(&self) -> (&ObjectId, Side) {
        (&self.link, self.side)
    }

    pub fn asks(&self) -> (&ObjectId, &PortMenu) {
        self.asked.asks()
    }

    /// L'équipement de l'autre bout.
    pub fn facing<'a>(&self, session: &'a Session) -> Option<&'a ObjectId> {
        Some(&end(session.link(&self.link)?, other(self.side)).device)
    }

    /// Rebranche ce bout : un seul pas, port ajouté et agrégat compris. Le même port ne fait aucun pas, et ne dit rien.
    pub fn plug(&self, port: PlugPort, session: &mut Session) -> Result<Option<Notice>, Refused> {
        let (_, menu) = self.asks();
        let before = menu.ports.iter().find(|port| port.is_own);
        let bundle = session.link(&self.link).and_then(|link| {
            let bundle = kyf_edit::bundle_of(session.document(), end(link, self.side));
            bundle.map(str::to_owned)
        });
        let command = Command::ChangePort {
            link: self.link.clone(),
            side: self.side,
            port,
        };
        let chosen = session.selection().to_vec();
        let (report, vlans) = replug(&command, &self.link, self.side, session)?;
        // Les autres câbles du faisceau restent choisis.
        session.select_only(chosen);
        let linked = report.and_then(|report| report.linked);
        Ok(linked.map(|linked| {
            let rank = usize::from(self.side == Side::Destination);
            let now = linked.ports[rank].as_deref();
            let before = before.map(|port| &*port.name);
            let ports = (now, before, bundle.as_deref());
            let notice = texts::port_changed(&linked.devices[rank], ports, session.version());
            texts::with_vlans(notice, vlans)
        }))
    }
}

/// Rebranche ce bout du câble, et dit d'où viennent ses VLAN s'ils ne sont plus les mêmes.
pub(super) fn replug(
    command: &Command,
    link: &ObjectId,
    side: Side,
    session: &mut Session,
) -> Result<(Option<Report>, Option<NewVlans>), Refused> {
    let vlans = |session: &Session| {
        let link = session.link(link)?;
        Some(kyf_layout::cable_vlans(session.document(), link))
    };
    let before = vlans(session);
    let report = session.play(command)?;
    let after =
        vlans(session).filter(|after| Some(&after.text) != before.as_ref().map(|before| &before.text));
    let new = after.map(|after| match after.text {
        None => NewVlans::None,
        Some(_) if after.ends[usize::from(side == Side::Destination)] => NewVlans::OfThisPort,
        Some(_) => NewVlans::OfTheOtherEnd,
    });
    Ok((report, new))
}
