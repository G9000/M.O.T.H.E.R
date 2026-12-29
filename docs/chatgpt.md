# ChatGPT connection boundary

The current Mother executable serves native redb storage through local MCP stdio and an authenticated local owner service. It does not create a ChatGPT registration, issue runtime keys or expose the service over HTTP. The former `connect chatgpt` workflow was removed with the legacy app.

A ChatGPT integration requires a separately supported transport that can reach the local stdio bridge and preserve its authentication boundary. This repository's current owner CLI does not configure or qualify that remote transport. Do not expose the owner service endpoint or bearer credentials over a public listener. Follow [native setup](setup.md) and [service operation](garden-service.md) for the supported local boundary.

An existing ChatGPT connection is not upgraded or verified by rebuilding Mother. Old SQLite configurations fail explicitly. Any host or external transport configuration change needs its own reviewed setup; source updates never alter those settings. Tool responses returned to a remote model leave the local machine even though canonical records remain local.

## Recover an existing cloud connection

Windows [Garden recovery](windows-supervisor.md#optional-chatgpt-recovery) is enabled by default. Reconnecting ChatGPT additionally requires a working registration, the existing tunnel client, an approved profile, a protected runtime key and an owner-issued grant.

1. Leave the owner running and check its ChatGPT credential with `mother garden connections` or `mother garden connection-check --config <chatgpt-service-file>`. Resolve any local error first.
2. If the probe succeeds but no new host request arrives, check the existing tunnel client, its selected workspace and the bridge executable. Use the same stable executable and private configuration for that credential. Avoid creating a duplicate server or grant.
3. In [ChatGPT Plugins](https://chatgpt.com/plugins), open the existing custom plugin, select **Settings**, then **Refresh tools**. Inspect its list for `mother_get_context`, `mother_get_record` and the tools supported by the owner. [OpenAI's connection guide](https://developers.openai.com/plugins/deploy/connect-chatgpt) describes the refresh flow.
4. Start a new chat with that plugin. Ask for one known, authorized record and check the reply. If the owner supports bounded reads, verify the host exposes the matching arguments. Follow a cursor using the [retrieval checks](context-retrieval.md#check-the-actual-connected-tool-contract). A previous chat may still have its earlier tool list.

If a write lost its reply, reconcile the original operation UUID before taking further action. Refreshing tools never resubmits a write.

Use a separate least-authority [credential](client-access.md) and verify the actual host with an authorized read and explicitly selected capture. Protocol discovery, owner approval and model recall are separate observations. Mother does not import ChatGPT history or automatically save conversations. [Living Memory](living-memory.md) describes the supported selected-proposal workflow.

For visual attachments, use the [shared media bridge](media-bridge.md). An accessible Library ID identifies a file but does not authorize original bytes. If the connection cannot supply original bytes, prepare the attachment and select the exported original in **Attachment review** in the local live Garden.
