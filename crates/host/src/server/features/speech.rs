//! Voice typing (`speech:*`), told to clients and asked for by them.
//!
//! The work is [`Speech`]'s, which follows its setting. This tells how it
//! stands, and writes a text the way the user would have typed it: with the
//! names Floti knows ([`KnownNames`]) and the user's own words, and, where it is
//! in English, cleaned up by what the engine says of its words. A text in
//! another language is written as the model heard it. Where the user has their
//! dictations kept, what became of this one goes to [`Samples`].
//!
//! A client one version older may ask for a cleanup of its own beside it, which
//! no host here has: it is told so, and its asking does nothing.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::{Arc, Weak};
use std::time::Instant;

use floti_protocol::channel::{Later, Router};
use floti_protocol::channels::panels::{KeptPanels, PanelShows};
use floti_protocol::channels::speech::{
    SoundForm, SpeechCancel, SpeechFinish, SpeechPart, SpeechPartName, SpeechSound, SpeechStart,
    SpeechStarted, SpeechState, SpeechStatus, SpeechText, SpeechTurnOff, SpeechTurnOn,
};
use floti_protocol::channels::workspace::{HostSettings, HostSettingsPatch, SpeechWord};
use floti_speech_cleanup::{is_for_cleanup, meant};
use floti_speech_text::{Names, OwnWord, tidy};

use super::blocking::{BlockingRoutes, Ordered};
use super::{Caller, Feature, FeatureContext, LinkBook, ProjectsHandle, WorkspaceContext};
use crate::plugins::Registry;
use crate::server::hosted::{Hosted, label_of, off_runtime};
use crate::session::ClientId;
use crate::speech::SpeechFrom;
use crate::speech::samples::{Finishing, Improved, Sample, Samples, Took};
use crate::speech::service::Speech;
use crate::speech::talks::{Said, Talks};
use crate::workspace::settings::SettingsService;

pub(crate) struct SpeechFeature {
    speech: Arc<Speech>,
    workspace: Arc<WorkspaceContext>,
    names: Arc<KnownNames>,
    samples: Arc<Samples>,
    /// Turning it on and off, in the order it was asked for.
    turned: Ordered,
}

/// What clients are told of it: one thing, with no cleanup that is turned on by
/// itself.
fn state(speech: SpeechPart) -> SpeechState {
    SpeechState {
        speech,
        cleanup: None,
    }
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
        from: &SpeechFrom,
        names: KnownNames,
    ) -> crate::Result<Self> {
        let events = Arc::clone(&context.events);
        let tell = Box::new(move |part: &SpeechPart| {
            if let Err(err) = events.set_state::<SpeechStatus, _>(&state(part.clone())) {
                log_line!("floti host: how voice typing stands could not be told: {err}");
            }
        });
        let speech = Speech::new(from, data, tell);
        context
            .events
            .serve_state::<SpeechStatus, _>(&state(speech.state()))?;

        let turn = speech.follow();
        let settings = &context.workspace.settings;
        if let Ok(now) = settings.read() {
            if now.speech {
                turn(true);
            } else {
                speech.clear_earlier();
            }
        }
        settings.on_change(move |settings: &HostSettings| turn(settings.speech));
        Ok(Self {
            speech: Arc::new(speech),
            workspace: Arc::clone(&context.workspace),
            names: Arc::new(names),
            samples: Arc::new(Samples::new(data, from.pieces())),
            turned: Ordered::default(),
        })
    }
}

fn set(settings: &SettingsService, speech: bool) -> Result<(), String> {
    let patch = HostSettingsPatch {
        speech: Some(speech),
        ..HostSettingsPatch::default()
    };
    let written = settings.write(&patch).map(|_| ());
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
}

/// What was meant with `heard`, and how that came about. A text that is not for
/// the cleanup, as one in another language, stands as it is.
async fn cleaned(heard: &str, talks: &Talks) -> (String, Improved) {
    let asked = is_for_cleanup(heard);
    let tags = if asked {
        talks.mark(heard.to_owned()).await
    } else {
        Err("too short, or not English")
    };
    let improved = Improved {
        asked,
        turned_down: None,
        left_alone: tags.as_ref().err().copied(),
    };
    let text = if asked {
        meant(heard, tags.ok().as_deref())
    } else {
        heard.to_owned()
    };
    (text, improved)
}

/// The answer to a text that is finished, which is `said` once the engine wrote
/// it. `with` reads what it is written with, `talks` has its words marked, and
/// `finishing` keeps it where it is to be kept.
async fn answered(
    said: Later<Said>,
    with: impl FnOnce() -> Written + Send + 'static,
    talks: Talks,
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
    let (text, improved) = cleaned(&heard, &talks).await;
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
                let workspace = Arc::clone(&self.workspace);
                move || {
                    if request.part == SpeechPartName::Speech {
                        speech.available()?;
                        set(&workspace.settings, true)?;
                        speech.again();
                    }
                    Ok(())
                }
            })
            .handle_ordered::<SpeechTurnOff, _>(&self.turned, move |request| {
                let speech = Arc::clone(&self.speech);
                let workspace = Arc::clone(&self.workspace);
                move || {
                    if request.part == SpeechPartName::Speech {
                        set(&workspace.settings, false)?;
                        if request.remove {
                            speech.remove()?;
                        }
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
                let marking = talks.clone();
                let names = Arc::clone(&self.names);
                let workspace = Arc::clone(&self.workspace);
                let with = move || Written {
                    own: own_words(&workspace.settings),
                    known: names.all(),
                };
                Ok(Box::pin(answered(said, with, marking, finishing)))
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
    use crate::speech::engine::{Engines, Packing, Running};
    use crate::speech::samples::tests::{names_in, on_a_slow_disk, recording};
    use crate::testkit::{TestDirs, eventually};

    /// Starts none: a text that is marked by nobody.
    struct NoEngines;

    impl Engines for NoEngines {
        fn start(&self) -> Running {
            unreachable!("nobody talks")
        }

        fn pack(&self) -> Packing {
            unreachable!("nothing is laid out")
        }
    }

    fn nobody_talks() -> Talks {
        Talks::new(Arc::new(NoEngines), Box::new(|| {}))
    }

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
        answered(
            Box::pin(async { Ok(said) }),
            with,
            nobody_talks(),
            finishing,
        )
        .await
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

    #[tokio::test]
    async fn without_marks_the_rules_clean_up_a_text_in_english_and_no_other() {
        let talks = nobody_talks();
        let (text, improved) =
            cleaned("Open the first, scratch that, the second page.", &talks).await;
        assert!(!text.contains("scratch that"), "{text}");
        assert!(improved.asked && improved.left_alone.is_some());

        let german = "Er kommt um acht Uhr, und er bringt das Buch mit.";
        let written = Written {
            own: Vec::new(),
            known: Vec::new(),
        };
        assert_eq!(written.plain(german), german);
        let (text, improved) = cleaned(german, &talks).await;
        assert_eq!(text, german);
        assert!(!improved.asked);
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
