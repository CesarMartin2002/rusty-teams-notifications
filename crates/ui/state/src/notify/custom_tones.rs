//! Sound files the user picked for alerts: one for messages and one for calls that apply to
//! everyone, the same pair per person and per group (group chat or channel).
//!
//! A person's tone plays only for their one-on-one chat and their direct calls; in a group the
//! group's tone plays, whoever writes. Without either, the tone for everyone; with no file at
//! all the Teams sounds chosen above play as before. Kept only in the local store.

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
pub struct GroupTones {
    /// The group chat's or channel's conversation id.
    pub conversation_id: String,
    pub name: String,
    #[serde(default)]
    pub message: Option<CustomTone>,
    #[serde(default)]
    pub call: Option<CustomTone>,
}

impl GroupTones {
    pub fn get(&self, kind: ToneKind) -> Option<&CustomTone> {
        match kind {
            ToneKind::Message => self.message.as_ref(),
            ToneKind::Call => self.call.as_ref(),
        }
    }
}

/// Where an alert comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToneSource<'a> {
    /// A one-on-one chat or a direct call: the other person's user id.
    Person(&'a str),
    /// A group chat, channel or group call: its conversation id.
    Group(&'a str),
    Unknown,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomTones {
    #[serde(default)]
    pub message: Option<CustomTone>,
    #[serde(default)]
    pub call: Option<CustomTone>,
    #[serde(default)]
    pub people: Vec<PersonTones>,
    #[serde(default)]
    pub groups: Vec<GroupTones>,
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

    /// The file to play for `kind` from `source`: the person's or group's own, else the
    /// default. None means the Teams sound.
    pub fn tone_for(&self, kind: ToneKind, source: ToneSource<'_>) -> Option<&CustomTone> {
        let own = match source {
            ToneSource::Person(user_id) => self.person(user_id).and_then(|person| person.get(kind)),
            ToneSource::Group(conversation_id) => self
                .group(conversation_id)
                .and_then(|group| group.get(kind)),
            ToneSource::Unknown => None,
        };
        own.or_else(|| self.default_tone(kind))
    }

    pub fn group(&self, conversation_id: &str) -> Option<&GroupTones> {
        self.groups
            .iter()
            .find(|group| group.conversation_id == conversation_id)
    }

    /// Adds the group with no tone of its own yet; a known group keeps its tones.
    pub fn add_group(&mut self, conversation_id: &str, name: &str) {
        if conversation_id.trim().is_empty() || self.group(conversation_id).is_some() {
            return;
        }
        self.groups.push(GroupTones {
            conversation_id: conversation_id.to_owned(),
            name: name.trim().to_owned(),
            message: None,
            call: None,
        });
        self.groups.sort_by_key(|group| group.name.to_lowercase());
    }

    pub fn set_group_tone(
        &mut self,
        conversation_id: &str,
        name: &str,
        kind: ToneKind,
        tone: Option<CustomTone>,
    ) {
        self.add_group(conversation_id, name);
        if let Some(group) = self
            .groups
            .iter_mut()
            .find(|group| group.conversation_id == conversation_id)
        {
            match kind {
                ToneKind::Message => group.message = tone,
                ToneKind::Call => group.call = tone,
            }
        }
    }

    pub fn remove_group(&mut self, conversation_id: &str) {
        self.groups
            .retain(|group| group.conversation_id != conversation_id);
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
        assert_eq!(
            tones.tone_for(ToneKind::Message, ToneSource::Person("u1")),
            None
        );
        tones.set_default(ToneKind::Message, Some(tone("todos.mp3")));
        assert_eq!(
            tones.tone_for(ToneKind::Message, ToneSource::Person("u1")),
            Some(&tone("todos.mp3"))
        );
        assert_eq!(
            tones.tone_for(ToneKind::Message, ToneSource::Unknown),
            Some(&tone("todos.mp3"))
        );
        tones.set_person_tone(
            "8:orgid:U1",
            "Ana",
            ToneKind::Message,
            Some(tone("ana.ogg")),
        );
        assert_eq!(
            tones.tone_for(ToneKind::Message, ToneSource::Person("u1")),
            Some(&tone("ana.ogg"))
        );
        assert_eq!(
            tones.tone_for(ToneKind::Message, ToneSource::Person("8:orgid:u1")),
            Some(&tone("ana.ogg"))
        );
        assert_eq!(
            tones.tone_for(ToneKind::Call, ToneSource::Person("u1")),
            None
        );
        tones.set_default(ToneKind::Call, Some(tone("llamada.flac")));
        assert_eq!(
            tones.tone_for(ToneKind::Call, ToneSource::Person("u1")),
            Some(&tone("llamada.flac"))
        );
    }

    #[test]
    fn a_group_tone_plays_for_the_group_and_never_a_member_tone() {
        let mut tones = CustomTones::default();
        tones.set_person_tone("u1", "Ana", ToneKind::Message, Some(tone("ana.mp3")));
        let group = ToneSource::Group("19:equipo@thread.v2");
        // Ana writes in a group: her own tone is for her chat only.
        assert_eq!(tones.tone_for(ToneKind::Message, group), None);
        tones.set_default(ToneKind::Message, Some(tone("todos.mp3")));
        assert_eq!(
            tones.tone_for(ToneKind::Message, group),
            Some(&tone("todos.mp3"))
        );
        tones.set_group_tone(
            "19:equipo@thread.v2",
            "Equipo",
            ToneKind::Message,
            Some(tone("equipo.ogg")),
        );
        assert_eq!(
            tones.tone_for(ToneKind::Message, group),
            Some(&tone("equipo.ogg"))
        );
        assert_eq!(tones.tone_for(ToneKind::Call, group), None);
        tones.set_group_tone(
            "19:equipo@thread.v2",
            "Equipo",
            ToneKind::Call,
            Some(tone("eq.wav")),
        );
        assert_eq!(tones.tone_for(ToneKind::Call, group), Some(&tone("eq.wav")));
        tones.add_group("19:otro@thread.v2", "Alfa");
        tones.add_group("19:equipo@thread.v2", "Renamed");
        let names: Vec<&str> = tones
            .groups
            .iter()
            .map(|group| group.name.as_str())
            .collect();
        assert_eq!(names, ["Alfa", "Equipo"]);
        tones.remove_group("19:equipo@thread.v2");
        assert_eq!(
            tones.tone_for(ToneKind::Message, group),
            Some(&tone("todos.mp3"))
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
        tones.set_group_tone("19:g", "Grupo", ToneKind::Call, Some(tone("g.mp3")));
        let json = serde_json::to_string(&tones).unwrap();
        assert_eq!(serde_json::from_str::<CustomTones>(&json).unwrap(), tones);
        assert_eq!(
            serde_json::from_str::<CustomTones>("{}").unwrap(),
            CustomTones::default()
        );
    }
}
