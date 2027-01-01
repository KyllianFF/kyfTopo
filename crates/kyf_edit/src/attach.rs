//! Poser un équipement déjà relié à un autre, d'un seul pas.

use crate::connect::{PlugPort, between};
use crate::ports::{Usage, go_together, menu_of};
use crate::{Counted, Ids, Refusal, Transaction, add, device};
use kyf_model::{Device, Document, ObjectId, PortKind, Position};

/// Les deux ports que prendrait un équipement neuf pour se relier à un autre.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Junction {
    /// Le nom du port sur l'équipement de départ, puis sur le neuf.
    pub ports: [String; 2],
    /// Vrai si le départ n'a plus de port libre qui convienne : le sien serait ajouté.
    pub is_added: bool,
    /// Vrai si le port du départ accepte plusieurs câbles.
    pub is_shared: bool,
    /// Vrai si des VLAN sont déjà réglés sur le port du départ : le câble les prend.
    pub has_vlans: bool,
}

/// Les ports que prendrait [`Command::Attach`](crate::Command::Attach), sans rien poser.
///
/// # Errors
/// Un type ou un équipement inconnu, un type où aucun câble ne se branche, ou un départ qui ne peut plus avoir de port.
pub fn junction(document: &Document, kind: &str, from: &ObjectId) -> Result<Junction, Refusal> {
    // Ses identifiants ne servent qu'à désigner un port ici : le tirage de l'utilisateur n'avance pas.
    let new = add::device(document, kind, Position::default(), &mut Ids::seeded(0))?;
    let (_, from) = device(document, from)?;
    let [own, far] = choose(document, from, &new)?;
    let [own, far] = [(from, own), (&new, far)].map(|(device, port)| {
        let mut ports = device.interfaces.iter();
        let port = ports.find(|own| matches!(&port, PlugPort::Existing(id) if own.id == *id));
        let name = port.map_or_else(|| crate::free_name(device), |port| port.name.clone());
        (name, port)
    });
    Ok(Junction {
        ports: [own.0, far.0],
        is_added: own.1.is_none(),
        is_shared: own.1.is_some_and(|port| port.shared),
        has_vlans: own.1.is_some_and(|port| port.vlans.is_some()),
    })
}

pub fn plan(
    document: &Document,
    kind: &str,
    at: Position,
    from: &ObjectId,
    ids: &mut Ids,
) -> Result<Transaction, Refusal> {
    // Un refus ne tire aucun identifiant.
    let mut draw = ids.clone();
    let new = add::device(document, kind, at, &mut draw)?;
    let from = device(document, from)?;
    let [own, far] = choose(document, from.1, &new)?;
    let ports = new.interfaces.len() + usize::from(matches!(own, PlugPort::New(_)));
    add::room(document, &[(Counted::Interfaces, ports)])?;
    let rank = document.devices().len();
    let cable = between(document, [from, (rank, &new)], [&own, &far], None, &mut draw)?;
    let mut all = add::arrive(document, vec![new], Vec::new(), Vec::new());
    all.patch.devices.splice(0..0, cable.patch.devices);
    all.patch.links = cable.patch.links;
    all.report.linked = cable.report.linked;
    *ids = draw;
    Ok(all)
}

/// Le port de chaque bout : ceux que proposerait le menu des ports, l'un d'après l'autre. Le neuf en prend toujours un des siens.
/// Aucun n'est dans un agrégat : le câble y entrerait sans que rien ne le dise.
fn choose(document: &Document, from: &Device, new: &Device) -> Result<[PlugPort; 2], Refusal> {
    let loose = |device: &Device| {
        let state = Usage::new(document, device, None);
        let mut own = device.clone();
        own.interfaces.retain(|port| state.bundle(&port.id).is_none());
        own
    };
    let (loose_from, loose_new) = (loose(from), loose(new));
    let propose = |device: &Device, other: Option<PortKind>| {
        let menu = menu_of(document, device, None, other, None, None);
        let ports = device.interfaces.iter();
        let mut proposed = ports.filter(|port| Some(&port.id) == menu.proposed.as_ref());
        let proposed = proposed.next().map(|port| (port.id.clone(), port.kind));
        (proposed, menu.new_kind)
    };
    let own = propose(&loose_from, None).0;
    let far = propose(&loose_new, own.as_ref().map(|(_, kind)| *kind)).0;
    let (far, far_kind) = far.ok_or(Refusal::NoPlug)?;
    let own = match own {
        // Le premier port libre ne va pas à ce type : un autre, plus loin, lui va peut-être.
        Some((port, kind)) if !go_together(kind, far_kind) => {
            let other = propose(&loose_from, Some(far_kind)).0;
            let other = other.filter(|(_, kind)| go_together(*kind, far_kind));
            PlugPort::Existing(other.map_or(port, |(port, _)| port))
        }
        Some((port, _)) => PlugPort::Existing(port),
        None => PlugPort::New(propose(&loose_from, Some(far_kind)).1),
    };
    if matches!(own, PlugPort::New(_)) && from.interfaces.len() >= kyf_model::MAX_INTERFACES {
        return Err(Refusal::TooMany {
            what: Counted::Interfaces,
            most: kyf_model::MAX_INTERFACES,
        });
    }
    Ok([own, PlugPort::Existing(far)])
}
