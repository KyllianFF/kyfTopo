//! La session : le schéma ouvert, ses changements, la vue et la recherche. Aucune bibliothèque d'interface ici.

pub mod addresses;
pub mod addressing;
pub mod area_texts;
pub mod arrange;
pub mod bar_texts;
pub mod clipboard;
pub mod details;
pub mod display;
pub mod exporting;
pub mod file_texts;
pub mod files;
pub mod focus;
pub mod following;
pub mod home_texts;
pub mod import;
mod index;
pub mod launch;
pub mod legend;
pub mod neighbours;
pub mod note_texts;
pub mod page_texts;
pub mod plan;
pub mod presenting;
pub mod relations;
pub mod review;
pub mod samples;
pub mod session;
pub mod settings;
pub mod shortcuts;
pub mod tabs;
pub mod texts;
pub mod tidy;
pub mod tools;
pub mod trial;

/// Les types d'équipement et leurs dessins, tels que la fenêtre les emploie.
pub use kyf_catalog as catalog;
/// Comment ranger des équipements choisis.
pub use kyf_edit::Arrange;
/// Les réglages du plan.
pub use kyf_edit::ViewSetting;
/// Ce qui se fait à une zone.
pub use kyf_edit::{AreaCommand, AreaSetting};
/// Ce qui se demande à un schéma, et ce que l'action en rend.
pub use kyf_edit::{Command, Refusal, Report};
/// Les réglages d'un équipement, d'un port et des VLAN.
pub use kyf_edit::{DeviceSetting, PortSetting, RelationSetting, VlanChange, VlanChoice, VlanSetting};
/// Ce que propose le menu des ports, et où un câble se branche.
pub use kyf_edit::{LinkSetting, PlugPort, PortChoice, PortMenu, Side};
/// Ce qui se fait aux pages d'un schéma.
pub use kyf_edit::{PageCommand, page_name};
/// Ce qu'un tracé a dû simplifier.
pub use kyf_layout::Shortcuts;
/// Les textes à écrire sur le plan en plus des noms.
pub use kyf_layout::Texts;
/// Le trait d'un support.
pub use kyf_layout::medium_stroke;
/// Le cadre d'une zone, et sa couleur sur le plan.
pub use kyf_layout::{area_frame, area_token, kind_token};
/// Côté du dessin d'un équipement, selon sa taille.
pub use kyf_layout::{mark as device_mark, side as device_side};
/// Le document, tel que la fenêtre le lit.
pub use kyf_model as model;
/// Le même schéma dans un fichier.
pub use kyf_render as export;
