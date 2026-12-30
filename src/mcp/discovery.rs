//! Native discovery pages fit bounded hosts without changing the advertised catalog.
use rmcp::{
    ErrorData,
    model::{ListToolsResult, PaginatedRequestParams, Tool},
};
use sha2::{Digest, Sha256};

const PAGE_BYTES: usize = 48 * 1024;

fn invalid_cursor() -> ErrorData {
    ErrorData::invalid_params(
        "Native discovery cursor is invalid or stale; restart discovery.",
        None,
    )
}

pub(super) fn list_tools(
    tools: &[Tool],
    request: Option<PaginatedRequestParams>,
) -> Result<ListToolsResult, ErrorData> {
    let catalog = serde_json::to_vec(tools).map_err(|_| {
        ErrorData::internal_error("Native discovery catalog cannot be encoded.", None)
    })?;
    let hash = format!("{:x}", Sha256::digest(catalog));
    let offset = match request.and_then(|request| request.cursor) {
        None => 0,
        Some(value) => {
            if value.len() > 96 {
                return Err(invalid_cursor());
            }
            let mut parts = value.split(':');
            if parts.next() != Some("g1") || parts.next() != Some(hash.as_str()) {
                return Err(invalid_cursor());
            }
            let raw = parts.next().ok_or_else(invalid_cursor)?;
            let offset: usize = raw.parse().map_err(|_| invalid_cursor())?;
            if parts.next().is_some()
                || offset == 0
                || offset >= tools.len()
                || raw != offset.to_string()
            {
                return Err(invalid_cursor());
            }
            offset
        }
    };
    if tools.is_empty() {
        return Ok(ListToolsResult::with_all_items(Vec::new()));
    }
    let mut envelope = ListToolsResult::with_all_items(Vec::new());
    let mut start = 0;
    let mut body_bytes = 0;
    let mut requested_end = None;
    let cursor = |end| (end < tools.len()).then(|| format!("g1:{hash}:{end}"));
    let encoding_error =
        |_| ErrorData::internal_error("Native discovery page cannot be encoded.", None);
    for (index, tool) in tools.iter().enumerate() {
        let end = index + 1;
        envelope.next_cursor = cursor(end);
        let overhead = serde_json::to_vec(&envelope).map_err(encoding_error)?.len();
        let bytes = serde_json::to_vec(tool).map_err(encoding_error)?.len();
        if bytes + overhead > PAGE_BYTES {
            return Err(ErrorData::internal_error(
                "A native discovery descriptor exceeds the page budget.",
                None,
            ));
        }
        let appended = body_bytes + usize::from(index > start) + bytes;
        if appended + overhead > PAGE_BYTES {
            if offset == start {
                requested_end = Some(index);
            }
            start = index;
            body_bytes = bytes;
        } else {
            body_bytes = appended;
        }
    }
    let end = if start == offset {
        tools.len()
    } else {
        requested_end.ok_or_else(invalid_cursor)?
    };
    let mut page = ListToolsResult::with_all_items(tools[offset..end].to_vec());
    page.next_cursor = cursor(end);
    Ok(page)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mcp::garden;
    use serde_json::{Value, json};

    #[test]
    fn memory_writers_share_one_format_without_changing_other_tools() {
        for tools in [
            garden::advertised_tools(true).unwrap(),
            garden::advertised_context_tools().unwrap(),
            garden::advertised_tools(false).unwrap(),
        ] {
            for tool in tools {
                let description = tool.description.as_deref().unwrap_or_default();
                if matches!(
                    tool.name.as_ref(),
                    "mother_write_record" | "mother_propose_memory"
                ) {
                    for hint in [
                        "Markdown",
                        "## Details",
                        "- When:",
                        "- Time zone:",
                        "- Source:",
                        "sources",
                        "https://",
                        "references",
                        "model_inference",
                    ] {
                        assert!(description.contains(hint), "{} lacks {hint}", tool.name);
                    }
                    assert!(description.len() <= 1024, "{}", tool.name);
                } else {
                    assert!(!description.contains("## Details"), "{}", tool.name);
                }
                // Shared words are not an answer. A list of sources must
                // never read as permission to answer without checking them.
                if description.contains("answerEvidence.ids") {
                    for hint in ["only share words", "say it is not recorded"] {
                        assert!(description.contains(hint), "{} lacks {hint}", tool.name);
                    }
                }
            }
        }
    }

    #[test]
    fn first_page_exposes_authorized_recall_even_with_graph_descriptors() {
        for tools in [
            garden::advertised_tools(true).unwrap(),
            garden::advertised_context_tools().unwrap(),
        ] {
            let first = list_tools(&tools, None).unwrap();
            assert_eq!(first.tools[0].name, "mother_get_capabilities");
            for name in [
                "mother_get_context",
                "mother_search_context",
                "mother_get_record",
                "mother_get_receipt",
                "mother_project_resume",
                "mother_read_original",
                "mother_find_moment",
                "mother_query",
            ] {
                let tool = first
                    .tools
                    .iter()
                    .find(|t| t.name == name)
                    .unwrap_or_else(|| panic!("missing {name} on the first page"));
                assert_eq!(
                    serde_json::to_value(tool).unwrap()["annotations"]["readOnlyHint"],
                    true,
                    "{name}"
                );
            }
            for name in [
                "mother_checkpoint",
                "mother_propose_memory",
                "mother_write_record",
            ] {
                assert!(first.tools.iter().any(|t| t.name == name), "{name}");
            }
            let mark = tools
                .iter()
                .find(|t| t.name == "mother_mark_project_seen")
                .unwrap();
            assert_ne!(
                serde_json::to_value(mark).unwrap()["annotations"]["readOnlyHint"],
                true
            );
        }
        let graph = garden::advertised_tools(false).unwrap();
        assert_eq!(
            list_tools(&graph, None).unwrap().tools[0].name,
            "mother_get_capabilities"
        );
        assert!(!graph.iter().any(|t| t.name == "mother_get_context"));
    }

    #[test]
    fn rebuilt_catalog_resumes_the_same_cursor_unless_the_surface_changed() {
        let full = garden::advertised_tools(true).unwrap();
        let cursor = list_tools(&full, None).unwrap().next_cursor.unwrap();
        let next = Some(PaginatedRequestParams::default().with_cursor(Some(cursor)));
        let fresh = garden::advertised_tools(true).unwrap();
        let expected = list_tools(&full, next.clone()).unwrap();
        let resumed = list_tools(&fresh, next.clone()).unwrap();
        assert_eq!(
            serde_json::to_value(expected).unwrap(),
            serde_json::to_value(resumed).unwrap()
        );
        assert!(list_tools(&garden::advertised_context_tools().unwrap(), next).is_err());
    }

    #[test]
    fn real_native_catalogs_complete_in_bounded_pages_without_schema_changes() {
        let context = garden::advertised_context_tools().unwrap();
        let graph = garden::advertised_tools(false).unwrap();
        let combined = garden::advertised_tools(true).unwrap();
        let mut all_grants = garden::with_media(
            combined.clone(),
            &["mother_garden_media_list", "mother_garden_media_get"],
        )
        .unwrap();
        garden::add_relationship_preview(&mut all_grants).unwrap();
        for contract in [
            include_str!("../../contracts/media-attachment-tools.json"),
            include_str!("../../contracts/media-host-file-tools.json"),
        ] {
            all_grants.extend(serde_json::from_str::<Vec<Tool>>(contract).unwrap());
        }
        for expected in [context, graph, combined, all_grants] {
            let mut request = None;
            let mut all = Vec::new();
            let mut pages = 0;
            loop {
                let page = list_tools(&expected, request.clone()).unwrap();
                assert_eq!(
                    serde_json::to_value(list_tools(&expected, request).unwrap()).unwrap(),
                    serde_json::to_value(&page).unwrap()
                );
                assert!(!page.tools.is_empty());
                assert!(serde_json::to_vec(&page).unwrap().len() <= PAGE_BYTES);
                let frame = json!({"jsonrpc":"2.0","id":"x".repeat(12 * 1024),"result":page});
                assert!(serde_json::to_vec(&frame).unwrap().len() < 64 * 1024);
                all.extend(page.tools);
                pages += 1;
                match page.next_cursor {
                    None => break,
                    Some(cursor) => {
                        request = Some(PaginatedRequestParams::default().with_cursor(Some(cursor)))
                    }
                }
                assert!(
                    pages < 4,
                    "current native catalog must fit the admitted host page count"
                );
            }
            if expected.iter().any(|tool| tool.name == "mother_garden_get") {
                assert!(pages > 1);
            }
            println!("native discovery: {pages} pages, {} tools", all.len());
            assert_eq!(
                serde_json::to_value(all).unwrap(),
                serde_json::to_value(expected).unwrap()
            );
        }
    }

    #[test]
    fn exact_wire_limit_counts_escaped_text_commas_and_continuation() {
        let mut tools = garden::advertised_context_tools().unwrap();
        tools.truncate(3);
        let prefix = "記憶 \"\n";
        tools[0].description = Some(prefix.into());
        let mut page = ListToolsResult::with_all_items(tools[..2].to_vec());
        page.next_cursor = Some(format!("g1:{}:2", "a".repeat(64)));
        let padding = PAGE_BYTES - serde_json::to_vec(&page).unwrap().len();
        tools[0].description = Some(format!("{prefix}{}", "x".repeat(padding)).into());
        let full = list_tools(&tools, None).unwrap();
        assert_eq!(full.tools.len(), 2);
        assert_eq!(serde_json::to_vec(&full).unwrap().len(), PAGE_BYTES);
        tools[0].description = Some(format!("{prefix}{}", "x".repeat(padding + 1)).into());
        assert_eq!(list_tools(&tools, None).unwrap().tools.len(), 1);
    }

    #[test]
    fn malformed_noncanonical_out_of_range_and_stale_cursors_are_rejected() {
        let tools = crate::mcp::garden::advertised_tools(true).unwrap();
        let first = list_tools(&tools, None).unwrap();
        let valid = first.next_cursor.unwrap();
        let hash = valid.split(':').nth(1).unwrap();
        for cursor in [
            String::new(),
            "unknown".into(),
            "x".repeat(97),
            format!("g1:{hash}:0"),
            format!("g1:{hash}:1"),
            format!("g1:{hash}:01"),
            format!("g1:{hash}:+1"),
            format!("g1:{hash}:{}", tools.len()),
            format!("{valid}:extra"),
            format!("g1:{}:1", "0".repeat(64)),
        ] {
            assert!(
                list_tools(
                    &tools,
                    Some(PaginatedRequestParams::default().with_cursor(Some(cursor.clone())))
                )
                .is_err(),
                "{cursor}"
            );
        }
        let mut changed = tools;
        changed[0].description = Some("Changed current catalog".into());
        assert!(
            list_tools(
                &changed,
                Some(PaginatedRequestParams::default().with_cursor(Some(valid)))
            )
            .is_err()
        );
    }

    #[test]
    fn every_conversation_id_tells_the_assistant_not_to_invent_one() {
        fn check(value: &Value, found: &mut usize) {
            if let Some(field) = value.pointer("/properties/conversationId") {
                let text = field["description"].as_str().unwrap_or_default();
                assert!(text.contains("Omit unless the owner gave you"), "{text:?}");
                *found += 1;
            }
            match value {
                Value::Object(map) => map.values().for_each(|v| check(v, found)),
                Value::Array(items) => items.iter().for_each(|v| check(v, found)),
                _ => {}
            }
        }
        let mut found = 0;
        for tool in crate::mcp::garden::advertised_tools(true).unwrap() {
            check(
                &serde_json::to_value(&tool.input_schema).unwrap(),
                &mut found,
            );
        }
        assert!(found > 20, "{found}");
    }

    #[test]
    fn an_oversized_descriptor_fails_closed_and_an_empty_catalog_terminates() {
        let mut tools = crate::mcp::garden::advertised_tools(true).unwrap();
        tools.last_mut().unwrap().description = Some("x".repeat(PAGE_BYTES).into());
        assert!(list_tools(&tools, None).is_err());
        let empty = list_tools(&[], None).unwrap();
        assert_eq!(
            serde_json::to_value(&empty).unwrap()["tools"],
            Value::Array(Vec::new())
        );
        assert!(empty.next_cursor.is_none());
    }
}
