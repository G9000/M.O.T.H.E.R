# Portable Life Chapters

The owner approved portable chapter files for MOT-15. Add a Life Chapters panel alongside Curated walks in the Reading Path.

An owner names a chapter, sets an optional inclusive event-date range, and selects accounts from the current Garden snapshot. Dated accounts appear in chronological event order. An account saved weeks later keeps its original event date and separately shows when it was recorded. Accounts without an event date remain selectable and appear in an explicit undated section. Date ranges suggest accounts, while explicit selection controls chapter membership.

Dates must be valid YYYY-MM-DD calendar dates. Prefer the owner's eventDate.value. Otherwise read only the eventDate field of complete JSON identified as mother.selected-conversation.v1, labelled as the selected conversation's date. Do not infer dates from prose, media metadata or createdAt. Invalid, absent or truncated structured dates remain undated. Equal event dates keep the saved selection order.

The chapter resolves approved media through each item's existing memoryLinks. Every displayed image, recording or video has a button that opens the selected account supporting it. Records open through the existing full-record reader. Missing accounts stay represented as unavailable references. Dates and account contents come from the current Garden view.

A bounded mother-chapter-v1 JSON file stores the name, optional date range, workspace, generation and selected record IDs. It contains no record contents or media bytes. Reopening validates all fields before replacing the current chapter and resolves the IDs in the current view. Editing chapters changes only the in-page selection and exported file.

Verification covers delayed recording, unknown event dates, selected source passages with embedded event dates, stable ordering, invalid and foreign files, missing records, media-account links, save/reopen, the full frontend suite, browser acceptance, bundled assets and required Cargo checks.
