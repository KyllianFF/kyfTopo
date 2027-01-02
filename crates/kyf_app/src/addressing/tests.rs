use super::*;
use kyf_model::{
    Device, DeviceDetails, Link, Medium, PortDetails, PortMode, PortVlans, Position, Vlan, VlanDetails,
    VlanList,
};

mod chance;
mod doubtful;
mod lines;
mod reading;
mod speed;

fn id(text: &str) -> ObjectId {
    ObjectId::new(text)
}

fn number(number: u16) -> VlanId {
    VlanId::new(number).unwrap()
}

fn device(kind: &str, name: &str, address: &str) -> Device {
    let mut device = Device::new(id(name), kind, name, Position::default());
    device.address = Some(address.to_owned()).filter(|address| !address.is_empty());
    device
}

fn pc(name: &str, address: &str) -> Device {
    device("pc", name, address)
}

/// Le même, qui note cette passerelle.
fn through(mut device: Device, gateway: &str) -> Device {
    device.details = Some(Arc::new(DeviceDetails {
        gateway: gateway.to_owned(),
        ..DeviceDetails::default()
    }));
    device
}

/// Avec une interface de plus, dont l'identifiant est le nom.
fn with_port(mut device: Device, name: &str, nature: PortNature, address: &str) -> Device {
    device.interfaces.push(Interface {
        nature,
        address: Some(address.to_owned()).filter(|address| !address.is_empty()),
        ..Interface::new(id(name), name)
    });
    device
}

/// Met la dernière interface dans ce VLAN, non tagué.
fn within(mut device: Device, vlan: u16) -> Device {
    device.interfaces.last_mut().unwrap().vlans = Some(PortVlans {
        mode: PortMode::Access,
        untagged: Some(number(vlan)),
        ..PortVlans::default()
    });
    device
}

fn vlan(own: u16, name: &str, subnets: &[&str]) -> Vlan {
    let details = VlanDetails {
        subnets: subnets.iter().map(|text| (*text).to_owned()).collect(),
        ..VlanDetails::default()
    };
    Vlan {
        details: (!subnets.is_empty()).then_some(Arc::new(details)),
        ..Vlan::new(id(&format!("v{own}-{}", name.len())), number(own), name)
    }
}

/// Un câble. « PC-1:eth0 » désigne une interface.
fn cable(a: &str, b: &str) -> Link {
    let end = |text: &str| kyf_model::End {
        device: id(text.split(':').next().unwrap()),
        interface: text.split_once(':').map(|(_, port)| id(port)),
    };
    let mut link = Link::new(id(&format!("{a}>{b}")), id("a"), id("b"), Medium::Copper);
    (link.a, link.b) = (end(a), end(b));
    link
}

fn document(devices: Vec<Device>, links: Vec<Link>, vlans: Vec<Vlan>) -> Arc<Document> {
    let document = Document::new("Essai", devices, links).unwrap();
    Arc::new(document.with_vlans(vlans).unwrap())
}

fn own(devices: Vec<Device>, vlans: Vec<Vlan>) -> Addressing {
    Addressing::new(&document(devices, Vec::new(), vlans))
}

fn ip(text: &str) -> IpAddr {
    text.parse().unwrap()
}

/// La plage qui s'écrit ainsi.
#[track_caller]
fn range<'a>(own: &'a Addressing, text: &str) -> &'a Range {
    let found = own.ranges.iter().find(|one| one.subnet.to_string() == text);
    found.unwrap_or_else(|| panic!("{text} n'y est pas"))
}

/// Ses adresses prises, puis ses trous.
fn told(range: &Range) -> (Vec<String>, Vec<String>) {
    let taken = range.content.taken.iter().map(|one| one.address.to_string());
    let gap = |(first, last): &Gap| {
        if first == last {
            first.to_string()
        } else {
            format!("{first} à {last}")
        }
    };
    (taken.collect(), range.content.gaps.iter().map(gap).collect())
}
