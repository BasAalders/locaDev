//! One long job at a time: making a new site and installing an update both
//! take the gate, so neither can start while the other runs.

use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Work {
    NewSite,
    Update,
    /// Installing, updating or removing PHP, or building the PATH tools.
    Php,
    /// Bring in a database, Put the old database back, Fix address.
    Import,
    /// Backing up or restoring a site.
    Backup,
}

impl Work {
    /// What the owner is told when this work holds the gate.
    pub fn busy(self) -> &'static str {
        match self {
            Work::NewSite => "A new site is being made.",
            Work::Update => "locaDev is updating. Try again when it has restarted.",
            Work::Php => "PHP is being installed or changed.",
            Work::Import => "A database is being brought in.",
            Work::Backup => "A site is being backed up or restored.",
        }
    }
}

#[derive(Default)]
pub struct Gate(Mutex<Option<Work>>);

/// Holds the gate until dropped, also when its thread panics.
pub struct Pass {
    gate: Arc<Gate>,
}

impl Gate {
    /// Takes the gate for `work`, or says which work holds it. Check and take
    /// are one step under the lock, so two starts can't both get in.
    pub fn begin(self: &Arc<Self>, work: Work) -> Result<Pass, Work> {
        let mut now = self.0.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(other) = *now {
            return Err(other);
        }
        *now = Some(work);
        Ok(Pass { gate: self.clone() })
    }

    pub fn current(&self) -> Option<Work> {
        *self.0.lock().unwrap_or_else(|p| p.into_inner())
    }
}

impl Drop for Pass {
    fn drop(&mut self) {
        *self.gate.0.lock().unwrap_or_else(|p| p.into_inner()) = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn only_one_work_holds_the_gate() {
        let gate = Arc::new(Gate::default());
        let pass = gate.begin(Work::NewSite).unwrap();
        assert_eq!(gate.current(), Some(Work::NewSite));
        assert_eq!(gate.begin(Work::Update).err(), Some(Work::NewSite));
        assert_eq!(gate.begin(Work::NewSite).err(), Some(Work::NewSite));
        drop(pass);
        assert_eq!(gate.current(), None);
        let _update = gate.begin(Work::Update).unwrap();
        assert_eq!(gate.begin(Work::NewSite).err(), Some(Work::Update));
    }

    #[test]
    fn an_import_says_what_it_is() {
        assert_eq!(Work::Import.busy(), "A database is being brought in.");
        let gate = Arc::new(Gate::default());
        let _p = gate.begin(Work::Import).unwrap();
        assert_eq!(gate.begin(Work::NewSite).err(), Some(Work::Import));
    }

    #[test]
    fn a_pass_dropped_by_a_panicking_thread_frees_the_gate() {
        let gate = Arc::new(Gate::default());
        let pass = gate.begin(Work::NewSite).unwrap();
        let r = std::thread::spawn(move || {
            let _pass = pass;
            panic!("job broke");
        })
        .join();
        assert!(r.is_err());
        assert_eq!(gate.current(), None);
        assert!(gate.begin(Work::Update).is_ok());
    }

    #[test]
    fn two_threads_racing_get_one_pass() {
        for _ in 0..200 {
            let gate = Arc::new(Gate::default());
            let barrier = Arc::new(std::sync::Barrier::new(2));
            let handles: Vec<_> = [Work::NewSite, Work::Update]
                .into_iter()
                .map(|w| {
                    let (g, b) = (gate.clone(), barrier.clone());
                    std::thread::spawn(move || {
                        b.wait();
                        // Keep the pass until both have tried.
                        let p = g.begin(w).ok();
                        b.wait();
                        p.is_some()
                    })
                })
                .collect();
            // The barrier's second wait needs both threads; collect after.
            let got: Vec<bool> = handles.into_iter().map(|h| h.join().unwrap()).collect();
            assert_eq!(got.iter().filter(|g| **g).count(), 1, "{got:?}");
        }
    }
}
