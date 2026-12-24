//! The game log allowlist: the only lines read, and the only fields read from them.
//!
//! | Line | Fields |
//! |---|---|
//! | "Contract Accepted" notification | title, `MissionId` |
//! | "New Objective" notification | text, `MissionId`, `ObjectiveId` |
//! | `<ObjectiveUpserted>` | `mission_id`, `objective_id`, `state` |
//! | `<MissionEnded>` | `mission_id`, `mission_state` |
//! | `<EndMission>` | `MissionId`, `CompletionType` |
//!
//! A line is matched by its type (the second `<...>` tag) first; any other type is dropped
//! without reading further. `CreateMarker` and `CObjectiveMarkerComponent` lines are never
//! matched (they carry the player's name, id and coordinates). Ids must look like ids, so a
//! field never yields free text. No raw line is kept: only a [`LogEvent`] leaves this module.

/// One allowlisted line's fields.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LogEvent {
    Accepted {
        mission_id: String,
        title: String,
    },
    Objective {
        mission_id: String,
        objective_id: String,
        text: String,
    },
    ObjectiveState {
        mission_id: String,
        objective_id: String,
        completed: bool,
    },
    Ended {
        mission_id: String,
        completed: bool,
    },
}

/// The allowlist in plain words, for the settings page and the first-run screen.
pub const READS: [&str; 5] = [
    "\"Contract Accepted\": the contract title and its mission id",
    "\"New Objective\": the objective text, its mission id and objective id",
    "Objective updates: the mission id, objective id and state",
    "Mission ended: the mission id and state",
    "End mission: the mission id and how it ended",
];

const MAX_TITLE: usize = 200;
const MAX_TEXT: usize = 300;
const ZERO_ID: &str = "00000000-0000-0000-0000-000000000000";

/// The line's type: the tag after the timestamp and level, as in
/// `<2026-...Z> [Notice] <EndMission> ...`.
fn line_type(line: &str) -> Option<&str> {
    let rest = line.strip_prefix('<')?;
    let (_, rest) = rest.split_once('>')?;
    let rest = rest.trim_start();
    let rest = match rest.strip_prefix('[') {
        Some(r) => r.split_once(']')?.1.trim_start(),
        None => rest,
    };
    let rest = rest.strip_prefix('<')?;
    Some(&rest[..rest.find('>')?])
}

/// Reads one log line; None for every line outside the allowlist.
pub fn read_line(line: &str) -> Option<LogEvent> {
    let kind = line_type(line)?;
    if kind.contains("Marker") {
        return None;
    }
    match kind {
        "SHUDEvent_OnNotification" => notification(line),
        "ObjectiveUpserted" => Some(LogEvent::ObjectiveState {
            mission_id: mission_id(push_field(line, "mission_id")?)?,
            objective_id: objective_id(push_field(line, "objective_id")?)?,
            completed: state(push_field(line, "state")?)? == "MISSION_OBJECTIVE_STATE_COMPLETED",
        }),
        "MissionEnded" => Some(LogEvent::Ended {
            mission_id: mission_id(push_field(line, "mission_id")?)?,
            completed: state(push_field(line, "mission_state")?)? == "MISSION_STATE_COMPLETED",
        }),
        "EndMission" => Some(LogEvent::Ended {
            mission_id: mission_id(field(line, "MissionId")?)?,
            completed: state(field(line, "CompletionType")?)? == "Complete",
        }),
        _ => None,
    }
}

/// `Added notification "<kind>: <text>: " [n] to queue. ..., MissionId: [..], ObjectiveId: [..]`.
/// Only the two contract notifications are read past their kind.
fn notification(line: &str) -> Option<LogEvent> {
    let (_, rest) = line.split_once("Added notification \"")?;
    let (note, _) = rest.split_once("\" [")?;
    if let Some(title) = note.strip_prefix("Contract Accepted:") {
        let title = bounded(title, MAX_TITLE)?;
        return Some(LogEvent::Accepted {
            mission_id: mission_id(field(line, "MissionId")?)?,
            title,
        });
    }
    if let Some(text) = note.strip_prefix("New Objective:") {
        let text = bounded(text, MAX_TEXT)?;
        return Some(LogEvent::Objective {
            mission_id: mission_id(field(line, "MissionId")?)?,
            objective_id: objective_id(field(line, "ObjectiveId")?)?,
            text,
        });
    }
    None
}

/// The notification's text without its trailing ": ".
fn bounded(text: &str, max: usize) -> Option<String> {
    let text = text.trim().trim_end_matches(':').trim();
    (!text.is_empty() && text.len() <= max).then(|| text.to_owned())
}

/// The value of `name` written as `name[v]`, `name: [v]` or `name [v]`. The name must start a
/// word, so `MissionId` is not read out of a longer name.
fn field<'a>(line: &'a str, name: &str) -> Option<&'a str> {
    let mut from = 0;
    while let Some(at) = line[from..].find(name).map(|i| i + from) {
        from = at + name.len();
        let starts_word = line[..at]
            .chars()
            .next_back()
            .is_none_or(|c| !(c.is_alphanumeric() || c == '_'));
        if !starts_word {
            continue;
        }
        if let Some(inner) = line[from..]
            .trim_start_matches([':', ' '])
            .strip_prefix('[')
        {
            return inner.split_once(']').map(|(v, _)| v.trim());
        }
    }
    None
}

/// A push message's field: `Received <Kind> push message for: name value - name value - ...`.
/// Only the pair whose name is exactly `name` is read.
fn push_field<'a>(line: &'a str, name: &str) -> Option<&'a str> {
    let (_, pairs) = line.split_once(" push message for: ")?;
    pairs
        .split(" - ")
        .find_map(|pair| match pair.trim().split_once(' ') {
            Some((n, v)) if n == name => v.split_whitespace().next(),
            _ => None,
        })
}

/// A mission id: a GUID, never the all-zero one the game uses for "no mission".
fn mission_id(v: &str) -> Option<String> {
    let ok = v.len() == 36
        && v.chars().enumerate().all(|(i, c)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                c == '-'
            } else {
                c.is_ascii_hexdigit()
            }
        })
        && v != ZERO_ID;
    ok.then(|| v.to_ascii_lowercase())
}

/// An objective id such as `dropoff_<guid>_0`, or a bare GUID.
fn objective_id(v: &str) -> Option<String> {
    let ok = !v.is_empty()
        && v.len() <= 80
        && v.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    ok.then(|| v.to_owned())
}

/// A state or completion type: one word of letters and underscores.
fn state(v: &str) -> Option<&str> {
    (!v.is_empty() && v.len() <= 64 && v.chars().all(|c| c.is_ascii_alphabetic() || c == '_'))
        .then_some(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MISSION: &str = "1b2c3d4e-0000-4a5b-8c6d-112233445566";

    /// Shaped like the game's lines (probe of 18 Dec), with made-up ids and no names.
    const ACCEPTED: &str = r#"<2026-12-18T20:39:38.096Z> [Notice] <SHUDEvent_OnNotification> Added notification "Contract Accepted:  Cargo Hauling Opportunity with Ling Hauling <EM4>[100 Rep]</EM4>: " [3] to queue. New queue size: 1, MissionId: [1b2c3d4e-0000-4a5b-8c6d-112233445566], ObjectiveId: [] [Team_CoreGameplayFeatures][Missions][Comms]"#;
    const OBJECTIVE: &str = r#"<2026-12-18T20:39:38.096Z> [Notice] <SHUDEvent_OnNotification> Added notification "New Objective: Deliver 0/24 SCU of Distilled Spirits to Stanton System: " [4] to queue. New queue size: 2, MissionId: [1b2c3d4e-0000-4a5b-8c6d-112233445566], ObjectiveId: [dropoff_aaaabbbb-cccc-dddd-eeee-ffff00001111_0] [Team_CoreGameplayFeatures][Missions][Comms]"#;
    const END: &str = "<2026-12-18T20:39:44.225Z> [Notice] <EndMission> Ending mission for player. MissionId[1b2c3d4e-0000-4a5b-8c6d-112233445566] Player[SomePilot] PlayerId[123456] CompletionType[Abandon] Reason[Player left] [Team_MissionFeatures][Missions]";
    const MARKER: &str = "<2026-12-18T20:39:38.090Z> [Notice] <CLocalMissionPhaseMarker::CreateMarker> Creating objective marker: missionId [1b2c3d4e-0000-4a5b-8c6d-112233445566], generator name [LingFamilyHauling_Delivery], contract [shapeless veta], contractDefinitionId[ecb6674b-0000-0000-0000-000000000000], objectiveId [dropoff_aaaabbbb-cccc-dddd-eeee-ffff00001111_0], markerEntityId [3043], zoneHostId [901754107914], player [SomePilot], position [x: 12345.6, y: -789.0, z: 42.1] [Team_MissionFeatures][Missions]";

    #[test]
    fn contract_accepted_gives_the_title_and_mission_id() {
        assert_eq!(
            read_line(ACCEPTED),
            Some(LogEvent::Accepted {
                mission_id: MISSION.into(),
                title: "Cargo Hauling Opportunity with Ling Hauling <EM4>[100 Rep]</EM4>".into()
            })
        );
    }

    #[test]
    fn new_objective_gives_its_text_and_ids() {
        assert_eq!(
            read_line(OBJECTIVE),
            Some(LogEvent::Objective {
                mission_id: MISSION.into(),
                objective_id: "dropoff_aaaabbbb-cccc-dddd-eeee-ffff00001111_0".into(),
                text: "Deliver 0/24 SCU of Distilled Spirits to Stanton System".into(),
            })
        );
    }

    #[test]
    fn end_mission_reads_two_fields_and_never_the_player() {
        assert_eq!(
            read_line(END),
            Some(LogEvent::Ended {
                mission_id: MISSION.into(),
                completed: false
            })
        );
        let done = END.replace("CompletionType[Abandon]", "CompletionType[Complete]");
        assert_eq!(
            read_line(&done),
            Some(LogEvent::Ended {
                mission_id: MISSION.into(),
                completed: true
            })
        );
        assert!(!format!("{:?}", read_line(END)).contains("SomePilot"));
    }

    /// Shaped like the game's push message lines (LIVE, 19 Dec), with made-up ids.
    const UPSERTED: &str = "<2026-12-19T15:56:49.506Z> [Notice] <ObjectiveUpserted> Received ObjectiveUpserted push message for: mission_id 1b2c3d4e-0000-4a5b-8c6d-112233445566 - objective_id pickup_aaaabbbb-cccc-dddd-eeee-ffff00001111_2 - state MISSION_OBJECTIVE_STATE_COMPLETED - created 0 - flags=ShowInLog| [Team_GameServices][Missions]";
    const ENDED: &str = "<2026-12-19T16:31:44.004Z> [Notice] <MissionEnded> Received MissionEnded push message for: mission_id 1b2c3d4e-0000-4a5b-8c6d-112233445566 - mission_state MISSION_STATE_COMPLETED [Team_GameServices][Missions]";

    #[test]
    fn objective_upserted_and_mission_ended() {
        assert_eq!(
            read_line(UPSERTED),
            Some(LogEvent::ObjectiveState {
                mission_id: MISSION.into(),
                objective_id: "pickup_aaaabbbb-cccc-dddd-eeee-ffff00001111_2".into(),
                completed: true
            })
        );
        let open = UPSERTED.replace(
            "MISSION_OBJECTIVE_STATE_COMPLETED",
            "MISSION_OBJECTIVE_STATE_INPROGRESS",
        );
        assert!(matches!(
            read_line(&open),
            Some(LogEvent::ObjectiveState {
                completed: false,
                ..
            })
        ));
        assert_eq!(
            read_line(ENDED),
            Some(LogEvent::Ended {
                mission_id: MISSION.into(),
                completed: true
            })
        );
        let failed = ENDED.replace("MISSION_STATE_COMPLETED", "MISSION_STATE_FAILED");
        assert_eq!(
            read_line(&failed),
            Some(LogEvent::Ended {
                mission_id: MISSION.into(),
                completed: false
            })
        );
        // MissionEnded's state is `mission_state`; a bare `state` is not read in its place.
        let renamed = ENDED.replace("mission_state", "state");
        assert_eq!(read_line(&renamed), None);
        // The old bracket shape is not this line type's shape.
        let brackets = format!(
            "<2026-12-19T16:31:44.004Z> [Notice] <MissionEnded> mission_id[{MISSION}] mission_state[MISSION_STATE_COMPLETED]"
        );
        assert_eq!(read_line(&brackets), None);
    }

    /// A marker line carries a name and coordinates and every id the allowlist wants; it is
    /// dropped whole on its type.
    #[test]
    fn a_create_marker_line_is_ignored_whole() {
        assert_eq!(read_line(MARKER), None);
        let component = MARKER.replace(
            "CLocalMissionPhaseMarker::CreateMarker",
            "CObjectiveMarkerComponent::OnUpdate",
        );
        assert_eq!(read_line(&component), None);
        // Even with the allowlisted fields' names on it.
        let disguised = format!("{MARKER} MissionId[{MISSION}] CompletionType[Complete]");
        assert_eq!(read_line(&disguised), None);
    }

    #[test]
    fn other_lines_are_dropped_on_their_type() {
        for line in [
            r#"<2026-12-18T20:31:43.608Z> [Notice] <SHUDEvent_OnNotification> Added notification "Entered Monitored Space: " [1] to queue. New queue size: 2, MissionId: [00000000-0000-0000-0000-000000000000], ObjectiveId: [] [Team_CoreGameplayFeatures][Missions][Comms]"#,
            "<2026-12-18T20:40:00.000Z> [Notice] <Actor Death> CActor::Kill: 'SomePilot' [123] killed by 'Other' [456] at position x: 1, y: 2, z: 3",
            "<2026-12-18T20:40:00.000Z> [Notice] <Legacy login response> User Login Success - Handle[SomePilot]",
            "not a log line",
            "",
        ] {
            assert_eq!(read_line(line), None, "{line}");
        }
        // The all-zero mission id is "no mission", even on an accepted line.
        let zero = ACCEPTED.replace(MISSION, ZERO_ID);
        assert_eq!(read_line(&zero), None);
    }

    #[test]
    fn ids_must_look_like_ids() {
        let named = END.replace(&format!("MissionId[{MISSION}]"), "MissionId[SomePilot]");
        assert_eq!(read_line(&named), None);
        assert_eq!(
            field("ParentMissionId[x] MissionId[y]", "MissionId"),
            Some("y")
        );
        assert_eq!(field("MissionId: [abc], next", "MissionId"), Some("abc"));
        assert_eq!(field("MissionId=abc", "MissionId"), None);
        assert_eq!(
            push_field(
                "X push message for: parent_mission_id x - mission_id y - state S",
                "mission_id"
            ),
            Some("y")
        );
        assert_eq!(push_field("no pairs here mission_id y", "mission_id"), None);
    }
}
