//! Current server consent for one explicitly bound capture conversation.
use super::capture_error;
use crate::error::Result;
pub(super) use crate::memory_controls::Saving;
use serde::Deserialize;
use serde_json::{Value, json};

pub(super) fn validate_id(id: &str) -> Result<()> {
    crate::memory_controls::validate_conversation(id)
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Selection {
    conversation_id: String,
    revision: u64,
    configured: bool,
    save_memories: Saving,
    personal_saving: Saving,
    work_saving: Saving,
    #[serde(default)]
    workspaces: Vec<String>,
    pub(super) destination: Option<Value>,
}

impl Selection {
    pub(super) fn read(
        call: &impl Fn(&str, &Value) -> Result<Value>,
        conversation_id: Option<&str>,
    ) -> Result<Option<Self>> {
        let args = conversation_id.map_or_else(|| json!({}), |id| json!({"conversationId":id}));
        let value = call("mother_get_memory_controls", &args)?;
        if conversation_id.is_none() && value["configured"] == false {
            return Ok(None);
        }
        let id = conversation_id.ok_or_else(|| {
            capture_error("This source requires an explicit conversation binding before capture.")
        })?;
        let selection: Self = serde_json::from_value(value).map_err(|_| {
            capture_error("This connection did not return complete conversation saving controls. Nothing was captured.")
        })?;
        if !selection.configured || selection.conversation_id != id {
            return Err(capture_error(
                "The selected conversation has no verified owner saving choices. Configure it before capture.",
            ));
        }
        if selection.save_memories != Saving::Off {
            match selection
                .destination
                .as_ref()
                .and_then(|d| d["area"].as_str())
            {
                Some("personal" | "work") => {}
                _ => {
                    return Err(capture_error(
                        "Choose Personal or a Work destination before capturing mixed or uncertain content.",
                    ));
                }
            }
        }
        Ok(Some(selection))
    }

    pub(super) fn permits_capture(&self) -> bool {
        self.save_memories != Saving::Off
            && match self.destination.as_ref().and_then(|d| d["area"].as_str()) {
                Some("personal") => self.personal_saving != Saving::Off,
                Some("work") => {
                    self.work_saving != Saving::Off
                        && self
                            .destination
                            .as_ref()
                            .and_then(|d| d["workspace"].as_str())
                            .is_some_and(|workspace| {
                                self.workspaces.iter().any(|allowed| allowed == workspace)
                            })
                }
                _ => false,
            }
    }

    pub(super) fn binding(&self) -> Value {
        json!({"conversationId":self.conversation_id,"destination":self.destination})
    }
}

pub(super) fn unchanged(
    call: &impl Fn(&str, &Value) -> Result<Value>,
    id: Option<&str>,
    initial: Option<&Selection>,
) -> Result<bool> {
    let current = Selection::read(call, id)?;
    Ok(current.as_ref() == initial && current.as_ref().is_none_or(Selection::permits_capture))
}

pub(super) fn call(
    transport: &impl Fn(&str, &Value) -> Result<Value>,
    id: Option<&str>,
    selection: Option<&Selection>,
    method: &str,
    args: &Value,
) -> Result<Value> {
    let mut args = args.clone();
    if let Some(id) = id {
        args["conversationId"] = json!(id);
    }
    if method == "mother_propose_memory"
        && let Some(selection) = selection
    {
        args["destination"] = json!(selection.destination);
    }
    transport(method, &args)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn controls(save: &str, work: &str, destination: Value) -> Value {
        json!({"conversationId":"session:one","revision":1,"configured":true,
            "useContext":"none","saveMemories":save,"personalSaving":"ask",
            "workSaving":work,"workspaces":["project"],"destination":destination})
    }

    #[test]
    fn local_capture_requires_current_selected_destination_opt_in() {
        for (save, work, destination, expected) in [
            ("off", "automatic", Value::Null, false),
            (
                "automatic",
                "off",
                json!({"area":"work","workspace":"project"}),
                false,
            ),
            (
                "automatic",
                "ask",
                json!({"area":"work","workspace":"project"}),
                true,
            ),
            ("ask", "off", json!({"area":"personal"}), true),
            (
                "automatic",
                "automatic",
                json!({"area":"work","workspace":"not-opted-in"}),
                false,
            ),
        ] {
            let value = controls(save, work, destination);
            let call = |name: &str, args: &Value| {
                assert_eq!(name, "mother_get_memory_controls");
                assert_eq!(args["conversationId"], "session:one");
                Ok(value.clone())
            };
            let selection = Selection::read(&call, Some("session:one"))
                .unwrap()
                .unwrap();
            assert_eq!(selection.permits_capture(), expected);
        }
    }

    #[test]
    fn unavailable_unconfigured_or_ambiguous_controls_never_allow_queueing() {
        for value in [
            json!({}),
            controls("ask", "off", Value::Null),
            {
                let mut v = controls("ask", "off", json!({"area":"personal"}));
                v["configured"] = json!(false);
                v
            },
            {
                let mut v = controls("ask", "off", json!({"area":"personal"}));
                v["conversationId"] = json!("elsewhere");
                v
            },
        ] {
            assert!(Selection::read(&|_, _| Ok(value.clone()), Some("session:one")).is_err());
        }
    }

    #[test]
    fn revision_or_saving_change_stops_a_prepared_capture() {
        let original = controls("ask", "off", json!({"area":"personal"}));
        let initial = Selection::read(&|_, _| Ok(original.clone()), Some("session:one")).unwrap();
        let mut current = original.clone();
        current["revision"] = json!(2);
        assert!(
            !unchanged(
                &|_, _| Ok(current.clone()),
                Some("session:one"),
                initial.as_ref()
            )
            .unwrap()
        );
        current["saveMemories"] = json!("off");
        assert!(
            !unchanged(
                &|_, _| Ok(current.clone()),
                Some("session:one"),
                initial.as_ref()
            )
            .unwrap()
        );
    }
}
