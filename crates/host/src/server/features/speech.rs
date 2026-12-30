//! Voice typing (`speech:*`), told to clients and asked for by them.
//!
//! The work is [`Speech`]'s. This follows the `speech` setting with it, and
//! writes a text the way the user would have typed it, with the names Floti
//! knows ([`KnownNames`]) and the user's own words.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::{Arc, Weak};

use floti_protocol::channel::Router;
use floti_protocol::channels::panels::{KeptPanels, PanelShows};
use floti_protocol::channels::speech::{
    SoundForm, SpeechCancel, SpeechFinish, SpeechPartName, SpeechSound, SpeechStart, SpeechStarted,
    SpeechState, SpeechStatus, SpeechText, SpeechTurnOff, SpeechTurnOn,
};
use floti_protocol::channels::workspace::{HostSettings, HostSettingsPatch, SpeechWord};
use floti_speech_text::{Names, OwnWord, tidy};

use super::blocking::{BlockingRoutes, Ordered};
use super::{Caller, Feature, FeatureContext, LinkBook, ProjectsHandle, WorkspaceContext};
use crate::plugins::Registry;
use crate::server::hosted::{Hosted, label_of, off_runtime};
use crate::session::ClientId;
use crate::speech::SpeechFrom;
use crate::speech::service::Speech;
use crate::workspace::settings::SettingsService;

pub(crate) struct SpeechFeature {
    speech: Arc<Speech>,
    workspace: Arc<WorkspaceContext>,
    names: Arc<KnownNames>,
    /// Turning it on and off, in the order it was asked for.
    turned: Ordered,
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
        let speech = Speech::new(
            from.pieces(),
            data,
            Box::new(move |state: &SpeechState| {
                if let Err(err) = events.set_state::<SpeechStatus, _>(state) {
                    log_line!("floti host: how voice typing stands could not be told: {err}");
                }
            }),
        );
        context
            .events
            .serve_state::<SpeechStatus, _>(&speech.state())?;
        let settings = &context.workspace.settings;
        let turn = speech.follow();
        if let Ok(now) = settings.read() {
            turn(now.speech);
        }
        settings.on_change(move |settings: &HostSettings| turn(settings.speech));
        Ok(Self {
            speech: Arc::new(speech),
            workspace: Arc::clone(&context.workspace),
            names: Arc::new(names),
            turned: Ordered::default(),
        })
    }
}

/// Refuses the part this host does not have.
fn only_speech(part: SpeechPartName) -> Result<(), String> {
    match part {
        SpeechPartName::Speech => Ok(()),
        SpeechPartName::Cleanup => {
            Err("Tidying with a language model is not available on this computer.".to_owned())
        }
    }
}

fn set(settings: &SettingsService, on: bool) -> Result<(), String> {
    settings
        .write(&HostSettingsPatch {
            speech: Some(on),
            ..HostSettingsPatch::default()
        })
        .map(|_| ())
        .map_err(|err| err.to_string())
}

/// `heard` as the user would have typed it.
fn written(heard: String, own: Vec<SpeechWord>, known: &[String]) -> SpeechText {
    let own: Vec<OwnWord> = own
        .into_iter()
        .map(|SpeechWord { word, heard, what }| OwnWord { word, heard, what })
        .collect();
    let text = tidy(&heard, &Names { own: &own, known });
    SpeechText { heard, text }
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
                    only_speech(request.part)?;
                    speech.available()?;
                    set(&workspace.settings, true)?;
                    speech.again();
                    Ok(())
                }
            })
            .handle_ordered::<SpeechTurnOff, _>(&self.turned, move |request| {
                let speech = Arc::clone(&self.speech);
                let workspace = Arc::clone(&self.workspace);
                move || {
                    only_speech(request.part)?;
                    set(&workspace.settings, false)?;
                    if request.remove {
                        speech.remove()?;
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
                let begun = self.speech.start(client, encoding)?;
                Ok(Box::pin(async move {
                    begun.await.map(|id| SpeechStarted { id })
                }))
            })
            .handle_later::<SpeechSound>(move |request| {
                Ok(Box::pin(talks.sound(client, request.id, request.sound.0)))
            })
            .handle_later::<SpeechFinish>(move |request| {
                let heard = talks.finish(client, request.id);
                let names = Arc::clone(&self.names);
                let workspace = Arc::clone(&self.workspace);
                Ok(Box::pin(async move {
                    let heard = heard.await?;
                    // The names and the words are on the disk.
                    off_runtime(move || {
                        let own = workspace.settings.read().map(|now| now.speech_words);
                        Ok(written(heard, own.unwrap_or_default(), &names.all()))
                    })
                    .await
                }))
            })
            .handle_later::<SpeechCancel>(move |request| {
                talks.cancel(client, request.id);
                Ok(Box::pin(async { Ok(()) }))
            });
    }

    fn client_left(&self, client: ClientId) {
        self.speech.talks().left(client);
    }
}

#[cfg(test)]
mod tests {
    use floti_protocol::channels::panels::{KeptPanel, OwnerPanels, PanelOwner};

    use super::*;

    #[test]
    fn a_text_is_written_with_the_users_words_and_the_names_floti_knows() {
        let own = vec![SpeechWord {
            word: "Trackr".into(),
            heard: vec!["tracker".into()],
            what: None,
        }];
        let text = written(
            "um open longship in tracker".into(),
            own,
            &["Longship".to_owned()],
        );
        assert_eq!(text.heard, "um open longship in tracker");
        assert!(text.text.contains("Longship"), "{}", text.text);
        assert!(text.text.contains("Trackr"), "{}", text.text);
        assert!(!text.text.contains("um "), "{}", text.text);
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
