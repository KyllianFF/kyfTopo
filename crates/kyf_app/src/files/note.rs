//! La fiche d'une copie de reprise : d'où vient le travail.

use kyf_format::MAX_RECOVERY;
use serde::{Deserialize, Serialize};
use std::fmt;
use std::path::PathBuf;

/// Ce que dit `recovery.json`. Elle n'est lue que dans le dossier des reprises de ce poste : un fichier ordinaire peut en porter
/// une, écrite par n'importe qui.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Note {
    /// Le nom de l'onglet.
    pub name: String,
    /// Le fichier du travail, s'il en a un. Il est peut-être sur un partage : dans ce cas, ne pas y toucher sans un geste
    /// de l'utilisateur.
    pub path: Option<PathBuf>,
    /// L'empreinte de ce fichier, quand ce travail en est parti. Une autre : il a changé depuis.
    pub fingerprint: Option<String>,
    /// La date de la copie, en secondes depuis le 1er janvier 1970.
    pub written: u64,
    /// Vrai si l'utilisateur a fermé l'onglet : son travail attend, sans revenir seul.
    pub closed: bool,
}

/// Sans le chemin entier : voir [`super::Place`].
impl fmt::Debug for Note {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Note")
            .field("name", &self.name)
            .field("path", &self.path.as_deref().map(super::jobs::Hidden))
            .field("fingerprint", &self.fingerprint)
            .field("written", &self.written)
            .field("closed", &self.closed)
            .finish()
    }
}

impl Note {
    /// Son texte. Un chemin illisible, ou si long que la fiche ne tiendrait pas, n'y est pas : mieux vaut un travail sans son
    /// chemin que pas de copie.
    pub(crate) fn bytes(&self) -> Vec<u8> {
        let whole = serde_json::to_vec(self).ok();
        whole
            .filter(|bytes| bytes.len() <= MAX_RECOVERY)
            .unwrap_or_else(|| {
                let short = Self {
                    name: kyf_model::shorten(&self.name, kyf_model::MAX_TITLE).0,
                    path: None,
                    ..self.clone()
                };
                serde_json::to_vec(&short).unwrap_or_default()
            })
    }

    /// `None` si ce n'en est pas une.
    pub(crate) fn read(bytes: &[u8]) -> Option<Self> {
        serde_json::from_slice(bytes).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn une_fiche_se_relit_et_tient_toujours() {
        let note = Note {
            name: "Réseau « du » siège".into(),
            path: Some("/schemas/siège.kyftopo".into()),
            fingerprint: Some("0a1b".into()),
            written: 1_798_700_000,
            closed: true,
        };
        assert_eq!(Note::read(&note.bytes()).unwrap(), note);
        let long = Note {
            path: Some("é".repeat(40_000).into()),
            ..note.clone()
        };
        assert!(long.bytes().len() <= MAX_RECOVERY);
        assert_eq!(Note::read(&long.bytes()).unwrap(), Note { path: None, ..note });
        // Un champ de plus, ou de moins, ne gêne pas.
        assert_eq!(Note::read(br#"{"name":"a","plus":1}"#).unwrap().name, "a");
        assert_eq!(Note::read(b"rien"), None);
    }
}
