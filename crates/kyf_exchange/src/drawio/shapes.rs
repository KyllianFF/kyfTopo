//! Ce qu'est une forme de draw.io : un équipement du catalogue, un dessin, un texte ou un cadre.
//!
//! Le nom d'une forme se réduit à son dernier morceau : `mxgraph.cisco.routers.router` et `img/lib/…/Router_128x128.png` disent tous deux
//! « router ». Rien n'est jamais ouvert : le nom suffit.

use super::cells::Cell;
use kyf_catalog::GENERIC;
use kyf_model::{fold, shorten};

/// Caractères du nom d'une forme, au plus.
const MAX_SHAPE_NAME: usize = 80;

/// Ce que l'on fait d'une forme, d'après son style seul.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    /// Un équipement. `None` : une icône de matériel dont le type reste à choisir. Vrai si le type n'est que deviné à un mot.
    Device(Option<&'static str>, bool),
    /// Un rectangle, une ellipse, un symbole d'une autre bibliothèque.
    Drawing,
    /// Une image étrangère aux bibliothèques d'icônes.
    Picture,
    /// Un texte sans cadre.
    Text,
    /// Un trait posé comme une forme.
    Line,
    /// Un cadre qui range d'autres formes. Vrai s'il ne se voit pas : un simple groupe.
    Frame(bool),
    /// Un document d'un autre logiciel, posé dans le dessin.
    Object,
}

/// Les formes connues par leur nom exact, vers la clé du catalogue.
const EXACT: &[(&str, &str)] = &[
    // Cisco, ancienne et nouvelle bibliothèques.
    ("router", "routeur"),
    ("atm_router", "routeur"),
    ("broadband_router", "routeur"),
    ("wavelength_router", "routeur"),
    ("netflow_router", "routeur"),
    ("content_service_router", "routeur"),
    ("content_router", "routeur"),
    ("secure_router", "routeur"),
    ("wireless_router", "routeur"),
    ("router_with_voice", "routeur"),
    ("router_with_firewall", "routeur"),
    ("asr_1000", "routeur"),
    ("asr_1000_series", "routeur"),
    ("asr_9000", "routeur"),
    ("csr_1000v", "routeur"),
    ("workgroup_switch", "switch"),
    ("layer_2_remote_switch", "switch"),
    ("l2_switch", "switch"),
    ("l2_modular", "switch"),
    ("l2_modular2", "switch"),
    ("l2_switch_with_dual_supervisor", "switch"),
    ("switch", "switch"),
    ("layer_3_switch", "switch-coeur"),
    ("multilayer_switch", "switch-coeur"),
    ("l3_switch", "switch-coeur"),
    ("l3_modular", "switch-coeur"),
    ("l3_modular2", "switch-coeur"),
    ("l3_modular3", "switch-coeur"),
    ("l3_switch_with_dual_supervisor", "switch-coeur"),
    ("fibre_channel_fabric_switch", "switch-stockage"),
    ("fibre_channel_director_mds_9000", "switch-stockage"),
    ("small_hub", "switch-non-administrable"),
    ("hub", "switch-non-administrable"),
    ("cisco_hub", "switch-non-administrable"),
    ("100baset_hub", "switch-non-administrable"),
    ("firewall", "pare-feu"),
    ("pix_firewall", "pare-feu"),
    ("asa_5500", "pare-feu"),
    ("web_application_firewall", "pare-feu"),
    ("access_point", "point-acces"),
    ("wireless_access_point", "point-acces"),
    ("mesh_access_point", "point-acces"),
    ("wireless_lan_controller", "controleur-wifi"),
    ("wlan_controller", "controleur-wifi"),
    ("wireless_hub", "controleur-wifi"),
    ("load_balancer", "repartiteur"),
    ("load_balancers", "repartiteur"),
    ("vpn_gateway", "passerelle-vpn"),
    ("vpn_concentrator", "passerelle-vpn"),
    ("universal_gateway", "sd-wan"),
    ("generic_gateway", "equipement-reseau"),
    ("cable_modem", "cpe"),
    ("modem", "modem"),
    ("wireless_modem", "modem"),
    ("dslam", "equipement-reseau"),
    ("ip_phone", "telephone-ip"),
    ("phone_1", "telephone-ip"),
    ("phone_2", "telephone-ip"),
    ("cell_phone", "mobile"),
    ("mobile", "mobile"),
    ("tablet", "mobile"),
    ("pc", "pc"),
    ("desktop_pc", "pc"),
    ("workstation", "pc"),
    ("sun_workstation", "pc"),
    ("macintosh", "pc"),
    ("laptop", "portable"),
    ("terminal", "client-leger"),
    ("printer", "imprimante"),
    ("copier", "imprimante"),
    ("black_and_white_printer", "imprimante"),
    // Serveurs et stockage.
    ("server", "serveur"),
    ("fileserver", "serveur"),
    ("standard_host", "serveur"),
    ("www_server", "serveur"),
    ("web_server", "serveur"),
    ("mail_server", "serveur"),
    ("dns_server", "serveur"),
    ("proxy_server", "serveur"),
    ("communications_server", "serveur"),
    ("mainframe", "serveur"),
    ("blade_server", "serveur"),
    ("ucs_c_series_server", "serveur"),
    ("virtual_server", "machine-virtuelle"),
    ("virtual_pc", "machine-virtuelle"),
    ("virtual_machine", "machine-virtuelle"),
    ("hypervisor", "hyperviseur"),
    ("nas_filer", "nas"),
    ("storage", "baie-stockage"),
    ("server_storage", "controleur-stockage"),
    ("external_storage", "sauvegarde"),
    ("tape_storage", "bibliotheque-bandes"),
    ("tape_array", "bibliotheque-bandes"),
    // Le reste.
    ("security_camera", "camera-ip"),
    ("surveillance_camera", "camera-ip"),
    ("rack", "baie"),
    ("patch_panel", "panneau-brassage"),
    ("ups", "onduleur"),
    ("ups_enterprise", "onduleur"),
    ("ups_small", "onduleur"),
];

/// À défaut, un mot du nom de la forme. `_` y marque le bord d'un mot. Le premier trouvé l'emporte.
const WORDS: &[(&str, &str)] = &[
    ("firewall", "pare-feu"),
    ("pare_feu", "pare-feu"),
    ("wireless_lan_controller", "controleur-wifi"),
    ("access_point", "point-acces"),
    ("load_balancer", "repartiteur"),
    ("application_gateway", "repartiteur"),
    ("vpn", "passerelle-vpn"),
    ("virtual_private_network", "passerelle-vpn"),
    ("fibre_channel", "switch-stockage"),
    ("fc_switch", "switch-stockage"),
    ("router", "routeur"),
    ("routeur", "routeur"),
    ("layer_3", "switch-coeur"),
    ("layer3", "switch-coeur"),
    ("l3_switch", "switch-coeur"),
    ("multilayer", "switch-coeur"),
    ("core_switch", "switch-coeur"),
    ("nexus_7k", "switch-coeur"),
    ("nexus_9500", "switch-coeur"),
    ("nexus", "switch"),
    ("switch", "switch"),
    ("commutateur", "switch"),
    ("wifi", "point-acces"),
    ("wi_fi", "point-acces"),
    ("wireless", "point-acces"),
    ("modem", "modem"),
    ("laptop", "portable"),
    ("notebook", "portable"),
    ("cell_phone", "mobile"),
    ("smartphone", "mobile"),
    ("tablet", "mobile"),
    ("phone", "telephone-ip"),
    ("printer", "imprimante"),
    ("imprimante", "imprimante"),
    ("camera", "camera-ip"),
    ("workstation", "pc"),
    ("_pc_", "pc"),
    ("_desktop_", "pc"),
    ("_computer_", "pc"),
    ("_nas_", "nas"),
    ("_san_", "san"),
    ("tape", "bibliotheque-bandes"),
    ("virtual_machine", "machine-virtuelle"),
    ("esxi", "esxi"),
    ("hyper_v", "hyper-v"),
    ("server", "serveur"),
    ("serveur", "serveur"),
    ("storage", "baie-stockage"),
    ("patch_panel", "panneau-brassage"),
    ("_ups_", "onduleur"),
    ("_pdu_", "pdu"),
    ("_hub_", "switch-non-administrable"),
];

/// Les mots d'une étiquette qui disent un type, entre deux espaces. Le premier de la ligne l'emporte.
const LABEL_WORDS: &[(&str, &str)] = &[
    ("switch", "switch"),
    ("sw", "switch"),
    ("commutateur", "switch"),
    ("routeur", "routeur"),
    ("router", "routeur"),
    ("rtr", "routeur"),
    ("firewall", "pare-feu"),
    ("pare feu", "pare-feu"),
    ("fw", "pare-feu"),
    ("fortigate", "pare-feu"),
    ("pfsense", "pare-feu"),
    ("opnsense", "pare-feu"),
    ("borne wifi", "point-acces"),
    ("borne wi fi", "point-acces"),
    ("point d acces", "point-acces"),
    ("access point", "point-acces"),
    ("ap", "point-acces"),
    ("wlc", "controleur-wifi"),
    ("load balancer", "repartiteur"),
    ("haproxy", "repartiteur"),
    ("repartiteur", "repartiteur"),
    ("lb", "repartiteur"),
    ("vpn", "passerelle-vpn"),
    ("modem", "modem"),
    ("ont", "modem"),
    ("cpe", "cpe"),
    ("sd wan", "sd-wan"),
    ("sdwan", "sd-wan"),
    ("esxi", "esxi"),
    ("proxmox", "proxmox"),
    ("pve", "proxmox"),
    ("hyper v", "hyper-v"),
    ("hyperviseur", "hyperviseur"),
    ("hypervisor", "hyperviseur"),
    ("vm", "machine-virtuelle"),
    ("machine virtuelle", "machine-virtuelle"),
    ("docker", "hote-docker"),
    ("conteneur", "conteneur"),
    ("kubernetes", "cluster-kubernetes"),
    ("k8s", "cluster-kubernetes"),
    ("serveur", "serveur"),
    ("server", "serveur"),
    ("srv", "serveur"),
    ("nas", "nas"),
    ("san", "san"),
    ("baie de stockage", "baie-stockage"),
    ("sauvegarde", "sauvegarde"),
    ("backup", "sauvegarde"),
    ("pc", "pc"),
    ("poste", "pc"),
    ("laptop", "portable"),
    ("portable", "portable"),
    ("smartphone", "mobile"),
    ("tablette", "mobile"),
    ("telephone", "telephone-ip"),
    ("imprimante", "imprimante"),
    ("printer", "imprimante"),
    ("camera", "camera-ip"),
    ("onduleur", "onduleur"),
    ("ups", "onduleur"),
    ("pdu", "pdu"),
    ("panneau de brassage", "panneau-brassage"),
    ("prise", "prise-reseau"),
    ("internet", "internet"),
    ("mpls", "reseau-operateur"),
    ("operateur", "reseau-operateur"),
    ("fai", "reseau-operateur"),
    ("isp", "reseau-operateur"),
    ("cloud", "cloud"),
    ("saas", "cloud"),
];

/// Les bibliothèques dont chaque icône est du matériel, ou un service. Une icône inconnue y est quand même un équipement.
const HARDWARE: [&str; 21] = [
    "cisco",
    "cisco19",
    "networks",
    "networks2",
    "rack",
    "aws3",
    "aws4",
    "azure",
    "azure2",
    "mscae",
    "gcp",
    "gcp2",
    "gcpicons",
    "alibaba_cloud",
    "kubernetes",
    "kubernetes2",
    "veeam",
    "citrix",
    "vvd",
    "openstack",
    "allied_telesis",
];
/// Celles qui mêlent matériel et symboles : seul un mot du nom y désigne un équipement.
const MIXED: [&str; 6] = [
    "cisco_safe",
    "office",
    "active_directory",
    "ibm",
    "cumulus",
    "sap",
];
/// Dans ces bibliothèques, ce qui n'est pas du matériel.
const SCENERY: [&str; 6] = [
    ".buildings.",
    ".people.",
    ".comm_link",
    ".bus",
    ".user_",
    ".users",
];
/// Les dossiers d'images de draw.io qui montrent du matériel.
const HARDWARE_IMAGES: [&str; 8] = [
    "/networking/",
    "/computers/",
    "/telecommunication/",
    "/allied_telesis/",
    "/azure2/",
    "/mscae/",
    "/active_directory/",
    "/cumulus/",
];

/// Le nom de la forme, tel que le style l'écrit : `mxgraph.cisco.routers.router`, un chemin d'image, ou rien.
fn written<'a>(cell: &Cell<'a>) -> &'a str {
    let style = &cell.style;
    let shape = style.get("shape").unwrap_or_default();
    // Ces cadres ne disent rien : c'est l'icône posée dedans qui compte.
    for icon in ["prIcon", "resIcon"] {
        if let Some(icon) = style.get(icon).filter(|icon| !icon.is_empty()) {
            return icon;
        }
    }
    if shape == "image" || style.has("image") || (shape.is_empty() || shape == "label") {
        let image = style.get("image").unwrap_or_default();
        if !image.is_empty() {
            return image;
        }
    }
    if !shape.is_empty() {
        return shape;
    }
    let names = [
        "ellipse", "rhombus", "triangle", "swimlane", "group", "text", "line",
    ];
    style
        .words()
        .find(|word| names.contains(word))
        .unwrap_or_default()
}

/// Le dernier morceau du nom d'une forme, en minuscules, ses mots séparés par `_`.
pub fn leaf(written: &str) -> String {
    let name = written.split(['?', '#']).next().unwrap_or_default();
    let file = name.rsplit('/').next().unwrap_or_default();
    let is_file = name.contains('/');
    let last = if is_file {
        file.rsplit_once('.').map_or(file, |(name, _)| name)
    } else {
        file.rsplit('.').next().unwrap_or_default()
    };
    let mut leaf = String::new();
    let mut was_small = false;
    for one in last.chars().take(MAX_SHAPE_NAME) {
        if one.is_uppercase() && was_small {
            leaf.push('_');
        }
        was_small = one.is_lowercase();
        if one.is_alphanumeric() {
            leaf.extend(one.to_lowercase());
        } else if !leaf.ends_with('_') {
            leaf.push('_');
        }
    }
    let leaf = leaf.trim_matches('_');
    // Les images de draw.io finissent par leur taille : « Laptop_128x128 ».
    let is_size = |part: &str| {
        let sides = part.split_once('x');
        sides.is_some_and(|(a, b)| [a, b].iter().all(|side| side.parse::<u16>().is_ok()))
    };
    let named = leaf.rsplit_once('_').filter(|(_, last)| is_size(last));
    let leaf = named.map_or(leaf, |(name, _)| name);
    leaf.strip_suffix("_icon").unwrap_or(leaf).to_owned()
}

fn is_embedded(written: &str) -> bool {
    written.starts_with("data:")
}

/// Le nom d'une forme, pour la montrer dans le compte rendu : « router », « rectangle », « image ».
pub fn name(cell: &Cell) -> String {
    if let Some(given) = &cell.given {
        return shorten(given.name, MAX_SHAPE_NAME).0;
    }
    let written = written(cell);
    if is_embedded(written) {
        return "image".to_owned();
    }
    let (name, _) = shorten(&leaf(written).replace('_', " "), MAX_SHAPE_NAME);
    if name.is_empty() {
        "rectangle".to_owned()
    } else {
        name
    }
}

/// Le type que kyfRev écrit dans les données d'une forme, s'il est au catalogue.
pub fn given_kind(cell: &Cell) -> Option<&'static str> {
    Some(kyf_catalog::find(cell.data("type")?)?.key)
}

/// Ce qu'est cette forme, d'après son style. `label` : son texte.
pub fn look(cell: &Cell, label: &str) -> Look {
    if let Some(given) = &cell.given {
        return given.look;
    }
    let style = &cell.style;
    if let Some(kind) = given_kind(cell) {
        return Look::Device(Some(kind), false);
    }
    let written = written(cell);
    if is_embedded(written) {
        return Look::Picture;
    }
    let leaf = leaf(written);
    let library = written
        .strip_prefix("mxgraph.")
        .and_then(|name| name.split('.').next());
    let is_group_icon = leaf == "group" || leaf == "group_center" || style.get("grIcon").is_some();
    if is_group_icon || style.has("group") {
        return Look::Frame(style.has("group") && label.is_empty());
    }
    if leaf == "cloud" || leaf == "cloud2" {
        return cloud(label);
    }
    let is_container = style.is_on("container") || style.has("swimlane") || leaf == "swimlane";
    let is_image = written.contains('/');
    let path = written.to_ascii_lowercase();
    let is_scenery = SCENERY.iter().any(|part| path.contains(part));
    let family = library.map(|name| name.trim_end_matches(|one: char| one.is_ascii_digit()));
    let is_mixed = is_image || family.is_some_and(|family| MIXED.contains(&family));
    let is_hardware = match (library, family) {
        (Some(library), Some(family)) => HARDWARE.contains(&library) || HARDWARE.contains(&family),
        // Les icônes de service n'ont que leur nom, sans bibliothèque.
        _ if is_image => HARDWARE_IMAGES.iter().any(|folder| path.contains(folder)),
        _ => style.get("prIcon").is_some() || style.get("resIcon").is_some(),
    };
    if !is_scenery && (is_hardware || is_mixed) {
        if let Some(kind) = exact_kind(&leaf).filter(|_| is_hardware) {
            return Look::Device(Some(kind), false);
        }
        if let Some(kind) = kind_by_word(&leaf) {
            return Look::Device(Some(kind), true);
        }
        if is_hardware && !is_container {
            return Look::Device(None, false);
        }
    }
    if is_container {
        return Look::Frame(false);
    }
    if is_image {
        return Look::Picture;
    }
    if leaf == "line" || leaf == "wire" || leaf == "bus" {
        return Look::Line;
    }
    let is_none = |key: &str| style.get(key) == Some("none");
    let has_no_frame = is_none("strokeColor") && style.get("fillColor").is_none_or(|fill| fill == "none");
    if leaf == "text" || style.has("text") || style.has("edgeLabel") || (written.is_empty() && has_no_frame) {
        return Look::Text;
    }
    Look::Drawing
}

/// Un nuage : Internet ou un opérateur si son étiquette le dit.
pub fn cloud(label: &str) -> Look {
    let kind = label_kind(label);
    let kind = kind.filter(|kind| ["internet", "reseau-operateur"].contains(kind));
    Look::Device(Some(kind.unwrap_or("cloud")), false)
}

/// Le type d'une forme connue par son nom exact, ses mots séparés par `_`.
pub fn exact_kind(leaf: &str) -> Option<&'static str> {
    let known = EXACT.iter().find(|(name, _)| *name == leaf);
    known.map(|(_, kind)| *kind)
}

/// Le type que propose un mot de son nom.
pub fn kind_by_word(leaf: &str) -> Option<&'static str> {
    let bounded = format!("_{leaf}_");
    let known = WORDS.iter().find(|(word, _)| bounded.contains(word));
    known.map(|(_, kind)| *kind)
}

/// Le type que dit une étiquette, s'il y en a un : « SW-1 », « Pare-feu Nord ».
pub fn label_kind(label: &str) -> Option<&'static str> {
    let mut words = String::from(" ");
    for part in fold(label).split(|one: char| !one.is_alphanumeric()) {
        // « sw1 » vaut « sw » ; « k8s » garde son chiffre.
        let word = part.trim_end_matches(|one: char| one.is_ascii_digit());
        if !word.is_empty() {
            words.push_str(word);
            words.push(' ');
        }
        if words.len() > 200 {
            break;
        }
    }
    let found = LABEL_WORDS.iter().filter_map(|(word, kind)| {
        let at = words.find(&format!(" {word} "))?;
        Some((at, std::cmp::Reverse(word.len()), *kind))
    });
    found
        .min_by_key(|(at, len, _)| (*at, *len))
        .map(|(.., kind)| kind)
}

/// La clé d'un type, ou celle du type générique.
pub fn or_generic(kind: Option<&'static str>) -> &'static str {
    kind.unwrap_or(GENERIC)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_tables_ne_citent_que_le_catalogue() {
        for (word, kind) in EXACT.iter().chain(WORDS).chain(LABEL_WORDS) {
            assert!(kyf_catalog::find(kind).is_some(), "{word} : {kind}");
        }
        for (name, _) in EXACT {
            assert_eq!(leaf(name), *name);
        }
        for (word, _) in LABEL_WORDS {
            assert_eq!(fold(word), *word);
        }
        let mut names: Vec<_> = EXACT.iter().map(|(name, _)| name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), EXACT.len());
    }

    #[test]
    fn le_nom_d_une_forme_est_son_dernier_morceau() {
        for (written, name) in [
            ("mxgraph.cisco.routers.router", "router"),
            ("img/lib/clip_art/networking/Router_Icon_128x128.png", "router"),
            ("img/lib/azure2/networking/Load_Balancers.svg", "load_balancers"),
            ("mxgraph.azure.VirtualMachine", "virtual_machine"),
            ("https://exemple.invalid/a/b.c.png?x=/router", "b_c"),
            ("", ""),
            ("...", ""),
        ] {
            assert_eq!(leaf(written), name);
        }
    }

    #[test]
    fn une_etiquette_dit_un_type_par_un_mot_entier() {
        for (label, kind) in [
            ("SW-1", Some("switch")),
            ("sw12 étage", Some("switch")),
            ("Pare-feu Nord", Some("pare-feu")),
            ("Internet", Some("internet")),
            ("Serveur NAS", Some("serveur")),
            ("NAS du serveur", Some("nas")),
            ("Borne Wi-Fi 3", Some("point-acces")),
            ("Swann", None),
            ("Apprentis", None),
            ("", None),
        ] {
            assert_eq!(label_kind(label), kind, "{label}");
        }
    }
}
