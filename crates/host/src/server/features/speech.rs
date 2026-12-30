//! Voice typing (`speech:*`), told to clients and asked for by them.
//!
//! The work is [`Speech`]'s and [`Cleaning`]'s, each of which follows a setting
//! of its own. This tells how both stand, and writes a text the way the user
//! would have typed it, with the names Floti knows ([`KnownNames`]) and the
//! user's own words. Where the cleanup is on it has the last word, and where it
//! has none to say the text stands as it was. Where the user has their dictations
//! kept, what became of this one goes to [`Samples`].

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::time::Instant;

use floti_protocol::channel::{Later, Router};
use floti_protocol::channels::panels::{KeptPanels, PanelShows};
use floti_protocol::channels::speech::{
    SoundForm, SpeechCancel, SpeechFinish, SpeechPart, SpeechPartName, SpeechSound, SpeechStart,
    SpeechStarted, SpeechState, SpeechStatus, SpeechText, SpeechTurnOff, SpeechTurnOn,
};
use floti_protocol::channels::workspace::{HostSettings, HostSettingsPatch, SpeechWord};
use floti_speech_cleanup::is_for_cleanup;
use floti_speech_text::{Names, OwnWord, tidy};

use super::blocking::{BlockingRoutes, Ordered};
use super::{Caller, Events, Feature, FeatureContext, LinkBook, ProjectsHandle, WorkspaceContext};
use crate::plugins::Registry;
use crate::server::hosted::{Hosted, label_of, off_runtime};
use crate::session::ClientId;
use crate::speech::SpeechFrom;
use crate::speech::cleanup::{Cleaning, Ready};
use crate::speech::samples::{Finishing, Improved, Sample, Samples, Took};
use crate::speech::service::{Speech, Tell};
use crate::speech::talks::Said;
use crate::workspace::settings::SettingsService;

pub(crate) struct SpeechFeature {
    speech: Arc<Speech>,
    /// `None` where there is none for this kind of computer.
    cleaning: Option<Arc<Cleaning>>,
    workspace: Arc<WorkspaceContext>,
    names: Arc<KnownNames>,
    samples: Arc<Samples>,
    /// Turning it on and off, in the order it was asked for.
    turned: Ordered,
}

/// Where the programs and the models come from.
pub(crate) struct From {
    pub speech: SpeechFrom,
    pub cleanup: SpeechFrom,
}

/// How both parts stand, told whenever one of them changes. `None` until both
/// are there.
type Stands = Arc<Mutex<Option<SpeechState>>>;

/// What tells a change of one part, for which `put` writes it down.
fn telling(
    stands: &Stands,
    events: &Arc<Events>,
    put: impl Fn(&mut SpeechState, SpeechPart) + Send + Sync + 'static,
) -> Tell {
    let (stands, events) = (Arc::clone(stands), Arc::clone(events));
    Box::new(move |part| {
        // Held while it is told, so nothing older is told after something newer.
        let mut stands = stands.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(state) = &mut *stands else {
            return;
        };
        put(state, part.clone());
        if let Err(err) = events.set_state::<SpeechStatus, _>(state) {
            log_line!("floti host: how voice typing stands could not be told: {err}");
        }
    })
}

/// What Floti knows the names of, for a text to be written with them right.
pub(crate) struct KnownNames {
    /// Weakly: what this is a part of is a part of the host.
    pub hosted: Weak<Hosted>,
    pub projects: ProjectsHandle,
    pub plugins: Registry,
    pub links: Arc<LinkBook>,
}

impl KnownNames {
    /// The names of the running sessions, the projects, the plugins, the files
    /// open in panels and the pages plugins linked. What cannot be read is
    /// left out: the text is worth more than a name in it.
    fn all(&self) -> Vec<String> {
        let mut names = BTreeSet::new();
        if let Some(hosted) = self.hosted.upgrade() {
            let sessions = hosted.list().unwrap_or_default();
            names.extend(sessions.iter().map(label_of));
            let kept = super::panels::kept(&hosted);
            names.extend(kept.iter().flat_map(open_files));
        }
        let projects = self.projects.list(false).unwrap_or_default();
        names.extend(projects.into_iter().map(|project| project.name));
        names.extend(self.plugins.list().into_iter().map(|plugin| plugin.name));
        names.extend(self.links.titles());
        names.retain(|name| !name.trim().is_empty());
        names.into_iter().collect()
    }
}

/// The names of the files and folders open in panels.
fn open_files(kept: &KeptPanels) -> impl Iterator<Item = String> {
    let panels = kept.owners.iter().flat_map(|owner| &owner.panels);
    panels.filter_map(|panel| match &panel.shows {
        PanelShows::File { path } => Path::new(path)
            .file_name()
            .map(|name| name.to_string_lossy().into_owned()),
        _ => None,
    })
}

impl SpeechFeature {
    /// Does as the settings say, and follows every change to them. Settings
    /// that cannot be read count as off.
    pub fn new(
        context: &FeatureContext,
        data: &Path,
        from: &From,
        names: KnownNames,
    ) -> crate::Result<Self> {
        let events = &context.events;
        let stands = Stands::default();
        let told = telling(&stands, events, |state, part| state.speech = part);
        let speech = Speech::new(from.speech.pieces(), data, told);
        let told = telling(&stands, events, |state, part| state.cleanup = Some(part));
        let settings = &context.workspace.settings;
        let words = Arc::clone(&context.workspace);
        let own = Box::new(move || own_words(&words.settings));
        let cleaning = Cleaning::new(&from.cleanup, data, &speech, own, told).map(Arc::new);
        let state = SpeechState {
            speech: speech.state(),
            cleanup: cleaning.as_ref().map(|cleaning| cleaning.state()),
        };
        events.serve_state::<SpeechStatus, _>(&state)?;
        *stands.lock().unwrap_or_else(PoisonError::into_inner) = Some(state);

        let turn_speech = speech.follow();
        let turn_cleaning = cleaning.as_ref().map(|cleaning| cleaning.follow());
        let turn = move |settings: &HostSettings| {
            turn_speech(settings.speech);
            // Without what was said there is nothing to clean up.
            if let Some(turn) = &turn_cleaning {
                turn(settings.speech && settings.speech_cleanup);
            }
        };
        let now = settings.read().ok();
        if let Some(now) = &now {
            turn(now);
        }
        // Its prompts have the user's own words in them, and are read anew when
        // those change, before anybody waits for it.
        let reads_anew = cleaning.as_ref().map(Arc::downgrade);
        let last = Mutex::new(now.map(|now| now.speech_words).unwrap_or_default());
        settings.on_change(move |settings: &HostSettings| {
            turn(settings);
            let mut last = last.lock().unwrap_or_else(PoisonError::into_inner);
            if *last == settings.speech_words {
                return;
            }
            last.clone_from(&settings.speech_words);
            let cleaning = reads_anew.as_ref().and_then(Weak::upgrade);
            if let Some(cleaner) = cleaning.and_then(|cleaning| cleaning.ready()) {
                cleaner.wake(as_own(&settings.speech_words));
            }
        });
        Ok(Self {
            speech: Arc::new(speech),
            cleaning,
            workspace: Arc::clone(&context.workspace),
            names: Arc::new(names),
            samples: Arc::new(Samples::new(
                data,
                from.speech.pieces(),
                from.cleanup.cleanup_pieces(),
            )),
            turned: Ordered::default(),
        })
    }

    /// Who cleans up a text, while that is on and ready.
    fn cleaner(&self) -> Option<Ready> {
        self.cleaning.as_ref()?.ready()
    }

    /// Has the cleanup ready for when somebody who begins to talk is done.
    fn wake_cleaner(&self) {
        let Some(cleaner) = self.cleaner() else {
            return;
        };
        let workspace = Arc::clone(&self.workspace);
        tokio::spawn(off_runtime(move || {
            cleaner.wake(own_words(&workspace.settings));
            Ok(())
        }));
    }
}

/// What turning it on says where it is not known at all.
const NO_CLEANUP: &str = "Improved dictation is not available on this computer.";

const SPEECH_FIRST: &str = "Improved dictation needs Speech dictation, which is off.";

/// The settings of the two parts, each left as it is where it is `None`.
fn only(speech: Option<bool>, speech_cleanup: Option<bool>) -> HostSettingsPatch {
    HostSettingsPatch {
        speech,
        speech_cleanup,
        ..HostSettingsPatch::default()
    }
}

fn set(settings: &SettingsService, patch: &HostSettingsPatch) -> Result<(), String> {
    let written = settings.write(patch).map(|_| ());
    written.map_err(|err| err.to_string())
}

/// The user's own words, or none where they cannot be read: a text is worth
/// more than a word in it.
fn own_words(settings: &SettingsService) -> Vec<OwnWord> {
    let own = settings.read().map(|now| now.speech_words);
    as_own(&own.unwrap_or_default())
}

fn as_own(words: &[SpeechWord]) -> Vec<OwnWord> {
    let own = words.iter().cloned();
    own.map(|SpeechWord { word, heard, what }| OwnWord { word, heard, what })
        .collect()
}

/// What a text is written with.
struct Written {
    own: Vec<OwnWord>,
    known: Vec<String>,
}

impl Written {
    /// `said` with the rules, the user's own words and the names.
    fn plain(&self, said: &str) -> String {
        let (own, known) = (&self.own, &self.known);
        tidy(said, &Names { own, known })
    }

    /// What was meant with `heard`, or it where the cleanup says nothing, and
    /// how that came about.
    async fn cleaned(&self, heard: &str, cleaner: Option<Ready>) -> (String, Improved) {
        let (asked, cleaned) = match cleaner {
            Some(cleaner) if is_for_cleanup(heard) => (true, cleaner.clean(heard, &self.own).await),
            Some(_) => (false, Err("too short, or not English")),
            None => (false, Err("it is off, or not ready")),
        };
        let improved = Improved {
            asked,
            turned_down: cleaned.as_ref().ok().and_then(|done| done.turned_down),
            left_alone: cleaned.as_ref().err().copied(),
        };
        let text = cleaned.map_or_else(|_| heard.to_owned(), |cleaned| cleaned.text);
        (text, improved)
    }
}

/// The answer to a text that is finished, which is `said` once the engine wrote
/// it. `with` reads what it is written with, and `finishing` keeps it where it is
/// to be kept.
async fn answered(
    said: Later<Said>,
    with: impl FnOnce() -> Written + Send + 'static,
    cleaner: Option<Ready>,
    finishing: Option<Finishing>,
) -> Result<SpeechText, String> {
    let finished = Instant::now();
    let Said {
        text: said,
        recording,
    } = said.await?;
    let written_down = Instant::now();
    // The names and the words are on the disk.
    let (written, said, heard) = off_runtime(move || {
        let written = with();
        let heard = written.plain(&said);
        Ok((written, said, heard))
    })
    .await?;
    let tidied = Instant::now();
    let (text, improved) = written.cleaned(&heard, cleaner).await;
    if let (Some(recording), Some(finishing)) = (recording, finishing) {
        let id = finishing.id();
        // The answer does not wait for it.
        finishing.keep(Sample {
            id,
            recording,
            said,
            heard: heard.clone(),
            text: text.clone(),
            improved,
            took: Took {
                speech: written_down - finished,
                rules: tidied - written_down,
                cleanup: tidied.elapsed(),
            },
            words: written.own,
            names: written.known,
        });
    }
    Ok(SpeechText { heard, text })
}

impl Feature for SpeechFeature {
    fn requests<'a>(&'a self, caller: Caller, router: &mut Router<'a>) {
        let client = caller.client;
        let talks = self.speech.talks();
        router
            .handle_ordered::<SpeechTurnOn, _>(&self.turned, move |request| {
                let speech = Arc::clone(&self.speech);
                let cleaning = self.cleaning.clone();
                let workspace = Arc::clone(&self.workspace);
                move || {
                    match request.part {
                        SpeechPartName::Speech => {
                            speech.available()?;
                            set(&workspace.settings, &only(Some(true), None))?;
                            speech.again();
                        }
                        SpeechPartName::Cleanup => {
                            let cleaning = cleaning.ok_or(NO_CLEANUP)?;
                            cleaning.available()?;
                            let now = workspace.settings.read();
                            if !now.map_err(|err| err.to_string())?.speech {
                                return Err(SPEECH_FIRST.to_owned());
                            }
                            set(&workspace.settings, &only(None, Some(true)))?;
                            cleaning.again();
                        }
                    }
                    Ok(())
                }
            })
            .handle_ordered::<SpeechTurnOff, _>(&self.turned, move |request| {
                let speech = Arc::clone(&self.speech);
                let cleaning = self.cleaning.clone();
                let workspace = Arc::clone(&self.workspace);
                move || {
                    // The cleanup goes with it, setting and files.
                    let all = request.part == SpeechPartName::Speech;
                    let off = only(all.then_some(false), Some(false));
                    set(&workspace.settings, &off)?;
                    if request.remove {
                        let cleaning = cleaning.as_ref().map_or(Ok(()), |each| each.remove());
                        if all {
                            speech.remove()?;
                        }
                        cleaning?;
                    }
                    Ok(())
                }
            })
            // These begin as they are routed, so a text's sound stays in its
            // order, and only their answers are waited for.
            .handle_later::<SpeechStart>(move |request| {
                let SoundForm { encoding, .. } = request.form;
                let taken = SoundForm {
                    encoding,
                    ..SoundForm::SPEECH
                };
                if request.form != taken {
                    return Err("This computer takes sound at 16 kHz with one channel.".to_owned());
                }
                let recording = self.samples.recording(encoding);
                let kept = recording.is_some().then(|| Arc::clone(&self.samples));
                let begun = self.speech.start(client, encoding, recording)?;
                self.wake_cleaner();
                Ok(Box::pin(async move {
                    let id = begun.await?;
                    // Before the client knows the id, and so can cancel it.
                    if let Some(samples) = kept {
                        samples.begun(client, id);
                    }
                    Ok(SpeechStarted { id })
                }))
            })
            .handle_later::<SpeechSound>(move |request| {
                Ok(Box::pin(talks.sound(client, request.id, request.sound.0)))
            })
            .handle_later::<SpeechFinish>(move |request| {
                let said = talks.finish(client, request.id);
                let finishing = self.samples.finishing(client, request.id);
                let cleaner = self.cleaner();
                let names = Arc::clone(&self.names);
                let workspace = Arc::clone(&self.workspace);
                let with = move || Written {
                    own: own_words(&workspace.settings),
                    known: names.all(),
                };
                Ok(Box::pin(answered(said, with, cleaner, finishing)))
            })
            .handle_later::<SpeechCancel>(move |request| {
                talks.cancel(client, request.id);
                self.samples.cancel(client, request.id);
                Ok(Box::pin(async { Ok(()) }))
            });
    }

    fn client_left(&self, client: ClientId) {
        self.speech.talks().left(client);
        self.samples.left(client);
    }
}

#[cfg(test)]
mod tests {
    use floti_protocol::channels::panels::{KeptPanel, OwnerPanels, PanelOwner};

    use super::*;
    use crate::speech::samples::tests::{names_in, on_a_slow_disk, recording};
    use crate::testkit::{TestDirs, eventually};

    /// The answer to "hello" from a client whose dictation `samples` keeps.
    async fn answer_to_hello(samples: &Arc<Samples>, id: u64) -> Result<SpeechText, String> {
        let client = ClientId(1);
        samples.begun(client, id);
        let said = Said {
            text: "um hello".into(),
            recording: Some(recording()),
        };
        let with = || Written {
            own: Vec::new(),
            known: Vec::new(),
        };
        let finishing = samples.finishing(client, id);
        assert!(finishing.is_some());
        answered(Box::pin(async { Ok(said) }), with, None, finishing).await
    }

    #[tokio::test]
    async fn a_client_gets_its_text_whatever_the_disk_for_the_samples_does() {
        let dirs = TestDirs::new();
        let (samples, disk) = on_a_slow_disk(&dirs);
        let samples = Arc::new(samples);
        // The disk has not answered, and does not until the client has its text:
        // it would give up waiting for the test otherwise, and leave no files.
        assert_eq!(answer_to_hello(&samples, 1).await.unwrap().text, "hello");
        assert!(names_in(&dirs).is_empty());
        disk.send(Ok(())).unwrap();
        disk.send(Ok(())).unwrap();
        eventually("both files are there", || {
            let names = names_in(&dirs);
            let is_whole = |name: &String| !name.starts_with('.');
            (names.len() == 2 && names.iter().all(is_whole)).then_some(())
        })
        .await;

        disk.send(Err(std::io::ErrorKind::StorageFull.into()))
            .unwrap();
        assert_eq!(answer_to_hello(&samples, 2).await.unwrap().text, "hello");
    }

    #[test]
    fn a_text_is_written_with_the_users_words_and_the_names_floti_knows() {
        let written = Written {
            own: vec![OwnWord {
                word: "Trackr".into(),
                heard: vec!["tracker".into()],
                what: None,
            }],
            known: vec!["Longship".to_owned()],
        };
        let text = written.plain("um open longship in tracker");
        assert!(text.contains("Longship"), "{text}");
        assert!(text.contains("Trackr"), "{text}");
        assert!(!text.contains("um "), "{text}");
    }

    #[test]
    fn a_file_in_a_panel_is_known_by_its_name() {
        let panel = |shows| KeptPanel {
            id: 1,
            shows,
            maker: None,
            kept: false,
            opened_at: String::new(),
            session: None,
        };
        let kept = KeptPanels {
            owners: vec![OwnerPanels {
                owner: PanelOwner::Group { group: "g".into() },
                panels: vec![
                    panel(PanelShows::File {
                        path: "/work/a project/settingsTable.ts".into(),
                    }),
                    panel(PanelShows::Page {
                        address: "https://example.com/".into(),
                    }),
                ],
            }],
        };
        let names: Vec<_> = open_files(&kept).collect();
        assert_eq!(names, ["settingsTable.ts"]);
    }
}
