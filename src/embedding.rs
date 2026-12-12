//! Pinned local sentence embeddings over verified, owner-provisioned assets.
use crate::{
    config,
    error::{Error, Result},
};
use candle_core::{DType, Device, Tensor};
use candle_nn::VarBuilder;
use candle_transformers::models::bert::{BertModel, Config};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
};
use tokenizers::Tokenizer;

/// The default sentence encoder used by the disposable vector cache.
pub const MODEL_ID: &str = "sentence-transformers/all-MiniLM-L6-v2";
/// Immutable upstream revision whose asset digests are checked before every load.
pub const MODEL_REVISION: &str = "1110a243fdf4706b3f48f1d95db1a4f5529b4d41";
/// Cache identity for tokenization, pooling, normalization and window policy.
pub const PROFILE: &str =
    "minilm-l6-v2-candle-f32-mean-l2-window192-overlap32-sentence96-pair192-max32-v2";
/// Explicitly selected multilingual encoder. It is never discovered automatically.
pub const E5_ID: &str = "intfloat/multilingual-e5-small";
/// Pinned upstream revision for the local E5 assets.
pub const E5_REVISION: &str = "614241f622f53c4eeff9890bdc4f31cfecc418b3";
/// Includes the asymmetric retrieval prompts and the original-token window policy.
pub const E5_PROFILE: &str = "multilingual-e5-small-candle-f32-mean-l2-query-passage-prefix-window192-overlap32-sentence96-pair192-max32-v1";
/// Number of coordinates produced by either pinned encoder.
pub const DIMENSIONS: usize = 384;

/// Versioned identity of a derived embedding space. Model names include their immutable revision.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EmbeddingProfile {
    pub version: u32,
    pub model: String,
    pub profile: String,
    pub dimensions: usize,
}
impl EmbeddingProfile {
    /// Fingerprint model, processing policy, dimensions and descriptor version together.
    pub fn fingerprint(&self) -> String {
        let mut hash = Sha256::new();
        hash.update(self.version.to_be_bytes());
        for value in [&self.model, &self.profile] {
            hash.update((value.len() as u64).to_be_bytes());
            hash.update(value.as_bytes());
        }
        hash.update((self.dimensions as u64).to_be_bytes());
        format!("{:x}", hash.finalize())
    }
}
/// Describe the optional pinned encoder without loading assets or accessing a network.
pub fn profile() -> EmbeddingProfile {
    MINILM.profile()
}

/// Describe the opt-in multilingual embedding space without reading assets.
pub fn e5_profile() -> EmbeddingProfile {
    E5.profile()
}
const WINDOW_TOKENS: usize = 192;
const WINDOW_OVERLAP: usize = 32;
const MAX_WINDOWS: usize = 32;
const MAX_SENTENCE_TOKENS: usize = 96;
const MAX_QUERY_TOKENS: usize = 256;
// Canonical records are bounded upstream; also bound this module independently.
const MAX_TEXT_BYTES: usize = 256 * 1024;
const CLS_TOKEN: u32 = 101;
const SEP_TOKEN: u32 = 102;

struct Asset {
    name: &'static str,
    size: u64,
    sha256: &'static str,
}
struct PinnedModel {
    id: &'static str,
    revision: &'static str,
    profile: &'static str,
    assets: [Asset; 3],
    start: (&'static str, u32),
    end: (&'static str, u32),
    query_prefix: &'static str,
    passage_prefix: &'static str,
}

impl PinnedModel {
    fn profile(&self) -> EmbeddingProfile {
        EmbeddingProfile {
            version: 1,
            model: format!("{}@{}", self.id, self.revision),
            profile: self.profile.into(),
            dimensions: DIMENSIONS,
        }
    }
}

const MINILM: PinnedModel = PinnedModel {
    id: MODEL_ID,
    revision: MODEL_REVISION,
    profile: PROFILE,
    start: ("[CLS]", CLS_TOKEN),
    end: ("[SEP]", SEP_TOKEN),
    query_prefix: "",
    passage_prefix: "",
    assets: [
        Asset {
            name: "model.safetensors",
            size: 90_868_376,
            sha256: "53aa51172d142c89d9012cce15ae4d6cc0ca6895895114379cacb4fab128d9db",
        },
        Asset {
            name: "config.json",
            size: 612,
            sha256: "953f9c0d463486b10a6871cc2fd59f223b2c70184f49815e7efbcab5d8908b41",
        },
        Asset {
            name: "tokenizer.json",
            size: 466_247,
            sha256: "be50c3628f2bf5bb5e3a7f17b1f74611b2561a3a27eeab05e5aa30f411572037",
        },
    ],
};

const E5: PinnedModel = PinnedModel {
    id: E5_ID,
    revision: E5_REVISION,
    profile: E5_PROFILE,
    start: ("<s>", 0),
    end: ("</s>", 2),
    query_prefix: "query: ",
    passage_prefix: "passage: ",
    assets: [
        Asset {
            name: "model.safetensors",
            size: 470_641_600,
            sha256: "1a55775f53449dac10a2bcbc312469fac40b96d53198c407081a831f81c98477",
        },
        Asset {
            name: "config.json",
            size: 655,
            sha256: "69137736cab8b8903a07fe8afaafdda25aac55415a12a55d1bffa9f581abf959",
        },
        Asset {
            name: "tokenizer.json",
            size: 17_082_730,
            sha256: "0b44a9d7b51c3c62626640cda0e2c2f70fdacdc25bbbd68038369d14ebdf4c39",
        },
    ],
};

fn unavailable() -> Error {
    Error::domain("MODEL_UNAVAILABLE", "Local embedding model is unavailable")
}

/// Resolve the local model directory without opening files or making network requests.
///
/// # Errors
/// Returns a sanitized configuration failure if no absolute directory can be resolved.
pub fn model_directory() -> Result<PathBuf> {
    let path = match std::env::var_os("MOTHER_MODEL_DIR") {
        Some(value) => PathBuf::from(value),
        None => config::data_directory()
            .map_err(|_| unavailable())?
            .join("models")
            .join("all-MiniLM-L6-v2"),
    };
    if !path.is_absolute() {
        return Err(unavailable());
    }
    Ok(path)
}

fn open_asset(dir: &Path, asset: &Asset) -> Result<File> {
    let path = dir.join(asset.name);
    let metadata = fs::symlink_metadata(&path).map_err(|_| unavailable())?;
    if !metadata.is_file() || metadata.len() != asset.size {
        return Err(unavailable());
    }
    let file = File::open(path).map_err(|_| unavailable())?;
    let metadata = file.metadata().map_err(|_| unavailable())?;
    if !metadata.is_file() || metadata.len() != asset.size {
        return Err(unavailable());
    }
    Ok(file)
}

fn valid_digest(bytes: &[u8], asset: &Asset) -> bool {
    bytes.len() as u64 == asset.size && format!("{:x}", Sha256::digest(bytes)) == asset.sha256
}

fn read_asset(dir: &Path, asset: &Asset) -> Result<Vec<u8>> {
    let file = open_asset(dir, asset)?;
    let mut bytes = Vec::with_capacity(asset.size as usize);
    file.take(asset.size + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| unavailable())?;
    if !valid_digest(&bytes, asset) {
        return Err(unavailable());
    }
    Ok(bytes)
}

fn verify_asset(dir: &Path, asset: &Asset) -> Result<()> {
    let mut reader = open_asset(dir, asset)?.take(asset.size + 1);
    let mut buffer = [0u8; 64 * 1024];
    let mut digest = Sha256::new();
    let mut size = 0u64;
    loop {
        let count = reader.read(&mut buffer).map_err(|_| unavailable())?;
        if count == 0 {
            break;
        }
        size += count as u64;
        digest.update(&buffer[..count]);
    }
    if size != asset.size || format!("{:x}", digest.finalize()) != asset.sha256 {
        return Err(unavailable());
    }
    Ok(())
}

/// Check every installed asset's size and SHA-256 without downloading anything.
///
/// # Errors
/// Returns an error only for a relative directory; absent or corrupt models report `ready: false`.
pub fn status(dir: &Path) -> Result<Value> {
    asset_status(dir, &MINILM)
}

/// Check only the pinned multilingual assets in an explicit local directory.
///
/// # Errors
/// Returns a sanitized error for a relative path. Absent or corrupt assets report `ready: false`.
pub fn e5_status(dir: &Path) -> Result<Value> {
    asset_status(dir, &E5)
}

fn asset_status(dir: &Path, spec: &PinnedModel) -> Result<Value> {
    if !dir.is_absolute() {
        return Err(unavailable());
    }
    let directory_valid = fs::symlink_metadata(dir).is_ok_and(|m| m.is_dir());
    let assets: Vec<Value> = spec.assets.iter().map(|asset| {
        let verified = directory_valid && verify_asset(dir, asset).is_ok();
        json!({"name":asset.name, "verified":verified, "bytes":asset.size, "sha256":asset.sha256})
    }).collect();
    let ready = assets.iter().all(|asset| asset["verified"] == true);
    Ok(
        json!({"model":spec.id, "revision":spec.revision, "profile":spec.profile,
        "dimensions":DIMENSIONS, "ready":ready, "assets":assets}),
    )
}

/// A bounded set of overlapping token windows with explicit omitted coverage.
#[derive(Debug)]
pub(crate) struct PassagePlan {
    pub passages: Vec<Passage>,
    pub partial: bool,
}
/// Byte offsets always reference the original title-newline-content string.
#[derive(Debug)]
pub(crate) struct Passage {
    pub start: usize,
    pub end: usize,
    token_ids: Vec<u32>,
}

pub(crate) struct LocalEmbedder {
    model: BertModel,
    tokenizer: Tokenizer,
    spec: &'static PinnedModel,
    frame: PassageFrame,
}
impl std::fmt::Debug for LocalEmbedder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LocalEmbedder")
            .field("model", &self.spec.id)
            .finish_non_exhaustive()
    }
}
impl LocalEmbedder {
    pub(crate) fn load(dir: &Path) -> Result<Self> {
        Self::load_pinned(dir, &MINILM)
    }

    pub(crate) fn load_e5(dir: &Path) -> Result<Self> {
        Self::load_pinned(dir, &E5)
    }

    pub(crate) fn profile(&self) -> EmbeddingProfile {
        self.spec.profile()
    }

    fn load_pinned(dir: &Path, spec: &'static PinnedModel) -> Result<Self> {
        if !dir.is_absolute() {
            return Err(unavailable());
        }
        let metadata = fs::symlink_metadata(dir).map_err(|_| unavailable())?;
        if !metadata.is_dir() {
            return Err(unavailable());
        }
        // Parse and load the exact verified bytes, never reopen them after validation.
        let config_bytes = read_asset(dir, &spec.assets[1])?;
        let tokenizer_bytes = read_asset(dir, &spec.assets[2])?;
        let weights = read_asset(dir, &spec.assets[0])?;
        let config: Config = serde_json::from_slice(&config_bytes).map_err(|_| unavailable())?;
        if config.hidden_size != DIMENSIONS || config.max_position_embeddings < MAX_QUERY_TOKENS {
            return Err(unavailable());
        }
        let mut tokenizer = Tokenizer::from_bytes(&tokenizer_bytes).map_err(|_| unavailable())?;
        tokenizer.with_padding(None);
        tokenizer.with_truncation(None).map_err(|_| unavailable())?;
        let frame = PassageFrame::new(&tokenizer, spec)?;
        let vb = VarBuilder::from_buffered_safetensors(weights, DType::F32, &Device::Cpu)
            .map_err(|_| unavailable())?;
        let model = BertModel::load(vb, &config).map_err(|_| unavailable())?;
        Ok(Self {
            model,
            tokenizer,
            spec,
            frame,
        })
    }

    pub(crate) fn query(&self, text: &str) -> Result<Vec<f32>> {
        if text.len() > MAX_TEXT_BYTES - self.spec.query_prefix.len() || text.trim().is_empty() {
            return Err(unavailable());
        }
        let prompted;
        let text = if self.spec.query_prefix.is_empty() {
            text
        } else {
            prompted = format!("{}{text}", self.spec.query_prefix);
            &prompted
        };
        let encoding = self
            .tokenizer
            .encode(text, true)
            .map_err(|_| unavailable())?;
        let ids = encoding.get_ids();
        if ids.len() <= self.frame.query_overhead || ids.len() > MAX_QUERY_TOKENS {
            return Err(unavailable());
        }
        self.encode(ids)
    }

    pub(crate) fn passages(&self, text: &str) -> Result<PassagePlan> {
        if text.len() > MAX_TEXT_BYTES {
            return Err(unavailable());
        }
        let encoding = self
            .tokenizer
            .encode(text, false)
            .map_err(|_| unavailable())?;
        plan_passages(
            text,
            encoding.get_ids(),
            encoding.get_offsets(),
            &self.frame,
        )
    }

    pub(crate) fn embed(&self, passage: &Passage) -> Result<Vec<f32>> {
        if !passage.token_ids.starts_with(&self.frame.start)
            || passage.token_ids.last() != Some(&self.frame.end)
        {
            return Err(unavailable());
        }
        self.encode(&passage.token_ids)
    }

    fn encode(&self, ids: &[u32]) -> Result<Vec<f32>> {
        if ids.is_empty() || ids.len() > MAX_QUERY_TOKENS {
            return Err(unavailable());
        }
        let forward = || -> candle_core::Result<Vec<f32>> {
            let input = Tensor::new(ids, &Device::Cpu)?.unsqueeze(0)?;
            let types = input.zeros_like()?;
            // Windows are unpadded, so every token participates in attention and pooling.
            let mask = input.ones_like()?;
            let hidden = self.model.forward(&input, &types, Some(&mask))?;
            let pooling_mask = mask.to_dtype(DType::F32)?.unsqueeze(2)?;
            let sums = hidden.broadcast_mul(&pooling_mask)?.sum(1)?;
            let pooled = sums.broadcast_div(&pooling_mask.sum(1)?)?;
            pooled.squeeze(0)?.to_vec1::<f32>()
        };
        normalize(forward().map_err(|_| unavailable())?)
    }
}

fn normalize(mut values: Vec<f32>) -> Result<Vec<f32>> {
    if values.len() != DIMENSIONS || values.iter().any(|v| !v.is_finite()) {
        return Err(unavailable());
    }
    let norm = values
        .iter()
        .map(|&v| f64::from(v).powi(2))
        .sum::<f64>()
        .sqrt();
    if !norm.is_finite() || norm <= 1e-12 {
        return Err(unavailable());
    }
    for value in &mut values {
        *value = (f64::from(*value) / norm) as f32;
    }
    let normalized_norm = values.iter().map(|&v| f64::from(v).powi(2)).sum::<f64>();
    if !normalized_norm.is_finite() || (normalized_norm - 1.0).abs() > 1e-5 {
        return Err(unavailable());
    }
    Ok(values)
}

// Tokenize the unmodified source once. Add prompt tokens only after choosing
// each span so offsets always refer to the original text, including mid-word windows.
struct PassageFrame {
    start: Vec<u32>,
    end: u32,
    query_overhead: usize,
}

impl PassageFrame {
    fn new(tokenizer: &Tokenizer, spec: &PinnedModel) -> Result<Self> {
        if tokenizer.token_to_id(spec.start.0) != Some(spec.start.1)
            || tokenizer.token_to_id(spec.end.0) != Some(spec.end.1)
        {
            return Err(unavailable());
        }
        let mut start = vec![spec.start.1];
        let mut query_overhead = 2;
        if !spec.passage_prefix.is_empty() {
            let prefix = tokenizer
                .encode(spec.passage_prefix.trim_end(), false)
                .map_err(|_| unavailable())?;
            start.extend_from_slice(prefix.get_ids());
            query_overhead = tokenizer
                .encode(spec.query_prefix.trim_end(), true)
                .map_err(|_| unavailable())?
                .len();
            if start.len() == 1
                || query_overhead <= 2
                || start.len() + WINDOW_TOKENS + 1 > MAX_QUERY_TOKENS
            {
                return Err(unavailable());
            }
        }
        Ok(Self {
            start,
            end: spec.end.1,
            query_overhead,
        })
    }

    fn wrap(&self, content: &[u32]) -> Vec<u32> {
        let mut ids = Vec::with_capacity(self.start.len() + content.len() + 1);
        ids.extend_from_slice(&self.start);
        ids.extend_from_slice(content);
        ids.push(self.end);
        ids
    }
}

// Duplicate token sequences carry identical model input, so keep their first provenance.
// Returning false means a distinct candidate could not fit the inference budget.
fn append_passage(
    text: &str,
    ids: &[u32],
    offsets: &[(usize, usize)],
    tokens: std::ops::Range<usize>,
    passages: &mut Vec<Passage>,
    frame: &PassageFrame,
) -> Result<bool> {
    let content_ids = &ids[tokens.clone()];
    if passages.iter().any(|passage| {
        passage.token_ids[frame.start.len()..passage.token_ids.len() - 1] == *content_ids
    }) {
        return Ok(true);
    }
    if passages.len() == MAX_WINDOWS {
        return Ok(false);
    }
    let start = offsets[tokens.start].0;
    let end = offsets[tokens.end - 1].1;
    if start >= end || text.get(start..end).is_none() {
        return Err(unavailable());
    }
    passages.push(Passage {
        start,
        end,
        token_ids: frame.wrap(content_ids),
    });
    Ok(true)
}

// Deterministic sentence-like boundaries, not a language-specific parser. Whole-record
// windows remain authoritative for coverage when punctuation is absent or ambiguous.
fn sentence_ranges(text: &str, offsets: &[(usize, usize)]) -> Vec<std::ops::Range<usize>> {
    let mut ranges = Vec::new();
    let mut start_byte = 0;
    for end_byte in text
        .char_indices()
        .filter(|(_, c)| matches!(c, '.' | '!' | '?' | '\n' | '\r' | '。' | '！' | '？'))
        .map(|(index, c)| index + c.len_utf8())
        .chain(std::iter::once(text.len()))
    {
        let start = offsets.partition_point(|&(_, end)| end <= start_byte);
        let end = offsets.partition_point(|&(start, _)| start < end_byte);
        if start < end {
            ranges.push(start..end);
        }
        start_byte = end_byte;
    }
    ranges
}

fn plan_passages(
    text: &str,
    ids: &[u32],
    offsets: &[(usize, usize)],
    frame: &PassageFrame,
) -> Result<PassagePlan> {
    if ids.len() != offsets.len() {
        return Err(unavailable());
    }
    let mut passages = Vec::new();
    let mut start_token = 0;
    let mut covered = 0;
    // Scan past duplicate windows even when all slots are occupied: repeated content
    // has already been represented and must not hide a later unique clause.
    while start_token < ids.len() {
        let end_token = (start_token + WINDOW_TOKENS).min(ids.len());
        if !append_passage(
            text,
            ids,
            offsets,
            start_token..end_token,
            &mut passages,
            frame,
        )? {
            break;
        }
        covered = end_token;
        if end_token == ids.len() {
            break;
        }
        start_token = end_token - WINDOW_OVERLAP;
    }
    let partial = covered < ids.len();
    // Short passages reduce dilution by unrelated surrounding text. Adjacent pairs
    // preserve relations split over sentence boundaries, using the same original tokens.
    if passages.len() < MAX_WINDOWS {
        let sentences = sentence_ranges(text, offsets);
        for (index, sentence) in sentences.iter().enumerate() {
            if sentence.len() <= MAX_SENTENCE_TOKENS {
                append_passage(text, ids, offsets, sentence.clone(), &mut passages, frame)?;
            }
            if index > 0 {
                let pair = sentences[index - 1].start..sentence.end;
                if pair.len() <= WINDOW_TOKENS {
                    append_passage(text, ids, offsets, pair, &mut passages, frame)?;
                }
            }
            if passages.len() == MAX_WINDOWS {
                break;
            }
        }
    }
    Ok(PassagePlan { passages, partial })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn minilm_frame() -> PassageFrame {
        PassageFrame {
            start: vec![CLS_TOKEN],
            end: SEP_TOKEN,
            query_overhead: 2,
        }
    }

    #[test]
    fn e5_has_an_independent_pinned_embedding_space() {
        let original = profile();
        assert_eq!(
            original.fingerprint(),
            "24de721ee2bec165e7c7acb5862e2135b7951d8010b9d286f81ff050736cec6f"
        );
        let multilingual = e5_profile();
        assert_eq!(multilingual.model, format!("{E5_ID}@{E5_REVISION}"));
        assert_eq!(multilingual.profile, E5_PROFILE);
        assert_eq!(original.dimensions, multilingual.dimensions);
        assert_ne!(original.fingerprint(), multilingual.fingerprint());
        assert_eq!(
            (E5.query_prefix, E5.passage_prefix),
            ("query: ", "passage: ")
        );
        assert_eq!((MINILM.query_prefix, MINILM.passage_prefix), ("", ""));
    }

    #[test]
    fn e5_rejects_bad_assets_without_leaking_paths_or_trying_minilm() {
        let root = tempfile::tempdir().expect("synthetic E5 directory");
        let dir = root.path().join("private-e5-path");
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("config.json"), [b'x'; 655]).unwrap();
        let status = e5_status(&dir).unwrap();
        assert_eq!(status["model"], E5_ID);
        assert_eq!(status["profile"], E5_PROFILE);
        assert_eq!(status["revision"], E5_REVISION);
        assert_eq!(status["ready"], false);
        assert_eq!(status["assets"][1]["verified"], false);
        assert!(!status.to_string().contains("private-e5-path"));
        for path in [dir.as_path(), Path::new("private-e5-path")] {
            let err = LocalEmbedder::load_e5(path).expect_err("bad E5 assets");
            assert_eq!(err.code(), "MODEL_UNAVAILABLE");
            assert!(!err.to_string().contains("private-e5-path"));
        }
        assert!(e5_status(Path::new("relative")).is_err());
    }

    #[test]
    fn passage_prompt_preserves_original_offsets_and_deduplicates_raw_spans() {
        let frame = PassageFrame {
            start: vec![0, 47, 99],
            end: 2,
            query_overhead: 4,
        };
        let text = "東京\n東京";
        let plan = plan_passages(text, &[8, 8], &[(0, 6), (7, 13)], &frame).unwrap();
        assert_eq!(plan.passages.len(), 2);
        assert_eq!(plan.passages[0].token_ids, [0, 47, 99, 8, 8, 2]);
        let first = &plan.passages[1];
        assert_eq!(&text[first.start..first.end], "東京");
        assert_eq!(first.start, 0);
        assert_eq!(first.token_ids, [0, 47, 99, 8, 2]);
        assert!(frame.wrap(&[8; WINDOW_TOKENS]).len() <= MAX_QUERY_TOKENS);
    }

    #[test]
    fn unavailable_model_is_sanitized_and_status_is_offline() {
        let root = tempfile::tempdir().expect("create synthetic model directory");
        let missing = root.path().join("private-path-must-not-escape");
        let error = LocalEmbedder::load(&missing).expect_err("missing assets must not load");
        assert_eq!(error.code(), "MODEL_UNAVAILABLE");
        assert!(!error.to_string().contains("private-path"));
        assert_eq!(status(&missing).expect("offline status")["ready"], false);
        fs::create_dir(&missing).expect("create corrupt model directory");
        fs::write(missing.join("config.json"), b"{}").expect("write synthetic corrupt asset");
        assert!(LocalEmbedder::load(&missing).is_err());
        assert_eq!(status(&missing).expect("corrupt status")["ready"], false);
        assert_eq!(
            fs::read(missing.join("config.json")).expect("preserved asset"),
            b"{}"
        );
    }

    #[test]
    fn digest_validation_rejects_same_length_corruption_and_extra_bytes() {
        let root = tempfile::tempdir().expect("create synthetic assets");
        let bytes = b"abc";
        let asset = Asset {
            name: "fixture",
            size: 3,
            sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
        };
        fs::write(root.path().join(asset.name), bytes).expect("write valid fixture");
        assert!(verify_asset(root.path(), &asset).is_ok());
        assert_eq!(
            read_asset(root.path(), &asset).expect("verified bytes"),
            bytes
        );
        fs::write(root.path().join(asset.name), b"abd").expect("write corrupt fixture");
        assert!(verify_asset(root.path(), &asset).is_err());
        assert!(read_asset(root.path(), &asset).is_err());
        fs::write(root.path().join(asset.name), b"abcd").expect("write oversized fixture");
        assert!(verify_asset(root.path(), &asset).is_err());
    }

    fn synthetic_plan(tokens: usize) -> PassagePlan {
        let text = "x ".repeat(tokens);
        let ids: Vec<_> = (0..tokens).map(|i| 1000 + i as u32).collect();
        let offsets: Vec<_> = (0..tokens).map(|i| (2 * i, 2 * i + 1)).collect();
        plan_passages(&text, &ids, &offsets, &minilm_frame())
            .expect("valid synthetic token offsets")
    }

    #[test]
    fn windows_cover_tail_overlap_and_explicitly_report_the_cap() {
        let plan = synthetic_plan(350);
        assert!(!plan.partial);
        assert_eq!(plan.passages.len(), 2);
        assert_eq!(plan.passages[0].start, 0);
        assert_eq!(plan.passages[0].end, 383);
        assert_eq!(plan.passages[1].start, 320);
        assert_eq!(plan.passages[1].end, 699);
        assert_eq!(plan.passages[0].token_ids.len(), 194);
        assert_eq!(plan.passages[0].token_ids.first(), Some(&CLS_TOKEN));
        assert_eq!(plan.passages[0].token_ids.last(), Some(&SEP_TOKEN));
        let full = synthetic_plan(5152);
        assert_eq!(full.passages.len(), 32);
        assert!(!full.partial);
        let partial = synthetic_plan(5153);
        assert_eq!(partial.passages.len(), 32);
        assert!(partial.partial);
        assert_eq!(partial.passages.last().expect("last window").end, 10303);
        assert!(synthetic_plan(0).passages.is_empty());
    }

    fn fixture_tokens(text: &str) -> (Vec<u32>, Vec<(usize, usize)>) {
        let mut vocabulary = std::collections::HashMap::new();
        let mut ids = Vec::new();
        let mut offsets = Vec::new();
        let mut cursor = 0;
        for word in text.split_whitespace() {
            let start = cursor + text[cursor..].find(word).expect("fixture word exists");
            let end = start + word.len();
            let next = vocabulary.len() as u32 + 1000;
            ids.push(*vocabulary.entry(word).or_insert(next));
            offsets.push((start, end));
            cursor = end;
        }
        (ids, offsets)
    }

    #[test]
    fn repeated_prefix_keeps_late_sentence_and_adjacent_pair() {
        let prefix = "Garden paths are lined with flowering plants and carefully watered soil. "
            .repeat(1000);
        let first = "Membership may be terminated at any time by sending written notice to the service provider.";
        let second = "Further monthly fees then cease.";
        let text = format!("Service notes\n{prefix}\n{first} {second}");
        let (ids, offsets) = fixture_tokens(&text);
        let plan = plan_passages(&text, &ids, &offsets, &minilm_frame())
            .expect("bounded multiresolution passages");
        assert!(
            !plan.partial,
            "repeated raw windows must not exhaust the coverage budget"
        );
        assert!(plan.passages.len() <= MAX_WINDOWS);
        assert!(
            plan.passages.iter().any(|p| &text[p.start..p.end] == first),
            "late sentence must receive a focused embedding"
        );
        let pair = format!("{first} {second}");
        assert!(
            plan.passages.iter().any(|p| text[p.start..p.end] == pair),
            "late adjacent pair must preserve the relationship between sentences"
        );
        let unique: std::collections::HashSet<_> = plan
            .passages
            .iter()
            .map(|p| p.token_ids.as_slice())
            .collect();
        assert_eq!(
            unique.len(),
            plan.passages.len(),
            "identical model inputs must not waste inference slots"
        );
    }

    #[test]
    fn sentence_enrichment_and_unique_raw_windows_share_one_total_cap() {
        let text: String = (0..1000).map(|i| format!("Item{i} ends. ")).collect();
        let (ids, offsets) = fixture_tokens(&text);
        let plan = plan_passages(&text, &ids, &offsets, &minilm_frame())
            .expect("bounded sentence enrichment");
        assert_eq!(plan.passages.len(), MAX_WINDOWS);
        assert!(
            !plan.partial,
            "raw windows cover the full text even when enrichment is capped"
        );
        let long_single_sentence = synthetic_plan(6000);
        assert_eq!(long_single_sentence.passages.len(), MAX_WINDOWS);
        assert!(
            long_single_sentence.partial,
            "unique raw content beyond the cap must remain explicit"
        );
    }

    #[test]
    fn byte_offsets_preserve_original_unicode_text() {
        let text = "Title\ncafé 東京🙂";
        let start = text.find("café").expect("synthetic token");
        let plan = plan_passages(
            text,
            &[1000, 1001],
            &[(start, start + 5), (start + 6, text.len())],
            &minilm_frame(),
        )
        .expect("original byte offsets");
        assert_eq!(
            &text[plan.passages[0].start..plan.passages[0].end],
            "café 東京🙂"
        );
        assert!(plan_passages("🙂", &[1], &[(1, 4)], &minilm_frame()).is_err());
        assert!(plan_passages("x", &[1], &[], &minilm_frame()).is_err());
    }

    #[test]
    fn normalization_rejects_bad_vectors_and_produces_unit_length() {
        for invalid in [
            vec![0.; DIMENSIONS],
            vec![f32::NAN; DIMENSIONS],
            vec![f32::INFINITY; DIMENSIONS],
            vec![1.; DIMENSIONS - 1],
        ] {
            assert!(normalize(invalid).is_err());
        }
        let normalized = normalize(vec![2.; DIMENSIONS]).expect("finite nonzero embedding");
        let norm: f32 = normalized.iter().map(|v| v * v).sum();
        assert!((norm - 1.).abs() < 1e-5);
    }
}
