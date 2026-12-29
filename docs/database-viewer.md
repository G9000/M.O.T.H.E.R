# Database viewer

Run `mother db` in a terminal to open a private, read-only view of the running owner's redb database. From the repository root, `cargo db` opens the same viewer. Use `mother db --endpoint "<path to service.json>"` for a custom endpoint.

The viewer has its own browser address and session. The half-circle button switches between dark and light. It can show working records such as checkpoints, tasks and decisions. The [Garden](garden-explorer.md) keeps its existing personal-memory view.

## Find a row

1. Select a collection in the sidebar. **All records** includes archived and working records. **All objects** opens the graph. A graph-only workspace starts there.
2. Press `/` to search text or an ID in that collection. **Filters** narrows results by writer and status. Select a column heading to sort. Use the arrows at the bottom to change pages.
3. Select a row for the full ID, attribution, content and links. The detail panel shows your position in the filtered results. Use its up and down buttons or the ↑ and ↓ keys to move between rows, even across pages. Follow a reference or choose **Find rows that reference this one**.
4. **JSON** shows the stored value with a copy button. **History** shows retained revisions of a record or graph object. Select a revision to read it and **View latest** to return. When more than 100 revisions exist, use the revision number field to open an older snapshot.

Choose **Back to previous results** to restore your search, filters, page, selected row, tab and scroll position. On narrow screens the back arrow is also in the detail panel.

If you were reading an older revision, you can go back, refresh the data or resize the window without losing that revision. If the row has moved off the page, the viewer leaves the panel closed and tells you to select a row.

Click **Refresh data** or press `R` outside a text field to see new commits. Each request uses a fresh read transaction on the owner's existing database handle. The viewer never opens the file itself. Page counts can change between reads.

## Inspect storage

**Tables** lists physical redb tables and entry counts in this database. Search by table name and choose an available view.

| View | What you can inspect |
| --- | --- |
| **Rows** | Records, current graph objects, v1 proposals, pins and task assignments with their linked records. |
| **Keys** | Keys in storage order, a value preview and the full decoded JSON or scalar for the selected entry. Key search covers the entire encoded key. Supported tables include graph history, indexes, operation receipts and media metadata. |
| **Count only** | Table name and count. This includes credential and persona storage, page tokens, raw media, embeddings and tables without a supported decoder. |

One record can have many index entries and past revisions. Counts across tables do not add up to a memory count. The viewer has no SQL prompt, editing, approval, deletion or restore controls.

## Enable or disable the viewer

The owner opts in with `--viewer`. If the command reports `VIEWER_DISABLED`, update the [owner service](garden-service.md#upgrade-an-existing-owner-and-verify-recall) and add the flag to its usual startup command. For example, an owner that also serves the Garden can run this command after stopping its previous instance.

```powershell
mother garden service --db "C:\private-data\mother\garden.redb" --endpoint "C:\private-data\mother\service.json" --explore --viewer
```

Use your existing paths, credentials and recall options. Restarting interrupts connected clients briefly. The two flags work independently. Omit `--explore` on a viewer-only owner. Remove `--viewer` and restart to disable inspection. Opening the viewer never starts an owner, creates a database, runs initialization or changes grants.

## Keep access private

This is an owner view. It can display data that a particular harness cannot recall. The viewer binds to `127.0.0.1` and accepts neither Garden sessions nor MCP credentials. Keep the service directory and links private. Never forward the listener or share a link, screenshot or clipboard containing private data.

`mother db --no-open` prints JSON with a single-use link that expires in two minutes. Open it on the same computer. The browser removes the launch token from the address bar and keeps the session in memory. Select **Lock viewer** when done. Sessions expire after 30 minutes without a read. After locking, reloading the browser tab or restarting the owner, run `mother db` again.
