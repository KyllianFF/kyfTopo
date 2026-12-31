//! Ce qu'est une forme de Visio, d'après le nom de son maître : « Router », « Workgroup switch.24 », « Pare-feu ».

use crate::drawio::shapes::{self, Look};
use kyf_model::fold;

/// Les formes de Visio dont le nom ne dit rien au lecteur de draw.io, ou pas assez sûrement. Noms universels des gabarits « Réseau et
/// périphériques », « Ordinateurs et écrans », « Serveurs » et « Baies », puis leurs noms français.
const EXACT: &[(&str, &str)] = &[
    ("atm_switch", "switch"),
    ("isdn_switch", "switch"),
    ("ethernet_switch", "switch"),
    ("rack_mounted_switch", "switch"),
    ("bridge", "equipement-reseau"),
    ("gateway", "equipement-reseau"),
    ("mux_demux", "equipement-reseau"),
    ("multiplexer", "equipement-reseau"),
    ("pbx", "equipement-reseau"),
    ("pabx", "equipement-reseau"),
    ("rack_mounted_router", "routeur"),
    ("wireless_controller", "controleur-wifi"),
    ("telephone", "telephone-ip"),
    ("phone", "telephone-ip"),
    ("smart_phone", "mobile"),
    ("pda", "mobile"),
    ("tablet_computer", "mobile"),
    ("tablet_pc", "mobile"),
    ("computer", "pc"),
    ("desktop", "pc"),
    ("new_pc", "pc"),
    ("tower_box", "pc"),
    ("all_in_one", "pc"),
    ("apple_macintosh", "pc"),
    ("laptop_computer", "portable"),
    ("notebook", "portable"),
    ("fax", "imprimante"),
    ("plotter", "imprimante"),
    ("multi_function_device", "imprimante"),
    ("file_server", "serveur"),
    ("application_server", "serveur"),
    ("database_server", "serveur"),
    ("directory_server", "serveur"),
    ("domain_controller", "serveur"),
    ("e_commerce_server", "serveur"),
    ("email_server", "serveur"),
    ("e_mail_server", "serveur"),
    ("ftp_server", "serveur"),
    ("management_server", "serveur"),
    ("content_management_server", "serveur"),
    ("mobile_information_server", "serveur"),
    ("print_server", "serveur"),
    ("rack_server", "serveur"),
    ("rack_mounted_server", "serveur"),
    ("real_time_communications_server", "serveur"),
    ("streaming_media_server", "serveur"),
    ("super_computer", "serveur"),
    ("disk_array", "baie-stockage"),
    ("disk_storage", "baie-stockage"),
    ("raid_array", "baie-stockage"),
    ("tape_drive", "bibliotheque-bandes"),
    ("nas", "nas"),
    ("cabinet", "baie"),
    ("rack_frame", "baie"),
    ("power_strip", "pdu"),
    ("power_supply_ups", "onduleur"),
    ("ip_camera", "camera-ip"),
    ("camera", "camera-ip"),
    // En français.
    ("commutateur", "switch"),
    ("commutateur_de_groupe_de_travail", "switch"),
    ("commutateur_multicouche", "switch-coeur"),
    ("routeur", "routeur"),
    ("routeur_sans_fil", "routeur"),
    ("pare_feu", "pare-feu"),
    ("point_d_acces_sans_fil", "point-acces"),
    ("concentrateur", "switch-non-administrable"),
    ("serveur", "serveur"),
    ("serveur_de_fichiers", "serveur"),
    ("serveur_web", "serveur"),
    ("serveur_de_base_de_donnees", "serveur"),
    ("serveur_de_messagerie", "serveur"),
    ("serveur_proxy", "serveur"),
    ("ordinateur", "pc"),
    ("ordinateur_de_bureau", "pc"),
    ("station_de_travail", "pc"),
    ("ordinateur_portable", "portable"),
    ("imprimante", "imprimante"),
    ("photocopieur", "imprimante"),
    ("telephone_ip", "telephone-ip"),
    ("telephone_mobile", "mobile"),
    ("armoire", "baie"),
    ("baie", "baie"),
    ("panneau_de_brassage", "panneau-brassage"),
    ("onduleur", "onduleur"),
];

/// Des gammes, à défaut du type : le type proposé reste à confirmer.
const MODELS: &[(&str, &str)] = &[
    ("nexus", "switch-coeur"),
    ("catalyst", "switch"),
    ("isr", "routeur"),
    ("asr", "routeur"),
    ("asa", "pare-feu"),
    ("fortigate", "pare-feu"),
    ("palo_alto", "pare-feu"),
    ("stormshield", "pare-feu"),
    ("aironet", "point-acces"),
    ("proliant", "serveur"),
    ("poweredge", "serveur"),
    ("thinksystem", "serveur"),
    ("synology", "nas"),
];

/// Ce qui range d'autres formes.
const FRAMES: [&str; 6] = [
    "container",
    "conteneur",
    "boundary",
    "swimlane",
    "network_container",
    "list",
];

/// Un nom sans le numéro que Visio ajoute aux copies, ses mots séparés par `_`, sans accent : « Switch.12 » devient « switch ».
fn plain(name: &str) -> String {
    let name = name.trim();
    let copy = name.rsplit_once('.');
    let copy =
        copy.filter(|(_, number)| !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit()));
    let name = copy.map_or(name, |(name, _)| name);
    // Un point ou une barre y sont des signes comme les autres.
    fold(&shapes::leaf(&name.replace(['.', '/', '?', '#'], " ")))
}

/// Vrai pour le nom que Visio donne à une forme qui n'en a pas : « Sheet.5 ».
pub fn is_unnamed(name: &str) -> bool {
    ["", "sheet", "feuille"].contains(&plain(name).as_str())
}

/// Le nom d'un maître, comme on le lit.
pub fn shown(name: &str) -> String {
    plain(name).replace('_', " ")
}

/// Vrai pour un nuage.
pub fn is_cloud(name: &str) -> bool {
    ["cloud", "nuage"].contains(&plain(name).as_str())
}

/// Ce que dit le nom d'un maître. `None` s'il ne dit rien d'un réseau.
pub fn look(name: &str, label: &str) -> Option<Look> {
    if is_cloud(name) {
        return Some(shapes::cloud(label));
    }
    let name = plain(name);
    if FRAMES.contains(&name.as_str()) {
        return Some(Look::Frame(false));
    }
    let own = EXACT.iter().find(|(own, _)| *own == name).map(|(_, kind)| *kind);
    if let Some(kind) = own.or_else(|| shapes::exact_kind(&name)) {
        return Some(Look::Device(Some(kind), false));
    }
    let bounded = format!("_{name}_");
    let model = MODELS
        .iter()
        .find(|(word, _)| bounded.contains(&format!("_{word}_")));
    let guess = shapes::kind_by_word(&name).or(model.map(|(_, kind)| *kind));
    let guess = guess.or_else(|| shapes::label_kind(&name));
    guess.map(|kind| Look::Device(Some(kind), true))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_tables_ne_citent_que_le_catalogue() {
        for (name, kind) in EXACT.iter().chain(MODELS) {
            assert!(kyf_catalog::find(kind).is_some(), "{name} : {kind}");
            assert_eq!(plain(name), *name);
        }
        let mut names: Vec<_> = EXACT.iter().map(|(name, _)| name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), EXACT.len());
    }

    #[test]
    fn le_nom_d_un_maitre_dit_un_type() {
        let sure = |kind| Some(Look::Device(Some(kind), false));
        let unsure = |kind| Some(Look::Device(Some(kind), true));
        for (name, look) in [
            ("Router", sure("routeur")),
            ("Workgroup switch.24", sure("switch")),
            ("Multilayer Switch", sure("switch-coeur")),
            ("Pare-feu", sure("pare-feu")),
            ("Point d'accès sans fil.3", sure("point-acces")),
            ("Wireless access point", sure("point-acces")),
            ("Mux/Demux", sure("equipement-reseau")),
            ("Catalyst 9300", unsure("switch")),
            ("Cisco ASA 5506", unsure("pare-feu")),
            ("FW-HA pair", unsure("pare-feu")),
            ("802.11 Access Point", unsure("point-acces")),
            ("Nuage", sure("cloud")),
            ("Container 1", None),
            ("Container", Some(Look::Frame(false))),
            ("Rectangle", None),
            ("Decision", None),
            ("Desk", None),
            ("Asrama", None),
            ("", None),
        ] {
            assert_eq!(super::look(name, ""), look, "{name}");
        }
        assert_eq!(super::look("Cloud", "Internet"), sure("internet"));
    }

    #[test]
    fn sheet_n_est_pas_un_nom() {
        assert!(is_unnamed("Sheet.12") && is_unnamed("") && !is_unnamed("Router.2"));
    }
}
