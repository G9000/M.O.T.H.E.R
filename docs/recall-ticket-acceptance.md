# Recall ticket acceptance

MOT-6 through MOT-10 were already implemented on main. This change adds one durable integration scenario in tests/garden_service_mcp.rs that exercises the native owner process and real stdio MCP bridges under independent credentials, rather than relying only on direct store calls. No new product feature is claimed by this acceptance change.

| Ticket | Verified behavior |
| --- | --- |
| MOT-6 | Explicit former/current project names resolve the same brief and acknowledged revisions; an unrelated project keeps a separate position. |
| MOT-7 | A pinned keepsake is absent from ordinary context, pins, literal search and project briefs. Explicit authorized clue lookup and ID reads still work; a restricted credential cannot retrieve it. |
| MOT-8 | Literal, project-alias and pinned selections expose their actual rule and an ID that opens the exact underlying account. |
| MOT-9 | A sentence clue returns the original account, its unknown event date, separate recorded time, linked account and approved photo handle. A credential without media metadata authority gets no photo metadata. |
| MOT-10 | Confirmed decision, checkpoint/next step and blocked task are included. Acknowledging a revision advances only that credential. Later changes compare the exact revision seen, and independent positions survive bridge reconnect and owner restart. |

Run the targeted integration test with an owner-private temporary root:

~~~text
cargo test --locked --test garden_service_mcp recall_tickets
~~~

The browser check uses a separate synthetic native Garden served by the release executable. In Reading Path, Find a moment from a clue with a sentence matched Opening after dusk. Opening that account displayed its preserved text and linked letter; the approved one-pixel PNG loaded successfully. The Archive stated that the event date was not recorded, displayed First recorded separately, and labeled the attachment date Unknown. A service-connected MCP read returned the same account, linked record, photo digest and null event date. Canonical readback of all five browser-fixture records remained identical after these reads.

These are synthetic native-service and browser acceptance results. They do not claim that a production harness was reconfigured, that an installed app was upgraded, or that a particular external AI host loaded a connection. Personal memories and live harness settings were not used as fixtures.

Validation on this branch: all 369 Rust tests passed (8 intentional ignores); the final strengthened transport scenario passed separately. Formatting, locked release build, strict all-target/all-feature Clippy and normal/build dependency audit excluding SQLite passed. Independent review approved. Synthetic browser fixtures were stopped, audited and removed.
