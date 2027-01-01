//! Le calcul du plan sur un autre fil : la fenêtre ne l'attend jamais.
//!
//! Un seul calcul à la fois. Une action faite pendant ce temps rend son résultat périmé : il est jeté, et le suivant part du
//! document le plus récent.

use eframe::egui::Context;
use kyf_app::plan::{Draft, Plan, Version};
use kyf_app::session::Session;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::thread;

/// Un calcul en route.
struct Run {
    version: Version,
    result: Receiver<Plan>,
}

/// Le calcul en route, s'il y en a un.
pub struct Worker {
    run: Option<Run>,
    /// Les états de document dont le calcul a échoué : le recommencer échouerait encore.
    failed: Vec<Version>,
    /// Le plan remplacé, tant que quelqu'un s'en sert : son dernier usage ne doit pas être ici.
    old: Option<Arc<Plan>>,
    compute: fn(Draft) -> Plan,
}

impl Default for Worker {
    fn default() -> Self {
        Self::with(Draft::compute)
    }
}

/// Réveille la fenêtre quand le fil finit, même s'il s'arrête sur une faute.
pub struct Wake(pub Context);

impl Drop for Wake {
    fn drop(&mut self) {
        self.0.request_repaint();
    }
}

impl Worker {
    /// Avec un autre calcul, pour les essais.
    pub fn with(compute: fn(Draft) -> Plan) -> Self {
        Self {
            run: None,
            failed: Vec::new(),
            old: None,
            compute,
        }
    }

    /// À chaque image : rend à la session le plan qui vient d'arriver, puis lance le calcul de celui qui manque. Vrai si le
    /// calcul de ce document vient d'échouer.
    pub fn update(&mut self, ctx: &Context, session: &mut Session) -> bool {
        self.bury();
        let mut has_failed = false;
        if let Some(run) = &self.run {
            match run.result.try_recv() {
                Ok(plan) => {
                    let before = Arc::clone(session.plan());
                    if session.receive(plan) {
                        self.old = Some(before);
                    }
                    self.run = None;
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    self.failed.push(run.version);
                    has_failed = run.version == session.version();
                    self.run = None;
                }
            }
        }
        if self.run.is_none()
            && let Some(draft) = session.draft()
            && !self.has_failed(draft.version())
        {
            let version = draft.version();
            let (sender, result) = channel();
            let (compute, ctx) = (self.compute, ctx.clone());
            let work = move || {
                // Lâché en dernier : le résultat est là, ou ne viendra plus, quand la fenêtre se réveille.
                let _wake = Wake(ctx);
                let sender: Sender<Plan> = sender;
                // Plus personne n'écoute si la fenêtre s'est fermée.
                let _ = sender.send(compute(draft));
            };
            if thread::Builder::new()
                .name("plan".to_owned())
                .spawn(work)
                .is_err()
            {
                self.failed.push(version);
                has_failed = true;
            } else {
                self.run = Some(Run { version, result });
            }
        }
        has_failed
    }

    /// Vrai si un calcul est en route.
    pub fn is_busy(&self) -> bool {
        self.run.is_some()
    }

    /// Vrai si le calcul de cet état a échoué.
    pub fn has_failed(&self, version: Version) -> bool {
        self.failed.contains(&version)
    }

    /// À chaque image où aucun schéma n'attend son plan : ne garde ni l'ancien, ni celui que l'on n'attend plus. Un calcul en route
    /// finit d'abord, pour qu'un second ne parte pas à côté.
    pub fn rest(&mut self) {
        self.bury();
        let Some(run) = &self.run else { return };
        match run.result.try_recv() {
            Ok(plan) => {
                self.run = None;
                scrap(plan);
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => self.run = None,
        }
    }

    /// Détruit l'ancien plan ailleurs : à 2 000 équipements, cela prend le temps d'une demi-image.
    fn bury(&mut self) {
        if self.old.as_ref().is_some_and(|old| Arc::strong_count(old) == 1) {
            scrap(self.old.take());
        }
    }
}

/// Détruit un plan sur un autre fil. Sans fil, il est détruit ici.
pub fn scrap<T: Send + 'static>(plan: T) {
    let _ = thread::Builder::new().spawn(move || drop(plan));
}

#[cfg(test)]
mod tests {
    use super::*;
    use kyf_app::model::Position;
    use kyf_app::{Command, samples};
    use std::time::{Duration, Instant};

    fn shift(session: &mut Session) {
        let objects = vec![session.document().devices()[0].id.clone()];
        let by = Position { x: 20.0, y: 0.0 };
        session.play(&Command::Move { objects, by }).unwrap().unwrap();
    }

    /// Fait tourner la fenêtre jusqu'au repos. Rend le nombre d'échecs annoncés.
    fn settle(worker: &mut Worker, session: &mut Session) -> usize {
        let start = Instant::now();
        let mut failures = 0;
        loop {
            failures += usize::from(worker.update(&Context::default(), session));
            if !worker.is_busy() {
                return failures;
            }
            assert!(start.elapsed() < Duration::from_secs(20));
            thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn le_plan_arrive_et_seul_le_plus_recent_compte() {
        let mut session = Session::new(samples::siege().unwrap());
        let mut worker = Worker::default();
        assert_eq!(settle(&mut worker, &mut session), 0);
        assert!(session.draft().is_none());
        for _ in 0..3 {
            shift(&mut session);
            assert!(!worker.update(&Context::default(), &mut session));
            assert!(worker.is_busy());
        }
        assert_eq!(settle(&mut worker, &mut session), 0);
        assert!(session.draft().is_none());
        assert_eq!(**session.plan().document(), *session.document());
        // L'ancien plan n'est plus gardé par personne : il part.
        worker.update(&Context::default(), &mut session);
        assert!(worker.old.is_none());
    }

    /// Quand plus aucun schéma n'attend son plan, rien n'en garde un : ni l'ancien, ni celui que l'on n'attend plus.
    #[test]
    fn au_repos_aucun_plan_ne_reste() {
        let rests = |worker: &mut Worker| {
            let start = Instant::now();
            while worker.old.is_some() || worker.run.is_some() {
                worker.rest();
                assert!(start.elapsed() < Duration::from_secs(20));
                thread::sleep(Duration::from_millis(1));
            }
        };
        let mut session = Session::new(samples::siege().unwrap());
        let mut worker = Worker::default();
        shift(&mut session);
        let before = Arc::downgrade(session.plan());
        settle(&mut worker, &mut session);
        rests(&mut worker);
        let start = Instant::now();
        while before.strong_count() > 0 {
            assert!(start.elapsed() < Duration::from_secs(20));
            thread::sleep(Duration::from_millis(1));
        }

        // Rouvert pendant le calcul. Tant qu'il dure, un second ne part pas à côté.
        worker.compute = |draft| {
            thread::sleep(Duration::from_millis(200));
            draft.compute()
        };
        shift(&mut session);
        worker.update(&Context::default(), &mut session);
        worker.rest();
        assert!(worker.is_busy());
        rests(&mut worker);
    }

    #[test]
    fn un_calcul_qui_plante_n_arrete_rien() {
        let mut session = Session::new(samples::siege().unwrap());
        let mut worker = Worker::with(|_| panic!("panne voulue"));
        shift(&mut session);
        assert_eq!(settle(&mut worker, &mut session), 1);
        // Le même document n'est pas repris sans fin.
        assert_eq!(settle(&mut worker, &mut session), 0);
        assert!(session.draft().is_some());
        // Un autre l'est, et l'annulation rend tout.
        worker.compute = Draft::compute;
        assert!(session.undo().unwrap());
        assert_eq!(settle(&mut worker, &mut session), 0);
        assert!(session.draft().is_none());
    }
}
