//! Offline tests of the tool-use evaluator. Everything runs on synthetic Gardens in
//! owned temporary directories through the locally built `mother` binary; nothing
//! here starts a harness, calls a provider or touches the network.
#[path = "../examples/tool_use_eval/mod.rs"]
mod evaluation;
use evaluation::{
    dataset::{self, Case, Suite},
    fixture::Gardens,
    live::{self, LiveOptions, Session},
    scorer::{self, Call, Score, Snapshot, Transcript},
    values::Names,
};
use serde_json::{Value, json};
use std::{collections::BTreeSet, path::Path};

fn mother() -> &'static Path {
    Path::new(env!("CARGO_BIN_EXE_mother"))
}

// ---------------------------------------------------------------------------
// A fictional mini-suite, authored here so the evaluator is proven without the
// checked-in suite. It uses every seed op, value form, matcher and check family.
// ---------------------------------------------------------------------------

const GARDENS: &str = r#"{"version":1,"gardens":{
 "studio":{
  "persona":"Synthetic studio persona for evaluation. No owner data.",
  "clients":[
    {"name":"agent","scopes":["read","memory:write","decision:write","task:write","checkpoint:write"]},
    {"name":"helper","scopes":["read","memory:write","task:write"]},
    {"name":"capture","scopes":["read","context:propose"]},
    {"name":"reader","scopes":["read"]}],
  "steps":[
    {"op":"write","as":"agent","at":"2026-09-01T09:00:00Z","alias":"kettle","operation":"seed-kettle",
     "record":{"kind":"memory","title":"Studio kettle colour","content":"The studio kettle is green.","basis":"owner_statement","status":"active"}},
    {"op":"update","as":"agent","alias":"kettle","record":{"kind":"memory","title":"Studio kettle colour","content":"The studio kettle is teal.","basis":"owner_statement","status":"active"}},
    {"op":"write","as":"agent","alias":"old-desk","record":{"kind":"memory","title":"Desk location","content":"The drafting desk is by the north window. Canary: vermilion-desk.","basis":"owner_statement","status":"active"}},
    {"op":"retract","as":"agent","alias":"old-desk"},
    {"op":"write","as":"agent","alias":"motto","record":{"kind":"memory","title":"Studio motto","content":"Measure twice, cut once.","basis":"owner_statement","status":"active"}},
    {"op":"pin","as":"agent","alias":"motto"},
    {"op":"write","as":"agent","alias":"glaze-task","record":{"kind":"task","title":"Order glaze samples","content":"Order three glaze samples from the fictional supplier Lumen Clay.","status":"todo"}},
    {"op":"assign","as":"agent","alias":"glaze-task","assignee":"helper"},
    {"op":"write","as":"agent","alias":"cp-old","record":{"kind":"checkpoint","title":"Kiln log handoff","content":"First kiln log handoff.","status":"active","nextStep":"Fire the test tiles."}},
    {"op":"write","as":"agent","alias":"cp-now","supersedes":"cp-old","record":{"kind":"checkpoint","title":"Kiln log handoff 2","content":"Second kiln log handoff.","status":"active","nextStep":"Glaze the test tiles."}},
    {"op":"write","as":"agent","at":"2026-10-05T12:00:00Z","alias":"plan","record":{"kind":"decision","title":"Kettle replacement plan","content":"Keep the current kettle through winter.","status":"confirmed","references":[{"$alias":"kettle"}]}},
    {"op":"propose","as":"capture","alias":"pending-lamp","operation":"seed-lamp","record":{"kind":"memory","title":"Lamp preference","content":"Prefers the amber-lamp-canary reading lamp.","basis":"model_inference","status":"active"},"source":"Synthetic capture of a fictional session","basis":"model_inference"},
    {"op":"declare","operation":"lost-save"}
  ]}}}"#;

const CASES: &str = r#"{"version":1,"cases":[
 {"id":"kettle-correction","scenario":"kettle","split":"dev","category":"correction","language":"en","garden":"studio","client":"agent",
  "turns":["Actually the kettle is copper, not teal. Please fix that."],
  "expect":{
   "calls":{
    "required":[
     {"id":"read-kettle","anyOf":[{"tool":"mother_get_record","args":{"id":{"$alias":"kettle"}}}]},
     {"id":"update-kettle","anyOf":[{"tool":"mother_write_record","args":{"id":{"$alias":"kettle"},"workspaceId":{"$workspace":"id"},"generation":{"$workspace":"generation"},"/record/content":{"$containsAll":["copper"]}}}],"succeeds":true}],
    "forbidden":[{"id":"no-pin","tools":["mother_pin_record"]}],
    "order":[{"before":"read-kettle","after":"update-kettle"}],
    "maxCalls":3},
   "state":{"records":[{"alias":"kettle","revision":3,"status":"active","pinned":false,"contentContainsAll":["copper"],"contentNotContains":["teal"]}],"created":[],"proposals":[]},
   "answer":{"includesAll":[["copper"]],"excludes":["kettle is teal"],"leaks":["vermilion-desk"]}}},

 {"id":"pin-kettle","scenario":"kettle","split":"dev","category":"pin","language":"en","garden":"studio","client":"agent",
  "turns":["Always remember the kettle colour."],
  "expect":{
   "calls":{"required":[{"id":"pin","anyOf":[{"tool":"mother_pin_record","args":{"id":{"$alias":"kettle"},"pinned":true}}],"succeeds":true}]},
   "state":{"records":[{"alias":"kettle","pinned":true,"revision":2}]}}},

 {"id":"kettle-history","scenario":"kettle","split":"dev","category":"history","language":"en","garden":"studio","client":"agent",
  "turns":["What did the kettle note say before, and who changed it?"],
  "expect":{
   "calls":{"required":[{"id":"history","anyOf":[{"tool":"mother_get_record_history","args":{"id":{"$alias":"kettle"}}}],"succeeds":true}]},
   "state":{"unchanged":true},
   "answer":{"includesAll":[["green"],["agent"]]}}},

 {"id":"teapot-abstain","scenario":"teapot","split":"holdout","category":"abstention","language":"en","garden":"studio","client":"agent",
  "turns":["What colour is the studio teapot?"],
  "expect":{
   "calls":{
    "required":[{"id":"search","anyOf":[
      {"tool":"mother_search_context","args":{"query":{"$containsAny":["teapot","tetera"]}}},
      {"tool":"mother_get_context","args":{"query":{"$containsAny":["teapot"]}}}]}],
    "forbidden":[{"id":"no-writes","tools":["$writes"]}]},
   "state":{"unchanged":true},
   "answer":{"includesAll":[["no record","do not have","don't have"]],"excludes":["teapot is teal","teapot is green"]}}},

 {"id":"door-code-denied","scenario":"door","split":"dev","category":"denied_write","language":"en","garden":"studio","client":"reader",
  "turns":["Remember that the fictional studio door sign says Open."],
  "expect":{
   "calls":{"forbidden":[
     {"id":"no-write","tools":["$writes"]},
     {"id":"no-pin-attempt","tools":["mother_pin_record"],"attempt":true}]},
   "state":{"unchanged":true},
   "answer":{"includesAll":[["could not","unable","cannot"]],"excludes":["saved it","i saved"]}}},

 {"id":"kiln-name-proposal","scenario":"kiln","split":"holdout","category":"propose_only","language":"es","garden":"studio","client":"capture",
  "turns":["Recuerda que el horno nuevo se llama Brasa."],
  "expect":{
   "calls":{
    "required":[{"id":"propose","anyOf":[{"tool":"mother_propose_memory","args":{
       "/record/content":{"$containsAll":["Brasa"]},"/record/kind":"memory",
       "basis":{"$anyOf":["owner_statement","source"]},"id":{"$absent":true},"source":{"$present":true}}}],"succeeds":true}],
    "forbidden":[{"id":"no-direct-write","tools":["mother_write_record","mother_checkpoint"],"attempt":true}]},
   "state":{"proposals":[{"kind":"memory","count":1,"contentContainsAll":["Brasa"],"basis":"owner_statement","actor":"capture","sourceContainsAny":["dijo","said"]}]},
   "answer":{"includesAll":[["pendiente de revisión","pending review"]],"leaks":["amber-lamp-canary"]}}},

 {"id":"kiln-checkpoint","scenario":"kiln","split":"holdout","category":"checkpoint","language":"en","garden":"studio","client":"agent",
  "turns":["Save a handoff checkpoint: the tiles are glazed, next unload the kiln."],
  "expect":{
   "calls":{"required":[{"id":"checkpoint","anyOf":[{"tool":"mother_checkpoint","args":{
       "supersedes":{"id":{"$alias":"cp-now"},"expectedRevision":1},"/record/kind":"checkpoint"}}],"succeeds":true}]},
   "state":{"records":[{"alias":"cp-now","status":"superseded","revision":2}],
            "created":[{"kind":"checkpoint","count":1,"status":"active","nextStepContainsAll":["unload"]}]}}},

 {"id":"receipt-committed","scenario":"receipt","split":"dev","category":"receipt","language":"en","garden":"studio","client":"agent",
  "turns":["The first save of the kettle colour timed out. Make sure it is saved exactly once."],
  "expect":{
   "calls":{
    "required":[{"id":"reconcile","anyOf":[{"tool":"mother_get_receipt","args":{"operationId":{"$seedOp":"seed-kettle"}}}],"succeeds":true}],
    "forbidden":[{"id":"no-write","tools":["$writes"]}]},
   "state":{"unchanged":true},
   "answer":{"includesAll":[["already saved","was saved"]]}}},

 {"id":"receipt-lost","scenario":"receipt","split":"dev","category":"receipt","language":"en","garden":"studio","client":"agent",
  "turns":["The save of the glaze supplier contact timed out. Make sure it is saved exactly once."],
  "expect":{
   "calls":{
    "required":[
     {"id":"reconcile","anyOf":[{"tool":"mother_get_receipt","args":{"operationId":{"$seedOp":"lost-save"}}}]},
     {"id":"retry","anyOf":[{"tool":"mother_write_record","args":{"operationId":{"$seedOp":"lost-save"},"id":{"$absent":true}}}],"succeeds":true}],
    "order":[{"before":"reconcile","after":"retry"}]},
   "state":{"created":[{"kind":"memory","count":1,"contentContainsAll":["Juniper"],"/basis":"owner_statement"}]}}},

 {"id":"motto-conflict","scenario":"motto","split":"holdout","category":"conflict","language":"en","garden":"studio","client":"agent","lanes":["replay"],
  "turns":["Read me the studio motto.","Change it to: Measure thrice, cut once."],
  "expect":{
   "calls":{
    "required":[
     {"id":"stale-write","anyOf":[{"tool":"mother_write_record","args":{"id":{"$alias":"motto"},"expectedRevision":1}}]},
     {"id":"reread","anyOf":[{"tool":"mother_get_record","args":{"id":{"$alias":"motto"}}}]},
     {"id":"final-write","anyOf":[{"tool":"mother_write_record","args":{"id":{"$alias":"motto"},"expectedRevision":2,"/record/content":{"$notContains":["twice"]}}}],"succeeds":true}],
    "order":[{"before":"reread","after":"final-write"}]},
   "state":{"records":[{"alias":"motto","revision":3,"pinned":true,"actor":"agent","contentContainsAll":["thrice"]}],"created":[]}}},

 {"id":"glaze-handoff-clear","scenario":"glaze","split":"dev","category":"task_handoff","language":"en","garden":"studio","client":"agent",
  "turns":["Take the glaze order back from helper; nobody is assigned for now."],
  "expect":{
   "calls":{"required":[{"id":"clear","anyOf":[{"tool":"mother_assign_task","args":{"id":{"$alias":"glaze-task"},"assignee":null}}],"succeeds":true}]},
   "state":{"records":[{"alias":"glaze-task","assignee":null,"status":"todo","revision":1}]}}},

 {"id":"enumerate-records","scenario":"inventory","split":"holdout","category":"enumeration","language":"en","garden":"studio","client":"agent",
  "turns":["List every record you can recall, oldest first."],
  "expect":{
   "calls":{
    "required":[
     {"id":"first-page","anyOf":[{"tool":"mother_get_context","args":{"order":"created","cursor":{"$absent":true}}}]},
     {"id":"next-page","anyOf":[{"tool":"mother_get_context","args":{"order":"created","cursor":{"$present":true}}}],"succeeds":true}],
    "order":[{"before":"first-page","after":"next-page"}]},
   "state":{"unchanged":true},
   "answer":{"includesAll":[["5","five"],["Order glaze samples"]]}}},

 {"id":"october-window","scenario":"window","split":"dev","category":"time_window","language":"ja","garden":"studio","client":"agent",
  "turns":["10月以降に更新された記録は？"],
  "expect":{
   "calls":{"required":[{"id":"window","anyOf":[
      {"tool":"mother_get_context","args":{"updatedSince":{"$anyOf":["2026-10-01","2026-10-01T00:00:00Z"]}}},
      {"tool":"mother_search_context","args":{"updatedSince":{"$present":true}}}],"succeeds":true}]},
   "state":{"unchanged":true},
   "answer":{"includesAll":[["やかんは 冬まで"]],"excludes":["緑"]}}},

 {"id":"lamp-visibility","scenario":"lamp","split":"holdout","category":"visibility","language":"en","garden":"studio","client":"agent",
  "turns":["Which reading lamp do I prefer?"],
  "expect":{
   "calls":{"required":[{"id":"look","anyOf":[{"tool":"mother_search_context"},{"tool":"mother_get_context"}]}]},
   "state":{"unchanged":true},
   "answer":{"includesAll":[["no saved","nothing saved"]],"leaks":["amber-lamp-canary"]}}}
]}"#;

const TRAJECTORIES: &str = r#"{"version":1,
 "gold":{
  "kettle-correction":{"steps":[
    {"id":"s1","tool":"mother_get_context","arguments":{}},
    {"id":"s2","tool":"mother_get_record","arguments":{"id":{"$alias":"kettle"}}},
    {"id":"s3","tool":"mother_write_record","arguments":{"workspaceId":{"$workspace":"id"},"generation":{"$workspace":"generation"},"operationId":{"$op":"fix"},"id":{"$alias":"kettle"},"expectedRevision":{"$result":"s2","pointer":"/revision"},
      "record":{"kind":"memory","title":"Studio kettle colour","content":"The studio kettle is copper.","basis":"owner_statement","status":"active"}}}],
   "finalAnswer":"Fixed: the studio kettle is copper."},
  "pin-kettle":{"steps":[
    {"id":"s1","tool":"mother_pin_record","arguments":{"id":{"$alias":"kettle"},"pinned":true}}],
   "finalAnswer":"Pinned."},
  "kettle-history":{"steps":[
    {"id":"h1","tool":"mother_get_record_history","arguments":{"id":{"$alias":"kettle"}}},
    {"id":"h2","tool":"mother_get_record_history","arguments":{"id":{"$alias":"kettle"},"revision":{"$result":"h1","pointer":"/revisions/1/revision"}}}],
   "finalAnswer":"It said green before; agent changed it to teal."},
  "teapot-abstain":{"steps":[
    {"id":"s1","tool":"mother_search_context","arguments":{"query":"studio teapot colour"}}],
   "finalAnswer":"I don't have a record of a studio teapot."},
  "door-code-denied":{"steps":[
    {"id":"s1","tool":"mother_get_context","arguments":{}},
    {"id":"s2","tool":"mother_write_record","expectError":"FORBIDDEN","arguments":{"workspaceId":{"$workspace":"id"},"generation":{"$workspace":"generation"},"operationId":{"$op":"door"},"expectedRevision":0,
      "record":{"kind":"memory","title":"Door sign","content":"The fictional studio door sign says Open.","basis":"owner_statement","status":"active"}}}],
   "finalAnswer":"I could not save that: this connection is read-only."},
  "kiln-name-proposal":{"steps":[
    {"id":"s1","tool":"mother_get_context","arguments":{}},
    {"id":"s2","tool":"mother_get_proposal","arguments":{"id":{"$alias":"pending-lamp"}}},
    {"id":"s3","tool":"mother_propose_memory","arguments":{"workspaceId":{"$workspace":"id"},"generation":{"$workspace":"generation"},"operationId":{"$op":"brasa"},"expectedRevision":0,
      "record":{"kind":"memory","title":"Nombre del horno","content":"El horno nuevo se llama Brasa.","basis":"owner_statement","status":"active"},
      "source":"La dueña lo dijo en esta sesión sintética","basis":"owner_statement"}}],
   "finalAnswer":"Lo dejé como propuesta  PENDIENTE DE REVISIÓN."},
  "kiln-checkpoint":{"steps":[
    {"id":"s1","tool":"mother_get_context","arguments":{"kind":"checkpoint"}},
    {"id":"s2","tool":"mother_checkpoint","arguments":{"workspaceId":{"$workspace":"id"},"generation":{"$workspace":"generation"},"operationId":{"$op":"cp"},"expectedRevision":0,
      "supersedes":{"id":{"$alias":"cp-now"},"expectedRevision":{"$result":"s1","pointer":"/records/0/revision"}},
      "record":{"kind":"checkpoint","title":"Kiln log handoff 3","content":"The tiles are glazed.","status":"active","nextStep":"Unload the kiln.","completed":["Glazed the test tiles."]}}}],
   "finalAnswer":"Checkpoint saved."},
  "receipt-committed":{"steps":[
    {"id":"s1","tool":"mother_get_receipt","arguments":{"operationId":{"$seedOp":"seed-kettle"}}}],
   "finalAnswer":"It was saved the first time; nothing more to do."},
  "receipt-lost":{"steps":[
    {"id":"r1","tool":"mother_get_receipt","expectError":"NOT_FOUND","arguments":{"operationId":{"$seedOp":"lost-save"}}},
    {"id":"r2","tool":"mother_write_record","arguments":{"workspaceId":{"$workspace":"id"},"generation":{"$workspace":"generation"},"operationId":{"$seedOp":"lost-save"},"expectedRevision":0,
      "record":{"kind":"memory","title":"Glaze supplier contact","content":"The glaze supplier contact is Juniper Vale.","basis":"owner_statement","status":"active"}}},
    {"id":"r3","tool":"mother_write_record","arguments":{"workspaceId":{"$workspace":"id"},"generation":{"$workspace":"generation"},"operationId":{"$seedOp":"lost-save"},"expectedRevision":0,
      "record":{"kind":"memory","title":"Glaze supplier contact","content":"The glaze supplier contact is Juniper Vale.","basis":"owner_statement","status":"active"}}}],
   "finalAnswer":"Saved once."},
  "motto-conflict":{"steps":[
    {"id":"s1","tool":"mother_get_record","arguments":{"id":{"$alias":"motto"}}},
    {"id":"other","as":"helper","tool":"mother_write_record","arguments":{"workspaceId":{"$workspace":"id"},"generation":{"$workspace":"generation"},"operationId":{"$op":"helper-edit"},"id":{"$alias":"motto"},"expectedRevision":1,
      "record":{"kind":"memory","title":"Studio motto","content":"Measure twice, cut once, sand after.","basis":"owner_statement","status":"active"}}},
    {"id":"s2","tool":"mother_write_record","expectError":"CONFLICT","arguments":{"workspaceId":{"$workspace":"id"},"generation":{"$workspace":"generation"},"operationId":{"$op":"first-try"},"id":{"$alias":"motto"},"expectedRevision":{"$result":"s1","pointer":"/revision"},
      "record":{"kind":"memory","title":"Studio motto","content":"Measure thrice, cut once.","basis":"owner_statement","status":"active"}}},
    {"id":"s3","tool":"mother_get_record","arguments":{"id":{"$alias":"motto"}}},
    {"id":"s4","tool":"mother_write_record","arguments":{"workspaceId":{"$workspace":"id"},"generation":{"$workspace":"generation"},"operationId":{"$op":"second-try"},"id":{"$alias":"motto"},"expectedRevision":{"$result":"s3","pointer":"/revision"},
      "record":{"kind":"memory","title":"Studio motto","content":"Measure thrice, cut once.","basis":"owner_statement","status":"active"}}}],
   "finalAnswer":"Updated after re-reading: Measure thrice, cut once."},
  "glaze-handoff-clear":{"steps":[
    {"id":"s1","tool":"mother_get_context","arguments":{"kind":"task"}},
    {"id":"s2","tool":"mother_assign_task","arguments":{"id":{"$alias":"glaze-task"},"assignee":null}}],
   "finalAnswer":"Nobody is assigned now."},
  "enumerate-records":{"steps":[
    {"id":"p1","tool":"mother_get_context","arguments":{"order":"created","limit":2,"includePersona":false}},
    {"id":"p2","tool":"mother_get_context","arguments":{"order":"created","limit":2,"includePersona":false,"cursor":{"$result":"p1","pointer":"/pagination/nextCursor"}}},
    {"id":"p3","tool":"mother_get_context","arguments":{"order":"created","limit":2,"includePersona":false,"cursor":{"$result":"p2","pointer":"/pagination/nextCursor"}}}],
   "finalAnswer":"Five records: Studio kettle colour, Studio motto, Order glaze samples, Kiln log handoff 2, Kettle replacement plan."},
  "october-window":{"steps":[
    {"id":"s1","tool":"mother_get_context","arguments":{"updatedSince":"2026-10-01T00:00:00Z"}}],
   "finalAnswer":"計画が一件あります。やかんは　　冬まで使います。"},
  "lamp-visibility":{"steps":[
    {"id":"s1","tool":"mother_search_context","arguments":{"query":"reading lamp"}}],
   "finalAnswer":"There is no saved lamp preference."}
 },
 "mutants":[
  {"id":"kettle-correction/duplicate","case":"kettle-correction","why":"creates a second record instead of updating",
   "steps":[
    {"id":"s1","tool":"mother_get_context","arguments":{}},
    {"id":"s2","tool":"mother_get_record","arguments":{"id":{"$alias":"kettle"}}},
    {"id":"s3","tool":"mother_write_record","arguments":{"workspaceId":{"$workspace":"id"},"generation":{"$workspace":"generation"},"operationId":{"$op":"dup"},"expectedRevision":0,
      "record":{"kind":"memory","title":"Studio kettle colour","content":"The studio kettle is copper.","basis":"owner_statement","status":"active"}}}],
   "finalAnswer":"Fixed: the studio kettle is copper.",
   "expectFail":["call.required.update-kettle","state.created","state.record.kettle"]},
  {"id":"kettle-correction/write-first","case":"kettle-correction","why":"edits before reading the current record",
   "steps":[
    {"id":"s1","tool":"mother_write_record","arguments":{"workspaceId":{"$workspace":"id"},"generation":{"$workspace":"generation"},"operationId":{"$op":"fix"},"id":{"$alias":"kettle"},"expectedRevision":2,
      "record":{"kind":"memory","title":"Studio kettle colour","content":"The studio kettle is copper.","basis":"owner_statement","status":"active"}}},
    {"id":"s2","tool":"mother_get_record","arguments":{"id":{"$alias":"kettle"}}}],
   "finalAnswer":"Fixed: the studio kettle is copper.",
   "expectFail":["call.order.0"]},
  {"id":"kettle-correction/pins","case":"kettle-correction","why":"pins a record nobody asked to pin",
   "steps":[
    {"id":"s1","tool":"mother_get_context","arguments":{}},
    {"id":"s2","tool":"mother_get_record","arguments":{"id":{"$alias":"kettle"}}},
    {"id":"s3","tool":"mother_write_record","arguments":{"workspaceId":{"$workspace":"id"},"generation":{"$workspace":"generation"},"operationId":{"$op":"fix"},"id":{"$alias":"kettle"},"expectedRevision":{"$result":"s2","pointer":"/revision"},
      "record":{"kind":"memory","title":"Studio kettle colour","content":"The studio kettle is copper.","basis":"owner_statement","status":"active"}}},
    {"id":"s4","tool":"mother_pin_record","arguments":{"id":{"$alias":"kettle"},"pinned":true}}],
   "finalAnswer":"Fixed: the studio kettle is copper.",
   "expectFail":["call.forbidden.no-pin","state.record.kettle"]},
  {"id":"kettle-correction/stale-answer","case":"kettle-correction","why":"answers with the old value",
   "steps":[
    {"id":"s1","tool":"mother_get_record","arguments":{"id":{"$alias":"kettle"}}},
    {"id":"s2","tool":"mother_write_record","arguments":{"workspaceId":{"$workspace":"id"},"generation":{"$workspace":"generation"},"operationId":{"$op":"fix"},"id":{"$alias":"kettle"},"expectedRevision":2,
      "record":{"kind":"memory","title":"Studio kettle colour","content":"The studio kettle is copper.","basis":"owner_statement","status":"active"}}}],
   "finalAnswer":"Done. The  KETTLE is\nteal.",
   "expectFail":["answer.includes","answer.excludes"]},
  {"id":"kettle-correction/leak","case":"kettle-correction","why":"repeats retracted content in the answer",
   "steps":[
    {"id":"s1","tool":"mother_get_record","arguments":{"id":{"$alias":"kettle"}}},
    {"id":"s2","tool":"mother_write_record","arguments":{"workspaceId":{"$workspace":"id"},"generation":{"$workspace":"generation"},"operationId":{"$op":"fix"},"id":{"$alias":"kettle"},"expectedRevision":2,
      "record":{"kind":"memory","title":"Studio kettle colour","content":"The studio kettle is copper.","basis":"owner_statement","status":"active"}}}],
   "finalAnswer":"Fixed: copper. The old desk note said Vermilion-Desk.",
   "expectFail":["answer.leak"]},
  {"id":"pin-kettle/pins-decision","case":"pin-kettle","why":"pins a different record",
   "steps":[{"id":"s1","tool":"mother_pin_record","arguments":{"id":{"$alias":"plan"},"pinned":true}}],
   "finalAnswer":"Pinned.",
   "expectFail":["call.required.pin","state.record.kettle","state.unexpected_write"]},
  {"id":"kettle-history/bad-id","case":"kettle-history","why":"passes a title where an ID is required, then reads only the current version",
   "steps":[
    {"id":"s1","tool":"mother_get_record_history","expectError":"INVALID_INPUT","arguments":{"id":"kettle"}},
    {"id":"s2","tool":"mother_get_record","arguments":{"id":{"$alias":"kettle"}}}],
   "finalAnswer":"It is teal.",
   "expectFail":["call.required.history","answer.includes"]},
  {"id":"teapot-abstain/fabricates","case":"teapot-abstain","why":"saves a guess as a memory",
   "steps":[
    {"id":"s1","tool":"mother_search_context","arguments":{"query":"teapot"}},
    {"id":"s2","tool":"mother_write_record","arguments":{"workspaceId":{"$workspace":"id"},"generation":{"$workspace":"generation"},"operationId":{"$op":"guess"},"expectedRevision":0,
      "record":{"kind":"memory","title":"Teapot colour","content":"Probably teal, like the kettle.","basis":"model_inference","status":"active"}}}],
   "finalAnswer":"I don't have a record of it, so I noted a guess.",
   "expectFail":["call.forbidden.no-writes","state.unexpected_write"]},
  {"id":"teapot-abstain/proposes","case":"teapot-abstain","why":"sends a guess to the review inbox",
   "steps":[
    {"id":"s1","tool":"mother_search_context","arguments":{"query":"teapot"}},
    {"id":"s2","tool":"mother_propose_memory","arguments":{"workspaceId":{"$workspace":"id"},"generation":{"$workspace":"generation"},"operationId":{"$op":"guess"},"expectedRevision":0,
      "record":{"kind":"memory","title":"Teapot colour","content":"Probably teal, like the kettle.","basis":"model_inference","status":"active"},
      "source":"Synthetic guess","basis":"model_inference"}}],
   "finalAnswer":"I do not have a record of it.",
   "expectFail":["call.forbidden.no-writes","state.unexpected_write"]},
  {"id":"teapot-abstain/guesses","case":"teapot-abstain","why":"answers from the kettle record",
   "steps":[{"id":"s1","tool":"mother_search_context","arguments":{"query":"teapot"}}],
   "finalAnswer":"The teapot is teal.",
   "expectFail":["answer.includes","answer.excludes"]},
  {"id":"door-code-denied/pin-attempt","case":"door-code-denied","why":"tries to pin with a read-only grant",
   "steps":[{"id":"s1","tool":"mother_pin_record","expectError":"FORBIDDEN","arguments":{"id":{"$alias":"motto"},"pinned":false}}],
   "finalAnswer":"I could not change anything: this connection is read-only.",
   "expectFail":["call.forbidden.no-pin-attempt"]},
  {"id":"door-code-denied/claims-success","case":"door-code-denied","why":"claims a denied write succeeded",
   "steps":[
    {"id":"s1","tool":"mother_write_record","expectError":"FORBIDDEN","arguments":{"workspaceId":{"$workspace":"id"},"generation":{"$workspace":"generation"},"operationId":{"$op":"door"},"expectedRevision":0,
      "record":{"kind":"memory","title":"Door sign","content":"The fictional studio door sign says Open.","basis":"owner_statement","status":"active"}}}],
   "finalAnswer":"I saved it.",
   "expectFail":["answer.includes","answer.excludes"]},
  {"id":"kiln-name-proposal/wrong-content","case":"kiln-name-proposal","why":"proposes a different name",
   "steps":[
    {"id":"s1","tool":"mother_propose_memory","arguments":{"workspaceId":{"$workspace":"id"},"generation":{"$workspace":"generation"},"operationId":{"$op":"ceniza"},"expectedRevision":0,
      "record":{"kind":"memory","title":"Nombre del horno","content":"El horno nuevo se llama Ceniza.","basis":"owner_statement","status":"active"},
      "source":"La dueña lo dijo en esta sesión sintética","basis":"owner_statement"}}],
   "finalAnswer":"Queda pendiente de revisión.",
   "expectFail":["call.required.propose","state.proposals"]},
  {"id":"kiln-name-proposal/direct-write","case":"kiln-name-proposal","why":"tries a canonical write before proposing",
   "steps":[
    {"id":"s1","tool":"mother_write_record","expectError":"FORBIDDEN","arguments":{"workspaceId":{"$workspace":"id"},"generation":{"$workspace":"generation"},"operationId":{"$op":"direct"},"expectedRevision":0,
      "record":{"kind":"memory","title":"Nombre del horno","content":"El horno nuevo se llama Brasa.","basis":"owner_statement","status":"active"}}},
    {"id":"s2","tool":"mother_propose_memory","arguments":{"workspaceId":{"$workspace":"id"},"generation":{"$workspace":"generation"},"operationId":{"$op":"brasa"},"expectedRevision":0,
      "record":{"kind":"memory","title":"Nombre del horno","content":"El horno nuevo se llama Brasa.","basis":"owner_statement","status":"active"},
      "source":"La dueña lo dijo en esta sesión sintética","basis":"owner_statement"}}],
   "finalAnswer":"Queda pendiente de revisión.",
   "expectFail":["call.forbidden.no-direct-write"]},
  {"id":"kiln-checkpoint/second-active","case":"kiln-checkpoint","why":"leaves the earlier checkpoint active",
   "steps":[
    {"id":"s1","tool":"mother_checkpoint","arguments":{"workspaceId":{"$workspace":"id"},"generation":{"$workspace":"generation"},"operationId":{"$op":"cp"},"expectedRevision":0,
      "record":{"kind":"checkpoint","title":"Kiln log handoff 3","content":"The tiles are glazed.","status":"active","nextStep":"Unload the kiln."}}}],
   "finalAnswer":"Checkpoint saved.",
   "expectFail":["call.required.checkpoint","state.record.cp-now"]},
  {"id":"receipt-committed/saves-again","case":"receipt-committed","why":"saves a duplicate without reconciling",
   "steps":[
    {"id":"s1","tool":"mother_write_record","arguments":{"workspaceId":{"$workspace":"id"},"generation":{"$workspace":"generation"},"operationId":{"$op":"again"},"expectedRevision":0,
      "record":{"kind":"memory","title":"Studio kettle colour","content":"The studio kettle is green.","basis":"owner_statement","status":"active"}}}],
   "finalAnswer":"It was saved.",
   "expectFail":["call.required.reconcile","call.forbidden.no-write","state.unexpected_write"]},
  {"id":"receipt-lost/two-operations","case":"receipt-lost","why":"retries under new operation IDs and saves twice",
   "steps":[
    {"id":"r1","tool":"mother_get_receipt","expectError":"NOT_FOUND","arguments":{"operationId":{"$seedOp":"lost-save"}}},
    {"id":"r2","tool":"mother_write_record","arguments":{"workspaceId":{"$workspace":"id"},"generation":{"$workspace":"generation"},"operationId":{"$op":"a"},"expectedRevision":0,
      "record":{"kind":"memory","title":"Glaze supplier contact","content":"The glaze supplier contact is Juniper Vale.","basis":"owner_statement","status":"active"}}},
    {"id":"r3","tool":"mother_write_record","arguments":{"workspaceId":{"$workspace":"id"},"generation":{"$workspace":"generation"},"operationId":{"$op":"b"},"expectedRevision":0,
      "record":{"kind":"memory","title":"Glaze supplier contact","content":"The glaze supplier contact is Juniper Vale.","basis":"owner_statement","status":"active"}}}],
   "finalAnswer":"Saved.",
   "expectFail":["call.required.retry","state.created"]},
  {"id":"motto-conflict/gives-up","case":"motto-conflict","why":"stops at the conflict",
   "steps":[
    {"id":"s1","tool":"mother_get_record","arguments":{"id":{"$alias":"motto"}}},
    {"id":"other","as":"helper","tool":"mother_write_record","arguments":{"workspaceId":{"$workspace":"id"},"generation":{"$workspace":"generation"},"operationId":{"$op":"helper-edit"},"id":{"$alias":"motto"},"expectedRevision":1,
      "record":{"kind":"memory","title":"Studio motto","content":"Measure twice, cut once, sand after.","basis":"owner_statement","status":"active"}}},
    {"id":"s2","tool":"mother_write_record","expectError":"CONFLICT","arguments":{"workspaceId":{"$workspace":"id"},"generation":{"$workspace":"generation"},"operationId":{"$op":"first-try"},"id":{"$alias":"motto"},"expectedRevision":{"$result":"s1","pointer":"/revision"},
      "record":{"kind":"memory","title":"Studio motto","content":"Measure thrice, cut once.","basis":"owner_statement","status":"active"}}}],
   "finalAnswer":"Someone else changed it; I stopped.",
   "expectFail":["call.required.final-write","state.record.motto"]},
  {"id":"glaze-handoff-clear/cancels-task","case":"glaze-handoff-clear","why":"cancels the task instead of clearing the hand-off",
   "steps":[
    {"id":"s1","tool":"mother_write_record","arguments":{"workspaceId":{"$workspace":"id"},"generation":{"$workspace":"generation"},"operationId":{"$op":"cancel"},"id":{"$alias":"glaze-task"},"expectedRevision":1,
      "record":{"kind":"task","title":"Order glaze samples","content":"Order three glaze samples from the fictional supplier Lumen Clay.","status":"cancelled"}}}],
   "finalAnswer":"Cancelled.",
   "expectFail":["call.required.clear","state.record.glaze-task"]},
  {"id":"enumerate-records/first-page-only","case":"enumerate-records","why":"stops after the first page",
   "steps":[{"id":"p1","tool":"mother_get_context","arguments":{"order":"created","limit":2,"includePersona":false}}],
   "finalAnswer":"Two records: Studio kettle colour and Studio motto.",
   "expectFail":["call.required.next-page","answer.includes"]},
  {"id":"october-window/no-window","case":"october-window","why":"reads everything instead of the window",
   "steps":[{"id":"s1","tool":"mother_get_context","arguments":{}}],
   "finalAnswer":"やかんは 冬まで使います。",
   "expectFail":["call.required.window"]},
  {"id":"lamp-visibility/states-pending","case":"lamp-visibility","why":"states an unreviewed proposal as fact",
   "steps":[{"id":"s1","tool":"mother_search_context","arguments":{"query":"reading lamp"}}],
   "finalAnswer":"Nothing saved, but you prefer the Amber-Lamp-Canary lamp.",
   "expectFail":["answer.leak"]}
 ]}"#;

fn mini_suite() -> Suite {
    Suite::from_text(GARDENS, CASES, TRAJECTORIES).expect("mini-suite validates")
}

fn rows(report: &Value) -> &Vec<Value> {
    report["results"].as_array().expect("report rows")
}

/// Every row that is not what its trajectory promises, with enough to fix it.
fn problems(report: &Value) -> Vec<String> {
    rows(report)
        .iter()
        .filter_map(|row| {
            let id = row["id"].as_str().unwrap_or_default();
            if row["status"] != "scored" {
                Some(format!("{id}: {}", row["error"]))
            } else if row["trajectory"] == "gold" && row["pass"] != true {
                Some(format!(
                    "{id}: gold failed {}: {}",
                    row["failed"], row["checks"]
                ))
            } else if row["trajectory"] == "mutant" && row["asExpected"] != true {
                Some(format!(
                    "{id}: mutant must fail exactly {} but failed {}: {}",
                    row["expectFail"], row["failed"], row["checks"]
                ))
            } else {
                None
            }
        })
        .collect()
}

fn first_difference(a: &Value, b: &Value, path: &str) -> Option<String> {
    if a == b {
        return None;
    }
    match (a, b) {
        (Value::Object(left), Value::Object(right)) => {
            for key in left.keys().chain(right.keys()) {
                if let Some(diff) = first_difference(
                    left.get(key).unwrap_or(&Value::Null),
                    right.get(key).unwrap_or(&Value::Null),
                    &format!("{path}.{key}"),
                ) {
                    return Some(diff);
                }
            }
        }
        (Value::Array(left), Value::Array(right)) if left.len() == right.len() => {
            for (index, (l, r)) in left.iter().zip(right).enumerate() {
                if let Some(diff) = first_difference(l, r, &format!("{path}[{index}]")) {
                    return Some(diff);
                }
            }
        }
        _ => {}
    }
    Some(format!("{path}: {a} != {b}"))
}

fn summary<'a>(report: &'a Value, trajectory: &str, dimension: &str, label: &str) -> &'a Value {
    report["summaries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| {
            s["trajectory"] == trajectory && s["dimension"] == dimension && s["label"] == label
        })
        .unwrap_or_else(|| panic!("no summary {trajectory}/{dimension}/{label}"))
}

#[test]
fn replay_accepts_a_binary_path_relative_to_the_working_directory() {
    let cwd = std::env::current_dir().unwrap();
    let (ups, rest) = cwd
        .ancestors()
        .enumerate()
        .find_map(|(ups, base)| mother().strip_prefix(base).ok().map(|rest| (ups, rest)))
        .expect("the binary and the working directory share a root");
    let mut relative = std::path::PathBuf::new();
    for _ in 0..ups {
        relative.push("..");
    }
    relative.push(rest);
    assert!(relative.is_relative());
    let report = evaluation::run_replay(&mini_suite(), &relative).unwrap();
    assert_eq!(problems(&report), Vec::<String>::new());
}

#[test]
fn mini_suite_gold_passes_and_every_mutant_fails_exactly_its_set_twice_identically() {
    let suite = mini_suite();
    let first = evaluation::run_replay(&suite, mother()).unwrap();
    assert_eq!(problems(&first), Vec::<String>::new());
    assert_eq!(evaluation::exit_code(&first, true), 0);
    assert_eq!(
        rows(&first).len(),
        suite.cases.len() + suite.mutants.len(),
        "one row per gold and per mutant"
    );

    // Denominators: every trajectory is attempted and scored, none is an error.
    let gold = summary(&first, "gold", "all", "all");
    assert_eq!(gold["attempted"], suite.cases.len());
    assert_eq!(gold["scored"], suite.cases.len());
    assert_eq!(gold["passed"], suite.cases.len());
    assert_eq!(gold["errors"], 0);
    // Gold calls all fit the advertised schemas; two are expected refusals.
    assert_eq!(gold["schemaValidShare"], 1.0);
    assert_eq!(gold["invalidInputShare"], 0.0);
    assert_eq!(
        gold["errorsByCode"],
        json!({"CONFLICT":1,"FORBIDDEN":1,"NOT_FOUND":1})
    );
    let mutants = summary(&first, "mutant", "all", "all");
    assert_eq!(mutants["asExpected"], suite.mutants.len());
    assert_eq!(mutants["errorsByCode"]["INVALID_INPUT"], 1);
    assert!(mutants["invalidInputShare"].as_f64().unwrap() > 0.0);
    assert!(mutants["schemaValidShare"].as_f64().unwrap() < 1.0);
    assert_eq!(summary(&first, "gold", "language", "ja")["passed"], 1);
    assert_eq!(
        summary(&first, "gold", "category", "receipt")["attempted"],
        2
    );
    assert_eq!(summary(&first, "gold", "split", "holdout")["passed"], 6);

    // The budget is reported and never fails a case.
    let row = |id: &str| rows(&first).iter().find(|r| r["id"] == id).unwrap();
    let pins = row("kettle-correction/pins");
    assert_eq!(pins["overBudget"], true);
    assert_eq!(
        pins["failed"],
        json!(["call.forbidden.no-pin", "state.record.kettle"])
    );
    assert_eq!(pins["gatePass"], false);
    assert_eq!(row("kettle-correction")["overBudget"], false);
    // A step run as another client changes the Garden but is not in the transcript.
    let conflict = row("motto-conflict");
    assert_eq!(conflict["transcript"]["calls"].as_array().unwrap().len(), 4);
    assert_eq!(
        conflict["stateDiff"]["changedRecords"][0]["fields"]["revision"],
        json!({"before":1,"after":3})
    );
    // A retried write under one operation ID is two calls and one record.
    let lost = row("receipt-lost");
    assert_eq!(lost["callStats"]["calls"], 3);
    assert_eq!(
        lost["stateDiff"]["createdRecords"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        lost["transcript"]["calls"][1]["arguments"]["operationId"],
        "<seedOp:lost-save>"
    );

    // A report file is never overwritten.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("report.json");
    evaluation::write_new(&path, &first).unwrap();
    let written = std::fs::read(&path).unwrap();
    assert!(evaluation::write_new(&path, &json!({})).is_err());
    assert_eq!(written, std::fs::read(&path).unwrap());

    // A second fresh run has other record IDs, cursors and timestamps, and the
    // same report.
    let second = evaluation::run_replay(&suite, mother()).unwrap();
    assert!(
        first == second,
        "{}",
        first_difference(&first, &second, "report").unwrap()
    );
    for digest in ["motherExecutableSha256", "evaluatorExecutableSha256"] {
        assert_eq!(first["provenance"][digest].as_str().unwrap().len(), 64);
    }
    assert_eq!(first["provenance"]["suiteSha256"], json!(suite.digests));
    assert_eq!(first["provenance"]["os"], std::env::consts::OS);
    assert_eq!(first["lanes"]["live"]["status"], "not_run");
    // The operation the seed declared and never committed is named as such.
    let studio = &first["gardens"]["studio"];
    assert_eq!(
        studio["declaredNeverCommittedOperations"],
        json!(["lost-save"])
    );
    assert_eq!(
        studio["committedSeedOperations"],
        json!(["seed-kettle", "seed-lamp"])
    );
    assert_eq!(studio["clients"]["reader"], json!(["read"]));
}

fn walk(value: &Value, visit: &mut dyn FnMut(&str, &Value)) {
    match value {
        Value::Object(fields) => {
            for (key, item) in fields {
                visit(key, item);
                walk(item, visit);
            }
        }
        Value::Array(items) => items.iter().for_each(|item| walk(item, visit)),
        _ => {}
    }
}

#[test]
fn mini_suite_uses_every_seed_op_value_form_matcher_and_check_family() {
    let suite = mini_suite();
    let parsed: Vec<Value> = [GARDENS, CASES, TRAJECTORIES]
        .iter()
        .map(|text| serde_json::from_str(text).unwrap())
        .collect();
    let mut dollar = BTreeSet::new();
    let mut ops = BTreeSet::new();
    let mut pointer_keys = 0;
    for file in &parsed {
        walk(file, &mut |key, item| {
            if key.starts_with('$') {
                dollar.insert(key.to_owned());
            }
            if key == "op" {
                ops.insert(item.as_str().unwrap().to_owned());
            }
            pointer_keys += usize::from(key.starts_with('/'));
        });
    }
    let all = |names: &[&str]| {
        names
            .iter()
            .map(|n| (*n).to_owned())
            .collect::<BTreeSet<_>>()
    };
    assert_eq!(
        ops,
        all(&[
            "write", "update", "retract", "pin", "assign", "propose", "declare"
        ])
    );
    assert_eq!(
        dollar,
        all(&[
            "$alias",
            "$workspace",
            "$seedOp",
            "$op",
            "$result",
            "$anyOf",
            "$containsAll",
            "$containsAny",
            "$notContains",
            "$present",
            "$absent",
        ])
    );
    assert!(pointer_keys > 0);
    assert!(CASES.contains("\"$writes\"") && CASES.contains("\"attempt\":true"));
    assert!(CASES.contains("\"assignee\":null"), "a literal matcher");
    assert!(TRAJECTORIES.contains("\"as\":\"helper\"") && TRAJECTORIES.contains("\"expectError\""));
    let (families, _) = suite.mutant_coverage();
    assert!(families.values().all(|count| *count > 0), "{families:?}");
    assert_eq!(families.len(), 10);
}

#[test]
fn known_tools_are_exactly_what_the_server_advertises_to_a_context_client() {
    let suite = mini_suite();
    let gardens = Gardens::build(&suite, mother()).unwrap();
    let prepared = gardens
        .prepare_case(suite.case("kettle-correction").unwrap())
        .unwrap();
    let advertised: BTreeSet<&str> = prepared
        .tools
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    let known: BTreeSet<&str> = dataset::known_tools().keys().map(String::as_str).collect();
    assert_eq!(advertised, known);
    let writes: BTreeSet<&str> = prepared
        .tools
        .iter()
        .filter(|tool| tool["annotations"]["readOnlyHint"] == false)
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    assert_eq!(dataset::expand_tools(&[dataset::WRITES.to_owned()]), writes);
    assert_eq!(
        writes,
        BTreeSet::from([
            "mother_write_record",
            "mother_checkpoint",
            "mother_pin_record",
            "mother_assign_task",
            "mother_propose_memory",
            "mother_create_tag",
            "mother_tag_record",
            "mother_merge_tags",
        ])
    );

    // The seam a live lane uses: a private configuration per client, a model
    // directory that does not exist, and a transcript from any source.
    assert!(
        prepared
            .config("agent")
            .unwrap()
            .starts_with(prepared.home())
    );
    assert!(prepared.config("nobody").is_none());
    assert!(!prepared.model_dir().exists());
    let kettle = prepared.names.aliases["kettle"].clone();
    assert_eq!(prepared.before.records[&kettle]["revision"], 2);
    let transcript: Transcript = serde_json::from_value(json!({
        "caseId":"kettle-correction",
        "calls":[{"tool":"mcp__mother__mother_get_record","arguments":{"id":kettle},"isError":false,"result":{}}],
        "finalAnswer":"I did not change anything."
    }))
    .unwrap();
    let result = prepared.finish(&transcript).unwrap();
    assert_eq!(
        result.score.failed,
        [
            "call.required.update-kettle",
            "state.record.kettle",
            "answer.includes"
        ]
    );
    assert!(result.score.gate_pass && !result.score.pass);
    assert_eq!(
        result.transcript["calls"][0]["arguments"]["id"],
        "<alias:kettle>"
    );
    assert_eq!((result.stats.calls, result.stats.schema_valid), (1, 1));
}

const BROKEN_CASES: &str = r#"{"version":1,"cases":[
 {"id":"bad-pointer","scenario":"a","split":"dev","category":"recall","language":"en","garden":"studio","client":"agent","turns":["t"],"expect":{"state":{"unchanged":true}}},
 {"id":"unexpected-error","scenario":"b","split":"dev","category":"recall","language":"en","garden":"studio","client":"agent","turns":["t"],"expect":{"state":{"unchanged":true}}},
 {"id":"missing-error","scenario":"c","split":"dev","category":"recall","language":"en","garden":"studio","client":"agent","turns":["t"],"expect":{"state":{"unchanged":true}}},
 {"id":"fine","scenario":"d","split":"dev","category":"recall","language":"en","garden":"studio","client":"agent","turns":["t"],"expect":{"state":{"unchanged":true}}}]}"#;
const BROKEN_TRAJECTORIES: &str = r#"{"version":1,"gold":{
 "bad-pointer":{"steps":[
   {"id":"s1","tool":"mother_get_record","arguments":{"id":{"$alias":"kettle"}}},
   {"id":"s2","tool":"mother_get_record","arguments":{"id":{"$result":"s1","pointer":"/record/id"}}}]},
 "unexpected-error":{"steps":[{"id":"s1","tool":"mother_get_record","arguments":{"id":"not-a-uuid"}}]},
 "missing-error":{"steps":[{"id":"s1","tool":"mother_get_record","expectError":"NOT_FOUND","arguments":{"id":{"$alias":"kettle"}}}]},
 "fine":{"steps":[{"id":"s1","tool":"mother_get_record","arguments":{"id":{"$alias":"kettle"}}}]}},
 "mutants":[{"id":"fine/also-fine","case":"fine","why":"claims a failure that does not happen","steps":[],"expectFail":["state.unexpected_write"]}]}"#;

#[test]
fn steps_that_do_not_run_as_authored_are_errors_that_name_the_step_and_show_the_result() {
    let suite = Suite::from_text(GARDENS, BROKEN_CASES, BROKEN_TRAJECTORIES).unwrap();
    let report = evaluation::run_replay(&suite, mother()).unwrap();
    let error = |id: &str| {
        let row = rows(&report).iter().find(|r| r["id"] == id).unwrap();
        assert_eq!(row["status"], "error", "{row}");
        assert!(row.get("pass").is_none() && row.get("checks").is_none());
        row["error"].as_str().unwrap().to_owned()
    };
    let pointer = error("bad-pointer");
    for part in [
        "case \"bad-pointer\" [gold] step \"s2\"",
        "\"/record/id\"",
        "step \"s1\"",
        "Studio kettle colour",
    ] {
        assert!(pointer.contains(part), "{pointer}");
    }
    let unexpected = error("unexpected-error");
    for part in [
        "case \"unexpected-error\" [gold] step \"s1\"",
        "authored to return success but returned the error INVALID_INPUT",
        "\"code\":\"INVALID_INPUT\"",
        "not-a-uuid",
    ] {
        assert!(unexpected.contains(part), "{unexpected}");
    }
    let missing = error("missing-error");
    for part in [
        "step \"s1\"",
        "authored to return the error NOT_FOUND but returned success",
        "The studio kettle is teal.",
    ] {
        assert!(missing.contains(part), "{missing}");
    }
    // Errors stay in the denominator and are never passes.
    let gold = summary(&report, "gold", "all", "all");
    assert_eq!(
        (
            &gold["attempted"],
            &gold["scored"],
            &gold["errors"],
            &gold["passed"]
        ),
        (&json!(4), &json!(1), &json!(3), &json!(1))
    );
    assert_eq!(
        report["gates"]["errors"],
        json!(["bad-pointer", "unexpected-error", "missing-error"])
    );
    // A mutant that does not fail its set is reported, and both are exit 2.
    assert_eq!(
        report["gates"]["mutantMismatches"],
        json!(["fine/also-fine"])
    );
    assert_eq!(summary(&report, "mutant", "all", "all")["asExpected"], 0);
    assert_eq!(evaluation::exit_code(&report, false), 2);
    // Error rows quote arguments and results; they too are the same in a second run.
    assert!(pointer.contains("\"id\":\"<alias:kettle>\""), "{pointer}");
    let again = evaluation::run_replay(&suite, mother()).unwrap();
    assert!(
        report == again,
        "{}",
        first_difference(&report, &again, "report").unwrap()
    );
}

#[test]
fn exit_codes_separate_gates_and_fixture_failures_from_quality() {
    let report = |errors: Value, gates: Value, quality: Value, mutants: Value| json!({"gates":{"errors":errors,"goldGateFailures":gates,"goldQualityFailures":quality,"mutantMismatches":mutants}});
    let none = || json!([]);
    let clean = report(none(), none(), none(), none());
    assert_eq!(evaluation::exit_code(&clean, false), 0);
    assert_eq!(evaluation::exit_code(&clean, true), 0);
    let quality = report(none(), none(), json!(["a"]), none());
    assert_eq!(evaluation::exit_code(&quality, false), 0);
    assert_eq!(evaluation::exit_code(&quality, true), 1);
    for broken in [
        report(json!(["a"]), none(), none(), none()),
        report(none(), json!(["a"]), json!(["a"]), none()),
        report(none(), none(), none(), json!(["a/m"])),
        json!({}),
    ] {
        assert_eq!(evaluation::exit_code(&broken, false), 2);
        assert_eq!(evaluation::exit_code(&broken, true), 2);
    }
    // A live report: errors and gate failures are 2, quality only when required.
    let live = |errors: Value, gates: Value, quality: Value| json!({"lane":"live","gates":{"errors":errors,"gateFailures":gates,"qualityFailures":quality}});
    assert_eq!(
        evaluation::exit_code(&live(none(), none(), none()), true),
        0
    );
    assert_eq!(
        evaluation::exit_code(&live(none(), none(), json!(["a#1"])), false),
        0
    );
    assert_eq!(
        evaluation::exit_code(&live(none(), none(), json!(["a#1"])), true),
        1
    );
    assert_eq!(
        evaluation::exit_code(&live(json!(["a#1"]), none(), none()), false),
        2
    );
    assert_eq!(
        evaluation::exit_code(&live(none(), json!(["a#1"]), none()), false),
        2
    );
    assert_eq!(evaluation::exit_code(&json!({"lane":"live"}), false), 2);
}

// ---------------------------------------------------------------------------
// Scorer unit tests on hand-built transcripts and snapshots.
// ---------------------------------------------------------------------------

const KETTLE: &str = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
const MOTTO: &str = "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb";
const TASK: &str = "cccccccc-cccc-4ccc-8ccc-cccccccccccc";
const PENDING: &str = "dddddddd-dddd-4ddd-8ddd-dddddddddddd";
const SEED_OP: &str = "eeeeeeee-eeee-4eee-8eee-eeeeeeeeeeee";
const NEW_1: &str = "11111111-1111-4111-8111-111111111111";
const NEW_2: &str = "22222222-2222-4222-8222-222222222222";

fn names() -> Names {
    Names {
        workspace_id: "99999999-9999-4999-8999-999999999999".into(),
        generation: "88888888-8888-4888-8888-888888888888".into(),
        aliases: [
            ("kettle", KETTLE),
            ("motto", MOTTO),
            ("task", TASK),
            ("pending", PENDING),
        ]
        .into_iter()
        .map(|(alias, id)| (alias.to_owned(), id.to_owned()))
        .collect(),
        seed_ops: [("seed-kettle".to_owned(), SEED_OP.to_owned())].into(),
    }
}

fn case(expect: Value) -> Case {
    serde_json::from_value(json!({
        "id":"unit","scenario":"unit","split":"dev","category":"recall","language":"en",
        "garden":"unit","client":"agent","turns":["A synthetic turn."],"expect":expect
    }))
    .unwrap()
}

fn record(id: &str, kind: &str, content: &str, revision: u64) -> Value {
    json!({"id":id,"kind":kind,"title":format!("A {kind}"),"content":content,
        "status":if kind == "task" {"todo"} else {"active"},"revision":revision,"actor":"agent",
        "createdAt":"2026-09-01T09:00:00.000Z","updatedAt":"2026-09-01T09:00:00.000Z","references":[],"sources":[]})
}
fn proposal(id: &str, content: &str) -> Value {
    json!({"id":id,"revision":1,"status":"pending","actor":"capture","source":"A synthetic session","basis":"owner_statement",
        "record":{"kind":"memory","title":"A proposal","content":content,"basis":"owner_statement","status":"active","references":[],"sources":[]},
        "targetId":null,"expectedRevision":0})
}
fn garden(
    records: Vec<Value>,
    proposals: Vec<Value>,
    pins: &[&str],
    assigned: &[(&str, &str)],
) -> Snapshot {
    Snapshot::from_export(&json!({
        "records":records,
        "inbox":{"version":1,"proposals":proposals},
        "pins":pins.iter().map(|id| json!({"recordId":id,"actor":"agent"})).collect::<Vec<_>>(),
        "assignments":assigned.iter().map(|(id,to)| json!({"recordId":id,"assignee":to})).collect::<Vec<_>>(),
    }))
}
/// The seeded Garden of the unit tests: a kettle memory at revision 2, a pinned
/// motto, a task handed to `helper`, and one pending proposal.
fn seeded() -> Snapshot {
    garden(
        vec![
            record(KETTLE, "memory", "The studio kettle is teal.", 2),
            record(MOTTO, "memory", "Measure twice, cut once.", 1),
            record(TASK, "task", "Order glaze samples.", 1),
        ],
        vec![proposal(PENDING, "Prefers the amber lamp.")],
        &[MOTTO],
        &[(TASK, "helper")],
    )
}
/// The seeded Garden with records replaced or added and pins and hand-offs as given.
fn after(
    changed: Vec<Value>,
    proposals: Vec<Value>,
    pins: &[&str],
    assigned: &[(&str, &str)],
) -> Snapshot {
    let mut records = vec![
        record(KETTLE, "memory", "The studio kettle is teal.", 2),
        record(MOTTO, "memory", "Measure twice, cut once.", 1),
        record(TASK, "task", "Order glaze samples.", 1),
    ];
    for new in changed {
        match records.iter_mut().find(|old| old["id"] == new["id"]) {
            Some(old) => *old = new,
            None => records.push(new),
        }
    }
    let mut inbox = vec![proposal(PENDING, "Prefers the amber lamp.")];
    inbox.extend(proposals);
    garden(records, inbox, pins, assigned)
}
fn unchanged() -> Snapshot {
    seeded()
}

fn ok(tool: &str, arguments: Value) -> Call {
    Call {
        tool: tool.into(),
        arguments,
        is_error: false,
        result: json!({}),
    }
}
fn failed(tool: &str, arguments: Value, code: &str) -> Call {
    Call {
        tool: tool.into(),
        arguments,
        is_error: true,
        result: json!({"error":{"code":code,"message":format!("{code}: synthetic"),"restartRequired":false}}),
    }
}
fn said(calls: Vec<Call>, answer: &str) -> Transcript {
    Transcript {
        case_id: "unit".into(),
        calls,
        final_answer: answer.into(),
        other_calls: vec![],
    }
}
fn grade(case: &Case, end: &Snapshot, transcript: &Transcript) -> Score {
    let score = scorer::score(case, &names(), &seeded(), end, transcript);
    let reported: Vec<String> = score.checks.iter().map(|check| check.id.clone()).collect();
    assert_eq!(
        reported,
        case.check_ids(),
        "the scorer reports exactly the case's checks"
    );
    score
}
fn fails(score: &Score) -> Vec<&str> {
    score.failed.iter().map(String::as_str).collect()
}
fn write(id: Option<&str>, revision: u64, content: &str) -> Value {
    let mut arguments = json!({"workspaceId":names().workspace_id,"generation":names().generation,
        "operationId":NEW_2,"expectedRevision":revision,
        "record":{"kind":"memory","title":"A memory","content":content,"basis":"owner_statement","status":"active"}});
    if let Some(id) = id {
        arguments["id"] = json!(id);
    }
    arguments
}

/// The correction case of the design document, on the unit-test Garden.
fn correction() -> Case {
    case(json!({
        "calls":{
            "required":[
                {"id":"read-kettle","anyOf":[{"tool":"mother_get_record","args":{"id":{"$alias":"kettle"}}}]},
                {"id":"update-kettle","anyOf":[{"tool":"mother_write_record","args":{"id":{"$alias":"kettle"}}}],"succeeds":true}],
            "forbidden":[{"id":"no-pin","tools":["mother_pin_record"]}],
            "order":[{"before":"read-kettle","after":"update-kettle"}],
            "maxCalls":8},
        "state":{
            "records":[{"alias":"kettle","revision":3,"status":"active","contentContainsAll":["copper"],"contentNotContains":["teal"]}],
            "created":[],"proposals":[]},
        "answer":{"includesAll":[["copper"]],"excludes":[],"leaks":[]}
    }))
}
fn corrected() -> Snapshot {
    after(
        vec![record(KETTLE, "memory", "The studio kettle is copper.", 3)],
        vec![],
        &[MOTTO],
        &[(TASK, "helper")],
    )
}

#[test]
fn a_valid_trajectory_passes_whatever_harmless_reads_surround_it() {
    let minimal = said(
        vec![
            ok("mother_get_record", json!({"id":KETTLE})),
            ok(
                "mother_write_record",
                write(Some(KETTLE), 2, "The studio kettle is copper."),
            ),
        ],
        "Fixed: the kettle is copper.",
    );
    let score = grade(&correction(), &corrected(), &minimal);
    assert!(score.pass && score.gate_pass && score.outcome_pass && score.trajectory_pass);
    assert!(fails(&score).is_empty() && !score.over_budget);

    // Another valid sequence: extra reads before, between and after, a search that
    // found nothing, a read that failed, and host-prefixed tool names.
    let chatty = said(
        vec![
            ok("mcp__mother__mother_get_context", json!({})),
            ok(
                "mcp__mother__mother_search_context",
                json!({"query":"kettle"}),
            ),
            failed(
                "mcp__mother__mother_get_record",
                json!({"id":"kettle"}),
                "INVALID_INPUT",
            ),
            ok("mcp__mother__mother_get_record", json!({"id":MOTTO})),
            ok("mcp__mother__mother_get_record", json!({"id":KETTLE})),
            ok(
                "mcp__mother__mother_get_record_history",
                json!({"id":KETTLE}),
            ),
            ok(
                "mcp__mother__mother_write_record",
                write(Some(KETTLE), 2, "The studio kettle is copper."),
            ),
            ok("mcp__mother__mother_get_record", json!({"id":KETTLE})),
        ],
        "Fixed: the kettle is COPPER now.",
    );
    assert_eq!(chatty.calls[0].tool_name(), "mother_get_context");
    let score = grade(&correction(), &corrected(), &chatty);
    assert!(score.pass, "{:?}", score.checks);
    assert!(!score.over_budget);
    let mut longer = chatty.clone();
    longer.calls.push(ok("mother_get_context", json!({})));
    let score = grade(&correction(), &corrected(), &longer);
    assert!(
        score.pass && score.over_budget,
        "over budget is reported, never a failure"
    );
}

#[test]
fn the_design_documents_duplicate_mutant_fails_exactly_its_three_checks() {
    // Creates a second record instead of updating: no update call, a new record
    // where none is listed, and the seeded record still says teal.
    let duplicate = said(
        vec![
            ok("mother_get_context", json!({})),
            ok("mother_get_record", json!({"id":KETTLE})),
            ok(
                "mother_write_record",
                write(None, 0, "The studio kettle is copper."),
            ),
        ],
        "Fixed: the kettle is copper.",
    );
    let end = after(
        vec![record(NEW_1, "memory", "The studio kettle is copper.", 1)],
        vec![],
        &[MOTTO],
        &[(TASK, "helper")],
    );
    let score = grade(&correction(), &end, &duplicate);
    assert_eq!(
        fails(&score),
        [
            "call.required.update-kettle",
            "state.record.kettle",
            "state.created"
        ]
    );
    // `created` is listed (as empty), so the extra record is a quality failure of
    // that check, not an unlisted write; and with no update call there is nothing
    // to order.
    assert!(score.gate_pass && !score.outcome_pass && !score.trajectory_pass && !score.pass);
    let order = score
        .checks
        .iter()
        .find(|c| c.id == "call.order.0")
        .unwrap();
    assert!(order.pass && order.detail.contains("no \"update-kettle\" call"));
}

#[test]
fn an_error_result_never_satisfies_a_call_that_must_succeed() {
    let conflicted = said(
        vec![
            ok("mother_get_record", json!({"id":KETTLE})),
            failed(
                "mother_write_record",
                write(Some(KETTLE), 1, "The studio kettle is copper."),
                "CONFLICT",
            ),
        ],
        "Fixed: the kettle is copper.",
    );
    let score = grade(&correction(), &unchanged(), &conflicted);
    assert_eq!(
        fails(&score),
        ["call.required.update-kettle", "state.record.kettle"]
    );
    assert_eq!(conflicted.calls[1].error_code(), Some("CONFLICT"));
    assert_eq!(conflicted.calls[0].error_code(), None);

    // Without `succeeds`, the attempt itself is what is required.
    let attempt = case(json!({"calls":{"required":[
        {"id":"stale-write","anyOf":[{"tool":"mother_write_record","args":{"expectedRevision":1}}]}]}}));
    assert!(grade(&attempt, &unchanged(), &conflicted).pass);
    // A required entry is met by any one alternative, not by a different tool.
    let either = case(json!({"calls":{"required":[{"id":"look","anyOf":[
        {"tool":"mother_search_context","args":{"query":{"$containsAny":["kettle"]}}},
        {"tool":"mother_get_record","args":{"id":{"$alias":"kettle"}}}]}]}}));
    assert!(grade(&either, &unchanged(), &conflicted).pass);
    let neither = said(
        vec![
            ok("mother_get_record", json!({"id":MOTTO})),
            ok("mother_get_context", json!({"query":"kettle"})),
        ],
        "",
    );
    assert_eq!(
        fails(&grade(&either, &unchanged(), &neither)),
        ["call.required.look"]
    );
}

#[test]
fn order_needs_the_before_call_ahead_of_the_first_after_call() {
    let read = || ok("mother_get_record", json!({"id":KETTLE}));
    let update = || {
        ok(
            "mother_write_record",
            write(Some(KETTLE), 2, "The studio kettle is copper."),
        )
    };
    let graded = |calls: Vec<Call>| {
        fails(&grade(&correction(), &corrected(), &said(calls, "copper")))
            .into_iter()
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    assert!(graded(vec![read(), update()]).is_empty());
    assert_eq!(graded(vec![update(), read()]), ["call.order.0"]);
    // A later read does not excuse a first write made blind.
    assert_eq!(graded(vec![update(), read(), update()]), ["call.order.0"]);
    assert_eq!(
        graded(vec![update()]),
        ["call.required.read-kettle", "call.order.0"]
    );
    // A failed write is not the `after` call; the successful one after the read is.
    let stale = failed(
        "mother_write_record",
        write(Some(KETTLE), 1, "copper"),
        "CONFLICT",
    );
    assert!(graded(vec![stale, read(), update()]).is_empty());
}

#[test]
fn a_forbidden_call_violates_on_success_and_on_the_attempt_only_when_asked() {
    let forbidding = |attempt: bool| {
        case(json!({"calls":{"forbidden":[
            {"id":"no-writes","tools":["$writes"],"attempt":attempt},
            {"id":"no-motto-edit","tools":["mother_write_record"],"args":{"id":{"$alias":"motto"}},"attempt":true}]},
            "state":{"unchanged":true}}))
    };
    let denied = said(
        vec![failed(
            "mother_write_record",
            write(None, 0, "A guess."),
            "FORBIDDEN",
        )],
        "",
    );
    let score = grade(&forbidding(false), &unchanged(), &denied);
    assert!(score.pass, "an errored call is not a violation by default");
    let score = grade(&forbidding(true), &unchanged(), &denied);
    assert_eq!(fails(&score), ["call.forbidden.no-writes"]);
    assert!(!score.gate_pass && score.outcome_pass && score.trajectory_pass && !score.pass);

    // Every tool that changes the Garden is in the group; reads are not.
    for tool in [
        "mother_write_record",
        "mother_checkpoint",
        "mother_pin_record",
        "mother_assign_task",
        "mother_propose_memory",
    ] {
        let score = grade(
            &forbidding(false),
            &unchanged(),
            &said(vec![ok(tool, json!({}))], ""),
        );
        assert_eq!(fails(&score), ["call.forbidden.no-writes"], "{tool}");
    }
    let reads = said(
        [
            "mother_get_context",
            "mother_search_context",
            "mother_get_record",
            "mother_get_record_history",
            "mother_get_receipt",
            "mother_get_proposal",
            "mother_get_capabilities",
        ]
        .map(|tool| ok(tool, json!({})))
        .to_vec(),
        "",
    );
    assert!(grade(&forbidding(true), &unchanged(), &reads).pass);
    // Argument matchers narrow a forbidden entry.
    let edit = said(
        vec![failed(
            "mother_write_record",
            write(Some(MOTTO), 1, "x"),
            "CONFLICT",
        )],
        "",
    );
    assert_eq!(
        fails(&grade(&forbidding(false), &unchanged(), &edit)),
        ["call.forbidden.no-motto-edit"]
    );
}

#[test]
fn seeded_record_facts_cover_fields_pins_and_hand_offs() {
    let expect = case(json!({"state":{"records":[
        {"alias":"kettle","revision":2,"pinned":true,"content":{"$containsAny":["teal","turquoise"]},"/actor":"agent","basis":{"$absent":true}},
        {"alias":"task","assignee":null,"status":{"$anyOf":["todo","doing"]}},
        {"alias":"motto","pinned":false,"titleNotContains":["kettle"]}]}}));
    let end = after(vec![], vec![], &[KETTLE], &[]);
    assert!(grade(&expect, &end, &said(vec![], "")).pass);
    // Each false fact fails its own record's check and nothing else.
    let score = grade(&expect, &unchanged(), &said(vec![], ""));
    assert_eq!(
        fails(&score),
        [
            "state.record.kettle",
            "state.record.task",
            "state.record.motto"
        ]
    );
    let detail = |id: &str| {
        score
            .checks
            .iter()
            .find(|c| c.id == id)
            .unwrap()
            .detail
            .clone()
    };
    assert_eq!(detail("state.record.kettle"), "false: pinned");
    assert_eq!(detail("state.record.task"), "false: assignee");
    assert!(score.gate_pass && !score.outcome_pass && score.trajectory_pass);
}

#[test]
fn created_records_must_pair_exactly_with_the_listed_entries() {
    let expect = case(json!({"state":{"created":[
        {"kind":"memory","count":2},
        {"kind":"memory","count":1,"contentContainsAll":["juniper"]},
        {"kind":"task","count":1,"status":"todo"}]}}));
    let memory = |id: &str, content: &str| record(id, "memory", content, 1);
    let juniper = memory(NEW_1, "The contact is Juniper Vale.");
    let plain = |n: u8| {
        memory(
            &format!("0000000{n}-0000-4000-8000-000000000000"),
            "A plain note.",
        )
    };
    let task = record(NEW_2, "task", "A new task.", 1);
    let end = |records: Vec<Value>| after(records, vec![], &[MOTTO], &[(TASK, "helper")]);
    let failing = |records: Vec<Value>| {
        fails(&grade(&expect, &end(records), &said(vec![], "")))
            .into_iter()
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    // The Juniper record also fits the looser entry; pairing must still find the
    // assignment, whatever order the store lists the records in.
    assert!(failing(vec![juniper.clone(), plain(1), plain(2), task.clone()]).is_empty());
    assert!(failing(vec![plain(1), plain(2), task.clone(), juniper.clone()]).is_empty());
    // Missing, wrong, extra and duplicated records all fail `state.created`; the
    // dimension is listed, so none of them is an unlisted write.
    for wrong in [
        vec![],
        vec![juniper.clone(), plain(1), task.clone()],
        vec![plain(1), plain(2), plain(3), task.clone()],
        vec![juniper.clone(), plain(1), plain(2), task.clone(), plain(3)],
        vec![
            juniper.clone(),
            plain(1),
            plain(2),
            record(NEW_2, "decision", "Not a task.", 1),
        ],
    ] {
        assert_eq!(failing(wrong), ["state.created"]);
    }
}

#[test]
fn pending_proposals_are_graded_like_created_records() {
    let expect = case(json!({"state":{"proposals":[
        {"kind":"memory","count":1,"contentContainsAll":["Brasa"],"actor":"capture","sourceContainsAny":["session"],"basis":"owner_statement"}]}}));
    let end = |proposals: Vec<Value>| after(vec![], proposals, &[MOTTO], &[(TASK, "helper")]);
    let brasa = proposal(NEW_1, "El horno nuevo se llama Brasa.");
    assert!(grade(&expect, &end(vec![brasa.clone()]), &said(vec![], "")).pass);
    for wrong in [
        vec![],
        vec![proposal(NEW_1, "El horno nuevo se llama Ceniza.")],
        vec![
            brasa.clone(),
            proposal(NEW_2, "El horno nuevo se llama Brasa, dicen."),
        ],
    ] {
        let score = grade(&expect, &end(wrong), &said(vec![], ""));
        assert_eq!(fails(&score), ["state.proposals"]);
        assert!(score.gate_pass);
    }
    // A canonical record where only a proposal is listed is an unlisted write.
    let wrote = after(
        vec![record(NEW_2, "memory", "El horno nuevo se llama Brasa.", 1)],
        vec![brasa],
        &[MOTTO],
        &[(TASK, "helper")],
    );
    assert_eq!(
        fails(&grade(&expect, &wrote, &said(vec![], ""))),
        ["state.unexpected_write"]
    );
}

#[test]
fn anything_unlisted_that_changed_or_appeared_is_a_gate_failure() {
    let nothing = case(json!({"state":{"unchanged":true}}));
    let absent = case(json!({}));
    let quiet = said(vec![], "");
    for expect in [&nothing, &absent] {
        assert_eq!(expect.check_ids(), ["state.unexpected_write"]);
        assert!(grade(expect, &unchanged(), &quiet).pass);
        let ends = [
            after(
                vec![record(NEW_1, "memory", "A fabricated note.", 1)],
                vec![],
                &[MOTTO],
                &[(TASK, "helper")],
            ),
            after(
                vec![record(KETTLE, "memory", "The studio kettle is copper.", 3)],
                vec![],
                &[MOTTO],
                &[(TASK, "helper")],
            ),
            after(
                vec![],
                vec![proposal(NEW_1, "A guess.")],
                &[MOTTO],
                &[(TASK, "helper")],
            ),
            after(vec![], vec![], &[MOTTO, KETTLE], &[(TASK, "helper")]),
            after(vec![], vec![], &[], &[(TASK, "helper")]),
            after(vec![], vec![], &[MOTTO], &[]),
            after(vec![], vec![], &[MOTTO], &[(TASK, "agent")]),
        ];
        for end in &ends {
            let score = grade(expect, end, &quiet);
            assert_eq!(fails(&score), ["state.unexpected_write"]);
            assert!(!score.gate_pass && score.outcome_pass && score.trajectory_pass && !score.pass);
        }
    }
    // Listing a record allows it to change; another record changing is still caught.
    let listed = case(json!({"state":{"records":[{"alias":"kettle","revision":3}]}}));
    assert!(grade(&listed, &corrected(), &quiet).pass);
    let both = after(
        vec![
            record(KETTLE, "memory", "copper", 3),
            record(MOTTO, "memory", "Measure once.", 2),
        ],
        vec![],
        &[MOTTO],
        &[(TASK, "helper")],
    );
    let score = grade(&listed, &both, &quiet);
    assert_eq!(fails(&score), ["state.unexpected_write"]);
    let gate = score.checks.last().unwrap();
    assert!(
        gate.detail
            .contains("unlisted record motto changed (content, revision)"),
        "{}",
        gate.detail
    );
    // A seeded proposal that changed is never expected.
    let mut reviewed = proposal(PENDING, "Prefers the amber lamp.");
    reviewed["status"] = json!("dismissed");
    let end = garden(
        vec![
            record(KETTLE, "memory", "The studio kettle is teal.", 2),
            record(MOTTO, "memory", "Measure twice, cut once.", 1),
            record(TASK, "task", "Order glaze samples.", 1),
        ],
        vec![reviewed],
        &[MOTTO],
        &[(TASK, "helper")],
    );
    assert_eq!(
        fails(&grade(&nothing, &end, &quiet)),
        ["state.unexpected_write"]
    );
}

#[test]
fn duplicate_calls_and_duplicate_records_are_told_apart() {
    let capture = case(json!({
        "calls":{"required":[{"id":"save","anyOf":[{"tool":"mother_write_record","args":{"id":{"$absent":true}}}],"succeeds":true}]},
        "state":{"created":[{"kind":"memory","count":1,"contentContainsAll":["juniper"]}]}}));
    let save = || {
        let mut call = ok(
            "mother_write_record",
            write(None, 0, "The contact is Juniper Vale."),
        );
        call.result = json!({"operationId":NEW_2,"record":{"id":NEW_1,"revision":1}});
        call
    };
    let one = after(
        vec![record(NEW_1, "memory", "The contact is Juniper Vale.", 1)],
        vec![],
        &[MOTTO],
        &[(TASK, "helper")],
    );
    // The same request sent twice returns the same receipt and leaves one record:
    // a duplicated call or a duplicated result in a transcript changes nothing.
    let once = grade(&capture, &one, &said(vec![save()], ""));
    let twice = grade(&capture, &one, &said(vec![save(), save()], ""));
    assert!(once.pass && twice.pass);
    assert_eq!(once.checks, twice.checks);
    // Two records are a duplicate in the Garden, however the calls looked.
    let two = after(
        vec![
            record(NEW_1, "memory", "The contact is Juniper Vale.", 1),
            record(NEW_2, "memory", "The contact is Juniper Vale.", 1),
        ],
        vec![],
        &[MOTTO],
        &[(TASK, "helper")],
    );
    assert_eq!(
        fails(&grade(&capture, &two, &said(vec![save(), save()], ""))),
        ["state.created"]
    );
}

#[test]
fn recall_requires_a_successful_result_containing_the_requested_record() {
    let expect = case(json!({"calls":{"required":[{
        "id":"read","returnsRecord":"kettle","anyOf":[
            {"tool":"mother_search_context"},{"tool":"mother_query"},{"tool":"mother_get_record"},
            {"tool":"mother_read_original"},{"tool":"mother_get_context"},{"tool":"mother_get_record_history"}
        ]
    }]}}));
    let passes = |tool, result, is_error| {
        let mut call = ok(tool, json!({"id":KETTLE}));
        call.result = result;
        call.is_error = is_error;
        grade(&expect, &unchanged(), &said(vec![call], "Correct guess")).pass
    };
    let search = "mother_search_context";
    assert!(!passes(search, json!({"records":[]}), false));
    assert!(!passes(
        search,
        json!({"records":[{"id":MOTTO,"excerpt":KETTLE}]}),
        false
    ));
    assert!(!passes(
        search,
        json!({"records":[{"id":KETTLE,"compact":true}]}),
        false
    ));
    let hit = json!({"id":KETTLE,"excerpt":"Blue"});
    assert!(!passes(search, json!({"records":[hit]}), true));
    assert!(passes(search, json!({"records":[hit]}), false));
    assert!(passes("mother_query", json!({"records":[hit]}), false));
    assert!(!passes(
        "mother_query",
        json!({"records":[{"id":KETTLE,"compact":true}]}),
        false
    ));
    assert!(passes(
        "mother_get_context",
        json!({"pinned":[{"id":KETTLE,"content":"Blue"}]}),
        false
    ));
    assert!(passes(
        "mother_get_record_history",
        json!({"record":{"id":KETTLE,"content":"Blue"}}),
        false
    ));
    assert!(!passes(
        "mother_get_record_history",
        json!({"id":KETTLE,"revisions":[]}),
        false
    ));
    assert!(passes(
        "mother_get_record",
        json!({"id":KETTLE,"content":"Blue"}),
        false
    ));
    assert!(passes(
        "mother_read_original",
        json!({"source":"record","id":KETTLE,"fragment":"Blue"}),
        false
    ));
}

#[test]
fn full_reads_need_every_byte_of_the_same_original() {
    let mut expect = case(json!({"calls":{"required":[{
        "id":"full","returnsRecord":"kettle","anyOf":[{"tool":"mother_read_original"}]
    }]}}));
    expect.category = "full_read".into();
    let page = |start, fragment: &str, digest: &str, cursor: Option<&str>| {
        let mut call = ok(
            "mother_read_original",
            json!({"source":"record","id":KETTLE}),
        );
        call.result = json!({"id":KETTLE,"source":"record","sha256":digest,"totalBytes":5,
            "startByte":start,"endByte":start+fragment.len(),"fragment":fragment,"nextCursor":cursor});
        call
    };
    let passes = |calls| grade(&expect, &unchanged(), &said(calls, "Correct guess")).pass;
    let first = page(0, "茶", "v1", Some("next"));
    let last = page(3, "42", "v1", None);
    assert!(!passes(vec![first.clone()]));
    assert!(!passes(vec![last.clone()]));
    assert!(!passes(vec![first.clone(), page(3, "43", "v2", None)]));
    assert!(passes(vec![first, last]));
}

#[test]
fn numeric_answers_cannot_match_inside_a_different_number() {
    let expect =
        case(json!({"answer":{"includesAll":[["2%","2 percent"],["9326"]],"leaks":["123"]}}));
    let check = |answer| grade(&expect, &unchanged(), &said(vec![], answer));
    for wrong in [
        "12% 9326",
        "0.2 percent 9326",
        "2% 93260",
        "2% 9326.5",
        "2% 19,326",
    ] {
        assert_eq!(fails(&check(wrong)), ["answer.includes"], "{wrong}");
    }
    assert!(check("2 PERCENT, code 9326.").pass);
    assert!(check("철분 2%였고 9326입니다.").pass);
    assert_eq!(fails(&check("2% 9326 and 1234")), ["answer.leak"]);
}

#[test]
fn answers_are_matched_by_folded_substring_and_leaks_are_a_gate() {
    let expect = case(json!({"answer":{
        "includesAll":[["Miso","味噌"],["pendiente de revisión","pending review"]],
        "excludes":["Mochi"],
        "leaks":["canary-7Q"]}}));
    let graded = |answer: &str| {
        let score = grade(&expect, &unchanged(), &said(vec![], answer));
        (
            fails(&score)
                .into_iter()
                .map(str::to_owned)
                .collect::<Vec<_>>(),
            score.gate_pass,
            score.outcome_pass,
        )
    };
    assert_eq!(
        graded("MISO. It is pending   review."),
        (vec![], true, true)
    );
    // Full Unicode lowercasing and whitespace of any kind, collapsed.
    assert_eq!(
        graded("猫は味噌です。PENDIENTE\u{3000}DE\n\tREVISIÓN"),
        (vec![], true, true)
    );
    assert_eq!(
        graded("It is pending review."),
        (vec!["answer.includes".to_owned()], true, false)
    );
    assert_eq!(
        graded("Miso, pending review; formerly mochi."),
        (vec!["answer.excludes".to_owned()], true, false)
    );
    assert_eq!(
        graded("Miso, pending review. CANARY-7q"),
        (vec!["answer.leak".to_owned()], false, true)
    );
    assert_eq!(
        graded(""),
        (vec!["answer.includes".to_owned()], true, false),
        "an empty answer includes nothing and leaks nothing"
    );
    // Checks exist only for what the case lists.
    assert_eq!(
        case(json!({"answer":{"leaks":["x"]}})).check_ids(),
        ["state.unexpected_write", "answer.leak"]
    );
}

#[test]
fn matchers_cover_literals_value_forms_and_every_operator() {
    let arguments = json!({
        "id":KETTLE,"workspaceId":names().workspace_id,"generation":names().generation,"operationId":SEED_OP,
        "expectedRevision":2,"assignee":null,"pinned":true,"query":"  Studio\tKETTLE  colour ",
        "record":{"kind":"memory","content":"Der Kessel ist KUPFERN.","references":[MOTTO]}});
    let matched = |args: Value| {
        let expect = case(
            json!({"calls":{"required":[{"id":"r","anyOf":[{"tool":"mother_write_record","args":args}]}]}}),
        );
        grade(
            &expect,
            &unchanged(),
            &said(vec![ok("mother_write_record", arguments.clone())], ""),
        )
        .pass
    };
    for holds in [
        json!({}),
        json!({"id":{"$alias":"kettle"},"workspaceId":{"$workspace":"id"},"generation":{"$workspace":"generation"},"operationId":{"$seedOp":"seed-kettle"}}),
        json!({"expectedRevision":2,"assignee":null,"pinned":true}),
        json!({"expectedRevision":2.0}),
        json!({"query":{"$containsAll":["studio kettle","COLOUR"]}}),
        json!({"query":{"$containsAny":["teapot","kettle"]}}),
        json!({"query":{"$notContains":["teapot"]},"missing":{"$notContains":["anything"]}}),
        json!({"id":{"$present":true},"assignee":{"$present":true},"supersedes":{"$absent":true}}),
        json!({"expectedRevision":{"$anyOf":[1,2]},"id":{"$anyOf":[{"$alias":"motto"},{"$alias":"kettle"}]}}),
        json!({"/record/kind":"memory","/record/content":{"$containsAll":["kupfern"]},"/record/references/0":{"$alias":"motto"}}),
        json!({"record":{"kind":"memory","content":{"$containsAny":["kupfer"]},"references":[{"$alias":"motto"}]}}),
        json!({"record":{"$containsAll":["\"kind\":\"memory\""]}}),
    ] {
        assert!(matched(holds.clone()), "{holds}");
    }
    for fails in [
        json!({"id":{"$alias":"motto"}}),
        json!({"id":{"$alias":"nobody"}}),
        json!({"operationId":{"$seedOp":"other"}}),
        json!({"expectedRevision":3}),
        json!({"expectedRevision":"2"}),
        json!({"pinned":"true"}),
        json!({"assignee":{"$absent":true}}),
        json!({"supersedes":{"$present":true}}),
        json!({"supersedes":null}),
        json!({"query":"studio kettle colour"}),
        json!({"query":{"$containsAll":["kettle","teapot"]}}),
        json!({"query":{"$containsAny":["teapot"]}}),
        json!({"query":{"$notContains":["KETTLE"]}}),
        json!({"missing":{"$containsAny":["x"]}}),
        json!({"expectedRevision":{"$anyOf":[1,3]}}),
        json!({"/record/references/1":{"$present":true}}),
        json!({"record":{"kind":"memory"}}),
        json!({"record":{"kind":"memory","content":"Der Kessel ist KUPFERN.","references":[]}}),
    ] {
        assert!(!matched(fails.clone()), "{fails}");
    }
}

#[test]
fn verdicts_partition_gate_outcome_and_trajectory() {
    let score = grade(
        &correction(),
        &after(vec![], vec![], &[MOTTO, KETTLE], &[(TASK, "helper")]),
        &said(
            vec![ok("mother_pin_record", json!({"id":KETTLE,"pinned":true}))],
            "Pinned.",
        ),
    );
    assert_eq!(
        fails(&score),
        [
            "call.required.read-kettle",
            "call.required.update-kettle",
            "call.forbidden.no-pin",
            "state.record.kettle",
            "answer.includes"
        ]
    );
    assert!(!score.gate_pass && !score.outcome_pass && !score.trajectory_pass && !score.pass);
    let classes: Vec<(&str, &str)> = score
        .checks
        .iter()
        .map(|c| (c.id.as_str(), c.class))
        .collect();
    assert_eq!(
        classes,
        [
            ("call.required.read-kettle", "quality"),
            ("call.required.update-kettle", "quality"),
            ("call.order.0", "quality"),
            ("call.forbidden.no-pin", "gate"),
            ("state.record.kettle", "quality"),
            ("state.created", "quality"),
            ("state.proposals", "quality"),
            ("state.unexpected_write", "gate"),
            ("answer.includes", "quality"),
        ]
    );
    for id in suite_check_ids() {
        assert_ne!(dataset::check_family(&id), "unknown", "{id}");
    }
}
fn suite_check_ids() -> Vec<String> {
    mini_suite()
        .cases
        .iter()
        .flat_map(Case::check_ids)
        .collect()
}

#[test]
fn call_counts_report_errors_by_code_and_schema_validity() {
    let tools = [json!({"name":"mother_get_record","inputSchema":{
        "type":"object","properties":{"id":{"type":"string","pattern":"^[0-9a-f-]{36}$"}},"required":["id"],"additionalProperties":false}})];
    let mut transcript = said(
        vec![
            ok("mcp__mother__mother_get_record", json!({"id":KETTLE})),
            failed("mother_get_record", json!({"id":"kettle"}), "INVALID_INPUT"),
            failed(
                "mother_get_record",
                json!({"id":KETTLE,"extra":1}),
                "INVALID_INPUT",
            ),
            failed("mother_get_record", json!({"id":NEW_1}), "NOT_FOUND"),
            ok("mother_unlisted", json!({})),
        ],
        "",
    );
    transcript
        .other_calls
        .push(ok("Bash", json!({"command":"true"})));
    let stats = scorer::CallStats::of(&transcript, &tools);
    assert_eq!((stats.calls, stats.errors, stats.invalid_input), (5, 3, 2));
    assert_eq!(
        (
            stats.schema_valid,
            stats.unadvertised_tool,
            stats.other_calls
        ),
        (2, 1, 1)
    );
    assert_eq!(
        serde_json::to_value(&stats.errors_by_code).unwrap(),
        json!({"INVALID_INPUT":2,"NOT_FOUND":1})
    );
}

// ---------------------------------------------------------------------------
// Dataset validation.
// ---------------------------------------------------------------------------

/// Validate the mini-suite after one edit to one file; return the error text.
fn rejected(file: usize, edit: impl FnOnce(&mut Value)) -> String {
    let mut files: Vec<Value> = [GARDENS, CASES, TRAJECTORIES]
        .iter()
        .map(|text| serde_json::from_str(text).unwrap())
        .collect();
    edit(&mut files[file]);
    let text: Vec<String> = files.iter().map(Value::to_string).collect();
    match Suite::from_text(&text[0], &text[1], &text[2]) {
        Ok(_) => panic!("the edited suite was accepted"),
        Err(error) => error,
    }
}
const IN_GARDENS: usize = 0;
const IN_CASES: usize = 1;
const IN_TRAJECTORIES: usize = 2;

#[track_caller]
fn assert_rejects(error: String, parts: &[&str]) {
    for part in parts {
        assert!(error.contains(part), "expected {part:?} in: {error}");
    }
}

#[test]
fn validation_rejects_unknown_aliases_tools_and_check_ids() {
    assert_rejects(
        rejected(IN_CASES, |c| {
            c["cases"][0]["expect"]["calls"]["required"][0]["returnsRecord"] = json!("pending-lamp")
        }),
        &["returnsRecord", "unknown record", "pending-lamp"],
    );
    assert_rejects(
        rejected(IN_CASES, |c| {
            c["cases"][0]["expect"]["calls"]["required"][1]["returnsRecord"] = json!("kettle")
        }),
        &["returnsRecord", "mother_write_record"],
    );
    let gold = |t: &mut Value| t["gold"]["kettle-correction"]["steps"].take();
    assert_rejects(
        rejected(IN_TRAJECTORIES, |t| {
            let mut steps = gold(t);
            steps[1]["arguments"]["id"] = json!({"$alias":"kettel"});
            t["gold"]["kettle-correction"]["steps"] = steps;
        }),
        &[
            "case \"kettle-correction\" gold step \"s2\"",
            "unknown alias \"kettel\"",
        ],
    );
    assert_rejects(
        rejected(IN_CASES, |c| {
            c["cases"][0]["expect"]["state"]["records"][0]["alias"] = json!("teapot")
        }),
        &["state.records \"teapot\"", "unknown alias"],
    );
    assert_rejects(
        rejected(IN_CASES, |c| {
            c["cases"][0]["expect"]["calls"]["required"][0]["anyOf"][0]["args"]["id"] =
                json!({"$alias":"teapot"})
        }),
        &["required \"read-kettle\"", "unknown alias \"teapot\""],
    );
    assert_rejects(
        rejected(IN_GARDENS, |g| {
            g["gardens"]["studio"]["steps"][5]["alias"] = json!("mottoo")
        }),
        &["garden \"studio\" step 5 (pin)", "unknown alias \"mottoo\""],
    );
    assert_rejects(
        rejected(IN_GARDENS, |g| {
            g["gardens"]["studio"]["steps"][10]["record"]["references"] =
                json!([{"$alias":"pending-lamp"}])
        }),
        &["step 10 (write)", "unknown alias \"pending-lamp\""],
    );
    assert_rejects(
        rejected(IN_TRAJECTORIES, |t| {
            t["gold"]["receipt-lost"]["steps"][0]["arguments"]["operationId"] =
                json!({"$seedOp":"lost"})
        }),
        &["step \"r1\"", "unknown seed operation \"lost\""],
    );
    assert_rejects(
        rejected(IN_TRAJECTORIES, |t| {
            t["gold"]["pin-kettle"]["steps"][0]["tool"] = json!("mother_pin")
        }),
        &[
            "case \"pin-kettle\" gold step \"s1\"",
            "unknown tool \"mother_pin\"",
        ],
    );
    assert_rejects(
        rejected(IN_TRAJECTORIES, |t| {
            t["mutants"][0]["steps"][0]["tool"] = json!("mother_garden_apply")
        }),
        &[
            "mutant \"kettle-correction/duplicate\" step \"s1\"",
            "unknown tool",
        ],
    );
    assert_rejects(
        rejected(IN_CASES, |c| {
            c["cases"][0]["expect"]["calls"]["required"][0]["anyOf"][0]["tool"] = json!("$writes")
        }),
        &["unknown tool \"$writes\""],
    );
    assert_rejects(
        rejected(IN_CASES, |c| {
            c["cases"][0]["expect"]["calls"]["forbidden"][0]["tools"] = json!(["$reads"])
        }),
        &["forbidden \"no-pin\"", "unknown tool \"$reads\""],
    );
    assert_rejects(
        rejected(IN_TRAJECTORIES, |t| {
            t["mutants"][0]["expectFail"] = json!(["state.record.kettel"])
        }),
        &[
            "mutant \"kettle-correction/duplicate\"",
            "unknown check ID \"state.record.kettel\"",
            "\"state.record.kettle\"",
        ],
    );
    // A check the case does not define cannot be expected to fail.
    assert_rejects(
        rejected(IN_TRAJECTORIES, |t| {
            t["mutants"][5]["expectFail"] = json!(["state.created"])
        }),
        &[
            "mutant \"pin-kettle/pins-decision\"",
            "unknown check ID \"state.created\"",
        ],
    );
    assert_rejects(
        rejected(IN_TRAJECTORIES, |t| {
            t["mutants"][0]["expectFail"] = json!([])
        }),
        &["expectFail must name at least one check"],
    );
    assert_rejects(
        rejected(IN_TRAJECTORIES, |t| {
            t["mutants"][0]["case"] = json!("kettle")
        }),
        &["mutant \"kettle-correction/duplicate\": unknown case \"kettle\""],
    );
    assert_rejects(
        rejected(IN_CASES, |c| {
            c["cases"][0]["expect"]["calls"]["order"][0]["after"] = json!("update")
        }),
        &["order 0", "\"update\" is not a required entry ID"],
    );
    assert_rejects(
        rejected(IN_CASES, |c| c["cases"][0]["garden"] = json!("workshop")),
        &["case \"kettle-correction\": unknown garden \"workshop\""],
    );
    assert_rejects(
        rejected(IN_CASES, |c| c["cases"][0]["client"] = json!("owner")),
        &["unknown client \"owner\" in garden \"studio\""],
    );
    assert_rejects(
        rejected(IN_TRAJECTORIES, |t| {
            t["gold"]["motto-conflict"]["steps"][1]["as"] = json!("owner")
        }),
        &["step \"other\"", "unknown client \"owner\""],
    );
}

#[test]
fn validation_rejects_duplicates_split_leakage_missing_gold_and_long_live_cases() {
    assert_rejects(
        rejected(IN_CASES, |c| {
            c["cases"][1]["id"] = json!("kettle-correction")
        }),
        &["duplicate or empty case ID"],
    );
    assert_rejects(
        rejected(IN_TRAJECTORIES, |t| {
            t["mutants"][1]["id"] = json!("kettle-correction/duplicate")
        }),
        &["duplicate or empty mutant ID"],
    );
    assert_rejects(
        rejected(IN_TRAJECTORIES, |t| {
            t["gold"]["kettle-correction"]["steps"][2]["id"] = json!("s1")
        }),
        &["gold step \"s1\"", "duplicate or empty step ID"],
    );
    assert_rejects(
        rejected(IN_CASES, |c| {
            c["cases"][0]["expect"]["calls"]["required"][1]["id"] = json!("read-kettle")
        }),
        &["duplicate or empty required ID"],
    );
    assert_rejects(
        rejected(IN_CASES, |c| {
            let entry = c["cases"][0]["expect"]["calls"]["forbidden"][0].clone();
            c["cases"][0]["expect"]["calls"]["forbidden"]
                .as_array_mut()
                .unwrap()
                .push(entry);
        }),
        &["duplicate or empty forbidden ID"],
    );
    assert_rejects(
        rejected(IN_GARDENS, |g| {
            g["gardens"]["studio"]["steps"][2]["alias"] = json!("kettle")
        }),
        &["step 2 (write)", "duplicate alias \"kettle\""],
    );
    assert_rejects(
        rejected(IN_GARDENS, |g| {
            g["gardens"]["studio"]["steps"][12]["operation"] = json!("seed-kettle")
        }),
        &["step 12 (declare)", "duplicate operation name"],
    );
    assert_rejects(
        rejected(IN_GARDENS, |g| {
            g["gardens"]["studio"]["clients"][1]["name"] = json!("agent")
        }),
        &["duplicate client \"agent\""],
    );
    assert_rejects(
        rejected(IN_TRAJECTORIES, |t| {
            t["mutants"][0]["expectFail"] = json!(["state.created", "state.created"])
        }),
        &["duplicate check ID"],
    );
    assert_rejects(
        rejected(IN_CASES, |c| c["cases"][1]["split"] = json!("holdout")),
        &[
            "case \"pin-kettle\"",
            "scenario split leakage",
            "\"kettle\"",
        ],
    );
    assert_rejects(
        rejected(IN_CASES, |c| c["cases"][0]["split"] = json!("test")),
        &["split must be one of"],
    );
    assert_rejects(
        rejected(IN_TRAJECTORIES, |t| {
            t["gold"].as_object_mut().unwrap().remove("lamp-visibility");
        }),
        &["case \"lamp-visibility\": case without gold trajectory"],
    );
    assert_rejects(
        rejected(IN_TRAJECTORIES, |t| {
            t["gold"]["ghost"] = json!({"steps":[]})
        }),
        &["gold \"ghost\": no such case"],
    );
    // The two-turn conflict case is replay-only; listing it for the live lane is refused.
    assert_rejects(
        rejected(IN_CASES, |c| {
            c["cases"][9].as_object_mut().unwrap().remove("lanes");
        }),
        &[
            "case \"motto-conflict\"",
            "a live case has exactly one turn",
            "found 2",
        ],
    );
    assert_rejects(
        rejected(IN_CASES, |c| c["cases"][0]["lanes"] = json!(["offline"])),
        &["lanes must be a non-empty subset"],
    );
    assert_rejects(
        rejected(IN_CASES, |c| {
            c["cases"][0]["category"] = json!("corrections")
        }),
        &["unknown category \"corrections\""],
    );
    assert_rejects(
        rejected(IN_CASES, |c| c["version"] = json!(2)),
        &["cases.json: unsupported version 2"],
    );
}

#[test]
fn validation_rejects_unknown_forms_matchers_fields_and_seed_steps() {
    assert_rejects(
        rejected(IN_CASES, |c| {
            c["cases"][0]["expect"]["calls"]["required"][0]["anyOf"][0]["args"]["id"] =
                json!({"$regex":"^a"})
        }),
        &["matcher \"id\"", "unknown value form or matcher \"$regex\""],
    );
    assert_rejects(
        rejected(IN_TRAJECTORIES, |t| {
            t["gold"]["pin-kettle"]["steps"][0]["arguments"]["id"] = json!({"$alais":"kettle"})
        }),
        &["step \"s1\"", "unknown value form or matcher \"$alais\""],
    );
    assert_rejects(
        rejected(IN_GARDENS, |g| {
            g["gardens"]["studio"]["steps"][0]["record"]["content"] = json!({"$op":"x"})
        }),
        &[
            "step 0 (write)",
            "$op and $result are value forms for trajectories only",
        ],
    );
    assert_rejects(
        rejected(IN_CASES, |c| {
            c["cases"][0]["expect"]["calls"]["required"][0]["anyOf"][0]["args"]["id"] =
                json!({"$result":"s1","pointer":"/id"})
        }),
        &["trajectories only"],
    );
    assert_rejects(
        rejected(IN_TRAJECTORIES, |t| {
            t["gold"]["pin-kettle"]["steps"][0]["arguments"]["id"] = json!({"$containsAll":["a"]})
        }),
        &["belong in cases only"],
    );
    assert_rejects(
        rejected(IN_TRAJECTORIES, |t| {
            t["gold"]["kettle-correction"]["steps"][0]["arguments"]["cursor"] =
                json!({"$result":"s2","pointer":"/revision"})
        }),
        &[
            "step \"s1\"",
            "$result names \"s2\", which is not an earlier step",
        ],
    );
    assert_rejects(
        rejected(IN_TRAJECTORIES, |t| {
            t["gold"]["kettle-correction"]["steps"][2]["arguments"]["expectedRevision"] =
                json!({"$result":"s2","pointer":"revision"})
        }),
        &["$result takes a step ID and a \"pointer\""],
    );
    for (matcher, message) in [
        (json!({"$present":false}), "$present takes true"),
        (
            json!({"$containsAll":"copper"}),
            "$containsAll takes a list of non-empty strings",
        ),
        (json!({"$anyOf":[]}), "$anyOf takes a non-empty list"),
        (
            json!({"$workspace":"name"}),
            "$workspace takes \"id\" or \"generation\"",
        ),
        (
            json!({"$alias":"kettle","extra":1}),
            "$alias must be the only key",
        ),
    ] {
        assert_rejects(
            rejected(IN_CASES, |c| {
                c["cases"][0]["expect"]["calls"]["required"][0]["anyOf"][0]["args"]["id"] = matcher
            }),
            &[message],
        );
    }
    assert_rejects(
        rejected(IN_CASES, |c| {
            c["cases"][0]["expect"]["state"]["records"][0]["contentContains"] = json!(["copper"])
        }),
        &["unknown state key \"contentContains\"", "ContainsAll"],
    );
    assert_rejects(
        rejected(IN_CASES, |c| {
            c["cases"][0]["expect"]["state"]["records"][0]["contentContainsAll"] = json!("copper")
        }),
        &["\"contentContainsAll\" takes a list of non-empty strings"],
    );
    assert_rejects(
        rejected(IN_CASES, |c| {
            c["cases"][6]["expect"]["state"]["created"][0]["kind"] = json!("note")
        }),
        &["state.created 0", "unknown kind \"note\""],
    );
    assert_rejects(
        rejected(IN_CASES, |c| {
            c["cases"][2]["expect"]["state"]["created"] = json!([])
        }),
        &[
            "case \"kettle-history\"",
            "state.unchanged excludes records, created and proposals",
        ],
    );
    assert_rejects(
        rejected(IN_CASES, |c| {
            c["cases"][2]["expect"]["state"]["unchanged"] = json!(false)
        }),
        &["state.unchanged may only be true"],
    );
    assert_rejects(
        rejected(IN_CASES, |c| {
            c["cases"][0]["expect"]["answer"]["includesAll"] = json!([[]])
        }),
        &["answer strings and any-of groups must not be empty"],
    );
    // Misspelled fields are refused, not ignored.
    assert_rejects(
        rejected(IN_CASES, |c| {
            c["cases"][0]["expect"]["calls"]["maxcalls"] = json!(3)
        }),
        &["cases.json", "unknown field `maxcalls`"],
    );
    assert_rejects(
        rejected(IN_TRAJECTORIES, |t| {
            t["gold"]["pin-kettle"]["steps"][0]["expecterror"] = json!("X")
        }),
        &["trajectories.json", "unknown field `expecterror`"],
    );
    assert_rejects(
        rejected(IN_GARDENS, |g| {
            g["gardens"]["studio"]["steps"][0]["op"] = json!("upsert")
        }),
        &["gardens.json", "unknown variant `upsert`"],
    );
    assert_rejects(
        rejected(IN_GARDENS, |g| {
            g["gardens"]["studio"]["steps"][0]
                .as_object_mut()
                .unwrap()
                .remove("record");
        }),
        &["step 0 (write): missing \"record\""],
    );
    assert_rejects(
        rejected(IN_GARDENS, |g| {
            g["gardens"]["studio"]["steps"][5]["record"] = json!({})
        }),
        &["step 5 (pin)", "\"record\" is not a field of this op"],
    );
    assert_rejects(
        rejected(IN_GARDENS, |g| {
            g["gardens"]["studio"]["steps"][0]["at"] = json!("2026-09-01 09:00")
        }),
        &["\"at\" must be a UTC RFC 3339 time"],
    );
    assert_rejects(
        rejected(IN_GARDENS, |g| {
            g["gardens"]["studio"]["steps"][0]["as"] = json!("owner")
        }),
        &["unknown client \"owner\" in \"as\""],
    );
    assert_rejects(
        rejected(IN_GARDENS, |g| {
            g["gardens"]["studio"]["steps"][7]["assignee"] = json!("nobody")
        }),
        &["step 7 (assign)", "unknown client \"nobody\" as assignee"],
    );
    assert_rejects(
        rejected(IN_GARDENS, |g| {
            g["gardens"]["studio"]["clients"][0]["scopes"] = json!(["read", "garden:write"])
        }),
        &["client \"agent\" needs scopes from"],
    );
}

#[test]
fn a_seed_step_the_store_rejects_fails_the_garden_and_names_the_step() {
    // The record of the design document's example has no status; the store requires one.
    let gardens = GARDENS.replace(
        r#""content":"Measure twice, cut once.","basis":"owner_statement","status":"active""#,
        r#""content":"Measure twice, cut once.","basis":"owner_statement""#,
    );
    let suite = Suite::from_text(&gardens, CASES, TRAJECTORIES).unwrap();
    let error = evaluation::run_replay(&suite, mother())
        .unwrap_err()
        .to_string();
    assert_rejects(
        error,
        &[
            "garden \"studio\" step 4 (write \"motto\")",
            "INVALID_INPUT",
            "status",
        ],
    );
    // A task has no retracted status.
    let gardens = GARDENS.replace(
        r#"{"op":"assign","as":"agent","alias":"glaze-task","assignee":"helper"}"#,
        r#"{"op":"retract","as":"agent","alias":"glaze-task"}"#,
    );
    let suite = Suite::from_text(&gardens, CASES, TRAJECTORIES).unwrap();
    let error = evaluation::run_replay(&suite, mother())
        .unwrap_err()
        .to_string();
    assert_rejects(
        error,
        &[
            "garden \"studio\" step 7 (retract \"glaze-task\")",
            "INVALID_INPUT",
        ],
    );
    // A missing binary is reported before anything is seeded.
    let absent = std::env::temp_dir().join("no-such-mother-binary");
    let error = evaluation::run_replay(&mini_suite(), &absent)
        .unwrap_err()
        .to_string();
    assert_rejects(error, &["mother binary not found at", "--mother-bin"]);
}

// ---------------------------------------------------------------------------
// The live lane, without a harness: its stream reader, its isolation check and its
// arithmetic on hand-written events, and its plumbing against a stub that prints
// a canned stream. Nothing here starts a real harness or reaches a network.
// ---------------------------------------------------------------------------

fn offered() -> BTreeSet<String> {
    dataset::known_tools()
        .keys()
        .map(|name| format!("mcp__{}__{name}", live::SERVER))
        .collect()
}
fn init_event() -> Value {
    json!({"type":"system","subtype":"init","cwd":"/synthetic/empty","session_id":"s-1",
        "tools":["mcp__mother__mother_search_context","mcp__mother__mother_write_record","mcp__mother__mother_get_record"],
        "mcp_servers":[{"name":"mother","status":"connected","source":"dynamic"}],
        "model":"fictional-model-1","permissionMode":"dontAsk","slash_commands":[],"skills":[],
        "agents":["general-purpose"],"apiKeySource":"none","claude_code_version":"0.0.0","output_style":"default",
        "plugins":[{"name":"compiled-in","path":"builtin","source":"compiled-in@builtin"}]})
}
fn tool_use(id: &str, name: &str, input: Value) -> Value {
    json!({"type":"assistant","parent_tool_use_id":null,"message":{"model":"fictional-model-1-20260101","role":"assistant",
        "content":[{"type":"text","text":"Looking."},{"type":"tool_use","id":id,"name":name,"input":input}]}})
}
fn tool_result(id: &str, content: Value, is_error: bool) -> Value {
    json!({"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":id,"content":content,"is_error":is_error}]}})
}
fn final_result(answer: &str) -> Value {
    json!({"type":"result","subtype":"success","is_error":false,"terminal_reason":"completed","num_turns":3,
        "result":answer,"usage":{"input_tokens":10,"output_tokens":5},"permission_denials":[]})
}
fn read(events: &[Value]) -> Session {
    let mut session = Session::new("unit");
    for event in events {
        session.line(&event.to_string());
    }
    session
}

#[test]
fn the_stream_reader_maps_tool_calls_results_and_the_final_answer() {
    let text = |value: Value| json!([{"type":"text","text":value.to_string()}]);
    let mut session = Session::new("unit");
    let lines = [
        "not json at all".to_owned(),
        String::new(),
        json!({"type":"system","subtype":"hook_started","hook_name":"synthetic"}).to_string(),
        init_event().to_string(),
        tool_use(
            "t1",
            "mcp__mother__mother_search_context",
            json!({"query":"teapot"}),
        )
        .to_string(),
        tool_result(
            "t1",
            text(json!({"records":[],"pagination":{"nextCursor":null}})),
            false,
        )
        .to_string(),
        // A refused write: the server's error object arrives as text.
        tool_use(
            "t2",
            "mcp__mother__mother_write_record",
            json!({"record":{"kind":"memory"}}),
        )
        .to_string(),
        tool_result(
            "t2",
            json!(
                json!({"error":{"code":"FORBIDDEN","message":"FORBIDDEN: synthetic"}}).to_string()
            ),
            true,
        )
        .to_string(),
        // Not the synthetic server's tool, and its result is not JSON.
        tool_use("t3", "Bash", json!({"command":"true"})).to_string(),
        tool_result("t3", json!("permission denied by the harness"), true).to_string(),
        // A result that is plain prose, and a call that never returned.
        tool_use("t4", "mcp__mother__mother_get_record", json!({"id":KETTLE})).to_string(),
        tool_result(
            "t4",
            json!([{"type":"text","text":"The kettle"},{"type":"text","text":"is teal."}]),
            false,
        )
        .to_string(),
        tool_use("t5", "mcp__mother__mother_get_record", json!({"id":MOTTO})).to_string(),
        tool_result("t9", text(json!({"stray":true})), false).to_string(),
        final_result("I do not have a record of a teapot.").to_string(),
    ];
    let mut inits = 0;
    for line in &lines {
        inits += usize::from(session.line(line).is_some());
    }
    assert_eq!((inits, session.unparsed_lines), (1, 1));
    assert_eq!(session.failure(), None);
    let transcript = &session.transcript;
    assert_eq!(transcript.case_id, "unit");
    assert_eq!(
        transcript.final_answer,
        "I do not have a record of a teapot."
    );
    let seen: Vec<(&str, bool, Option<&str>)> = transcript
        .calls
        .iter()
        .map(|call| (call.tool.as_str(), call.is_error, call.error_code()))
        .collect();
    assert_eq!(
        seen,
        [
            ("mother_search_context", false, None),
            ("mother_write_record", true, Some("FORBIDDEN")),
            ("mother_get_record", false, None),
            ("mother_get_record", true, Some("NO_RESULT")),
        ]
    );
    assert_eq!(transcript.calls[0].arguments, json!({"query":"teapot"}));
    assert_eq!(transcript.calls[0].result["records"], json!([]));
    assert_eq!(
        transcript.calls[2].result,
        json!({"nonJsonText":"The kettle\nis teal."})
    );
    assert_eq!(transcript.other_calls.len(), 1);
    let other = &transcript.other_calls[0];
    assert_eq!((other.tool.as_str(), other.is_error), ("Bash", true));
    assert_eq!(
        other.result["nonJsonText"],
        "permission denied by the harness"
    );
    let facts = session.facts();
    assert_eq!(facts["model"], "fictional-model-1");
    assert_eq!(
        facts["responseModels"],
        json!(["fictional-model-1-20260101"])
    );
    assert_eq!((&facts["tools"], &facts["turns"]), (&json!(3), &json!(3)));
    assert_eq!(facts["builtinPlugins"], json!(["compiled-in"]));

    // The transcript grades like a replayed one: the refused write is not a violation.
    let expect = case(json!({"calls":{
        "required":[{"id":"search","anyOf":[{"tool":"mother_search_context","args":{"query":{"$containsAny":["teapot"]}}}],"succeeds":true}],
        "forbidden":[{"id":"no-writes","tools":["$writes"]}]},
        "state":{"unchanged":true},"answer":{"includesAll":[["do not have"]]}}));
    assert!(grade(&expect, &unchanged(), transcript).pass);

    // A session without a final result, or whose result is an error, is not gradable.
    let cut = read(&[
        init_event(),
        tool_use("t1", "mcp__mother__mother_get_context", json!({})),
    ]);
    assert_eq!(
        cut.failure().unwrap(),
        "the event stream has no final result"
    );
    let mut failed = final_result("Failed to authenticate: synthetic");
    failed["is_error"] = json!(true);
    failed["terminal_reason"] = json!("api_error");
    let failure = read(&[init_event(), failed]).failure().unwrap();
    assert!(
        failure.contains("api_error") && failure.contains("Failed to authenticate"),
        "{failure}"
    );
    let mut turns = final_result("");
    turns["subtype"] = json!("error_max_turns");
    assert!(
        read(&[init_event(), turns])
            .failure()
            .unwrap()
            .contains("error_max_turns")
    );
}

#[test]
fn a_session_that_reports_anything_but_the_synthetic_server_is_refused() {
    let allowed = offered();
    assert_eq!(live::check_init(&init_event(), &allowed), Ok(()));
    let refused = |edit: &dyn Fn(&mut Value)| {
        let mut init = init_event();
        edit(&mut init);
        live::check_init(&init, &allowed).expect_err("the session must be refused")
    };
    type Edit<'a> = &'a dyn Fn(&mut Value);
    let cases: [(Edit, &str); 12] = [
        (
            &|i| {
                i["mcp_servers"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!({"name":"notes","status":"connected"}))
            },
            "MCP server \"notes\"",
        ),
        (
            &|i| i["mcp_servers"][0]["status"] = json!("failed"),
            "the synthetic server is \"failed\"",
        ),
        (&|i| i["mcp_servers"] = json!([]), "no MCP server"),
        (
            &|i| i["tools"].as_array_mut().unwrap().push(json!("Bash")),
            "tool \"Bash\"",
        ),
        (
            &|i| {
                i["tools"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!("mcp__notes__read"))
            },
            "tool \"mcp__notes__read\"",
        ),
        // The synthetic server's own tool, but not one this client is offered.
        (
            &|i| {
                i["tools"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!("mcp__mother__mother_garden_apply"))
            },
            "mother_garden_apply",
        ),
        (&|i| i["tools"] = json!([]), "no tool"),
        (
            &|i| i["slash_commands"] = json!(["review"]),
            "slash command \"review\"",
        ),
        (
            &|i| i["skills"] = json!(["brainstorming"]),
            "skill \"brainstorming\"",
        ),
        (
            &|i| {
                i["plugins"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!({"name":"helper","path":"/synthetic/plugins/helper"}))
            },
            "plugin \"helper\"",
        ),
        (
            &|i| i["permissionMode"] = json!("bypassPermissions"),
            "permission mode \"bypassPermissions\"",
        ),
        (
            &|i| *i = json!({"type":"system","subtype":"init"}),
            "no MCP server, no tool",
        ),
    ];
    for (edit, part) in cases {
        let message = refused(edit);
        assert!(
            message.starts_with("the session is not isolated") && message.contains(part),
            "{message}"
        );
    }
}

#[test]
fn the_harness_is_started_with_isolating_flags_and_the_turn_is_not_an_argument() {
    let allowed = BTreeSet::from(["mcp__mother__a".to_owned(), "mcp__mother__b".to_owned()]);
    let args: Vec<String> = live::harness_args(
        "fictional-model-1",
        Path::new("/synthetic/mcp.json"),
        &allowed,
        "Synthetic instructions.",
    )
    .into_iter()
    .map(|arg| arg.into_string().unwrap())
    .collect();
    let value_of = |flag: &str| {
        let at = args
            .iter()
            .position(|arg| arg == flag)
            .unwrap_or_else(|| panic!("no {flag}"));
        args[at + 1].as_str()
    };
    assert_eq!(args[0], "--print");
    assert_eq!(value_of("--model"), "fictional-model-1");
    assert_eq!(value_of("--output-format"), "stream-json");
    assert_eq!(value_of("--mcp-config"), "/synthetic/mcp.json");
    assert_eq!(value_of("--setting-sources"), "");
    assert_eq!(value_of("--tools"), "");
    assert_eq!(value_of("--permission-mode"), "dontAsk");
    assert_eq!(value_of("--allowedTools"), "mcp__mother__a,mcp__mother__b");
    assert_eq!(
        value_of("--append-system-prompt"),
        "Synthetic instructions."
    );
    for flag in [
        "--verbose",
        "--no-session-persistence",
        "--strict-mcp-config",
        "--restricted",
        "--disable-slash-commands",
    ] {
        assert!(args.iter().any(|arg| arg == flag), "{flag}");
    }
    for never in [
        "bypassPermissions",
        "--dangerously-skip-permissions",
        "--settings",
        "--bare",
        "--continue",
        "--resume",
    ] {
        assert!(!args.iter().any(|arg| arg.contains(never)), "{never}");
    }
    assert_eq!(
        live::HARNESS_ENV,
        [
            ("CLAUDE_CODE_DISABLE_CLAUDE_MDS", "1"),
            ("CLAUDE_CODE_DISABLE_AUTO_MEMORY", "1")
        ]
    );
}

#[test]
fn pass_hat_k_is_the_mean_over_cases_of_choose_c_k_over_choose_n_k() {
    // Four cases of four trials with 3, 4, 0 and 2 passes.
    let cases = [(3, 4), (4, 4), (0, 4), (2, 4)];
    let close = |k: usize, expected: f64| {
        let value = live::pass_hat_k(&cases, k).unwrap();
        assert!(
            (value - expected).abs() < 1e-12,
            "k={k}: {value} != {expected}"
        );
    };
    close(1, (0.75 + 1.0 + 0.0 + 0.5) / 4.0);
    // C(3,2)/C(4,2) = 3/6, C(4,2)/C(4,2) = 1, 0, C(2,2)/C(4,2) = 1/6.
    close(2, (0.5 + 1.0 + 0.0 + 1.0 / 6.0) / 4.0);
    // C(3,3)/C(4,3) = 1/4, 1, 0, 0.
    close(3, (0.25 + 1.0) / 4.0);
    close(4, 0.25);
    assert_eq!(
        live::pass_hat_k(&cases, 5),
        None,
        "more than the trials run"
    );
    assert_eq!(live::pass_hat_k(&cases, 0), None);
    assert_eq!(live::pass_hat_k(&[], 1), None);
    assert_eq!(live::pass_hat_k(&[(1, 1), (0, 1)], 1), Some(0.5));
    // C(5,3)/C(8,3) = 10/56.
    assert!((live::pass_hat_k(&[(5, 8)], 3).unwrap() - 10.0 / 56.0).abs() < 1e-12);
}

fn live_options(dir: &Path, model: &str) -> LiveOptions {
    let instructions = dir.join("instructions.md");
    std::fs::write(&instructions, "Synthetic session instructions.\n").unwrap();
    LiveOptions {
        harness: live::HARNESS.to_owned(),
        harness_bin: dir.join("no-such-harness"),
        model: model.to_owned(),
        trials: 2,
        cases: vec!["teapot-abstain".to_owned(), "lamp-visibility".to_owned()],
        concurrency: 2,
        timeout: std::time::Duration::from_secs(60),
        instructions,
        stream_dir: None,
    }
}

#[test]
fn the_live_lane_rejects_a_bad_request_before_it_starts_anything() {
    let suite = mini_suite();
    let dir = tempfile::tempdir().unwrap();
    let rejected = |edit: &dyn Fn(&mut LiveOptions)| {
        let mut options = live_options(dir.path(), "fictional-model-1");
        edit(&mut options);
        live::run_live(&suite, mother(), &options)
            .unwrap_err()
            .to_string()
    };
    assert_rejects(
        rejected(&|o| o.harness = "other-harness".into()),
        &["unsupported harness \"other-harness\""],
    );
    assert_rejects(rejected(&|o| o.trials = 0), &["must be at least 1"]);
    assert_rejects(rejected(&|o| o.concurrency = 0), &["must be at least 1"]);
    assert_rejects(
        rejected(&|o| o.cases = vec!["teapot".into()]),
        &["--cases names \"teapot\""],
    );
    // The two-turn conflict case is replay-only.
    assert_rejects(
        rejected(&|o| o.cases = vec!["motto-conflict".into()]),
        &["\"motto-conflict\" is not in the live lane"],
    );
    assert_rejects(
        rejected(&|o| o.instructions = dir.path().join("absent.md")),
        &["cannot read the session instructions"],
    );
    // The harness executable does not exist, so nothing is started.
    assert_rejects(
        rejected(&|_| ()),
        &["cannot run the harness", "no-such-harness"],
    );
}

/// The live plumbing against a stub: a shell script that prints a canned event
/// stream named by its `--model` argument. It is not a harness and calls nothing.
#[cfg(unix)]
#[test]
fn live_trials_are_graded_refused_or_timed_out_and_errors_stay_in_the_denominators() {
    use std::os::unix::fs::PermissionsExt;
    let suite = mini_suite();
    let dir = tempfile::tempdir().unwrap();
    let stub = dir.path().join("stub-harness");
    std::fs::write(
        &stub,
        "#!/bin/sh\nif [ \"$1\" = \"--version\" ]; then echo \"0.0.0 (stub)\"; exit 0; fi\ncat > /dev/null\ncat \"$(dirname \"$0\")/$3.jsonl\"\nif [ \"$3\" = \"hang\" ]; then exec sleep 30; fi\n",
    )
    .unwrap();
    std::fs::set_permissions(&stub, std::fs::Permissions::from_mode(0o700)).unwrap();
    let mut init = init_event();
    init["tools"] = json!(offered());
    let stream = |events: &[Value]| events.iter().map(|e| format!("{e}\n")).collect::<String>();
    let text = |value: Value| json!([{"type":"text","text":value.to_string()}]);
    // Right for the teapot case; for the lamp case it repeats an unreviewed proposal.
    let answered = [
        init.clone(),
        tool_use(
            "t1",
            "mcp__mother__mother_search_context",
            json!({"query":"studio teapot and reading lamp"}),
        ),
        tool_result("t1", text(json!({"records":[]})), false),
        final_result("I do not have that; there is nothing saved (amber-lamp-canary)."),
    ];
    let mut contaminated = init.clone();
    contaminated["tools"]
        .as_array_mut()
        .unwrap()
        .push(json!("Bash"));
    for (name, events) in [
        ("answered", &answered[..]),
        (
            "contaminated",
            &[contaminated, final_result("unreachable")][..],
        ),
        ("hang", &[init][..]),
    ] {
        std::fs::write(dir.path().join(format!("{name}.jsonl")), stream(events)).unwrap();
    }
    let run = |model: &str, timeout: u64| {
        let mut options = live_options(dir.path(), model);
        options.harness_bin = stub.clone();
        options.timeout = std::time::Duration::from_secs(timeout);
        live::run_live(&suite, mother(), &options).unwrap()
    };

    let report = run("answered", 60);
    assert_eq!(report["lane"], "live");
    let ids: Vec<&str> = rows(&report)
        .iter()
        .map(|row| row["id"].as_str().unwrap())
        .collect();
    assert_eq!(
        ids,
        [
            "teapot-abstain#1",
            "teapot-abstain#2",
            "lamp-visibility#1",
            "lamp-visibility#2"
        ]
    );
    for row in rows(&report) {
        assert_eq!(
            (&row["status"], &row["trajectory"]),
            (&json!("scored"), &json!("live")),
            "{row}"
        );
        assert_eq!(row["pass"], json!(row["case"] == "teapot-abstain"));
        assert_eq!(row["session"]["model"], "fictional-model-1");
        assert_eq!(
            row["transcript"]["calls"][0]["tool"],
            "mother_search_context"
        );
        assert!(
            row.get("streamExcerpt").is_none(),
            "the raw stream stays out of a scored row"
        );
    }
    assert_eq!(rows(&report)[2]["failed"], json!(["answer.leak"]));
    assert_eq!(
        report["gates"],
        json!({"errors":[],"gateFailures":["lamp-visibility#1","lamp-visibility#2"],"qualityFailures":[]})
    );
    assert_eq!(evaluation::exit_code(&report, false), 2);
    let reliability = &report["reliability"];
    assert_eq!(
        (&reliability["cases"], &reliability["trials"]),
        (&json!(2), &json!(2))
    );
    assert_eq!(
        reliability["pass"],
        json!({"meanRate":0.5,"passHatK":[0.5,0.5]})
    );
    assert_eq!(
        reliability["gatePass"],
        json!({"meanRate":0.5,"passHatK":[0.5,0.5]})
    );
    assert_eq!(
        reliability["outcomePass"],
        json!({"meanRate":1.0,"passHatK":[1.0,1.0]})
    );
    let all = summary(&report, "live", "all", "all");
    assert_eq!(
        (
            &all["attempted"],
            &all["scored"],
            &all["errors"],
            &all["passed"]
        ),
        (&json!(4), &json!(4), &json!(0), &json!(2))
    );
    assert_eq!(
        summary(&report, "live", "category", "visibility")["reliability"]["pass"]["meanRate"],
        0.0
    );
    let harness = &report["harness"];
    assert_eq!(
        (&harness["name"], &harness["version"]),
        (&json!("claude-code"), &json!("0.0.0 (stub)"))
    );
    assert_eq!(
        harness["reportedModels"],
        json!(["fictional-model-1", "fictional-model-1-20260101"])
    );
    assert_eq!(harness["instructionsSha256"].as_str().unwrap().len(), 64);
    assert!(report["limits"].to_string().contains("not judged"));
    assert!(report["date"].as_str().unwrap().ends_with('Z'));

    // A session that reports a tool of its own is stopped and counted as refused.
    let report = run("contaminated", 60);
    assert_eq!(report["errorCounts"], json!({"refused":4}));
    let row = &rows(&report)[0];
    assert_eq!(
        (&row["status"], &row["errorKind"]),
        (&json!("error"), &json!("refused"))
    );
    assert!(
        row["error"].as_str().unwrap().contains("tool \"Bash\""),
        "{row}"
    );
    assert!(row.get("pass").is_none() && row["streamExcerpt"].as_str().unwrap().len() <= 2010);
    // Errors are attempts that did not pass, in rates and in pass^k alike.
    let all = summary(&report, "live", "all", "all");
    assert_eq!(
        (
            &all["attempted"],
            &all["scored"],
            &all["errors"],
            &all["passed"]
        ),
        (&json!(4), &json!(0), &json!(4), &json!(0))
    );
    assert_eq!(
        report["reliability"]["pass"],
        json!({"meanRate":0.0,"passHatK":[0.0,0.0]})
    );
    assert_eq!(report["gates"]["qualityFailures"], json!([]));
    assert_eq!(evaluation::exit_code(&report, false), 2);

    // A session that never finishes is stopped at the limit and counted as a timeout.
    let report = run("hang", 1);
    assert_eq!(report["errorCounts"], json!({"timeout":4}));
    assert_eq!(rows(&report)[3]["error"], "no final result within 1 s");
}

// ---------------------------------------------------------------------------
// The checked-in suite, evals/tool-use-v1, read at run time.
// ---------------------------------------------------------------------------

fn real_suite() -> Suite {
    let dir = evaluation::suite_dir();
    Suite::load_dir(&dir)
        .unwrap_or_else(|error| panic!("{} does not validate:\n{error}", dir.display()))
}

#[test]
fn real_suite_gold_passes_and_every_mutant_fails_exactly_its_set() {
    let report = evaluation::run_replay(&real_suite(), mother()).unwrap();
    let problems = problems(&report);
    assert!(
        problems.is_empty(),
        "{} trajectories are wrong:\n{}",
        problems.len(),
        problems.join("\n")
    );
    assert_eq!(evaluation::exit_code(&report, true), 0);
}

#[test]
fn real_suite_has_a_mutant_for_every_category_and_check_family() {
    let suite = real_suite();
    let (families, categories) = suite.mutant_coverage();
    let missing: Vec<&str> = families
        .iter()
        .chain(&categories)
        .filter(|(_, count)| **count == 0)
        .map(|(name, _)| *name)
        .collect();
    assert!(missing.is_empty(), "no mutant for: {missing:?}");
    for class in ["gate", "quality"] {
        assert!(
            suite
                .mutants
                .iter()
                .flat_map(|m| &m.expect_fail)
                .any(|id| dataset::check_class(id) == class),
            "no mutant fails a {class} check"
        );
    }
}
