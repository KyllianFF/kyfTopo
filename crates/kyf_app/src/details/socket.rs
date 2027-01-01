//! Ce qui est une prise sur l'appareil, et ce qui n'est qu'un réglage : un VLAN, une boucle, un tunnel, un agrégat, une sous-interface.
//!
//! Dans le doute, c'est une prise : un vrai port ne se cache jamais. Un nom ne compte donc que s'il est entier, suivi d'un numéro et de rien
//! d'autre. « Vlan10 » n'est pas une prise ; « Vlan10 vers le bureau », peut-être.

use kyf_model::{Interface, PortKind, PortNature, fold, one_line};
use std::collections::HashSet;

/// Ce qui n'a pas de prise, avant son numéro. Chez Cisco, Juniper, HPE et Aruba, MikroTik et Fortinet, en entier et en court. « br » n'y est
/// pas : c'est aussi une prise RNIS.
const SETTINGS: [&str; 62] = [
    // Les VLAN et le routage entre eux.
    "vlan",
    "vl",
    "vlan-interface",
    "vlanif",
    "irb",
    "bvi",
    "bdi",
    "nve",
    "vxlan",
    "vtep",
    // Les boucles et le vide.
    "loopback",
    "lo",
    "inloopback",
    "null",
    "nu",
    // Les agrégats : leurs prises sont celles de leurs membres.
    "port-channel",
    "portchannel",
    "po",
    "bridge-aggregation",
    "bagg",
    "route-aggregation",
    "ragg",
    "bundle-ether",
    "eth-trunk",
    "ae",
    "reth",
    "lag",
    "trk",
    "bond",
    "bonding",
    "multilink",
    // Les ponts.
    "bridge",
    "virbr",
    "vmbr",
    "docker",
    "veth",
    // Les tunnels et les liaisons montées à la demande.
    "tunnel",
    "tu",
    "tun",
    "tunnel-ip",
    "tunnel-te",
    "gre",
    "ipip",
    "gre-tunnel",
    "ipip-tunnel",
    "eoip-tunnel",
    "wireguard",
    "wg",
    "dialer",
    "pppoe-out",
    "pptp-out",
    "l2tp-out",
    "sstp-out",
    "ovpn-out",
    "virtual-template",
    "virtual-access",
    "virtual-ppp",
    "vrrp",
    "npu0_vlink",
    "npu1_vlink",
    "npu2_vlink",
    "npu3_vlink",
];
/// Ce qui n'en a pas non plus, à ce nom exact.
const WHOLE: [&str; 14] = [
    "irb",
    "lo",
    "loopback",
    "bridge",
    "bridge-local",
    "vtep",
    "st0",
    "pp0",
    "ssl.root",
    "naf.root",
    "l2t.root",
    "lsi",
    "dsc",
    "mtun",
];
/// Les tunnels de Juniper, toujours suivis d'un emplacement : « gr-0/0/0 ».
const SLOTTED: [&str; 3] = ["gr-", "ip-", "lt-"];

/// Le nom tel qu'il se compare.
pub(super) fn plain_name(port: &Interface) -> String {
    fold(&one_line(&port.name))
}

/// Vrai si cette interface est une prise. `names` : les noms de toutes celles de l'équipement, tels que les rend [`plain_name`].
///
/// Le Wi-Fi n'en est pas une, comme ce que le schéma dit déjà être virtuel.
pub(super) fn is_socket(port: &Interface, names: &HashSet<String>) -> bool {
    let has_none =
        matches!(port.kind, PortKind::Virtual | PortKind::Radio) || port.nature != PortNature::Physical;
    !has_none && !says_setting(&plain_name(port), names)
}

fn says_setting(name: &str, names: &HashSet<String>) -> bool {
    if WHOLE.contains(&name) {
        return true;
    }
    if !name.ends_with(|sign: char| sign.is_ascii_digit()) {
        return false;
    }
    let is_digit = |sign: char| sign.is_ascii_digit() || sign == '.';
    let word = name.trim_end_matches(is_digit);
    if SETTINGS.contains(&word.trim_end_matches([' ', '-', '_'])) {
        return true;
    }
    let slot = |start: &&str| name.strip_prefix(*start);
    let slot = SLOTTED.iter().find_map(slot);
    if slot.is_some_and(|slot| slot.contains('/') && slot.chars().all(|sign| is_digit(sign) || sign == '/')) {
        return true;
    }
    // « Gi0/1.10 », une part de Gi0/1. Mais « port1.0.24 » et « 1.24 » sont de vraies prises, et « ge-0/0/1.0 » peut être le port lui-même.
    let Some((port, part)) = name.rsplit_once('.') else {
        return false;
    };
    let is_port = port.ends_with(|sign: char| sign.is_ascii_digit()) && !port.contains('.');
    if !is_port || !part.chars().all(|sign| sign.is_ascii_digit()) {
        return false;
    }
    let (has_word, has_slot) = (port.starts_with(char::is_alphabetic), port.contains('/'));
    let is_beside = names.contains(port) && (has_word || has_slot);
    WHOLE.contains(&port) || is_beside || has_word && has_slot && part != "0"
}
