//! Un réglage enregistré se relit tel quel, et ce que nous ne connaissons pas reste.

use crate::{id, play};
use kyf_app::details::Field;
use kyf_app::files;
use kyf_app::session::{Refused, Session};
use kyf_edit::{Command, DeviceSetting, LinkSetting, PortSetting, ViewSetting, VlanSetting};
use kyf_model::{CableShape, Color, DeviceSize, LabelSettings, PortMode, Speed, VlanId, VlanLabels};

const WITNESS: &[u8] = include_bytes!("../../../../testdata/format/format-1.kyftopo");
const WORDS: &[u8] = include_bytes!("../../../../testdata/format/mots-inconnus.kyftopo");
const NEWER: &[u8] = include_bytes!("../../../../testdata/format/plus-recent.kyftopo");

/// Rien ne s'écrit que les noms.
const NOTHING: LabelSettings = LabelSettings {
    ports: false,
    vlans: VlanLabels::Hidden,
    addresses: false,
    bundle_speeds: false,
    compact: true,
};

fn save(session: &Session) -> Vec<u8> {
    session.saving().bytes(None).unwrap()
}

fn reopen(bytes: &[u8]) -> Session {
    files::open(bytes).unwrap().session
}

/// Combien de fois le fichier garde ce mot inconnu.
fn count(session: &Session, word: &str) -> usize {
    let kept = kyf_format::read(&save(session)).unwrap().kept;
    format!("{kept:?}").matches(word).count()
}

fn typed(field: &Field, object: &str, text: &str) -> Command {
    field.command(&id(object), text).unwrap()
}

fn ports(ports: &str, setting: PortSetting) -> Command {
    Command::SetPorts {
        device: id("d0"),
        ports: ports.split_whitespace().map(id).collect(),
        setting,
    }
}

fn vlans(name: &str, setting: VlanSetting) -> Command {
    ports(name, PortSetting::Vlans(setting))
}

/// Un réglage de chaque sorte, sur le témoin du format 1.
fn settings() -> Vec<Command> {
    let device = |setting| Command::SetDevice {
        objects: vec![id("d0"), id("d1")],
        setting,
    };
    let link = |setting| Command::SetLink {
        objects: vec![id("l12"), id("l7")],
        setting,
    };
    vec![
        device(DeviceSetting::Size(DeviceSize::Large)),
        device(DeviceSetting::Locked(true)),
        typed(&Field::Name, "d1", "é👨\u{200d}👩\u{200d}👧 \"\\ <b>"),
        typed(&Field::Address, "d1", "e\u{301}\u{202e}  fin"),
        typed(&Field::Address, "d1", ""),
        typed(&Field::PortAddress(id("i3")), "d0", &"é".repeat(80)),
        typed(&Field::PortAddress(id("i0")), "d0", " "),
        Command::MoveAddress {
            device: id("d0"),
            from: Some(id("i3")),
            to: None,
        },
        Command::RenamePort {
            device: id("d0"),
            port: id("i0"),
            name: " Gi 1/0/1\t".to_owned(),
        },
        ports("i0 i3", PortSetting::Speed(Speed::from_mbits(Speed::MAX))),
        ports("i0 i3", PortSetting::Speed(None)),
        ports("i0 i3", PortSetting::Disabled(false)),
        ports("i0 i1 i2", PortSetting::Disabled(true)),
        // `i0` est dans un agrégat qui a ses VLAN.
        vlans(
            "i0 i3",
            VlanSetting::Tagged(kyf_model::VlanList::parse("4094;1 2-3")),
        ),
        vlans("i0 i3", VlanSetting::Mode(PortMode::Access)),
        // Un port en accès, sans aucun VLAN : pas la même chose que rien.
        vlans("i3", VlanSetting::Tagged(None)),
        vlans("i3", VlanSetting::Unset),
        vlans("i2", VlanSetting::Access(VlanId::new(4094))),
        link(LinkSetting::Speed(Speed::from_mbits(1))),
        link(LinkSetting::OwnShape(Some(CableShape::Angled))),
        link(LinkSetting::OwnShape(None)),
        link(LinkSetting::Speed(None)),
        typed(
            &Field::NewVlan(VlanId::new(4094).unwrap(), Some(Color([0xc0, 0x39, 0x2b]))),
            "d0",
            "Vidéo",
        ),
        Command::SetView(ViewSetting::Shape(CableShape::Straight)),
        Command::SetView(ViewSetting::Labels(NOTHING)),
        Command::SetView(ViewSetting::Labels(LabelSettings::default())),
    ]
}

/// Un port de plus, puis un de moins : le fichier se relit, et ce qu'il disait d'inconnu d'un port retiré revient avec lui.
#[test]
fn un_port_ajoute_ou_retire_se_relit_et_s_annule() {
    let mut session = reopen(WITNESS);
    let first = save(&session);
    let device = id("d0");
    let add = Command::AddPort {
        device: device.clone(),
    };
    let new = session.play(&add).unwrap().unwrap().port.unwrap();
    let with = save(&session);
    assert_eq!(reopen(&with).document(), session.document());
    let document = session.document().clone();
    let ports = document.device(&device).unwrap().interfaces.iter();
    let free: Vec<_> = ports
        .filter(|port| kyf_edit::port_use(&document, &device, port).is_none())
        .map(|port| port.id.clone())
        .collect();
    assert!(free.contains(&new) && free.len() > 1, "{free:?}");
    for port in &free {
        let remove = Command::RemovePort {
            device: device.clone(),
            port: port.clone(),
        };
        play(&mut session, &remove);
        assert_eq!(reopen(&save(&session)).document(), session.document(), "{port}");
    }
    for _ in &free {
        assert!(session.undo().unwrap());
    }
    assert!(save(&session) == with);
    assert!(session.undo().unwrap() && save(&session) == first);
}

#[test]
fn chaque_reglage_se_relit_a_l_identique_et_garde_l_inconnu() {
    let first = save(&reopen(WITNESS));
    let unknown = ["mac", "rack", "length", "hash", "tension", "zones"];
    let mut session = reopen(WITNESS);
    let kept = unknown.map(|word| count(&session, word));
    assert!(kept.iter().all(|count| *count > 0), "{kept:?}");
    let mut steps = vec![first.clone()];
    for command in settings() {
        play(&mut session, &command);
        let bytes = save(&session);
        let again = reopen(&bytes);
        assert_eq!(again.document(), session.document(), "{command:?}");
        // Relu, il ne reste rien à changer.
        let mut again = again;
        assert_eq!(again.play(&command), Ok(None), "{command:?}");
        assert!(save(&again) == bytes);
        assert_eq!(unknown.map(|word| count(&session, word)), kept, "{command:?}");
        steps.push(bytes);
    }
    let last = steps.pop().unwrap();
    while let Some(before) = steps.pop() {
        assert!(session.undo().unwrap());
        assert!(save(&session) == before);
    }
    assert!(!session.undo().unwrap() && save(&session) == first);
    while session.redo().unwrap() {}
    assert!(save(&session) == last);
}

#[test]
fn un_mot_inconnu_part_avec_le_choix_et_revient_en_annulant() {
    let first = save(&reopen(WORDS));
    let size = |size| Command::SetDevice {
        objects: vec![id("a")],
        setting: DeviceSetting::Size(size),
    };
    let own = |setting| Command::SetPorts {
        device: id("a"),
        ports: vec![id("i")],
        setting: PortSetting::Vlans(setting),
    };
    // Le port `i` est dans un agrégat qui a ses VLAN : c'est le mot de l'agrégat qui part, celui du port reste.
    for (word, command) in [
        ("huge", size(DeviceSize::Large)),
        ("\"auto\"", own(VlanSetting::Mode(PortMode::Trunk))),
        ("\"auto\"", own(VlanSetting::Unset)),
        (
            "spiral",
            Command::SetLink {
                objects: vec![id("l")],
                setting: LinkSetting::OwnShape(Some(CableShape::Straight)),
            },
        ),
        ("spline", Command::SetView(ViewSetting::Shape(CableShape::Curved))),
        ("colors", Command::SetView(ViewSetting::Labels(NOTHING))),
    ] {
        let mut session = reopen(WORDS);
        let words = [word.trim_matches('"'), "dynamic", "ghost"];
        assert_eq!(words.map(|word| count(&session, word)), [1, 1, 1], "{word}");
        play(&mut session, &command);
        assert_eq!(words.map(|word| count(&session, word)), [0, 1, 1], "{word}");
        assert_eq!(reopen(&save(&session)).document(), session.document());
        assert!(session.undo().unwrap());
        assert!(save(&session) == first, "{word}");
    }
    // Passer par un autre choix, puis revenir à la valeur habituelle : le mot ne revient pas avec elle.
    let shape = |shape| Command::SetView(ViewSetting::Shape(shape));
    let labels = |labels| Command::SetView(ViewSetting::Labels(labels));
    for (word, [other, usual]) in [
        ("spline", [CableShape::Curved, CableShape::Straight].map(shape)),
        ("colors", [NOTHING, LabelSettings::default()].map(labels)),
    ] {
        let mut session = reopen(WORDS);
        let start = session.document().clone();
        play(&mut session, &other);
        play(&mut session, &usual);
        assert_eq!(*session.document(), start, "{word}");
        assert_eq!(count(&session, word), 0, "{word}");
        assert!(session.undo().unwrap() && session.undo().unwrap());
        assert!(save(&session) == first, "{word}");
    }
    // Un mot inconnu se lit comme la valeur habituelle : la choisir ne change rien, et le mot reste.
    let mut session = reopen(WORDS);
    assert_eq!(session.play(&size(DeviceSize::Normal)), Ok(None));
    assert_eq!(count(&session, "huge"), 1);
}

#[test]
fn le_mot_inconnu_d_un_port_part_aussi_quand_il_a_ses_vlan() {
    let mut session = reopen(WORDS);
    // Sans l'agrégat, les VLAN sont ceux du port.
    let mut aggregates = session.document().aggregates().to_vec();
    aggregates.clear();
    let document = session.document().clone().with_aggregates(aggregates).unwrap();
    let command = Command::SetPorts {
        device: id("a"),
        ports: vec![id("i")],
        setting: PortSetting::Vlans(VlanSetting::Mode(PortMode::Trunk)),
    };
    let plan = kyf_edit::plan(&document, &command, &mut kyf_edit::Ids::seeded(1)).unwrap();
    let mut kept = kyf_format::read(WORDS).unwrap().kept;
    let words = kept.replaced_by(&plan.patch);
    assert!(format!("{words:?}").contains("dynamic"));
    kept.forget(&words);
    assert!(!format!("{kept:?}").contains("dynamic"));
    kept.give_back(&words);
    assert_eq!(kept, kyf_format::read(WORDS).unwrap().kept);
    assert!(!session.undo().unwrap());
}

#[test]
fn un_schema_en_lecture_seule_refuse_chaque_reglage() {
    let mut session = reopen(NEWER);
    let before = session.document().clone();
    let all = settings();
    assert!(all.len() > 20);
    for command in all {
        assert_eq!(session.play(&command), Err(Refused::ReadOnly), "{command:?}");
    }
    assert_eq!(session.document(), &before);
    assert!(!session.can_undo() && !session.is_changed());
}
