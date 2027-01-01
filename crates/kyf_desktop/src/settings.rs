//! Les réglages de ce poste, et ce qu'ils changent à la fenêtre.
//!
//! Ce qui se lit en dessinant, loin d'ici, est retenu par egui : le quadrillage, le relief, la durée des animations, la taille du texte.

use eframe::egui::{Context, Id, Style, ThemePreference, Vec2, vec2};
use kyf_app::files::Folders;
use kyf_app::settings::{Change, Ending, Keeper, Motion, Settings as Kept, TEXT_SIZES, Theme};

/// La fenêtre ne descend pas sous cette taille, en points : un texte plus grand ne doit pas y couper la page.
pub const LEAST: Vec2 = vec2(470.0, 540.0);

/// Les réglages en cours. Sans dossier, ils valent pour cette fenêtre seulement.
#[derive(Default)]
pub struct Settings {
    keeper: Option<Keeper>,
    now: Kept,
}

impl Settings {
    /// Lit ceux de ce poste et les donne à la fenêtre. Avant la première image : elle est déjà dans le bon thème.
    pub fn start(folders: &Folders, ctx: &Context) -> Self {
        let waking = ctx.clone();
        let keeper = Keeper::new(folders).waking(move || waking.request_repaint());
        let now = keeper.read();
        ctx.set_theme(match now.theme {
            Theme::System => ThemePreference::System,
            Theme::Light => ThemePreference::Light,
            Theme::Dark => ThemePreference::Dark,
        });
        let own = Self {
            keeper: Some(keeper),
            now,
        };
        own.give(ctx);
        // Dès la première image, tant que la fenêtre n'a pas dit sa taille. `follow` corrige, si elle est trop petite.
        ctx.set_zoom_factor(f32::from(own.now.text_size) / 100.0);
        own
    }

    /// Tels qu'ils sont maintenant.
    pub fn now(&self) -> &Kept {
        &self.now
    }

    /// Les choix que le disque refuse encore.
    pub fn unsaved(&self) -> Vec<Change> {
        self.keeper.as_ref().map_or_else(Vec::new, Keeper::unsaved)
    }

    /// À chaque image : garde le thème s'il vient de changer, et donne au texte la taille que la fenêtre permet. Le thème, c'est egui qui le
    /// porte, et le menu ou la page qui le choisit.
    pub fn follow(&mut self, ctx: &Context) {
        let theme = match ctx.options(|options| options.theme_preference) {
            ThemePreference::System => Theme::System,
            ThemePreference::Light => Theme::Light,
            ThemePreference::Dark => Theme::Dark,
        };
        if self.now.theme != theme {
            self.keep(Change::Theme(theme));
        }
        let share = f32::from(self.fitting(ctx)) / 100.0;
        if (ctx.zoom_factor() - share).abs() > 0.001 {
            ctx.set_zoom_factor(share);
        }
    }

    /// La taille du texte que la fenêtre permet, en centièmes : celle qui est choisie, ou la plus grande qui tient.
    pub fn fitting(&self, ctx: &Context) -> u16 {
        let wanted = self.now.text_size;
        let window = ctx.content_rect().size() * ctx.zoom_factor();
        let fits = |size: &u16| {
            let share = f32::from(*size) / 100.0;
            // Un demi-point : l'arrondi d'un écran à 150 % ne doit pas faire changer la taille.
            let room = window / share + Vec2::splat(0.5);
            *size <= 100 || room.x >= LEAST.x && room.y >= LEAST.y
        };
        let sizes = TEXT_SIZES.into_iter().rev();
        sizes.filter(|size| *size <= wanted).find(fits).unwrap_or(wanted)
    }

    /// Change un réglage : il prend effet tout de suite, et se garde.
    pub fn change(&mut self, change: Change, ctx: &Context) {
        if let Change::Theme(theme) = &change {
            ctx.set_theme(match theme {
                Theme::System => ThemePreference::System,
                Theme::Light => ThemePreference::Light,
                Theme::Dark => ThemePreference::Dark,
            });
        }
        self.keep(change);
        self.give(ctx);
        ctx.request_repaint();
    }

    fn keep(&mut self, change: Change) {
        self.now.apply(&change);
        if let Some(keeper) = &mut self.keeper {
            keeper.keep(change);
        }
    }

    /// Ce qui se lit en dessinant.
    fn give(&self, ctx: &Context) {
        ctx.data_mut(|data| data.insert_temp(grid_id(), self.now.has_grid));
        set_motion(ctx, |own| own.wanted = self.now.motion);
    }

    /// La fenêtre se ferme, sans attendre le disque.
    pub fn leave(&mut self) {
        if let Some(keeper) = &mut self.keeper {
            keeper.leave();
        }
    }

    /// De quoi attendre ce qui reste à écrire, une fois la fenêtre partie.
    pub fn ending(&self) -> Ending {
        self.keeper.as_ref().map(Keeper::ending).unwrap_or_default()
    }
}

fn grid_id() -> Id {
    Id::unique("quadrillage")
}

/// Vrai si le quadrillage se voit.
pub fn has_grid(ctx: &Context) -> bool {
    ctx.data(|data| data.get_temp(grid_id())).unwrap_or(true)
}

/// Ce qui bouge : le réglage, et ce que dit Windows.
#[derive(Clone, Copy, Default, PartialEq)]
struct Moves {
    wanted: Motion,
    /// `None` : on ne le lui a pas demandé.
    windows: Option<bool>,
}

fn motion_id() -> Id {
    Id::unique("animations")
}

fn moves(ctx: &Context) -> Moves {
    ctx.data(|data| data.get_temp(motion_id())).unwrap_or_default()
}

fn set_motion(ctx: &Context, change: impl FnOnce(&mut Moves)) {
    let before = moves(ctx);
    let mut now = before;
    change(&mut now);
    if now == before {
        return;
    }
    ctx.data_mut(|data| data.insert_temp(motion_id(), now));
    let moves = now.wanted != Motion::Still && now.windows != Some(false);
    let length = if moves {
        Style::default().animation_time
    } else {
        0.0
    };
    // egui suit la même durée pour ses propres animations, et le plan la regarde aussi.
    ctx.all_styles_mut(|style| style.animation_time = length);
}

/// Windows demande que rien ne bouge, ou ne le demande plus. Il passe avant le réglage.
#[cfg(windows)]
pub fn set_windows_motion(ctx: &Context, moves: bool) {
    set_motion(ctx, |own| own.windows = Some(moves));
}

/// Vrai si les équipements se soulèvent sous la souris.
pub fn has_relief(ctx: &Context) -> bool {
    ctx.global_style().animation_time > 0.0 && moves(ctx).wanted == Motion::All
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Windows passe avant le réglage : s'il demande que rien ne bouge, rien ne bouge. Et rallumé, le réglage vaut de nouveau.
    #[test]
    fn windows_passe_avant_le_reglage_des_animations() {
        let ctx = Context::default();
        let mut own = Settings::default();
        let moves = |ctx: &Context| (ctx.global_style().animation_time > 0.0, has_relief(ctx));
        assert_eq!(moves(&ctx), (true, true));
        own.change(Change::Motion(Motion::Essential), &ctx);
        assert_eq!(moves(&ctx), (true, false));
        own.change(Change::Motion(Motion::Still), &ctx);
        assert_eq!(moves(&ctx), (false, false));
        own.change(Change::Motion(Motion::All), &ctx);
        set_motion(&ctx, |own| own.windows = Some(false));
        assert_eq!(moves(&ctx), (false, false));
        own.change(Change::Motion(Motion::Essential), &ctx);
        own.change(Change::Motion(Motion::All), &ctx);
        assert_eq!(moves(&ctx), (false, false));
        set_motion(&ctx, |own| own.windows = Some(true));
        assert_eq!(moves(&ctx), (true, true));
    }
}
