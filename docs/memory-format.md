# Writing a Garden memory

Give the memory a title someone will recognize, like **The spare chair**. Start with the moment. A sentence can be enough. Use a blank line when the thought changes.

## A prompt for ChatGPT or another connected writer

```text
Use M.O.T.H.E.R to draft one memory from the moment I chose. Start with a short title in my language. Open with what happened and keep one thought per paragraph. Keep the details I cared about and any uncertainty. Quote only words you can verify exactly and name the speaker. Keep your interpretation in a separate reflection.

Use simple Markdown. Separate paragraphs and blocks with blank lines. Use ## headings only when a longer story changes subject. Use > for a direct quote with its speaker. For sensitive memories set record.privacy to {"visibility":"private","sensitivity":"sensitive"}. Otherwise use {"visibility":"private","sensitivity":"unclassified"}. Do not add a privacy heading to the story. Preserve any warning in quoted source material. Put the following block last, with only the lines you can support.

## Details
- When: <event date, local time or period>
- Time zone: <known time zone>
- Source: <where this came from if there is no link>

Omit placeholders and unknowns. Never infer the event date from the save time. Put real, shareable HTTPS links in sources as {label, uri} and verified Garden record IDs in references. Keep original evidence, attribution and correction history intact.

Show me the title, story and evidence here. Wait for my approval before submitting anything. Leave existing records alone.
```

## A fictional example

Set `title` to **The spare chair** and put the following in `content`.

```markdown
You told me Ari saved a seat by the window on both days of the fair.

> Ari: Only until noon.

## The second morning

It rained. You both stayed until closing.

## Details
- When: 12–13 March 2024
- Time zone: Asia/Tokyo
- Source: A conversation with Finch
```

In this example the conversation preserves Ari's exact words. If the evidence only gives the gist, paraphrase it in the story. Use the structured privacy field on each memory and reflection. Only the owner can mark a revision shared, public or non-sensitive. If the connected writer cannot send privacy metadata, report that limitation before saving sensitive material.

Put each `## ` heading on its own line. The reader accepts headings with or without blank lines around them. Use `> ` on each quoted line and `- ` for each list item. Separate quotes and lists from ordinary paragraphs with a blank line. The reader treats HTML, inline links and images as text. Selected conversation turns stay literal, including any Markdown in the original words.

The final `## Details` block is optional. Keep the labels as shown, in any order. Use each label once, with one value per line. You can write the story and values in any language. Omit empty fields and leave off the whole block when nothing is known.

- **When** gives the time the story covers. Use the precision the source supports, such as “last summer” or “8 September 2023, 16:30”.
- **Time zone** belongs to that time. Use a zone only if the source establishes it.
- **Source** names an origin without an address, such as a conversation, a paper notebook or a conversation excerpt.

## Evidence and dates

| Information | Where it belongs |
| --- | --- |
| A real source address | In the memory's `sources` array. A fictional example is `[{"label":"Visit notes","uri":"https://example.test/visit"}]`. Use only actual shareable HTTPS addresses, free of credentials. Omit the link if none is available. |
| Another Garden record | In `references` as its verified record ID. Keep citations to specific revisions with the claims they support. |
| The writer's basis | Use `owner_statement` for an attributed account, `source` for a source summary, or `model_inference` for a separate interpretation. A quoted block alone cannot establish who said something. |
| Review attribution | A proposal still needs its outer `source` and matching `basis`. Keep those complete even when the story includes Details. |
| A calendar event | Use the owner's **Keepsake & event date** control or the dedicated event date in a [selected conversation](claude-code-capture.md). |
| Save and revision times | The service supplies them. The reader shows the timestamp in UTC, separately from the story's period. |

The reader displays a recorded event date first. Otherwise **Dated** marks a period supplied by the writer or taken from a clear date prefix in an older title. **Saved** gives the recording date. A written period never sets a calendar event. It can place an undated memory in the [Timeline](garden-explorer.md#timeline), where it is labeled as written in the story. Date filters in Ask still need an event date. Open **Source & timing** to inspect the details and copy a source address. The Garden does not open that address.

## How connected writers get this format

The v1 MCP server includes the same writing guidance at startup and on `mother_write_record` and `mother_propose_memory`. Clients with cached tools may need to reconnect or refresh tool discovery after an upgrade. These are writing suggestions. Plain text remains valid. Access, review, receipts and the record schema are unchanged.

Keep [selected-conversation data](memory-spaces.md), corrections and speaker labels in their existing structure. Keep next steps and pending work in their usual [working memory](memory-spaces.md#recall-by-purpose) fields. Formatting never changes those classifications.

The **Sources** view retains the original title and text. On older records the reader recognizes a narrow set of dated titles and introductory source lines. Unclear boundaries stay in the prose. Use the [review prompt](regarden.md) for any intentional rewrite of a reflection.
