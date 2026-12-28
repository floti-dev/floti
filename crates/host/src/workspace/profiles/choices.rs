//! A profile's model and effort, kept per backend.
//!
//! Each backend's choices live under its id (`Profile::models`,
//! `Profile::efforts`), as an agent file keys its own. A launch takes the
//! entry of the backend it runs on and no other, so one provider's model never
//! reaches another provider's CLI, and a profile switched to another backend
//! and back finds each one's choices where they were. `model` and `effort`
//! are the profile's own backend's entries, for a client before protocol 4.10.

use std::collections::BTreeMap;

use floti_protocol::BackendId;
use floti_protocol::channels::sessions::{EffortLevel, PiOptions, Profile, ProfileDraft};

/// Each backend's model, by backend id.
pub type Models = BTreeMap<String, String>;
/// Each backend's effort, by backend id.
pub type Efforts = BTreeMap<String, EffortLevel>;

/// The backend a profile's `model` and `effort` belong to: the one it names,
/// else Claude Code, which ran every profile before profiles named one.
pub fn own_backend(backend: Option<&BackendId>) -> BackendId {
    backend
        .map(|id| id.as_str().trim())
        .filter(|id| !id.is_empty())
        .map_or_else(BackendId::claude_code, BackendId::new)
}

/// `map`'s entry for `backend`, its id compared without case.
pub fn entry<'a, V>(map: &'a BTreeMap<String, V>, backend: &BackendId) -> Option<&'a V> {
    map.iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(backend.as_str()))
        .map(|(_, value)| value)
}

/// `map` with `backend`'s entry set to `value`, or taken out for none.
fn with_entry<V>(
    mut map: BTreeMap<String, V>,
    backend: &BackendId,
    value: Option<V>,
) -> BTreeMap<String, V> {
    map.retain(|key, _| !key.eq_ignore_ascii_case(backend.as_str()));
    if let Some(value) = value {
        map.insert(backend.as_str().to_owned(), value);
    }
    map
}

/// The models a draft gives, trimmed, with blank ids and blank models left out.
fn clean_models(models: &Models) -> Models {
    models
        .iter()
        .map(|(backend, model)| (backend.trim().to_owned(), model.trim().to_owned()))
        .filter(|(backend, model)| !backend.is_empty() && !model.is_empty())
        .collect()
}

/// The efforts a draft gives, with blank ids left out.
fn clean_efforts(efforts: &Efforts) -> Efforts {
    efforts
        .iter()
        .map(|(backend, effort)| (backend.trim().to_owned(), effort.clone()))
        .filter(|(backend, _)| !backend.is_empty())
        .collect()
}

/// Every backend's model and effort once `draft` is saved over `stored`
/// (none for a new profile). A draft that sends the maps gives the whole set.
/// One that sends none, from a client before protocol 4.10 or a document
/// written with one model, gives its own backend's `model` and `effort`, and
/// the other backends' stay as stored.
pub fn saved_choices(draft: &ProfileDraft, stored: Option<&Profile>) -> (Models, Efforts) {
    let own = own_backend(draft.backend.as_ref());
    let models = match &draft.models {
        Some(models) => clean_models(models),
        None => with_entry(
            stored
                .map(|profile| profile.models.clone())
                .unwrap_or_default(),
            &own,
            draft
                .model
                .as_deref()
                .map(str::trim)
                .filter(|model| !model.is_empty())
                .map(str::to_owned),
        ),
    };
    let efforts = match &draft.efforts {
        Some(efforts) => clean_efforts(efforts),
        None => with_entry(
            stored
                .map(|profile| profile.efforts.clone())
                .unwrap_or_default(),
            &own,
            draft.effort.clone(),
        ),
    };
    (models, efforts)
}

/// A `models` column as stored: a JSON object of backend id to model. A
/// column that is not one reads as no choices.
pub fn models_from_column(text: Option<&str>) -> Models {
    let parsed: Models = text
        .and_then(|text| serde_json::from_str(text).ok())
        .unwrap_or_default();
    clean_models(&parsed)
}

/// An `efforts` column as stored. A level that is not one word reads as not
/// chosen.
pub fn efforts_from_column(text: Option<&str>) -> Efforts {
    let parsed: BTreeMap<String, String> = text
        .and_then(|text| serde_json::from_str(text).ok())
        .unwrap_or_default();
    parsed
        .iter()
        .filter_map(|(backend, word)| Some((backend.trim().to_owned(), EffortLevel::parse(word)?)))
        .filter(|(backend, _)| !backend.is_empty())
        .collect()
}

/// A `pi` column as stored: Pi's options as a JSON object. None, or a column
/// that is not one, reads as no options.
pub fn pi_from_column(text: Option<&str>) -> Option<PiOptions> {
    serde_json::from_str::<PiOptions>(text?).ok()?.given()
}

/// A map as its column holds it.
pub fn to_column<V: serde::Serialize>(map: &BTreeMap<String, V>) -> String {
    serde_json::to_string(map).unwrap_or_else(|_| "{}".to_owned())
}
