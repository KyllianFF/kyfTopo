//! Les câbles et les agrégats du tiroir : changer un bout de port, réunir, défaire.

use super::App;
use crate::bar::Bars;
use crate::properties::Deed;
use eframe::egui::Ui;
use kyf_app::Command;
use kyf_app::details;
use kyf_app::model::ObjectId;

impl App {
    /// « Réunir en agrégat… » du menu : la question s'ouvre dans le tiroir.
    pub(super) fn ask_to_unite(&mut self, ui: &Ui, bars: &Bars) {
        if self.session().only_cables().len() > 1 {
            self.open_properties(ui, bars);
            self.properties.unite();
        }
    }

    /// Fait ce que demande un câble ou un agrégat du tiroir.
    pub(super) fn do_deed(&mut self, ui: &Ui, deed: Deed, bars: &Bars) {
        let ctx = ui.ctx();
        self.keep_field(ctx);
        match deed {
            Deed::Swap(link, side) => {
                self.notices.clear();
                let effect = self.tools.swap_port(&link, side, self.open.session_mut());
                self.obey(effect, bars, false, ui);
            }
            Deed::Only(link) => {
                self.session_mut().select(Some(link));
                self.properties.goes_to_list();
            }
            Deed::Settle { device, bundle } => {
                // L'autre bout d'un câble qui quitte la page est sur la sienne.
                self.page_of(&device, ui.ctx());
                self.session_mut().reveal(&device);
                self.properties.show_bundle(bundle);
            }
            Deed::Unite(command) => self.play_union(&command, ctx),
            Deed::Members(command) => {
                let notice = details::entry_notice(self.session().document(), &command);
                match self.session_mut().play(&command) {
                    Ok(Some(_)) => {
                        if let Some(notice) = notice {
                            self.say(notice);
                        }
                    }
                    Ok(None) => {}
                    Err(refused) => self.refuse(&refused, ctx),
                }
            }
            Deed::Unbundle(bundle) => {
                let before = self.session().shared().clone();
                match self.session_mut().play(&Command::Unbundle {
                    bundle: bundle.clone(),
                }) {
                    Ok(Some(_)) => {
                        let now = self.session().version();
                        self.properties.goes_to_list();
                        if let Some(notice) = details::unbundled(&before, &bundle, now) {
                            self.say(notice);
                        }
                    }
                    Ok(None) => {}
                    Err(refused) => self.refuse(&refused, ctx),
                }
            }
        }
    }

    /// Réunit, dit ce qui est fait, et montre l'agrégat de l'équipement que l'on réglait.
    fn play_union(&mut self, command: &Command, ctx: &eframe::egui::Context) {
        let Command::Bundle { ends, .. } = command else {
            return;
        };
        let report = match self.session_mut().play(command) {
            Ok(Some(report)) => report,
            Ok(None) => return,
            Err(refused) => return self.refuse(&refused, ctx),
        };
        let document = self.session().document();
        let notice = details::united(document, &report, ends);
        let made = |device: &ObjectId| {
            let end = ends.iter().find(|end| end.device == *device)?;
            let mut all = document.aggregates().iter();
            let own = all.find(|one| one.device == *device && one.members == end.ports)?;
            Some(own.id.clone())
        };
        if let Some(first) = ends.first() {
            let (device, bundle) = (first.device.clone(), made(&first.device));
            self.properties.united(&device, bundle);
        }
        self.say(notice);
    }
}
