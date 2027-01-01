//! Des schémas au hasard, avec des noms qui voudraient sortir de leur attribut.

use super::*;

pub const MEDIA: [Medium; 14] = [
    Medium::Copper,
    Medium::SingleModeFiber,
    Medium::MultiModeFiber,
    Medium::Dac,
    Medium::Aoc,
    Medium::Radio,
    Medium::Cellular,
    Medium::FibreChannel,
    Medium::Usb,
    Medium::Console,
    Medium::Virtual,
    Medium::Wan,
    Medium::HighAvailability,
    Medium::Custom,
];

/// Un tirage simple, toujours le même pour une même graine.
pub struct Random(u64);

impl Random {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }

    pub fn below(&mut self, count: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((mixed ^ (mixed >> 31)) % count as u64) as usize
    }

    pub fn chance(&mut self, out_of: usize) -> bool {
        self.below(out_of) == 0
    }

    pub fn one<T: Copy>(&mut self, among: &[T]) -> T {
        among[self.below(among.len())]
    }

    fn maybe<T: Copy>(&mut self, among: &[T]) -> Option<T> {
        (!self.chance(3)).then(|| self.one(among))
    }

    /// Un texte qui n'arrive qu'une fois : `rank` y est.
    fn text(&mut self, rank: usize) -> String {
        let odd = [
            "SW-",
            "</b></object>",
            "\"/><script>x</script>",
            "a;image=x;b",
            "%nom%",
            "&amp;#x41;",
            "10.0.0.",
            "VLAN ",
            "Trunk 10 ",
            "é\u{301}  À",
            "\t\n",
            "👩‍💻",
            "Gi1/0/",
            "<br>",
            "]]>",
            "Fibre 10G ",
            "&",
            "'",
            "=",
            "natif ",
        ];
        format!(
            "{}{rank}{}",
            self.one(&odd),
            if self.chance(3) { self.one(&odd) } else { "" }
        )
    }

    fn place(&mut self, far: usize) -> Position {
        let mut one = || self.below(far) as f64 * 0.37 - far as f64 * 0.18;
        Position { x: one(), y: one() }
    }

    fn vlan(&mut self) -> VlanId {
        VlanId::new(1 + self.below(4_094) as u16).unwrap()
    }

    fn vlans(&mut self) -> PortVlans {
        let tagged: Vec<String> = (0..self.below(4))
            .map(|_| {
                let first = self.vlan().number();
                let last = (first + self.below(20) as u16).min(VlanId::MAX);
                format!("{first}-{last}")
            })
            .collect();
        PortVlans {
            mode: self.one(&[PortMode::Access, PortMode::Trunk, PortMode::Hybrid]),
            untagged: self.chance(2).then(|| self.vlan()),
            tagged: VlanList::parse(&tagged.join(",")),
            voice: None,
        }
    }

    fn device(&mut self, rank: usize) -> Device {
        let far = self.one(&[600, 6_000, 100_000]);
        let place = self.place(far);
        let kind = self.one(&[
            "switch", "routeur", "pare-feu", "serveur", "internet", "zut", "poste",
        ]);
        let name = if self.chance(12) {
            " \t".to_owned()
        } else {
            self.text(rank)
        };
        let mut device = Device::new(id(&format!("dev{rank}")), kind, name, place);
        device.size = self.one(&[DeviceSize::Small, DeviceSize::Normal, DeviceSize::Large]);
        device.locked = self.chance(5);
        if self.chance(2) {
            let address = self.text(rank);
            device.address = Some(self.one(&["10.0.0.1/24", "DHCP", "fe80::1", &address]).to_owned());
        }
        for port in 0..self.below(5) {
            let mut one = Interface::new(id(&format!("p{port}")), self.text(port));
            one.speed = self
                .maybe(&[100, 1_000, 2_500, 100_000])
                .and_then(Speed::from_mbits);
            one.vlans = self.chance(2).then(|| self.vlans());
            one.address = self.chance(4).then(|| "192.168.7.9/24".to_owned());
            device.interfaces.push(one);
        }
        device
    }

    fn end(&mut self, devices: &[Device]) -> End {
        let device = &devices[self.below(devices.len())];
        let ports: Vec<&ObjectId> = device.interfaces.iter().map(|port| &port.id).collect();
        End {
            device: device.id.clone(),
            interface: (!ports.is_empty() && !self.chance(4)).then(|| self.one(&ports).clone()),
        }
    }

    pub fn document(&mut self) -> Document {
        let devices: Vec<Device> = (0..1 + self.below(12)).map(|rank| self.device(rank)).collect();
        let shapes = [CableShape::Straight, CableShape::Angled, CableShape::Curved];
        let mut links = Vec::new();
        for rank in 0..self.below(25) {
            let (a, b) = (self.end(&devices), self.end(&devices));
            let mut link = Link::new(id(&format!("link{rank}")), a, b, self.one(&MEDIA));
            link.style = if self.chance(4) {
                Some(self.one(&[LineStyle::Dashed, LineStyle::Dotted]))
            } else {
                None
            };
            link.shape = self.maybe(&shapes);
            if self.chance(3) {
                link.waypoints = (0..1 + self.below(5)).map(|_| self.place(3_000)).collect();
            }
            if link.a.device == link.b.device {
                // Un tour qui reste sous son équipement ne se voit pas.
                let own = devices
                    .iter()
                    .find(|device| device.id == link.a.device)
                    .unwrap()
                    .position;
                link.waypoints
                    .retain(|point| (point.x - own.x).hypot(point.y - own.y) > 200.0);
            }
            link.landing = self.maybe(&[Landing::Horizontal(12.5), Landing::Vertical(-80.0)]);
            link.bend = self.maybe(&[-120.0, 0.0, 33.3]);
            link.speed = self.maybe(&[10, 10_000, 400_000]).and_then(Speed::from_mbits);
            link.shows_ports = self.maybe(&[true, false]);
            links.push(link);
        }
        let groups = devices.iter().filter(|device| device.interfaces.len() > 2);
        let groups: Vec<Aggregate> = groups
            .map(|device| {
                let members = device.interfaces.iter().take(2).map(|port| port.id.clone());
                let name = format!("group{}", device.id.as_str());
                let mut group = Aggregate::new(id(&name), device.id.clone(), "Po1", members.collect());
                group.vlans = self.chance(2).then(|| self.vlans());
                group
            })
            .collect();
        let vlans = (0..self.below(8)).map(|rank| Vlan {
            id: id(&format!("vlan{rank}")),
            number: self.vlan(),
            name: if self.chance(6) {
                String::new()
            } else {
                self.text(rank)
            },
            color: self.maybe(&[Color([1, 2, 3]), Color([200, 30, 90])]),
            details: None,
        });
        let vlans = vlans.collect();
        let title = self.text(0);
        Document::new(title, devices, links)
            .unwrap()
            .with_aggregates(groups)
            .unwrap()
            .with_vlans(vlans)
            .unwrap()
            .with_cabling(Cabling {
                shape: self.one(&shapes),
                combed: self.chance(2),
            })
            .with_labels(LabelSettings {
                ports: !self.chance(4),
                vlans: self.one(&[
                    VlanLabels::Hidden,
                    VlanLabels::Modes,
                    VlanLabels::All,
                    VlanLabels::All,
                ]),
                addresses: !self.chance(4),
                bundle_speeds: self.chance(2),
                compact: self.chance(6),
            })
    }
}
