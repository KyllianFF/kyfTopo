use super::super::{Field, FieldError, cable, port_details, port_list};
use super::*;
use kyf_edit::{Command, Ids, PortSetting, VlanSetting};
use kyf_model::{End, Interface, Medium, Position, Vlan};

fn vlan(number: u16) -> Option<VlanId> {
    VlanId::new(number)
}

fn id(text: &str) -> ObjectId {
    ObjectId::new(text)
}

fn device(name: &str, kind: &str, ports: &[&str]) -> Device {
    Device {
        interfaces: ports.iter().map(|port| Interface::new(id(port), *port)).collect(),
        ..Device::new(id(name), kind, name, Position { x: 0.0, y: 0.0 })
    }
}

fn link(name: &str, [a, b]: [(&str, &str); 2]) -> Link {
    let end = |(device, port): (&str, &str)| End {
        device: id(device),
        interface: Some(id(port)),
    };
    Link::new(id(name), end(a), end(b), Medium::Copper)
}

/// Un switch et un poste, un switch et un autre switch.
fn office() -> Document {
    let vlans = [(10, "Bureaux"), (30, "Téléphonie"), (40, "Caisses")];
    let vlans = vlans.map(|(number, name)| Vlan::new(id(name), vlan(number).unwrap(), name));
    let devices = vec![
        device("SW-Etage2", "switch", &["1", "2", "3", "4"]),
        device("SW-Coeur", "switch", &["1", "2"]),
        device("PC-Accueil", "poste", &["eth0"]),
    ];
    let links = vec![
        link("poste", [("SW-Etage2", "1"), ("PC-Accueil", "eth0")]),
        link("tronc", [("SW-Etage2", "4"), ("SW-Coeur", "1")]),
    ];
    let document = Document::new("Essai", devices, links).unwrap();
    let mut document = document.with_vlans(vlans.to_vec()).unwrap();
    for number in ["1", "2"] {
        access(&mut document, "SW-Etage2", number, 10);
    }
    document
}

fn play(document: &mut Document, command: &Command) {
    let step = kyf_edit::plan(document, command, &mut Ids::seeded(7)).unwrap();
    *document = document.apply(&step.patch).unwrap();
}

fn access(document: &mut Document, device: &str, port: &str, number: u16) {
    let setting = PortSetting::Vlans(VlanSetting::Access(vlan(number)));
    let command = Command::SetPorts {
        device: id(device),
        ports: vec![id(port)],
        setting,
    };
    play(document, &command);
}

fn write(document: &mut Document, object: &str, field: &Field, text: &str) {
    play(document, &field.command(&id(object), text).unwrap());
}

/// Le champ d'un port, sa liste et ce qu'il dit.
#[test]
fn un_port_d_acces_montre_sa_voix() {
    let mut document = office();
    write(&mut document, "SW-Etage2", &Field::PortVoice(id("1")), " 30 ");
    let own = |document: &Document| port_details(document, &id("SW-Etage2"), &id("1")).unwrap();
    let now = own(&document);
    assert_eq!((&*now.untagged, &*now.voice), ("10", "30"));
    let names: Vec<&str> = now.names.iter().map(|one| &*one.text).collect();
    assert_eq!(names, ["10 Bureaux", "30 Téléphonie, voix"]);
    assert_eq!((now.voice_doubt, now.voice_kept, now.unknown), (None, None, None));
    let list = port_list(&document, &id("SW-Etage2"));
    let line = list.lines.iter().find(|line| line.name == "1").unwrap();
    assert_eq!(line.vlans, "U 10 · voix 30");
    assert!(line.matches("vlan 30") && line.matches("30") && !line.matches("vlan 31"));

    write(&mut document, "SW-Etage2", &Field::PortVoice(id("1")), "10");
    let doubt = own(&document).voice_doubt.unwrap();
    assert_eq!(
        doubt,
        "Le même que le VLAN du port : le téléphone et le poste ne seraient plus séparés."
    );
    // Un VLAN que personne ne déclare se propose à la déclaration, comme ailleurs.
    write(&mut document, "SW-Etage2", &Field::PortVoice(id("1")), "99");
    assert_eq!(own(&document).unknown.unwrap().first, vlan(99).unwrap());
    let trunk = Command::SetPorts {
        device: id("SW-Etage2"),
        ports: vec![id("1")],
        setting: PortSetting::Vlans(VlanSetting::Mode(PortMode::Trunk)),
    };
    play(&mut document, &trunk);
    assert_eq!(
        own(&document).voice_kept.unwrap(),
        "VLAN voix 99 gardé, sans effet en trunk. Il revient avec « Accès »."
    );
    assert_eq!(own(&document).unknown, None);
}

/// Un seul numéro, ou « Aucun ».
#[test]
fn le_champ_ne_prend_qu_un_numero() {
    for list in ["30,40", "30 40", "30-40", "30;40"] {
        assert_eq!(read(list), Err(FieldError::OnlyOneVlan), "{list}");
    }
    assert_eq!(FieldError::OnlyOneVlan.to_string(), "Un seul numéro ici.");
    assert_eq!(
        read("4095").unwrap_err().to_string(),
        "4095 : un VLAN va de 1 à 4094."
    );
    assert_eq!(
        read("voix").unwrap_err().to_string(),
        "« voix » n'est pas un numéro de VLAN."
    );
    for none in ["", "  ", "aucun", "Aucun"] {
        assert_eq!(read(none), Ok(None), "{none}");
    }
    assert_eq!(choice(" "), Ok(VlanChoice::Kept));
    assert_eq!(choice("Aucun"), Ok(VlanChoice::Is(None)));
}

/// Plusieurs ports : ce qui est vide reste.
#[test]
fn deux_champs_reglent_plusieurs_ports() {
    let mut document = office();
    let ports: Arc<[ObjectId]> = ["1", "2", "3"].map(id).to_vec().into();
    let both = |voice: &str| Field::PortsAccess(Arc::clone(&ports)).with_voice(voice);
    assert_eq!(both(" "), Field::PortsAccess(Arc::clone(&ports)));
    assert!(both("").erases("") && !both("30").erases(""));
    let values = |document: &Document| {
        ["1", "2", "3"].map(|port| {
            let own = port_details(document, &id("SW-Etage2"), &id(port)).unwrap();
            format!("{} {}", own.untagged, own.voice)
        })
    };
    write(&mut document, "SW-Etage2", &both("30"), "");
    assert_eq!(values(&document), ["10 30", "10 30", " 30"]);
    write(&mut document, "SW-Etage2", &both(""), "40");
    assert_eq!(values(&document), ["40 30", "40 30", "40 30"]);
    write(&mut document, "SW-Etage2", &both("Aucun"), "10");
    assert_eq!(values(&document), ["10 ", "10 ", "10 "]);
}

/// Il s'écrit côté switch ; entre deux switchs, sur les deux ; sans switch en accès, il n'y a pas de champ.
#[test]
fn un_cable_dit_de_quel_cote_se_regle_la_voix() {
    let mut document = office();
    let own = |document: &Document, link: &str| cable(document, &id(link)).unwrap().voice;
    let voice = own(&document, "poste").unwrap();
    assert_eq!(voice.ends.len(), 1);
    assert_eq!(
        voice.side.as_deref(),
        Some("Le VLAN voix se règle sur SW-Etage2, côté switch.")
    );
    write(&mut document, "poste", &Field::Voice(voice.ends), "30");
    assert_eq!(own(&document, "poste").unwrap().value, Shared::Same(vlan(30)));
    let far = document.device(&id("PC-Accueil")).unwrap();
    assert_eq!(far.interfaces[0].vlans, None);

    assert_eq!(own(&document, "tronc"), None);
    access(&mut document, "SW-Etage2", "4", 10);
    access(&mut document, "SW-Coeur", "1", 10);
    let voice = own(&document, "tronc").unwrap();
    assert_eq!((voice.ends.len(), &voice.side), (2, &None));
    write(&mut document, "SW-Coeur", &Field::PortVoice(id("1")), "40");
    let doubt = own(&document, "tronc").unwrap().doubt;
    assert_eq!(doubt.as_deref(), Some("VLAN voix, différents : aucun et 40."));
    write(&mut document, "tronc", &Field::Voice(voice.ends), "30");
    assert_eq!(own(&document, "tronc").unwrap().value, Shared::Same(vlan(30)));
}

/// D'abord ceux qui servent déjà à la voix, « Aucun » toujours au bout.
#[test]
fn la_liste_propose_d_abord_ce_qui_sert_deja() {
    let mut document = office();
    for port in ["1", "2"] {
        write(&mut document, "SW-Etage2", &Field::PortVoice(id(port)), "30");
    }
    access(&mut document, "SW-Coeur", "2", 10);
    write(&mut document, "SW-Coeur", &Field::PortVoice(id("2")), "77");
    let all = voices(&document);
    let shown: Vec<(&str, &str)> = all.iter().map(|one| (&*one.name, &*one.times)).collect();
    let expected = [
        ("30 Téléphonie", "déjà sur 2 ports"),
        ("77", "déjà sur 1 port"),
        ("10 Bureaux", ""),
        ("40 Caisses", ""),
        ("Aucun", ""),
    ];
    assert_eq!(shown, expected);
    let found = |typed: &str| {
        let found = proposed_voices(&all, typed);
        found.iter().map(|one| one.value.clone()).collect::<Vec<_>>()
    };
    assert_eq!(found("").len(), 5);
    assert_eq!(found("tel"), ["30"]);
    assert_eq!(found("3"), ["30"]);
    assert!(found("30").is_empty());
    assert_eq!(
        voices_said(5, all.first()),
        "5 choix, 30 Téléphonie, déjà sur 2 ports"
    );
    let place = voice_place(&document, vlan(30).unwrap()).unwrap();
    assert_eq!(place.concat(), "VLAN voix de 2 ports d'accès, sur SW-Etage2.");
    assert_eq!(place[1], "2 ports");
    assert_eq!(voice_place(&document, vlan(10).unwrap()), None);
}
