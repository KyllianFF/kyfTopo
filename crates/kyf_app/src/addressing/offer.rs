//! Ce que devient, au clic, une adresse proposée un peu plus tôt : le schéma a pu changer entre-temps.

use super::{Addressing, Range, Subnet, read};
use kyf_model::{ObjectId, VlanId};
use std::net::IpAddr;

/// Une adresse proposée, et la plage d'où elle vient.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Offer {
    /// L'adresse.
    pub address: IpAddr,
    /// Les bouts de la plage.
    pub subnet: Subnet,
    /// Le VLAN qui la déclare.
    pub vlan: Option<VlanId>,
}

impl Offer {
    /// Cette adresse, de cette plage.
    pub fn new(range: &Range, address: IpAddr) -> Self {
        Self {
            address,
            subnet: range.subnet,
            vlan: range.vlan.as_ref().map(|own| own.number),
        }
    }
}

/// Ce que vaut encore une proposition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing {
    /// Elle tient : l'adresse peut se donner.
    Holds,
    /// L'adresse est prise, ou n'est plus sûre.
    Taken,
    /// L'adresse est déjà dans ce champ.
    Here,
    /// L'équipement n'en a plus besoin, ou une autre se propose.
    Gone,
}

impl Addressing {
    /// Ce que vaut encore cette proposition, pour cet équipement ou ce port. Elle se refait par [`Addressing::spare`] : même plage, même
    /// adresse. L'adresse de gestion est souvent celle d'un port : notée entre-temps sur l'autre champ du même équipement, elle se donne encore.
    pub fn standing(&self, offer: &Offer, device: &ObjectId, port: Option<&ObjectId>) -> Standing {
        if !self.gives(offer.address, device, port) {
            return Standing::Taken;
        }
        let own = self.document.device(device);
        let text = own.and_then(|own| match port {
            Some(port) => {
                let mut all = own.interfaces.iter();
                all.find(|own| own.id == *port)?.address.as_deref()
            }
            None => own.address.as_deref(),
        });
        let written = text.and_then(|text| read(text.trim()).ok());
        if written.is_some_and(|own| own.address == offer.address) {
            return Standing::Here;
        }
        let again = self.spare(device, port);
        let again = again.and_then(|(rank, address)| Some(Offer::new(self.ranges.get(rank)?, address)));
        let holds = again.is_some_and(|again| {
            let is_own = self.taken(offer.address).is_some();
            (again.subnet, again.vlan) == (offer.subnet, offer.vlan)
                && (again.address == offer.address || is_own)
        });
        if holds { Standing::Holds } else { Standing::Gone }
    }
}
