use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Mutex;
use std::time::Instant;

use crate::config::Config;

pub const WINDOW_LABEL: &str = "main";
pub const START_URL: &str = "https://muse.ai";

/// Passed by the autostart entry so a launch from the registry is known to be
/// an automatic one.
pub const AUTOSTART_ARG: &str = "--autostart";

/// Where the shell is in its life cycle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Visible,
    HiddenSuspended,
    /// The destroy has been asked for but the window may still exist. Kept
    /// separate from `Destroyed` so a summon in between can never race a
    /// half dead window.
    Destroying,
    Destroyed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    Summon,
    Hide,
    Threshold,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Show,
    Focus,
    Resume,
    Suspend,
    HideWindow,
    Destroy,
    Recreate,
}

/// The whole weight design is this function. It is pure so it can be tested
/// without a WebView, and it is the only place that changes phase.
pub fn decide(phase: Phase, event: Event, keep_ready: bool) -> (Phase, Vec<Action>) {
    use Action::*;
    use Event::*;
    use Phase::*;

    match (phase, event) {
        (Visible, Summon) => (Visible, vec![Show, Focus]),
        // The window has to be hidden before TrySuspend is requested: WebView2
        // refuses to suspend a visible controller.
        (Visible, Hide) => (HiddenSuspended, vec![HideWindow, Suspend]),
        (Visible, Threshold) => (Visible, Vec::new()),
        (HiddenSuspended, Summon) => (Visible, vec![Resume, Show, Focus]),
        (HiddenSuspended, Hide) => (HiddenSuspended, Vec::new()),
        (HiddenSuspended, Threshold) => {
            if keep_ready {
                (HiddenSuspended, Vec::new())
            } else {
                (Destroying, vec![Destroy])
            }
        }
        // A summon while the destroy is in flight must not be lost. Recreate
        // shows the existing window if it is still alive and builds a new one
        // only when the destroy really completed.
        (Destroying, Summon) => (Visible, vec![Recreate]),
        (Destroying, Hide) => (Destroying, Vec::new()),
        (Destroying, Threshold) => (Destroying, Vec::new()),
        (Destroyed, Summon) => (Visible, vec![Recreate]),
        (Destroyed, Hide) => (Destroyed, Vec::new()),
        (Destroyed, Threshold) => (Destroyed, Vec::new()),
    }
}

pub struct Paths {
    pub profile_gpu_on: PathBuf,
    pub profile_gpu_off: PathBuf,
    pub config_file: PathBuf,
}

pub struct AppCore {
    pub paths: Paths,
    pub downloads_dir: PathBuf,
    pub config: Mutex<Config>,
    pub phase: Mutex<Phase>,
    pub hidden_since: Mutex<Option<Instant>>,
    /// Set right before a deliberate window destroy so the close handler lets it through.
    pub destroy_allowed: AtomicBool,
}

impl AppCore {
    pub fn config_snapshot(&self) -> Config {
        self.config.lock().expect("config lock").clone()
    }

    pub fn set_config(&self, config: Config) {
        *self.config.lock().expect("config lock") = config;
    }

    /// Reads, changes and writes the config as one step under one lock, so two
    /// changes made at the same moment cannot overwrite each other.
    pub fn update_config<T>(
        &self,
        change: impl FnOnce(&mut Config) -> T,
    ) -> (T, std::io::Result<()>) {
        let mut config = self.config.lock().expect("config lock");
        let result = change(&mut config);
        config.sanitize();
        let saved = crate::config::save(&self.paths.config_file, &config);
        (result, saved)
    }

    pub fn phase_now(&self) -> Phase {
        *self.phase.lock().expect("phase lock")
    }

    pub fn set_phase(&self, next: Phase) {
        *self.phase.lock().expect("phase lock") = next;
    }

    /// Runs one event through the state machine and returns the work to do.
    pub fn dispatch(&self, event: Event) -> Vec<Action> {
        let keep_ready = self.config_snapshot().keep_ready;
        let mut phase = self.phase.lock().expect("phase lock");
        let (next, actions) = decide(*phase, event, keep_ready);
        *phase = next;

        let mut hidden_since = self.hidden_since.lock().expect("hidden lock");
        match event {
            Event::Hide => *hidden_since = Some(Instant::now()),
            Event::Summon => *hidden_since = None,
            Event::Threshold => {
                if next == Phase::Destroyed || next == Phase::Destroying {
                    *hidden_since = None;
                }
            }
        }

        actions
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hiding_a_visible_window_hides_before_it_suspends() {
        let (phase, actions) = decide(Phase::Visible, Event::Hide, false);
        assert_eq!(phase, Phase::HiddenSuspended);
        assert_eq!(actions, vec![Action::HideWindow, Action::Suspend]);
    }

    #[test]
    fn summoning_a_suspended_window_resumes_before_showing() {
        let (phase, actions) = decide(Phase::HiddenSuspended, Event::Summon, false);
        assert_eq!(phase, Phase::Visible);
        assert_eq!(actions, vec![Action::Resume, Action::Show, Action::Focus]);
    }

    #[test]
    fn threshold_destroys_the_webview_when_keep_ready_is_off() {
        let (phase, actions) = decide(Phase::HiddenSuspended, Event::Threshold, false);
        assert_eq!(phase, Phase::Destroying);
        assert_eq!(actions, vec![Action::Destroy]);
    }

    #[test]
    fn threshold_keeps_the_webview_when_keep_ready_is_on() {
        let (phase, actions) = decide(Phase::HiddenSuspended, Event::Threshold, true);
        assert_eq!(phase, Phase::HiddenSuspended);
        assert!(actions.is_empty());
    }

    #[test]
    fn summoning_a_destroyed_window_recreates_it() {
        let (phase, actions) = decide(Phase::Destroyed, Event::Summon, false);
        assert_eq!(phase, Phase::Visible);
        assert_eq!(actions, vec![Action::Recreate]);
    }

    #[test]
    fn a_summon_during_the_destroy_is_not_lost() {
        let (phase, actions) = decide(Phase::Destroying, Event::Summon, false);
        assert_eq!(phase, Phase::Visible);
        assert_eq!(actions, vec![Action::Recreate]);
    }

    #[test]
    fn destroying_is_sticky_against_hide_and_threshold() {
        for event in [Event::Hide, Event::Threshold] {
            let (phase, actions) = decide(Phase::Destroying, event, false);
            assert_eq!(phase, Phase::Destroying);
            assert!(actions.is_empty());
        }
    }

    #[test]
    fn threshold_never_fires_while_visible() {
        let (phase, actions) = decide(Phase::Visible, Event::Threshold, false);
        assert_eq!(phase, Phase::Visible);
        assert!(actions.is_empty());
    }

    #[test]
    fn hide_while_already_destroyed_does_nothing() {
        let (phase, actions) = decide(Phase::Destroyed, Event::Hide, false);
        assert_eq!(phase, Phase::Destroyed);
        assert!(actions.is_empty());
    }

    #[test]
    fn repeated_cycles_always_return_to_the_same_phase() {
        for _ in 0..5 {
            let (phase, _) = decide(Phase::Visible, Event::Hide, false);
            assert_eq!(phase, Phase::HiddenSuspended);
            let (phase, _) = decide(phase, Event::Threshold, false);
            assert_eq!(phase, Phase::Destroying);
            let (phase, _) = decide(phase, Event::Summon, false);
            assert_eq!(phase, Phase::Visible);
        }
    }
}
