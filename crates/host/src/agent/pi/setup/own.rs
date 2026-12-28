//! Pi run for its own commands: with its folder, as the install at hand has
//! to be started, and never with a session's environment.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

use floti_protocol::channels::pi_setup::PiProvider;

use super::commands::{self, COMMON, LLAMA_CPP, PROVIDERS};
use super::{Document, SetupFiles};
use crate::Result;
use crate::agent::ask::{self, Asked};
use crate::agent::pi::extension::llama;
use crate::agent::pi::{PiBackend, models, packages};
use crate::platform::launcher::Program;

/// How many providers are asked after at once: each is a run of Pi.
const AT_ONCE: usize = 4;

/// What the providers' states were read beside: any change of these files may
/// change them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Beside(models::Stamp);

impl PiBackend {
    /// Whether there is a Pi to set up.
    pub fn is_installed(&self) -> bool {
        self.executable_found().is_some()
    }

    pub fn setup_files(&self) -> SetupFiles {
        SetupFiles::new(&self.settings.agent_dir)
    }

    /// The user's home, where Pi's own commands run.
    pub fn home(&self) -> &Path {
        &self.settings.home
    }

    /// Pi with the arguments of a command of its own, and what it is given.
    ///
    /// # Errors
    ///
    /// The sentence saying why an argument would not reach it whole.
    pub fn own_command(&self, args: &[OsString]) -> Result<Program> {
        let mut program = self.program(args)?;
        program.env.extend(self.settings.env.iter().cloned());
        Ok(program)
    }

    /// Runs one with no window and answers once it has ended.
    pub fn ask_own(&self, args: &[OsString], within: Duration) -> Result<Asked> {
        let run = self.own_command(args)?;
        Ok(ask::ask(&run.program, &run.args, &run.env, within))
    }

    /// A package as Pi's settings name it, in a form a command takes from any
    /// folder.
    pub fn package_from_anywhere(&self, source: &str) -> String {
        packages::from_anywhere(source, &self.settings.agent_dir)
    }

    /// Has the list of models read again by whoever asks next.
    pub fn forget_models(&self) {
        if let Some(executable) = self.executable_found().map(PathBuf::into_os_string) {
            self.catalogs.outdate(&executable);
        }
    }

    pub fn beside(&self) -> Beside {
        Beside(models::Stamp::of(&self.settings.agent_dir))
    }

    /// Every provider and whether it is signed in. One whose models Pi lists
    /// is; Pi is asked after the common ones it does not list; and any other
    /// is not, as long as there was a list. llama.cpp is asked after with the
    /// extension at `llama`, and unknown without it.
    pub fn providers(&self, llama: Option<&Path>) -> Vec<PiProvider> {
        let listed = self.listed().map(|catalog| {
            let named = catalog.models.iter();
            let mut providers: Vec<String> = named
                .filter_map(|model| model.name.split_once('/'))
                .map(|(provider, _)| provider.to_owned())
                .collect();
            providers.dedup();
            providers
        });
        let models_file = self.setup_files().models();
        // With a models.json it ignores, Pi lists nothing at all.
        let sure = listed.is_some() && models_file.as_ref().is_ok_and(|file| file.file.is_ok());
        let listed = listed.unwrap_or_default();
        let is_listed = |id: &str| listed.iter().any(|listed| listed == id);
        let asked: Vec<&str> = COMMON.into_iter().filter(|id| !is_listed(id)).collect();
        let mut answers: Vec<(&str, Option<bool>)> = Vec::new();
        for some in asked.chunks(AT_ONCE) {
            answers.extend(std::thread::scope(|scope| {
                let runs: Vec<_> = some
                    .iter()
                    .map(|id| (*id, scope.spawn(|| self.is_ready(id, llama))))
                    .collect();
                runs.into_iter()
                    .map(|(id, run)| (id, run.join().unwrap_or(None)))
                    .collect::<Vec<_>>()
            }));
        }
        let signed_in = |id: &str| {
            if is_listed(id) {
                return Some(true);
            }
            match answers.iter().find(|(asked, _)| *asked == id) {
                Some((_, answer)) => *answer,
                None => sure.then_some(false),
            }
        };
        let mut providers: Vec<PiProvider> = PROVIDERS
            .iter()
            .map(|(id, name)| PiProvider {
                id: (*id).to_owned(),
                name: (*name).to_owned(),
                signed_in: signed_in(id),
                common: COMMON.contains(id),
            })
            .collect();
        // A server of the user's own is listed with the servers.
        let own = |id: &str| {
            let file = models_file
                .as_ref()
                .ok()
                .and_then(|file| file.file.as_ref().ok());
            file.is_some_and(|file: &Document| {
                super::servers(file).iter().any(|server| server.id == id)
            })
        };
        for id in &listed {
            if !providers.iter().any(|known| known.id == *id) && !own(id) {
                providers.push(PiProvider {
                    id: id.clone(),
                    name: id.clone(),
                    signed_in: Some(true),
                    common: false,
                });
            }
        }
        providers
    }

    fn is_ready(&self, provider: &str, llama: Option<&Path>) -> Option<bool> {
        let within = self.settings.ask_within;
        if provider == LLAMA_CPP {
            let asked = self.ask_own(&llama::state_args(llama?), within).ok()?;
            return llama::state(&asked.answer()?.stderr);
        }
        // Without `--no-refresh` it would renew a token over the network.
        let args = [
            "auth",
            "check",
            "--provider",
            provider,
            "--no-refresh",
            "--json",
        ];
        let asked = self.ask_own(&args.map(OsString::from), within).ok()?;
        let answer = asked.answer()?;
        commands::readiness(answer.code, &answer.stdout)
    }
}
