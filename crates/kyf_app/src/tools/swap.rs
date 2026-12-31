//! Changer le port d'un bout de câble sans le prendre en main (planche 2F) : le câble reste branché et choisi pendant que son
//! équipement montre ses ports.

use super::connect::{Asked, end, other};
use crate::session::{Refused, Session};
use crate::texts::{self, Notice};
use kyf_edit::{Command, Plug, PlugPort, PortMenu, Refusal, Side};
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
        let mut menu = kyf_edit::reconnect_ports(session.document(), device, link, side)?;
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

    /// Rebranche ce bout : un seul pas, port ajouté compris. Le même port ne fait aucun pas, et ne dit rien.
    pub fn plug(&self, port: PlugPort, session: &mut Session) -> Result<Option<Notice>, Refused> {
        let (device, menu) = self.asks();
        let before = menu.ports.iter().find(|port| port.is_own);
        let command = Command::Reconnect {
            link: self.link.clone(),
            side: self.side,
            to: Plug {
                device: device.clone(),
                port,
            },
        };
        let report = session.play(&command)?;
        let linked = report.and_then(|report| report.linked);
        Ok(linked.map(|linked| {
            let rank = usize::from(self.side == Side::Destination);
            let now = linked.ports[rank].as_deref();
            let before = before.map(|port| &*port.name);
            texts::port_changed(&linked.devices[rank], now, before, session.version())
        }))
    }
}
