//! Les parties d'un long essai. Celle qui échoue n'arrête pas les autres : un seul passage dit tous les défauts.

use std::any::Any;
use std::cell::RefCell;
use std::panic::{AssertUnwindSafe, catch_unwind};

/// `tidy` : ce qui remet tout en ordre après un échec, pour que la partie suivante parte du même point.
pub struct Suite<'a> {
    tidy: &'a dyn Fn(),
    failed: RefCell<Vec<String>>,
}

impl<'a> Suite<'a> {
    pub fn new(tidy: &'a dyn Fn()) -> Self {
        let failed = RefCell::default();
        Self { tidy, failed }
    }

    /// Joue une partie.
    pub fn part(&self, name: &str, work: impl FnOnce()) {
        println!("{name}");
        let Err(panic) = catch_unwind(AssertUnwindSafe(work)) else {
            return;
        };
        self.fail(name, &said(&*panic));
        if let Err(panic) = catch_unwind(AssertUnwindSafe(self.tidy)) {
            self.fail(&format!("remettre en ordre après « {name} »"), &said(&*panic));
        }
    }

    /// Ne la joue pas : elle dépend d'une autre, qui a échoué.
    pub fn skip(&self, name: &str, why: &str) {
        self.fail(name, &format!("pas essayé, {why}"));
    }

    fn fail(&self, name: &str, why: &str) {
        println!("ÉCHEC : {name} : {why}");
        self.failed.borrow_mut().push(format!("- {name} : {why}"));
    }

    /// Échoue si une partie a échoué, et les redit toutes.
    #[track_caller]
    pub fn end(self) {
        let failed = self.failed.into_inner();
        assert!(
            failed.is_empty(),
            "{} en échec :\n{}",
            failed.len(),
            failed.join("\n")
        );
    }
}

fn said(panic: &(dyn Any + Send)) -> String {
    let text = panic.downcast_ref::<String>().map(String::as_str);
    let text = text.or_else(|| panic.downcast_ref::<&str>().copied());
    text.unwrap_or("sans un mot").to_owned()
}
