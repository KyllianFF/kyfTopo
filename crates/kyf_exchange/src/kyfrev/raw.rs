//! La forme des fichiers de kyfRev, réduite à ce qui est lu.
//!
//! Le fichier n'est jamais chargé en entier dans un arbre : un petit JSON hostile y prendrait des gigaoctets. Ce qui
//! n'est que compté ne coûte aucune mémoire, et une liste ne garde que ses premiers éléments.

use super::MAX_PAGES;
use super::details::{Properties, RawMember, Said, SaidList};
use super::labels::{Ports, RawDisplay, RawVlan, RawVlans, placed};
use super::relations::RawRelation;
use kyf_model::{MAX_MEMBERS, MAX_OBJECTS, MAX_STACK, MAX_TAGS, MAX_VLANS, MAX_WAYPOINTS};
use serde::de::value::MapAccessDeserializer;
use serde::de::{
    Deserialize, Deserializer, Error, IgnoredAny, IntoDeserializer, MapAccess, SeqAccess, Visitor,
};
use std::fmt;
use std::marker::PhantomData;

#[derive(serde::Deserialize)]
pub struct Raw {
    pub format: Option<u64>,
    pub version: Option<u64>,
    pub titre: Option<String>,
    #[serde(default)]
    pub description: Said,
    #[serde(default)]
    pub pages: List<RawPage>,
    #[serde(default)]
    pub equipements: List<RawDevice>,
    #[serde(default)]
    pub liens: List<RawLink>,
    #[serde(default)]
    pub relations: Loose<List<Loose<RawRelation>>>,
    #[serde(default)]
    pub vlans: Loose<List<Loose<RawVlan>, MAX_VLANS>>,
    #[serde(default)]
    pub affichage: Loose<RawDisplay>,
    #[serde(default)]
    pub vue: Loose<Box<str>>,
    #[serde(default)]
    pub agregats: List<RawAggregate>,
    #[serde(default)]
    pub groupes: Loose<List<Loose<RawDrawn>>>,
    #[serde(default)]
    pub annotations: Loose<List<Loose<RawDrawn>>>,
    #[serde(default)]
    pub ensembles: Count,
    #[serde(default)]
    pub modeles: Count,
    #[serde(rename = "cablesCoudes")]
    pub cables_coudes: Option<bool>,
    #[serde(rename = "cablesCourbes")]
    pub cables_courbes: Option<bool>,
    #[serde(rename = "cablesEnPeigne")]
    pub cables_en_peigne: Option<bool>,
    /// Format 1.
    #[serde(default)]
    pub zones: Count,
    /// Format 1.
    #[serde(default)]
    pub notes: Count,
}

impl Raw {
    /// Vrai si le fichier n'a ni un objet, ni un titre.
    pub fn is_empty(&self) -> bool {
        let count = self.equipements.total + self.liens.total + self.zones.0 + self.notes.0;
        count == 0 && self.titre.is_none()
    }
}

/// De quoi dire si du JSON illisible est un schéma.
#[derive(serde::Deserialize)]
pub struct Probe {
    #[serde(default)]
    format: Loose<u64>,
    #[serde(default)]
    version: Loose<u64>,
    #[serde(default)]
    equipements: Loose<IgnoredAny>,
}

impl Probe {
    /// Le format annoncé. `None` si ce n'est pas un schéma.
    pub fn format(self) -> Option<u64> {
        let format = match (self.format, self.version) {
            (Loose::Read(format), _) => format,
            (_, Loose::Read(1)) => 1,
            _ => return None,
        };
        let is_schema = !matches!(self.equipements, Loose::Missing);
        is_schema.then_some(format)
    }
}

#[derive(serde::Deserialize)]
pub struct RawPage {
    pub id: String,
    #[serde(default)]
    pub nom: Loose<Box<str>>,
}

#[derive(Default, serde::Deserialize)]
pub struct RawDevice {
    pub id: Option<String>,
    #[serde(rename = "type")]
    pub kind: Option<String>,
    pub nom: Option<String>,
    pub page: Option<String>,
    #[serde(default)]
    pub position: RawPoint,
    pub taille: Option<String>,
    #[serde(default)]
    pub interfaces: Loose<Ports>,
    #[serde(default)]
    pub gestion: Loose<RawManagement>,
    /// Son nom, placé ou tourné à la main.
    #[serde(default)]
    pub pose: Loose<RawPose>,
    /// Ne se déplace ni ne se retire.
    #[serde(default)]
    pub verrou: Loose<bool>,
    /// Format 4 : les autres pages où l'équipement est dessiné.
    #[serde(default)]
    pub ailleurs: List<RawPresence, MAX_PAGES>,
    /// Format 1.
    pub x: Option<f64>,
    /// Format 1.
    pub y: Option<f64>,
    #[serde(default)]
    pub description: Said,
    #[serde(default, rename = "nomHote")]
    pub hostname: Said,
    #[serde(default)]
    pub fabricant: Said,
    #[serde(default)]
    pub reference: Said,
    #[serde(default)]
    pub serie: Said,
    #[serde(default)]
    pub inventaire: Said,
    #[serde(default)]
    pub role: Said,
    #[serde(default)]
    pub site: Said,
    #[serde(default)]
    pub salle: Said,
    #[serde(default)]
    pub baie: Said,
    #[serde(default, rename = "positionRack")]
    pub rack_unit: Said,
    #[serde(default)]
    pub statut: Loose<Box<str>>,
    #[serde(default)]
    pub criticite: Loose<Box<str>>,
    #[serde(default)]
    pub systeme: Said,
    #[serde(default)]
    pub contact: Said,
    #[serde(default)]
    pub tags: SaidList<MAX_TAGS>,
    #[serde(default)]
    pub notes: Said,
    #[serde(default)]
    pub documentation: Said,
    #[serde(default)]
    pub garantie: Said,
    #[serde(default)]
    pub passerelle: Said,
    #[serde(default)]
    pub dns: Said,
    #[serde(default)]
    pub vrf: Said,
    #[serde(default)]
    pub proprietes: Loose<Properties>,
    #[serde(default)]
    pub membres: Loose<List<Loose<RawMember>, MAX_STACK>>,
}

/// Une zone, une note ou une forme.
#[derive(Default, serde::Deserialize)]
pub struct RawDrawn {
    #[serde(default)]
    pub id: Loose<Box<str>>,
    #[serde(default)]
    pub page: Loose<Box<str>>,
    #[serde(default)]
    pub genre: Loose<Box<str>>,
    #[serde(default)]
    pub forme: Loose<Box<str>>,
    #[serde(default)]
    pub nom: Said,
    #[serde(default)]
    pub texte: Said,
    /// Son coin en haut à gauche.
    #[serde(default)]
    pub position: Loose<RawWaypoint>,
    #[serde(default)]
    pub largeur: Loose<f64>,
    #[serde(default)]
    pub hauteur: Loose<f64>,
    #[serde(default)]
    pub angle: Loose<f64>,
    #[serde(default)]
    pub couleur: Loose<Box<str>>,
    #[serde(default)]
    pub verrou: Loose<bool>,
}

#[derive(Clone, Copy, Default, serde::Deserialize)]
pub struct RawPoint {
    pub x: Option<f64>,
    pub y: Option<f64>,
}

#[derive(serde::Deserialize)]
pub struct RawManagement {
    #[serde(default)]
    pub adresse: Loose<Box<str>>,
    /// Le schéma ne le porte pas, mais l'équipement s'en sert.
    #[serde(default)]
    pub vlan: Said,
}

/// Une étiquette placée ou tournée à la main.
#[derive(Clone, Copy, Default, serde::Deserialize)]
pub struct RawPose {
    #[serde(default)]
    place: Loose<RawPlace>,
    #[serde(default)]
    angle: Loose<f64>,
}

#[derive(Clone, Copy, serde::Deserialize)]
struct RawPlace {
    #[serde(default)]
    t: Loose<f64>,
    #[serde(default)]
    x: Loose<f64>,
    #[serde(default)]
    y: Loose<f64>,
}

impl Loose<RawPose> {
    /// Vrai si kyfRev en tient compte : une place entière, ou un angle. Sur un câble, une place a sa fraction `t`.
    pub fn is_set(self, on_cable: bool) -> bool {
        let Self::Read(pose) = self else { return false };
        let is_read = |value: Loose<f64>| matches!(value, Loose::Read(_));
        let placed = matches!(pose.place, Loose::Read(place)
            if is_read(place.x) && is_read(place.y) && (is_read(place.t) || !on_cable));
        // Un demi-tour rend le texte à l'endroit.
        placed || matches!(pose.angle, Loose::Read(angle) if angle % 180.0 != 0.0)
    }
}

#[derive(serde::Deserialize)]
pub struct RawPresence {
    pub page: String,
    #[serde(default)]
    pub position: RawPoint,
}

#[derive(Default, serde::Deserialize)]
pub struct RawLink {
    pub id: Option<String>,
    pub a: Option<RawEnd>,
    pub b: Option<RawEnd>,
    pub support: Option<String>,
    #[serde(default)]
    pub couleur: Loose<Box<str>>,
    #[serde(default)]
    pub nom: Loose<Box<str>>,
    #[serde(default)]
    pub debit: Loose<f64>,
    #[serde(default)]
    pub libelles: Loose<Box<str>>,
    /// Combien de ses étiquettes sont placées ou tournées à la main.
    #[serde(default, deserialize_with = "placed")]
    pub poses: u8,
    #[serde(rename = "trait", default)]
    pub line: Loose<String>,
    /// La forme propre au câble. Au format 1, celle de son trait, avec d'autres noms.
    #[serde(default)]
    pub forme: Loose<String>,
    #[serde(default)]
    pub points: RawPoints,
    #[serde(default)]
    pub palier: Loose<RawLanding>,
    #[serde(default)]
    pub courbure: Loose<f64>,
    /// Format 4 : la page du tracé ci-dessus.
    #[serde(rename = "pageDuTrace")]
    pub page_du_trace: Option<String>,
    /// Format 4 : ses tracés sur les autres pages.
    #[serde(default)]
    pub ailleurs: Traces,
    /// Format 1.
    pub de: Option<String>,
    /// Format 1.
    pub vers: Option<String>,
    /// Format 1.
    pub style: Option<String>,
    /// Format 1.
    #[serde(rename = "portDe", default)]
    pub port_de: Loose<Box<str>>,
    /// Format 1.
    #[serde(rename = "portVers", default)]
    pub port_vers: Loose<Box<str>>,
    /// Format 1 : son nom.
    #[serde(default)]
    pub libelle: Loose<Box<str>>,
    /// Format 1.
    pub coude: Option<RawPoint>,
    #[serde(default, rename = "longueurM")]
    pub length: Loose<f64>,
    #[serde(default)]
    pub categorie: Said,
    #[serde(default)]
    pub technologie: Said,
    #[serde(default, rename = "supportPerso")]
    pub medium: Said,
    #[serde(default)]
    pub description: Said,
    #[serde(default)]
    pub statut: Loose<Box<str>>,
    #[serde(default)]
    pub notes: Said,
}

#[derive(serde::Deserialize)]
pub struct RawEnd {
    pub equipement: Option<String>,
    #[serde(default)]
    pub interface: Loose<Box<str>>,
}

/// Les points de passage. Un seul illisible n'empêche pas de lire les autres. Seuls ceux qui se lisent sont gardés :
/// un fichier peut en porter des millions, sur des pages qui ne servent pas.
#[derive(Default)]
pub struct RawPoints {
    pub places: Vec<(f64, f64)>,
    /// Vrai s'il en manque : illisibles, ou trop nombreux.
    pub wrong: bool,
}

impl<'de> Deserialize<'de> for RawPoints {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Places(RawPoints);
        impl<'de> Deserialize<'de> for Places {
            fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                deserializer.deserialize_seq(Reader).map(Places)
            }
        }

        struct Reader;
        impl<'de> Visitor<'de> for Reader {
            type Value = RawPoints;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a list")
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut list: A) -> Result<RawPoints, A::Error> {
                let mut points = RawPoints::default();
                for _ in 0..MAX_WAYPOINTS {
                    let Some(point) = list.next_element::<Loose<RawWaypoint>>()? else {
                        points.places.shrink_to_fit();
                        return Ok(points);
                    };
                    // Un point à moitié lisible serait posé n'importe où : il est ignoré en entier.
                    let mut wrong = matches!(point, Loose::Missing);
                    let place = point.take(&mut wrong).map(|point| {
                        let mut place = |value: Loose<f64>| value.take(&mut wrong).unwrap_or(0.0);
                        (place(point.x), place(point.y))
                    });
                    points.wrong |= wrong;
                    points.places.extend(place.filter(|_| !wrong));
                }
                while list.next_element::<IgnoredAny>()?.is_some() {
                    points.wrong = true;
                }
                points.places.shrink_to_fit();
                Ok(points)
            }
        }

        Ok(match Loose::<Places>::deserialize(deserializer)? {
            Loose::Missing => Self::default(),
            Loose::Wrong => Self {
                wrong: true,
                ..Self::default()
            },
            Loose::Read(Places(points)) => points,
        })
    }
}

/// Les tracés d'un câble sur les pages nommées. Les autres ne serviraient à rien.
#[derive(Default)]
pub struct Traces {
    pub items: Vec<RawTrace>,
    /// Combien il y en avait.
    pub total: usize,
}

impl<'de> Deserialize<'de> for Traces {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let mut traces = List::<RawTrace, MAX_PAGES>::deserialize(deserializer)?;
        traces.items.retain(|trace| trace.page.is_some());
        traces.items.shrink_to_fit();
        Ok(Self {
            items: traces.items,
            total: traces.total,
        })
    }
}

#[derive(Clone, Copy, serde::Deserialize)]
pub struct RawWaypoint {
    #[serde(default)]
    pub x: Loose<f64>,
    #[serde(default)]
    pub y: Loose<f64>,
}

#[derive(Clone, Copy, serde::Deserialize)]
pub struct RawLanding {
    #[serde(default)]
    pub axe: Loose<RawAxis>,
    #[serde(default)]
    pub position: Loose<f64>,
}

#[derive(Clone, Copy, serde::Deserialize)]
pub enum RawAxis {
    #[serde(rename = "x")]
    X,
    #[serde(rename = "y")]
    Y,
}

/// Un fichier peut en porter des millions : il est gardé petit.
#[derive(serde::Deserialize)]
pub struct RawTrace {
    pub page: Option<Box<str>>,
    #[serde(default)]
    pub points: RawPoints,
    #[serde(default)]
    pub palier: Loose<RawLanding>,
    #[serde(default)]
    pub courbure: Loose<f64>,
    #[serde(default, deserialize_with = "placed")]
    pub poses: u8,
}

#[derive(serde::Deserialize)]
pub struct RawAggregate {
    pub id: Option<String>,
    pub equipement: Option<String>,
    #[serde(default)]
    pub nom: Loose<Box<str>>,
    #[serde(default)]
    pub vlan: Loose<RawVlans>,
    #[serde(default)]
    pub mode: Loose<Box<str>>,
    #[serde(default)]
    pub lacp: Loose<Box<str>>,
    #[serde(default)]
    pub membres: List<Loose<Box<str>>, MAX_MEMBERS>,
}

/// Une valeur dont seul le dessin d'un câble dépend. D'un autre genre que celui attendu, elle ne fait pas refuser le
/// fichier : elle est ignorée, et peut être comptée.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Loose<T> {
    /// Absente, ou `null`.
    #[default]
    Missing,
    /// D'un autre genre.
    Wrong,
    Read(T),
}

impl<T> Loose<T> {
    pub const fn as_ref(&self) -> Loose<&T> {
        match self {
            Self::Missing => Loose::Missing,
            Self::Wrong => Loose::Wrong,
            Self::Read(value) => Loose::Read(value),
        }
    }

    /// La valeur, si elle se lit. `wrong` passe à `true` si elle est là sans se lire.
    pub fn take(self, wrong: &mut bool) -> Option<T> {
        match self {
            Self::Missing => None,
            Self::Wrong => {
                *wrong = true;
                None
            }
            Self::Read(value) => Some(value),
        }
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Loose<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Reader<T>(PhantomData<T>);

        impl<T> Reader<T> {
            fn scalar<'de, E: Error>(value: impl IntoDeserializer<'de, E>) -> Result<Loose<T>, E>
            where
                T: Deserialize<'de>,
            {
                Ok(T::deserialize(value.into_deserializer()).map_or(Loose::Wrong, Loose::Read))
            }
        }

        impl<'de, T: Deserialize<'de>> Visitor<'de> for Reader<T> {
            type Value = Loose<T>;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a value")
            }

            fn visit_unit<E>(self) -> Result<Loose<T>, E> {
                Ok(Loose::Missing)
            }

            fn visit_bool<E: Error>(self, value: bool) -> Result<Loose<T>, E> {
                Self::scalar(value)
            }

            fn visit_i64<E: Error>(self, value: i64) -> Result<Loose<T>, E> {
                Self::scalar(value)
            }

            fn visit_u64<E: Error>(self, value: u64) -> Result<Loose<T>, E> {
                Self::scalar(value)
            }

            fn visit_f64<E: Error>(self, value: f64) -> Result<Loose<T>, E> {
                Self::scalar(value)
            }

            fn visit_str<E: Error>(self, value: &str) -> Result<Loose<T>, E> {
                Self::scalar(value)
            }

            // Une liste ou un objet refusés sont lus jusqu'au bout : la suite du fichier reste à sa place.
            fn visit_seq<A: SeqAccess<'de>>(self, mut list: A) -> Result<Loose<T>, A::Error> {
                let read = T::deserialize(OnlyList(&mut list));
                while list.next_element::<IgnoredAny>()?.is_some() {}
                Ok(read.map_or(Loose::Wrong, Loose::Read))
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Loose<T>, A::Error> {
                let read = T::deserialize(MapAccessDeserializer::new(&mut map));
                while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
                Ok(read.map_or(Loose::Wrong, Loose::Read))
            }
        }
        deserializer.deserialize_any(Reader(PhantomData))
    }
}

/// Une liste, pour qui en attend une. Sans cela, serde lirait `[1, 2]` comme un objet dont les champs se suivent.
struct OnlyList<A>(A);

impl<'de, A: SeqAccess<'de>> Deserializer<'de> for OnlyList<A> {
    type Error = A::Error;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, A::Error> {
        visitor.visit_seq(self.0)
    }

    fn deserialize_struct<V: Visitor<'de>>(
        self,
        _: &'static str,
        _: &'static [&'static str],
        _: V,
    ) -> Result<V::Value, A::Error> {
        Err(A::Error::custom("a list instead of an object"))
    }

    serde::forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string bytes byte_buf option unit
        unit_struct newtype_struct seq tuple tuple_struct map enum identifier ignored_any
    }
}

/// Le nombre d'éléments d'une liste, sans les garder.
#[derive(Clone, Copy, Default)]
pub struct Count(pub usize);

impl<'de> Deserialize<'de> for Count {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Counter;
        impl<'de> Visitor<'de> for Counter {
            type Value = Count;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a list")
            }

            fn visit_unit<E>(self) -> Result<Count, E> {
                Ok(Count(0))
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut list: A) -> Result<Count, A::Error> {
                let mut count = 0;
                while list.next_element::<IgnoredAny>()?.is_some() {
                    count += 1;
                }
                Ok(Count(count))
            }
        }
        deserializer.deserialize_any(Counter)
    }
}

/// Les `MAX` premiers éléments d'une liste, et leur nombre réel.
pub struct List<T, const MAX: usize = MAX_OBJECTS> {
    pub items: Vec<T>,
    pub total: usize,
}

impl<T, const MAX: usize> Default for List<T, MAX> {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            total: 0,
        }
    }
}

impl<'de, T: Deserialize<'de>, const MAX: usize> Deserialize<'de> for List<T, MAX> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Reader<T, const MAX: usize>(PhantomData<T>);
        impl<'de, T: Deserialize<'de>, const MAX: usize> Visitor<'de> for Reader<T, MAX> {
            type Value = List<T, MAX>;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a list")
            }

            fn visit_unit<E>(self) -> Result<List<T, MAX>, E> {
                Ok(List::default())
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut list: A) -> Result<List<T, MAX>, A::Error> {
                let mut read = List::default();
                while read.items.len() < MAX {
                    let Some(item) = list.next_element()? else {
                        return Ok(read);
                    };
                    read.items.push(item);
                    read.total += 1;
                }
                while list.next_element::<IgnoredAny>()?.is_some() {
                    read.total += 1;
                }
                Ok(read)
            }
        }
        deserializer.deserialize_any(Reader(PhantomData))
    }
}
