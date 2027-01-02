//! La forme d'un fichier de kyfRev, réduite à ce que kyfTopo sait dire. Ses mots et son ordre sont ceux des fichiers que kyfRev a écrits.

use serde::{Serialize, Serializer};

/// Un nombre, sans « .0 » quand il est entier.
#[derive(Clone, Copy, PartialEq)]
pub struct Number(pub f64);

impl Serialize for Number {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let whole = self.0 as i64;
        // Un entier de cette taille tient exactement dans un `f64`.
        if whole.unsigned_abs() < 1 << 52 && whole as f64 == self.0 {
            serializer.serialize_i64(whole)
        } else {
            serializer.serialize_f64(self.0)
        }
    }
}

#[derive(Serialize)]
pub struct File {
    pub format: u8,
    /// kyfRev lui donne le sien en l'important.
    pub id: &'static str,
    pub titre: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub pages: Vec<Page>,
    pub modeles: [(); 0],
    pub equipements: Vec<Device>,
    pub liens: Vec<Link>,
    pub relations: Vec<Relation>,
    pub vlans: Vec<Vlan>,
    pub agregats: Vec<Aggregate>,
    pub groupes: Vec<Area>,
    pub annotations: Vec<Note>,
    pub ensembles: [(); 0],
    pub vue: &'static str,
    #[serde(rename = "cablesCoudes", skip_serializing_if = "is_false")]
    pub angled: bool,
    #[serde(rename = "cablesCourbes", skip_serializing_if = "is_false")]
    pub curved: bool,
    #[serde(rename = "cablesEnPeigne", skip_serializing_if = "is_false")]
    pub combed: bool,
    pub affichage: Display,
}

fn is_false(value: &bool) -> bool {
    !value
}

#[derive(Serialize)]
pub struct Page {
    pub id: String,
    pub nom: String,
}

#[derive(Clone, Copy, Serialize)]
pub struct Place {
    pub x: Number,
    pub y: Number,
}

#[derive(Serialize)]
pub struct Device {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub nom: String,
    #[serde(rename = "nomHote", skip_serializing_if = "String::is_empty")]
    pub hostname: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub fabricant: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub reference: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub serie: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub inventaire: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub role: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub site: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub salle: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub baie: String,
    #[serde(rename = "positionRack", skip_serializing_if = "String::is_empty")]
    pub rack_unit: String,
    pub statut: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub criticite: Option<&'static str>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub systeme: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub contact: String,
    pub tags: Vec<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub notes: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub documentation: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub garantie: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gestion: Option<Management>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub passerelle: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub dns: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub vrf: String,
    pub proprietes: Properties,
    pub membres: Vec<Member>,
    pub interfaces: Vec<Port>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page: Option<String>,
    pub position: Place,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub taille: Option<&'static str>,
    #[serde(skip_serializing_if = "is_false")]
    pub verrou: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub ailleurs: Vec<Presence>,
}

/// Les champs nommés par l'utilisateur : un objet, dans leur ordre.
#[derive(Default)]
pub struct Properties(pub Vec<(String, String)>);

impl Serialize for Properties {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_map(self.0.iter().map(|(name, value)| (name, value)))
    }
}

#[derive(Serialize)]
pub struct Management {
    pub adresse: String,
}

#[derive(Serialize)]
pub struct Member {
    pub numero: usize,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub nom: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub modele: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub serie: String,
    /// Comment kyfRev fabrique les noms de ses ports : kyfTopo ne le sait pas.
    pub groupes: [(); 0],
}

#[derive(Serialize)]
pub struct Presence {
    pub page: String,
    pub position: Place,
}

#[derive(Serialize)]
pub struct Port {
    pub id: String,
    pub nom: String,
    pub numero: usize,
    pub genre: &'static str,
    pub nature: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role: Option<&'static str>,
    pub admin: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vitesse: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vlan: Option<PortVlans>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub poe: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    pub macs: Vec<String>,
    pub adresses: Vec<Address>,
    #[serde(rename = "multiConnexion", skip_serializing_if = "is_false")]
    pub shared: bool,
}

#[derive(Serialize)]
pub struct Address {
    pub adresse: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prefixe: Option<u8>,
}

#[derive(Serialize)]
pub struct PortVlans {
    pub mode: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub acces: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub natif: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tagues: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub voix: Option<u16>,
}

#[derive(Serialize)]
pub struct End {
    pub equipement: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub interface: Option<String>,
}

#[derive(Serialize)]
pub struct Landing {
    pub axe: &'static str,
    pub position: Number,
}

#[derive(Serialize)]
pub struct Link {
    pub id: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub nom: String,
    pub a: End,
    pub b: End,
    pub support: &'static str,
    #[serde(rename = "supportPerso", skip_serializing_if = "String::is_empty")]
    pub medium: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub categorie: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub technologie: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub debit: Option<u32>,
    #[serde(rename = "longueurM", skip_serializing_if = "Option::is_none")]
    pub length: Option<Number>,
    pub statut: &'static str,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub notes: String,
    #[serde(rename = "trait", skip_serializing_if = "Option::is_none")]
    pub line: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub forme: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub libelles: Option<&'static str>,
    #[serde(rename = "pageDuTrace", skip_serializing_if = "Option::is_none")]
    pub page: Option<String>,
    #[serde(flatten)]
    pub route: Route,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub ailleurs: Vec<Trace>,
}

#[derive(Serialize)]
pub struct Relation {
    pub id: String,
    pub genre: &'static str,
    pub de: String,
    pub vers: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub nom: String,
    pub statut: &'static str,
    pub proprietes: Properties,
    pub points: Vec<Place>,
}

/// Le tracé d'un câble sur une page.
#[derive(Serialize)]
pub struct Route {
    pub points: Vec<Place>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub palier: Option<Landing>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub courbure: Option<Number>,
}

#[derive(Serialize)]
pub struct Trace {
    pub page: String,
    #[serde(flatten)]
    pub route: Route,
}

#[derive(Serialize)]
pub struct Aggregate {
    pub id: String,
    pub equipement: String,
    pub nom: String,
    pub membres: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mode: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lacp: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vlan: Option<PortVlans>,
}

#[derive(Serialize)]
pub struct Vlan {
    pub id: String,
    pub numero: u16,
    pub nom: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub couleur: Option<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub usage: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(rename = "sousReseaux", skip_serializing_if = "Vec::is_empty")]
    pub subnets: Vec<String>,
}

#[derive(Serialize)]
pub struct Area {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page: Option<String>,
    pub genre: &'static str,
    pub nom: String,
    pub forme: &'static str,
    /// Son coin en haut à gauche.
    pub position: Place,
    pub largeur: Number,
    pub hauteur: Number,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub couleur: Option<String>,
    #[serde(skip_serializing_if = "is_false")]
    pub verrou: bool,
}

#[derive(Serialize)]
pub struct Note {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page: Option<String>,
    pub forme: &'static str,
    pub texte: String,
    pub position: Place,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub largeur: Option<Number>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hauteur: Option<Number>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub angle: Option<Number>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub couleur: Option<String>,
}

#[derive(Serialize)]
pub struct Display {
    pub ports: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vlans: Option<bool>,
    pub adresses: bool,
    #[serde(rename = "debitFaisceaux")]
    pub bundle_speeds: bool,
    pub densite: &'static str,
}
