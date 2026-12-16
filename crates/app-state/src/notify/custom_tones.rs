//! Sound files the user picked for alerts: one for messages and one for calls that apply to
//! everyone, and the same pair per person. A person's own tone wins over the default; with no
//! file at all the Teams sounds chosen above play as before. Kept only in the local store.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use store::Store;

const META_KEY: &str = "notifications.custom_tones";
const ORGID_PREFIX: &str = "8:orgid:";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ToneKind {
    Message,
    Call,
}

impl ToneKind {
    pub const ALL: [ToneKind; 2] = [ToneKind::Message, ToneKind::Call];
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomTone {
    /// The copy in the app's data folder.
    pub file: PathBuf,
    /// The name of the file the user picked.
    pub label: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersonTones {
    pub user_id: String,
    pub name: String,
    #[serde(default)]
    pub message: Option<CustomTone>,
    #[serde(default)]
    pub call: Option<CustomTone>,
}

impl PersonTones {
    pub fn get(&self, kind: ToneKind) -> Option<&CustomTone> {
        match kind {
            ToneKind::Message => self.message.as_ref(),
            ToneKind::Call => self.call.as_ref(),
        }
    }

    fn slot(&mut self, kind: ToneKind) -> &mut Option<CustomTone> {
        match kind {
            ToneKind::Message => &mut self.message,
            ToneKind::Call => &mut self.call,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomTones {
    #[serde(default)]
    pub message: Option<CustomTone>,
    #[serde(default)]
    pub call: Option<CustomTone>,
    #[serde(default)]
    pub people: Vec<PersonTones>,
}

/// Teams ids come as `8:orgid:<guid>` or as the bare guid, in any case.
pub fn normalize_user_id(user_id: &str) -> String {
    let trimmed = user_id.trim();
    let bare = trimmed
        .get(..ORGID_PREFIX.len())
        .filter(|prefix| prefix.eq_ignore_ascii_case(ORGID_PREFIX))
        .map_or(trimmed, |_| &trimmed[ORGID_PREFIX.len()..]);
    bare.to_lowercase()
}

impl CustomTones {
    pub fn default_tone(&self, kind: ToneKind) -> Option<&CustomTone> {
        match kind {
            ToneKind::Message => self.message.as_ref(),
            ToneKind::Call => self.call.as_ref(),
        }
    }

    pub fn set_default(&mut self, kind: ToneKind, tone: Option<CustomTone>) {
        match kind {
            ToneKind::Message => self.message = tone,
            ToneKind::Call => self.call = tone,
        }
    }

    pub fn person(&self, user_id: &str) -> Option<&PersonTones> {
        let id = normalize_user_id(user_id);
        self.people.iter().find(|person| person.user_id == id)
    }

    /// The file to play for `kind` from `user_id`: the person's own, else the default.
    /// None means the Teams sound.
    pub fn tone_for(&self, kind: ToneKind, user_id: Option<&str>) -> Option<&CustomTone> {
        user_id
            .and_then(|id| self.person(id))
            .and_then(|person| person.get(kind))
            .or_else(|| self.default_tone(kind))
    }

    /// Adds the person with no tone of their own yet; a known person keeps theirs.
    pub fn add_person(&mut self, user_id: &str, name: &str) {
        let id = normalize_user_id(user_id);
        if id.is_empty() || self.person(&id).is_some() {
            return;
        }
        self.people.push(PersonTones {
            user_id: id,
            name: name.trim().to_owned(),
            message: None,
            call: None,
        });
        self.people.sort_by_key(|person| person.name.to_lowercase());
    }

    pub fn set_person_tone(
        &mut self,
        user_id: &str,
        name: &str,
        kind: ToneKind,
        tone: Option<CustomTone>,
    ) {
        self.add_person(user_id, name);
        let id = normalize_user_id(user_id);
        if let Some(person) = self.people.iter_mut().find(|person| person.user_id == id) {
            *person.slot(kind) = tone;
        }
    }

    pub fn remove_person(&mut self, user_id: &str) {
        let id = normalize_user_id(user_id);
        self.people.retain(|person| person.user_id != id);
    }
}

pub fn load(store: &Store) -> CustomTones {
    store
        .meta(META_KEY)
        .ok()
        .flatten()
        .and_then(|json| serde_json::from_str(&json).ok())
        .unwrap_or_default()
}

pub fn save(store: &Store, tones: &CustomTones) {
    match serde_json::to_string(tones) {
        Ok(json) => {
            if let Err(error) = store.set_meta(META_KEY, &json) {
                log::warn!("custom tones not saved: {error}");
            }
        }
        Err(error) => log::warn!("custom tones not saved: {error}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(name: &str) -> CustomTone {
        CustomTone {
            file: PathBuf::from(format!("/sounds/{name}")),
            label: name.to_owned(),
        }
    }

    #[test]
    fn ids_lose_the_orgid_prefix_and_case() {
        assert_eq!(normalize_user_id("8:orgid:ABC-1"), "abc-1");
        assert_eq!(normalize_user_id("8:OrgId:abc-1"), "abc-1");
        assert_eq!(normalize_user_id(" abc-1 "), "abc-1");
    }

    #[test]
    fn a_person_tone_wins_over_the_default_and_the_default_over_teams() {
        let mut tones = CustomTones::default();
        assert_eq!(tones.tone_for(ToneKind::Message, Some("u1")), None);
        tones.set_default(ToneKind::Message, Some(tone("todos.mp3")));
        assert_eq!(
            tones.tone_for(ToneKind::Message, Some("u1")),
            Some(&tone("todos.mp3"))
        );
        assert_eq!(
            tones.tone_for(ToneKind::Message, None),
            Some(&tone("todos.mp3"))
        );
        tones.set_person_tone(
            "8:orgid:U1",
            "Ana",
            ToneKind::Message,
            Some(tone("ana.ogg")),
        );
        assert_eq!(
            tones.tone_for(ToneKind::Message, Some("u1")),
            Some(&tone("ana.ogg"))
        );
        assert_eq!(
            tones.tone_for(ToneKind::Message, Some("8:orgid:u1")),
            Some(&tone("ana.ogg"))
        );
        assert_eq!(tones.tone_for(ToneKind::Call, Some("u1")), None);
        tones.set_default(ToneKind::Call, Some(tone("llamada.flac")));
        assert_eq!(
            tones.tone_for(ToneKind::Call, Some("u1")),
            Some(&tone("llamada.flac"))
        );
    }

    #[test]
    fn people_are_added_once_sorted_and_removed() {
        let mut tones = CustomTones::default();
        tones.add_person("u2", "Bea");
        tones.add_person("u1", "ana");
        tones.add_person("U1", "Ana again");
        tones.add_person("", "Nobody");
        let names: Vec<&str> = tones
            .people
            .iter()
            .map(|person| person.name.as_str())
            .collect();
        assert_eq!(names, ["ana", "Bea"]);
        tones.set_person_tone("u2", "Bea", ToneKind::Call, Some(tone("bea.wav")));
        tones.set_person_tone("u2", "Bea", ToneKind::Call, None);
        assert_eq!(tones.person("u2").unwrap().call, None);
        tones.remove_person("8:orgid:u2");
        assert!(tones.person("u2").is_none());
        assert_eq!(tones.people.len(), 1);
    }

    #[test]
    fn the_settings_round_trip_and_unknown_text_is_ignored() {
        let mut tones = CustomTones::default();
        tones.set_default(ToneKind::Call, Some(tone("llamada.mp3")));
        tones.set_person_tone("u1", "Ana", ToneKind::Message, Some(tone("ana.mp3")));
        let json = serde_json::to_string(&tones).unwrap();
        assert_eq!(serde_json::from_str::<CustomTones>(&json).unwrap(), tones);
        assert_eq!(
            serde_json::from_str::<CustomTones>("{}").unwrap(),
            CustomTones::default()
        );
    }
}
