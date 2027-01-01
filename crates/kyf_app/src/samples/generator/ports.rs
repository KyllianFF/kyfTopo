//! Les interfaces du réseau inventé : leurs noms, leurs débits, leurs VLAN et leurs adresses, toutes privées.

use super::Builder;
use kyf_model::{Color, Interface, Medium, ObjectId, PortMode, PortVlans, Speed, Vlan, VlanId, VlanList};
use std::sync::Arc;

/// Le VLAN des postes, celui des serveurs, et ainsi de suite : numéro, nom, couleur.
const VLANS: [(u16, &str, [u8; 3]); 6] = [
    (10, "Postes", [0x1f, 0x62, 0xb0]),
    (20, "Serveurs", [0x6a, 0x3f, 0xb0]),
    (30, "Voix", [0xa3, 0x5a, 0x00]),
    (40, "Vidéo", [0x16, 0x7a, 0x5a]),
    (50, "Stockage", [0xc0, 0x39, 0x2b]),
    (MANAGEMENT, "Gestion", [0x4b, 0x55, 0x63]),
];
const MANAGEMENT: u16 = 99;

pub fn declared() -> Vec<Vlan> {
    let vlan = |(number, name, color): (u16, &str, [u8; 3])| {
        Some(Vlan {
            id: ObjectId::new(format!("v{number}")),
            number: VlanId::new(number)?,
            name: name.to_owned(),
            color: Some(Color(color)),
            details: None,
        })
    };
    VLANS.into_iter().filter_map(vlan).collect()
}

/// Ce qui relie, et qu'on administre par son adresse de gestion.
fn is_network(kind: &str) -> bool {
    kind.starts_with("switch") || matches!(kind, "routeur" | "pare-feu")
}

/// Le réseau de l'adresse d'un équipement. Internet n'en a pas.
fn network(kind: &str) -> Option<u16> {
    Some(match kind {
        "internet" => return None,
        "pc" | "portable" | "client-leger" | "imprimante" => 10,
        "serveur" | "proxmox" | "esxi" | "hote-docker" | "hyper-v" => 20,
        "telephone-ip" => 30,
        "camera-ip" => 40,
        "nas" | "sauvegarde" | "san" | "baie-stockage" | "bibliotheque-bandes" => 50,
        _ => MANAGEMENT,
    })
}

/// Les VLAN d'un câble entre deux équipements, les mêmes aux deux bouts.
pub fn vlans(a: &str, b: &str, medium: Medium) -> Option<PortVlans> {
    if !matches!(
        medium,
        Medium::Copper | Medium::SingleModeFiber | Medium::MultiModeFiber | Medium::Dac
    ) {
        return None;
    }
    let trunk = |tagged: &str| PortVlans {
        mode: PortMode::Trunk,
        untagged: VlanId::new(MANAGEMENT),
        tagged: VlanList::parse(tagged),
        voice: None,
    };
    let ends = [a, b];
    Some(match ends.into_iter().find(|kind| !is_network(kind)) {
        // Deux pare-feu se parlent hors des VLAN, et un routeur est au bord du réseau.
        None if ends == ["pare-feu", "pare-feu"] || ends.contains(&"routeur") => return None,
        None => trunk("10,20,30,40,50"),
        Some("proxmox" | "esxi" | "hyper-v") => trunk("20,50"),
        Some("point-acces") => trunk("10,30"),
        // Un ordinateur est derrière un téléphone : le second des deux.
        Some(kind) => PortVlans {
            mode: PortMode::Access,
            untagged: VlanId::new(network(if ends[0] == "telephone-ip" { b } else { kind })?),
            tagged: None,
            voice: None,
        },
    })
}

fn speed(medium: Medium) -> Option<Speed> {
    Speed::from_mbits(match medium {
        Medium::SingleModeFiber => 40_000,
        Medium::MultiModeFiber | Medium::Dac => 10_000,
        Medium::FibreChannel => 16_000,
        _ => 1_000,
    })
}

/// Le début du nom d'une interface, et son premier numéro.
fn naming(kind: &str, medium: Medium) -> (&'static str, usize) {
    match (kind, medium) {
        ("switch-stockage" | "san" | "baie-stockage" | "bibliotheque-bandes", _) => ("fc1/", 1),
        (_, Medium::FibreChannel) => ("hba", 0),
        (kind, medium) if kind.starts_with("switch") => match medium {
            Medium::Copper => ("Gi1/0/", 1),
            Medium::SingleModeFiber => ("Fo1/1/", 1),
            _ => ("Te1/1/", 1),
        },
        ("pare-feu", Medium::HighAvailability) => ("ha", 1),
        ("pare-feu", _) => ("port", 1),
        ("routeur", _) => ("Gi0/0/", 0),
        ("internet", _) => ("Accès ", 1),
        ("esxi", _) => ("vmnic", 0),
        ("nas" | "imprimante" | "telephone-ip" | "camera-ip" | "point-acces", _) => ("LAN", 1),
        _ => ("eth", 0),
    }
}

impl Builder {
    pub(super) fn kind(&self, device: &ObjectId) -> Arc<str> {
        let device = self.ranks.get(device).and_then(|rank| self.devices.get(*rank));
        device.map(|device| Arc::clone(&device.kind)).unwrap_or_default()
    }

    /// La prochaine adresse libre du réseau d'un équipement, dans le site en cours : `10.site.vlan.numéro`.
    pub(super) fn next_address(&mut self, kind: &str) -> Option<String> {
        let network = network(kind)?;
        let host = self.hosts.entry((self.site, network)).or_default();
        *host += 1;
        Some(format!("10.{}.{network}.{host}/24", self.site % 256))
    }

    /// Une interface de plus. L'adresse d'un équipement d'extrémité est celle de sa première.
    pub(super) fn port(
        &mut self,
        device: &ObjectId,
        medium: Medium,
        vlans: Option<PortVlans>,
    ) -> Option<ObjectId> {
        let device = self.devices.get_mut(*self.ranks.get(device)?)?;
        let (prefix, first) = naming(&device.kind, medium);
        let same = device
            .interfaces
            .iter()
            .filter(|port| port.name.starts_with(prefix));
        let name = format!("{prefix}{}", first + same.count());
        let id = ObjectId::new(format!("i{}", device.interfaces.len()));
        let address = if device.interfaces.is_empty() && !is_network(&device.kind) {
            device.address.take()
        } else {
            None
        };
        device.interfaces.push(Interface {
            speed: speed(medium),
            vlans,
            address,
            ..Interface::new(id.clone(), name)
        });
        Some(id)
    }
}
