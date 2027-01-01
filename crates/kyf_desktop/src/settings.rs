//! Les réglages de ce poste, et ce qu'ils changent à la fenêtre.

use eframe::egui::{Context, ThemePreference};
use kyf_app::files::Folders;
use kyf_app::settings::{Change, Keeper, Theme};
use std::time::Duration;

/// Les réglages en cours. Sans dossier, ils valent pour cette fenêtre seulement.
#[derive(Default)]
pub struct Settings {
    keeper: Option<Keeper>,
    /// Le dernier thème gardé, ou lu.
    theme: Theme,
}

impl Settings {
    /// Lit ceux de ce poste et les donne à la fenêtre. Avant la première image : elle est déjà dans le bon thème.
    pub fn start(folders: &Folders, ctx: &Context) -> Self {
        let keeper = Keeper::new(folders);
        let theme = keeper.read().theme;
        ctx.set_theme(match theme {
            Theme::System => ThemePreference::System,
            Theme::Light => ThemePreference::Light,
            Theme::Dark => ThemePreference::Dark,
        });
        Self {
            keeper: Some(keeper),
            theme,
        }
    }

    /// À chaque image : garde le thème s'il vient de changer. C'est egui qui le porte, et le menu qui le choisit.
    pub fn follow(&mut self, ctx: &Context) {
        let theme = match ctx.options(|options| options.theme_preference) {
            ThemePreference::System => Theme::System,
            ThemePreference::Light => Theme::Light,
            ThemePreference::Dark => Theme::Dark,
        };
        if std::mem::replace(&mut self.theme, theme) != theme
            && let Some(keeper) = &mut self.keeper
        {
            keeper.keep(Change::Theme(theme));
        }
    }

    /// La fenêtre se ferme.
    pub fn finish(&mut self, limit: Duration) {
        if let Some(keeper) = &mut self.keeper {
            keeper.finish(limit);
        }
    }
}
