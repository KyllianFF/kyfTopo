//! Les câbles qui vont ensemble : un agrégat, des câbles parallèles à un ou à plusieurs réglages, un trunk à longue liste.

use kyf_model::{
    Aggregate, CableShape, Cabling, Color, Device, Document, End, Interface, LabelSettings, Link, Medium,
    ModelError, ObjectId, PortMode, PortVlans, Position, Speed, Vlan, VlanId, VlanList,
};

/// Un réglage : un accès dans ce VLAN, ou un trunk qui en porte plusieurs.
#[derive(Clone, Copy)]
enum Setting {
    Access(u16),
    Trunk(u16, &'static str),
}

impl Setting {
    fn vlans(self) -> PortVlans {
        match self {
            Self::Access(vlan) => PortVlans {
                mode: PortMode::Access,
                untagged: VlanId::new(vlan),
                tagged: None,
                voice: None,
            },
            Self::Trunk(native, tagged) => PortVlans {
                mode: PortMode::Trunk,
                untagged: VlanId::new(native),
                tagged: VlanList::parse(tagged),
                voice: None,
            },
        }
    }
}

const TRUNK: Setting = Setting::Trunk(99, "10,20,30");

#[derive(Default)]
struct Builder {
    devices: Vec<Device>,
    links: Vec<Link>,
    aggregates: Vec<Aggregate>,
}

impl Builder {
    /// Deux équipements et un câble par réglage. `bundle` : ils forment un agrégat.
    fn pair(&mut self, names: [&str; 2], places: [(f64, f64); 2], settings: &[Setting], bundle: bool) {
        let port = |rank: usize| ObjectId::new(format!("p{rank}"));
        for (side, (name, (x, y))) in names.into_iter().zip(places).enumerate() {
            let mut device = Device::new(ObjectId::new(name), "switch", name, Position { x, y });
            let ports = settings.iter().enumerate().map(|(rank, setting)| Interface {
                speed: Speed::from_mbits(10_000),
                vlans: Some(setting.vlans()),
                ..Interface::new(port(rank), format!("1/{}", rank + 1 + 24 * side))
            });
            device.interfaces = ports.collect();
            self.devices.push(device);
            if bundle {
                let id = ObjectId::new(format!("agrégat {name}"));
                let ports = (0..settings.len()).map(port).collect();
                let mut aggregate = Aggregate::new(id, ObjectId::new(name), "Po1", ports);
                aggregate.vlans = settings.first().map(|setting| setting.vlans());
                self.aggregates.push(aggregate);
            }
        }
        for rank in 0..settings.len() {
            let [a, b] = names.map(|name| End {
                device: ObjectId::new(name),
                interface: Some(port(rank)),
            });
            let id = ObjectId::new(format!("c{}", self.links.len()));
            self.links.push(Link::new(id, a, b, Medium::Copper));
        }
    }
}

/// Le schéma de ces câbles : une paire debout et une paire couchée de chaque sorte.
///
/// # Errors
/// Jamais en pratique : le document produit est cohérent.
pub fn build() -> Result<Document, ModelError> {
    const LONG: &str = "10,12,14,16,18,20,22,24,26,28,30,32,34,36,38,40,42,44,46,48,50,52,54,56,58,60,62,64,66,\
                        68,70,72,74,76,78,80,82,84,86,88";
    let several = [
        Setting::Access(10),
        Setting::Access(10),
        TRUNK,
        Setting::Access(30),
    ];
    let mut plan = Builder::default();
    plan.pair(["AG-1", "AG-2"], [(0.0, 0.0), (0.0, 330.0)], &[TRUNK; 4], true);
    plan.pair(
        ["AG-3", "AG-4"],
        [(-60.0, 470.0), (500.0, 470.0)],
        &[TRUNK; 4],
        true,
    );
    plan.pair(
        ["UN-1", "UN-2"],
        [(360.0, 0.0), (360.0, 330.0)],
        &[Setting::Access(20); 3],
        false,
    );
    plan.pair(
        ["UN-3", "UN-4"],
        [(680.0, 470.0), (1120.0, 470.0)],
        &[Setting::Access(20); 3],
        false,
    );
    plan.pair(
        ["DIV-1", "DIV-2"],
        [(720.0, 0.0), (720.0, 330.0)],
        &several,
        false,
    );
    plan.pair(
        ["DIV-3", "DIV-4"],
        [(-60.0, 640.0), (440.0, 640.0)],
        &several,
        false,
    );
    plan.pair(
        ["LONG-1", "LONG-2"],
        [(680.0, 640.0), (1120.0, 640.0)],
        &[Setting::Trunk(99, LONG)],
        false,
    );
    let vlans = [
        (10, "Postes", [0x1f, 0x62, 0xb0]),
        (20, "Serveurs", [0x6a, 0x3f, 0xb0]),
        (30, "Voix", [0xa3, 0x5a, 0x00]),
    ];
    let vlans = vlans.into_iter().filter_map(|(number, name, color)| {
        Some(Vlan {
            id: ObjectId::new(format!("v{number}")),
            number: VlanId::new(number)?,
            name: name.to_owned(),
            color: Some(Color(color)),
            details: None,
        })
    });
    let document = Document::new("Faisceaux", plan.devices, plan.links)?;
    Ok(document
        .with_aggregates(plan.aggregates)?
        .with_vlans(vlans.collect())?
        .with_labels(LabelSettings {
            bundle_speeds: true,
            ..LabelSettings::default()
        })
        .with_cabling(Cabling {
            shape: CableShape::Angled,
            combed: false,
        }))
}
