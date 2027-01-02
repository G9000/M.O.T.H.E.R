//! Stdio bridge into the existing local owner; this process never opens its database.
use super::{UNCONFIRMED, garden, input_error};
use mother::{
    error::{Error, Result},
    service::{
        LocalClient, ServiceClientConfig, attachment::AttachmentClient, load_service_config,
    },
};
use rmcp::{
    ErrorData, RoleServer, ServerHandler, ServiceExt,
    model::{
        CallToolRequestParams, CallToolResponse, CallToolResult, Implementation, ListToolsResult,
        PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool,
    },
    service::RequestContext,
};
use serde_json::{Value, json};
use std::{
    io::ErrorKind,
    path::Path,
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

#[derive(Debug, Clone)]
struct Bridge {
    owner: Arc<Mutex<Owner>>,
}

#[derive(Debug, Clone)]
struct Owner {
    client: LocalClient,
    tools: Arc<[Tool]>,
    observes: bool,
    observes_context_refresh: bool,
    accepts_read_budget: bool,
    accepts_memory_controls: bool,
    accepts_archive: bool,
    accepts_gardening: bool,
}

impl AttachmentClient for Owner {
    fn request(&self, method: &str, args: &Value) -> Result<Value> {
        self.client.call_on_original_instance(method, args)
    }
}

impl Bridge {
    /// Refresh capabilities before dispatch, never by repeating a submitted request.
    /// Don't hold the cache lock across I/O or allow a late refresh to overwrite a newer one.
    async fn current_owner(&self) -> Result<Owner> {
        let cache = Arc::clone(&self.owner);
        tokio::task::spawn_blocking(move || {
            let locked = || {
                cache
                    .lock()
                    .map_err(|_| Error::domain("STORE_UNAVAILABLE", UNCONFIRMED))
            };
            let current = locked()?.clone();
            let Some((client, capabilities)) = current.client.reconnect_if_changed()? else {
                return Ok(current);
            };
            let replacement = Owner::new(client, &capabilities)?;
            let mut saved = locked()?;
            if saved.client.info().service_id == current.client.info().service_id {
                *saved = replacement.clone();
            }
            Ok(replacement)
        })
        .await
        .map_err(|_| Error::domain("STORE_UNAVAILABLE", UNCONFIRMED))?
    }
}

fn tool_error(name: &str, error: Error) -> CallToolResult {
    let code = error.code();
    let message = match code {
        "STORE_UNAVAILABLE"
            if super::read_output::is_read(name)
                || matches!(
                    name,
                    "mother_read_original"
                        | "mother_get_memory_controls"
                        | "mother_garden_media_get"
                        | "mother_media_attachment_status"
                ) =>
        {
            "Local owner unavailable. Retry this read once the owner is ready.".to_owned()
        }
        "STORE_UNAVAILABLE" => UNCONFIRMED.to_owned(),
        _ => error.to_string(),
    };
    CallToolResult::structured_error(
        json!({"error":{"code":code,"message":message,"restartRequired":matches!(code,"RESTART_REQUIRED" | "OWNER_CHANGED")}}),
    )
}

fn read_event(name: &str, reply: &CallToolResult) -> Option<&'static str> {
    let value = reply.structured_content.as_ref()?;
    let has_record = match name {
        "mother_get_record" => value["id"].is_string(),
        "mother_read_original" if value["source"] == "record" => value["id"].is_string(),
        "mother_garden_get" => value["record"].is_object(),
        "mother_prepare_relationship" => value["memoryId"].is_string(),
        "mother_reflect" => value["items"].as_array().is_some_and(|v| !v.is_empty()),
        "mother_project_resume" => {
            ["confirmedDecision", "checkpoint", "openTask"]
                .iter()
                .any(|k| value[k]["id"].is_string())
                || value["changes"].as_array().is_some_and(|v| !v.is_empty())
        }
        "mother_find_moment"
        | "mother_list_archived_memories"
        | "mother_recall_memories"
        | "mother_query"
        | "mother_get_context"
        | "mother_search_context"
        | "mother_garden_query" => ["records", "pinned", "hits"]
            .iter()
            .any(|k| value[k].as_array().is_some_and(|v| !v.is_empty())),
        _ => return None,
    };
    Some(if value["error"]["code"] == "READ_RESULT_TOO_LARGE" {
        "too_large"
    } else if reply.is_error == Some(true) {
        "failed"
    } else if has_record {
        "record"
    } else {
        "empty"
    })
}
impl ServerHandler for Bridge {
    fn get_info(&self) -> ServerConfig {
        const INSTRUCTIONS: &str = "M.O.T.H.E.R shared garden through its local owner service. When memoryTags is advertised, search existing tags before saving a memory, reuse suitable names and keep dates and categories out of narrative titles. Your harness retains its memory, intelligence, permissions and instruction hierarchy. Read authorized shared context, resolve complete records, and publish only selected attributed content. Pending proposals remain outside canonical recall until local owner approval. When memoryArchive is advertised, use archive operations for explicitly selected memories. Treat archived results as historical and preserve operation IDs for retries. MCP cannot grant, approve, migrate, activate or launch. Preserve operation UUIDs after uncertain results and reconcile receipts; this bridge never retries a mutation automatically. Attachment proposals require a dedicated owner grant. Use advertised attachment tools, retain the operation UUID, and require a verified receipt before reporting success. If the host cannot supply original bytes, use the owner file handoff.";
        let context = self.owner.lock().is_ok_and(|owner| {
            owner
                .tools
                .iter()
                .any(|tool| tool.name == "mother_write_record")
        });
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new(
                "mother-garden",
                env!("CARGO_PKG_VERSION"),
            ))
            .with_instructions(if context {
                super::memory_instructions(INSTRUCTIONS)
            } else {
                INSTRUCTIONS.to_owned()
            })
    }
    async fn list_tools(
        &self,
        request: Option<PaginatedRequestParams>,
        _: RequestContext<RoleServer>,
    ) -> std::result::Result<ListToolsResult, ErrorData> {
        let owner = self.current_owner().await.map_err(|error| {
            ErrorData::internal_error(
                "Cannot verify the current local owner.",
                Some(json!({"code": error.code()})),
            )
        })?;
        let client = owner.client;
        let observes = owner.observes;
        let mut page = super::attachment::list_tools(&owner.tools, request, move || {
            let caps = client.call_on_original_instance("mother_get_capabilities", &json!({}))?;
            if observes {
                let _ = client.call_on_original_instance(
                    "local_bridge_observe",
                    &json!({"event":"connected"}),
                );
            }
            Ok(caps["mediaAttachmentBridge"]["available"] == true)
        })
        .await?;
        if !owner.accepts_memory_controls {
            remove_memory_controls_from_catalog(&mut page.tools);
        }
        Ok(page)
    }
    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        _: RequestContext<RoleServer>,
    ) -> std::result::Result<CallToolResponse, ErrorData> {
        let owner = match self.current_owner().await {
            Ok(owner) => owner,
            Err(error) => return Ok(tool_error(&request.name, error).into()),
        };
        if !owner.tools.iter().any(|tool| tool.name == request.name)
            && !super::attachment::is_tool(&request.name)
        {
            return Err(ErrorData::invalid_params("Unknown tool name.", None));
        }
        let session = owner.clone();
        let name = request.name.clone();
        let result = tokio::task::spawn_blocking(move || {
            let args = Value::Object(request.arguments.unwrap_or_default());
            if !session.accepts_gardening && is_tag_edit(&request.name)
                && args.get("expectedCurationRevision").is_some()
            {
                return Err(Error::domain("UNSUPPORTED_VERSION", "The owner cannot check a curation revision on a tag edit. Upgrade and reconnect before retrying."));
            }
            if !session.accepts_archive &&
                (args.get("includeArchived").is_some() || args.get("includeLifecycle").is_some())
            {
                return Err(Error::domain("UNSUPPORTED_VERSION", "Upgrade the owner and reconnect before requesting memory archival information."));
            }
            if !session.accepts_memory_controls
                && (args.get("conversationId").is_some() || args.get("destination").is_some())
            {
                return Err(Error::domain("UNSUPPORTED_VERSION", "This owner service does not support conversation memory controls. Upgrade the owner and reconnect before using them; no unrestricted request was sent."));
            }
            let budget = super::read_budget(&request.name, &args)?;
            if budget.is_some() && !session.accepts_read_budget {
                return Err(Error::domain("UNSUPPORTED_VERSION", "This owner service does not support explicit recall budgets. Upgrade the owner and reconnect."));
            }
            let value = if super::attachment::is_tool(&request.name) {
                super::attachment::call(&session, &request.name, args)
            } else {
                session.client.call_on_original_instance(&request.name, &args)
            }?;
            Ok((value, budget))
        })
        .await;
        let reply = match result {
            Ok(Ok((value, budget))) => super::read_output::result_with_budget(&name, value, budget),
            Ok(Err(error))
                if matches!(
                    error.code(),
                    "STORE_UNAVAILABLE"
                        | "OWNER_BUSY"
                        | "OWNER_CHANGED"
                        | "RESTART_REQUIRED"
                        | "UNAUTHORIZED"
                ) =>
            {
                return Ok(tool_error(&name, error).into());
            }
            Ok(Err(error)) => tool_error(&name, error),
            Err(_) => {
                return Ok(
                    tool_error(&name, Error::domain("STORE_UNAVAILABLE", UNCONFIRMED)).into(),
                );
            }
        };
        if owner.observes {
            let event = read_event(&name, &reply).unwrap_or("request");
            let mut observation = json!({"event": event});
            if owner.observes_context_refresh
                && name == "mother_get_context"
                && matches!(event, "record" | "empty")
                && let Some(context) = &reply.structured_content
            {
                observation["contextProfile"] = context["selection"]["profile"].clone();
            }
            let _ = tokio::task::spawn_blocking(move || {
                owner
                    .client
                    .call_on_original_instance("local_bridge_observe", &observation)
            })
            .await;
        }
        Ok(reply.into())
    }
}
fn remove_read_budget_from_catalog(tools: &mut [Tool]) {
    for tool in tools
        .iter_mut()
        .filter(|t| super::is_budgeted_recall(&t.name))
    {
        let schema = std::sync::Arc::make_mut(&mut tool.input_schema);
        if let Some(fields) = schema.get_mut("properties").and_then(Value::as_object_mut) {
            fields.remove("maxResponseBytes");
        }
    }
}

fn is_tag_edit(name: &str) -> bool {
    matches!(
        name,
        "mother_create_tag" | "mother_tag_record" | "mother_merge_tags"
    )
}

fn remove_gardening_from_catalog(tools: &mut Vec<Tool>) {
    tools.retain(|t| {
        !matches!(
            t.name.as_ref(),
            "mother_gardening_scan" | "mother_organize_memory"
        )
    });
    for tool in tools {
        if is_tag_edit(&tool.name)
            && let Some(fields) = Arc::make_mut(&mut tool.input_schema)
                .get_mut("properties")
                .and_then(Value::as_object_mut)
        {
            fields.remove("expectedCurationRevision");
        }
        let description = match tool.name.as_ref() {
            "mother_create_tag" => {
                "Propose adding a tag and optional aliases to one current memory. Search for existing names first. Owner review is required."
            }
            "mother_tag_record" => {
                "Propose adding or removing tags on one current memory. Removing a tag removes its aliases. Owner review is required."
            }
            "mother_merge_tags" => {
                "Propose merging two tags on one current memory, keeping the former name as an alias. Owner review is required."
            }
            "mother_archive_memory" => {
                "Archive one active memory without deleting evidence. Requires read and memory:write. Read both records before linking a primary."
            }
            "mother_restore_memory" => {
                "Return one archived memory to ordinary discovery under current privacy and keepsake controls. Requires read and memory:write."
            }
            _ => continue,
        };
        tool.description = Some(description.into());
    }
}

fn remove_archive_from_catalog(tools: &mut Vec<Tool>) {
    tools.retain(|tool| {
        !matches!(
            tool.name.as_ref(),
            "mother_archive_memory"
                | "mother_restore_memory"
                | "mother_list_archived_memories"
                | "mother_propose_memory_archive"
        )
    });
    for tool in tools {
        let field = match tool.name.as_ref() {
            "mother_get_record" => {
                tool.description = Some("Read one complete current record by public ID, including its status and revision.".into());
                "includeLifecycle"
            }
            "mother_search_context" => "includeArchived",
            "mother_read_original" => "includeLifecycle",
            _ => continue,
        };
        if let Some(props) = std::sync::Arc::make_mut(&mut tool.input_schema)
            .get_mut("properties")
            .and_then(Value::as_object_mut)
        {
            props.remove(field);
        }
    }
}

fn remove_memory_controls_from_catalog(tools: &mut [Tool]) {
    for tool in tools {
        let schema = std::sync::Arc::make_mut(&mut tool.input_schema);
        if let Some(fields) = schema.get_mut("properties").and_then(Value::as_object_mut) {
            fields.remove("conversationId");
            fields.remove("destination");
        }
        let definition = schema
            .get("$ref")
            .and_then(Value::as_str)
            .and_then(|r| r.strip_prefix("#/$defs/"))
            .map(str::to_owned);
        if let Some(name) = definition
            && let Some(fields) = schema
                .get_mut("$defs")
                .and_then(|defs| defs.get_mut(name))
                .and_then(|definition| definition.get_mut("properties"))
                .and_then(Value::as_object_mut)
        {
            fields.remove("conversationId");
            fields.remove("destination");
        }
    }
}

fn transient_startup_error(error: &Error) -> bool {
    match error {
        Error::Io(error) => error.kind() == ErrorKind::NotFound,
        Error::Domain { code, .. } => {
            matches!(
                *code,
                "STORE_UNAVAILABLE" | "OWNER_BUSY" | "RESTART_REQUIRED"
            )
        }
        Error::Json(_) => false,
    }
}

/// Hosts can start before the owner publishes or replaces its descriptor at sign-in.
/// Retry only the initial capability read, never a host request. Each in-flight
/// handshake retains the ordinary IPC deadlines.
fn connect_at_startup(config: ServiceClientConfig) -> Result<(LocalClient, Value)> {
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut wait = Duration::from_millis(50);
    loop {
        match LocalClient::connect_with_capabilities(config.clone()) {
            Err(error) if transient_startup_error(&error) => {
                if Instant::now() + wait >= deadline {
                    if error.code() == "OWNER_BUSY" {
                        return Err(error);
                    }
                    return Err(Error::domain(
                        "STORE_UNAVAILABLE",
                        "Local owner did not become ready. Check the owner service and reconnect the host.",
                    ));
                }
                thread::sleep(wait);
                wait = (wait * 2).min(Duration::from_millis(400));
            }
            result => return result,
        }
    }
}

impl Owner {
    fn new(client: LocalClient, available: &Value) -> Result<Self> {
        let enabled = available["v1"]["available"]
            .as_bool()
            .ok_or_else(input_error)?;
        let graph_available = available["garden"]["available"]
            .as_bool()
            .ok_or_else(input_error)?;
        let mut tools = if graph_available {
            let granted: Vec<&str> = available["garden"]["availableTools"]
                .as_array()
                .ok_or_else(input_error)?
                .iter()
                .filter_map(Value::as_str)
                .collect();
            garden::with_media(garden::advertised_tools(enabled)?, &granted)?
        } else if enabled {
            garden::advertised_context_tools()?
        } else {
            return Err(input_error());
        };
        if available["v1"]["readOriginal"] != 1 {
            tools.retain(|t| t.name.as_ref() != "mother_read_original");
        }
        if available["v1"]["momentLookup"] != 1 {
            tools.retain(|t| t.name.as_ref() != "mother_find_moment");
        }
        let accepts_archive = available["v1"]["memoryArchive"] == 1;
        let accepts_gardening = accepts_archive && available["v1"]["memoryGardening"] == 1;
        if !accepts_gardening {
            remove_gardening_from_catalog(&mut tools);
        }
        if !accepts_archive {
            remove_archive_from_catalog(&mut tools);
        }
        if available["v1"]["memoryTags"] != 1 {
            tools.retain(|t| {
                !matches!(
                    t.name.as_ref(),
                    "mother_list_tags"
                        | "mother_search_tags"
                        | "mother_create_tag"
                        | "mother_tag_record"
                        | "mother_merge_tags"
                )
            });
            for tool in &mut tools {
                let schema = std::sync::Arc::make_mut(&mut tool.input_schema);
                if let Some(props) = schema.get_mut("properties").and_then(Value::as_object_mut) {
                    props.remove("tags");
                    if let Some(variants) = props
                        .get_mut("record")
                        .and_then(|r| r.get_mut("oneOf"))
                        .and_then(Value::as_array_mut)
                    {
                        for variant in variants {
                            if let Some(fields) =
                                variant.get_mut("properties").and_then(Value::as_object_mut)
                            {
                                fields.remove("tags");
                                fields.remove("tagAliases");
                            }
                        }
                    }
                }
            }
        }
        if available["v1"]["memoryQuery"] != 1 {
            tools.retain(|t| t.name.as_ref() != "mother_query");
        }
        if available["v1"]["memoryReflection"] != 1 {
            tools.retain(|t| t.name.as_ref() != "mother_reflect");
        }
        if available["v1"]["memorySpaces"] != 1 {
            tools.retain(|t| {
                !matches!(
                    t.name.as_ref(),
                    "mother_recall_memories" | "mother_extract_memories"
                )
            });
        }
        if enabled && graph_available && available["v1"]["relationshipPreview"] == true {
            garden::add_relationship_preview(&mut tools)?;
        }
        let accepts_read_budget = available["v1"]["explicitReadBudget"] == 1;
        if !accepts_read_budget {
            remove_read_budget_from_catalog(&mut tools);
        }
        let accepts_memory_controls = available["v1"]["memoryControls"] == 1;
        if !accepts_memory_controls {
            tools.retain(|tool| tool.name != "mother_get_memory_controls");
            remove_memory_controls_from_catalog(&mut tools);
        }
        if available["v1"]["projectResume"] != 1 {
            tools.retain(|t| {
                !matches!(
                    t.name.as_ref(),
                    "mother_project_resume" | "mother_mark_project_seen"
                )
            });
        }
        Ok(Self {
            client,
            tools: tools.into(),
            observes: available["bridgeObservations"] == 1,
            observes_context_refresh: available["contextRefreshObservations"] == 1,
            accepts_read_budget,
            accepts_memory_controls,
            accepts_archive,
            accepts_gardening,
        })
    }
}

pub(super) async fn serve(path: &Path) -> Result<()> {
    let path = path.to_owned();
    let bridge = tokio::task::spawn_blocking(move || -> Result<Bridge> {
        let (client, available) = connect_at_startup(load_service_config(&path)?)?;
        let owner = Owner::new(client, &available)?;
        Ok(Bridge {
            owner: Arc::new(Mutex::new(owner)),
        })
    })
    .await
    .map_err(|_| Error::domain("STORE_UNAVAILABLE", UNCONFIRMED))??;
    bridge
        .serve(rmcp::transport::stdio())
        .await
        .map_err(|_| Error::domain("STORE_UNAVAILABLE", "Local service MCP could not start."))?
        .waiting()
        .await
        .map_err(|_| Error::domain("STORE_UNAVAILABLE", "Local service MCP stopped."))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outages_keep_mutations_unconfirmed_and_do_not_expose_transport_details() {
        for name in [
            "mother_write_record",
            "mother_checkpoint",
            "mother_garden_apply",
            "unknown",
        ] {
            let error = tool_error(name, Error::domain("STORE_UNAVAILABLE", "private detail"));
            assert_eq!(
                error.structured_content.unwrap()["error"]["message"],
                UNCONFIRMED
            );
        }
        let read = tool_error(
            "mother_get_context",
            Error::domain("STORE_UNAVAILABLE", "private detail"),
        );
        let value = read.structured_content.unwrap();
        assert!(!value.to_string().contains("private detail"));
        assert!(
            value["error"]["message"]
                .as_str()
                .unwrap()
                .contains("Retry this read")
        );
    }

    #[test]
    fn startup_never_waits_on_identity_or_policy_errors() {
        for code in [
            "UNAUTHORIZED",
            "FORBIDDEN",
            "GENERATION_MISMATCH",
            "WORKSPACE_MISMATCH",
            "MIGRATION_FENCED",
            "INVALID_INPUT",
            "UNSUPPORTED_VERSION",
        ] {
            assert!(!transient_startup_error(&Error::domain(code, "")), "{code}");
        }
        assert!(!transient_startup_error(&Error::Io(
            ErrorKind::PermissionDenied.into()
        )));
        assert!(transient_startup_error(&Error::Io(
            ErrorKind::NotFound.into()
        )));
        for code in ["STORE_UNAVAILABLE", "OWNER_BUSY", "RESTART_REQUIRED"] {
            assert!(transient_startup_error(&Error::domain(code, "")), "{code}");
        }
    }

    #[test]
    fn old_owners_keep_review_only_tags_and_revision_checked_archives() {
        let mut tools = garden::advertised_context_tools().unwrap();
        let total = tools.len();
        remove_gardening_from_catalog(&mut tools);
        assert_eq!(tools.len(), total - 2);
        for tool in tools {
            assert!(!matches!(
                tool.name.as_ref(),
                "mother_gardening_scan" | "mother_organize_memory"
            ));
            let fields = &tool.input_schema["properties"];
            if is_tag_edit(&tool.name) {
                assert!(fields.get("expectedCurationRevision").is_none());
                assert!(
                    tool.description
                        .as_deref()
                        .unwrap()
                        .contains("Owner review is required")
                );
            } else if matches!(
                tool.name.as_ref(),
                "mother_archive_memory" | "mother_restore_memory"
            ) {
                assert!(fields.get("expectedCurationRevision").is_some());
                assert!(
                    tool.description
                        .as_deref()
                        .unwrap()
                        .contains("memory:write")
                );
            }
        }
    }

    #[test]
    fn older_owner_cannot_advertise_archive_tools_or_flags() {
        let mut tools = garden::advertised_context_tools().unwrap();
        remove_gardening_from_catalog(&mut tools);
        let total = tools.len();
        remove_archive_from_catalog(&mut tools);
        assert_eq!(tools.len(), total - 4);
        for tool in tools {
            let schema = serde_json::to_value(&tool.input_schema).unwrap();
            for key in ["includeArchived", "includeLifecycle"] {
                assert!(schema["properties"].get(key).is_none());
                assert!(
                    !tool
                        .description
                        .as_deref()
                        .unwrap_or_default()
                        .contains(key)
                );
            }
        }
    }

    #[test]
    fn older_owner_catalog_omits_unsupported_memory_controls_but_keeps_read_filters() {
        let mut catalog = garden::advertised_tools(true).unwrap();
        remove_memory_controls_from_catalog(&mut catalog);
        for tool in &catalog {
            let schema = serde_json::to_value(&tool.input_schema).unwrap();
            assert!(
                !schema.to_string().contains("\"conversationId\""),
                "{}",
                tool.name
            );
            assert!(schema["properties"].get("destination").is_none());
        }
        for name in ["mother_get_context", "mother_search_context"] {
            let tool = catalog.iter().find(|t| t.name == name).unwrap();
            assert_eq!(tool.input_schema["properties"]["actor"]["type"], "string");
            assert_eq!(tool.input_schema["properties"]["cursor"]["type"], "string");
        }
    }

    #[test]
    fn older_owner_catalog_keeps_cursors_and_omits_unsupported_budget() {
        let mut catalog = garden::advertised_context_tools().unwrap();
        for tool in catalog
            .iter()
            .filter(|t| super::super::is_budgeted_recall(&t.name))
        {
            let field = &tool.input_schema["properties"]["maxResponseBytes"];
            assert_eq!(field["minimum"], 4096);
            assert_eq!(field["maximum"], 12288);
        }
        remove_read_budget_from_catalog(&mut catalog);
        for tool in catalog
            .iter()
            .filter(|t| super::super::is_budgeted_recall(&t.name))
        {
            let fields = &tool.input_schema["properties"];
            assert!(fields.get("maxResponseBytes").is_none());
            assert_eq!(fields["cursor"]["type"], "string");
        }
    }
}
