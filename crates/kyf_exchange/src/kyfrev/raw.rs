//! La forme des fichiers de kyfRev, réduite à ce qui est lu.
//!
//! Le fichier n'est jamais chargé en entier dans un arbre : un petit JSON hostile y prendrait des gigaoctets. Ce qui
//! n'est que compté ne coûte aucune mémoire, et une liste ne garde que [`MAX_OBJECTS`] éléments.

use super::MAX_OBJECTS;
use serde::de::{Deserialize, Deserializer, IgnoredAny, SeqAccess, Visitor};
use std::fmt;
use std::marker::PhantomData;

#[derive(serde::Deserialize)]
pub struct Raw {
    pub format: Option<u64>,
    pub version: Option<u64>,
    pub titre: Option<String>,
    #[serde(default)]
    pub pages: List<RawPage>,
    #[serde(default)]
    pub equipements: List<RawDevice>,
    #[serde(default)]
    pub liens: List<RawLink>,
    #[serde(default)]
    pub relations: Count,
    #[serde(default)]
    pub vlans: Count,
    #[serde(default)]
    pub agregats: Count,
    #[serde(default)]
    pub groupes: Count,
    #[serde(default)]
    pub annotations: Count,
    #[serde(default)]
    pub ensembles: Count,
    #[serde(default)]
    pub modeles: Count,
    /// Format 1.
    #[serde(default)]
    pub zones: Count,
    /// Format 1.
    #[serde(default)]
    pub notes: Count,
}

#[derive(serde::Deserialize)]
pub struct RawPage {
    pub id: String,
}

#[derive(serde::Deserialize)]
pub struct RawDevice {
    pub id: Option<String>,
    #[serde(rename = "type")]
    pub kind: Option<String>,
    pub nom: Option<String>,
    pub page: Option<String>,
    #[serde(default)]
    pub position: RawPoint,
    #[serde(default)]
    pub interfaces: Count,
    pub gestion: Option<RawManagement>,
    /// Format 4 : les autres pages où l'équipement est dessiné.
    #[serde(default)]
    pub ailleurs: List<RawPresence>,
    /// Format 1.
    pub x: Option<f64>,
    /// Format 1.
    pub y: Option<f64>,
}

#[derive(Clone, Copy, Default, serde::Deserialize)]
pub struct RawPoint {
    pub x: Option<f64>,
    pub y: Option<f64>,
}

#[derive(serde::Deserialize)]
pub struct RawManagement {
    pub adresse: Option<IgnoredAny>,
}

#[derive(serde::Deserialize)]
pub struct RawPresence {
    pub page: String,
    #[serde(default)]
    pub position: RawPoint,
}

#[derive(serde::Deserialize)]
pub struct RawLink {
    pub id: Option<String>,
    pub a: Option<RawEnd>,
    pub b: Option<RawEnd>,
    pub support: Option<String>,
    #[serde(default)]
    pub points: Count,
    pub palier: Option<IgnoredAny>,
    pub courbure: Option<IgnoredAny>,
    pub forme: Option<IgnoredAny>,
    /// Format 1.
    pub de: Option<String>,
    /// Format 1.
    pub vers: Option<String>,
    /// Format 1.
    pub style: Option<String>,
    /// Format 1.
    #[serde(rename = "portDe")]
    pub port_de: Option<String>,
    /// Format 1.
    #[serde(rename = "portVers")]
    pub port_vers: Option<String>,
    /// Format 1.
    pub coude: Option<IgnoredAny>,
}

#[derive(serde::Deserialize)]
pub struct RawEnd {
    pub equipement: Option<String>,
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

/// Les premiers éléments d'une liste, et leur nombre réel.
pub struct List<T> {
    pub items: Vec<T>,
    pub total: usize,
}

impl<T> Default for List<T> {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            total: 0,
        }
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for List<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Reader<T>(PhantomData<T>);
        impl<'de, T: Deserialize<'de>> Visitor<'de> for Reader<T> {
            type Value = List<T>;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a list")
            }

            fn visit_unit<E>(self) -> Result<List<T>, E> {
                Ok(List::default())
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut list: A) -> Result<List<T>, A::Error> {
                let mut read = List::default();
                while read.items.len() < MAX_OBJECTS {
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
