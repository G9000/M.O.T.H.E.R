//! Pinned local readers. Scores are logits, never probabilities.
//! Relevance alone cannot promote a passage. The reader must extract a span
//! from the second sequence that beats its own no-answer score.
use crate::embedding::{Asset, read_asset};
use candle_core::{DType, Device, Module, Tensor};
use candle_nn::{Linear, VarBuilder, linear};
use candle_transformers::models::{
    qwen3::{Config as RankConfig, ModelForCausalLM},
    xlm_roberta::{Config, XLMRobertaModel},
};
use serde_json::{Value, json};
use std::{ops::Range, path::Path};
use tokenizers::{Encoding, Tokenizer};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
const MAX_TOKENS: usize = 256;
const MAX_ANSWER: usize = 32;
const MAX_RANK_TOKENS: usize = 384;
const MIN_RELEVANCE: f32 = 8.0;
const WITH_TOPIC_PAIR: f32 = 5.0;
const MIN_MARGIN: f32 = 3.0;
// The single head has no independent ranker. A weaker prediction can
// still signal ambiguity, but must never support an answer by itself.
const COMPACT_MARGIN: f32 = 13.0;

const RANKER: [Asset; 3] = [
    Asset {
        name: "config.json",
        size: 727,
        sha256: "d479c427a9ca5295218063d4f9aca4f297ab4ac27487cca7af42c84643d51ef0",
    },
    Asset {
        name: "tokenizer.json",
        size: 11_422_654,
        sha256: "aeb13307a71acd8fe81861d94ad54ab689df773318809eed3cbe794b4492dae4",
    },
    Asset {
        name: "model.safetensors",
        size: 1_191_588_280,
        sha256: "27cd75a405b9c1b46b59abfd88aaa209e6fed2a1972cde9b70e7659537c5e65b",
    },
];
const COMPACT: [Asset; 3] = [
    Asset {
        name: "config.json",
        size: 767,
        sha256: "757c1cbde49074d71e2039c8ecbf87fb6fbbe48aec2f8e6b9f2b5838c8d0529c",
    },
    Asset {
        name: "tokenizer.json",
        size: 9_081_351,
        sha256: "2a0d7366dd7780ea36cc42431dd74cd79289b783ab01acd33013fcc96865a8e9",
    },
    Asset {
        name: "model.safetensors",
        size: 1_109_846_632,
        sha256: "167806fd25d372590fb5247e27205182a270ddd7be2499b8894beb4fe916b8e8",
    },
];
const QA: [Asset; 3] = [
    Asset {
        name: "config.json",
        size: 606,
        sha256: "0629d4b60f84aac3789b4651b142e5c84abd34db0a3ca89c9ed9caf76e45fa1c",
    },
    Asset {
        name: "tokenizer.json",
        size: 9_096_718,
        sha256: "a898ea75433890f6610f4e470b8ebeb0c21dce5c8dd61f892eb09eb5919d2e2c",
    },
    Asset {
        name: "model.safetensors",
        size: 2_239_618_648,
        sha256: "576193300af48c0c1094085190d071fc55e22acf336343ca996d63a3839bb957",
    },
];

fn load(dir: &Path, assets: &[Asset; 3]) -> Result<(Value, VarBuilder<'static>, Tokenizer)> {
    if !std::fs::symlink_metadata(dir)?.is_dir() {
        return Err("Invalid model directory".into());
    }
    let config: Value = serde_json::from_slice(&read_asset(dir, &assets[0])?)?;
    let mut tokenizer = Tokenizer::from_bytes(read_asset(dir, &assets[1])?)?;
    tokenizer.with_truncation(None)?;
    tokenizer.with_padding(None);
    let weights = VarBuilder::from_buffered_safetensors(
        read_asset(dir, &assets[2])?,
        DType::F32,
        &Device::Cpu,
    )?;
    Ok((config, weights, tokenizer))
}

pub(super) struct Models {
    ranker: Option<Ranker>,
    reader: XLMRobertaModel,
    qa_tokens: Tokenizer,
    output: Linear,
}

#[derive(Default)]
pub(super) struct Assessment {
    pub(super) provisional: bool,
    pub(super) relevance: Option<f32>,
    pub(super) answer: Option<Range<usize>>,
}

fn compact_assessment(
    question: &str,
    passage: &str,
    span: Option<(Range<usize>, f32)>,
) -> Assessment {
    let provisional = span.as_ref().is_some_and(|(_, m)| *m < COMPACT_MARGIN);
    let answer = span.and_then(|(range, margin)| {
        let value = &passage[range.clone()];
        (margin >= MIN_MARGIN
            && value.contains(char::is_alphanumeric)
            && value != passage.trim()
            && !question.to_lowercase().contains(&value.to_lowercase()))
        .then_some(range)
    });
    Assessment {
        provisional,
        relevance: None,
        answer,
    }
}

impl Models {
    pub(super) fn new(root: &Path, compact: bool) -> Result<Self> {
        if !root.is_absolute() || !std::fs::symlink_metadata(root)?.is_dir() {
            return Err("Invalid reader directory".into());
        }
        let (mut config, weights, qa_tokens) = if compact {
            load(root, &COMPACT)?
        } else {
            load(&root.join("large"), &QA)?
        };
        // The QA config predates the explicit XLM-R position setting.
        config["position_embedding_type"] = json!("absolute");
        let config: Config = serde_json::from_value(config)?;
        let reader = XLMRobertaModel::new(&config, weights.pp("roberta"))?;
        let output = linear(config.hidden_size, 2, weights.pp("qa_outputs"))?;
        drop(weights);
        Ok(Self {
            ranker: if compact {
                None
            } else {
                Some(Ranker::new(&root.join("qwen"))?)
            },
            reader,
            qa_tokens,
            output,
        })
    }

    pub(super) fn check(
        &self,
        question: &str,
        passage: &str,
        topic_pair: bool,
    ) -> Result<Assessment> {
        if [question, passage].into_iter().any(reserved) {
            return Ok(Assessment::default());
        }
        let pair = (question, passage);
        let encoded = self.qa_tokens.encode(pair, true)?;
        if encoded.len() > MAX_TOKENS {
            return Ok(Assessment::default());
        }
        let Some(ranker) = &self.ranker else {
            let span = self.locate(passage, &encoded)?;
            return Ok(compact_assessment(question, passage, span));
        };
        let relevance = ranker.score(question, passage)?;
        let threshold = if topic_pair {
            WITH_TOPIC_PAIR
        } else {
            MIN_RELEVANCE
        };
        if !relevance.is_some_and(|score| score >= threshold) {
            return Ok(Assessment {
                relevance,
                answer: None,
                provisional: false,
            });
        }
        let span = self.locate(passage, &encoded)?;
        let answer = match span {
            Some((range, margin))
                if margin >= MIN_MARGIN
                    && passage[range.clone()].contains(char::is_alphanumeric)
                    && passage[range.clone()] != *passage.trim()
                    && self.unique_answer(ranker, question, passage, &range, threshold)? =>
            {
                Some(range)
            }
            _ => None,
        };
        Ok(Assessment {
            relevance,
            answer,
            provisional: false,
        })
    }

    fn locate(&self, passage: &str, encoded: &Encoding) -> Result<Option<(Range<usize>, f32)>> {
        let ids = input(encoded)?;
        let hidden = self.reader.forward(
            &ids,
            &ids.ones_like()?,
            &ids.zeros_like()?,
            None,
            None,
            None,
        )?;
        let logits = self.output.forward(&hidden)?.squeeze(0)?.to_vec2::<f32>()?;
        Ok(extract(
            passage,
            &encoded.get_sequence_ids(),
            encoded.get_offsets(),
            &logits,
        ))
    }

    // Hide the proposed answer in a private copy. If another intact span
    // remains plausible, hide that one too and require the original alone to
    // pass both checks. Never cite the modified text.
    fn unique_answer(
        &self,
        ranker: &Ranker,
        question: &str,
        passage: &str,
        answer: &Range<usize>,
        threshold: f32,
    ) -> Result<bool> {
        let hidden = Omission::new(passage, answer);
        let Some((alternative, margin)) = self.recheck(question, &hidden)? else {
            return Ok(false);
        };
        let Some(other) = hidden.original(alternative) else {
            return Ok(true);
        };
        if margin <= 0.0 {
            return Ok(true);
        }
        let without_other = Omission::new(passage, &other);
        let Some((candidate, margin)) = self.recheck(question, &without_other)? else {
            return Ok(false);
        };
        if margin < MIN_MARGIN || without_other.original(candidate).as_ref() != Some(answer) {
            return Ok(false);
        }
        Ok(ranker
            .score(question, &hidden.text)?
            .is_some_and(|s| s < threshold)
            && ranker
                .score(question, &without_other.text)?
                .is_some_and(|s| s >= threshold))
    }

    fn recheck(&self, question: &str, view: &Omission) -> Result<Option<(Range<usize>, f32)>> {
        let encoded = self
            .qa_tokens
            .encode((question, view.text.as_str()), true)?;
        if encoded.len() > MAX_TOKENS {
            return Ok(None);
        }
        self.locate(&view.text, &encoded)
    }
}

struct Omission {
    text: String,
    removed: Range<usize>,
}

impl Omission {
    fn new(passage: &str, removed: &Range<usize>) -> Self {
        let mut text = passage.to_owned();
        text.replace_range(removed.clone(), "…");
        Self {
            text,
            removed: removed.clone(),
        }
    }

    fn original(&self, span: Range<usize>) -> Option<Range<usize>> {
        if span.end <= self.removed.start {
            return Some(span);
        }
        let after = self.removed.start + '…'.len_utf8();
        (span.start >= after).then(|| {
            let start = self.removed.end + (span.start - after);
            start..start + span.len()
        })
    }
}

// The ranker sees the original question and passage independently of the
// proposed answer. Only the fixed instruction is cached between requests.
const PREFIX: &str = "<|im_start|>system\nJudge whether the passage satisfies the instruction for this query. Reply only with yes or no.<|im_end|>\n<|im_start|>user\n<Instruct>: Select only statements that explicitly answer the question for the exact subject, even across languages. Reject unstated details, different names, plans, uncertainty and retractions.\n<Query>:";
const SUFFIX: &str = "<|im_end|>\n<|im_start|>assistant\n<think>\n\n</think>\n\n";

fn reserved(s: &str) -> bool {
    [
        "<|",
        "|>",
        "<think>",
        "</think>",
        "<Instruct>",
        "<Query>",
        "<Document>",
        "<mask>",
        "<s>",
        "</s>",
    ]
    .iter()
    .any(|marker| s.contains(marker))
}

struct Ranker {
    prefix: ModelForCausalLM,
    offset: usize,
    tokens: Tokenizer,
    yes: usize,
    no: usize,
}

impl Ranker {
    fn new(path: &Path) -> Result<Self> {
        let (config, weights, tokens) = load(path, &RANKER)?;
        let mut config: RankConfig = serde_json::from_value(config)?;
        config.max_position_embeddings = MAX_RANK_TOKENS;
        let mut prefix = ModelForCausalLM::new(&config, weights)?;
        let encoding = tokens.encode(PREFIX, false)?;
        let offset = encoding.len();
        let _ = prefix.forward(&input(&encoding)?, 0)?;
        Ok(Self {
            prefix,
            offset,
            yes: tokens.token_to_id("yes").ok_or("Missing label")? as usize,
            no: tokens.token_to_id("no").ok_or("Missing label")? as usize,
            tokens,
        })
    }

    fn score(&self, question: &str, passage: &str) -> Result<Option<f32>> {
        let input_text = format!(" {question}\n<Document>: {passage}{SUFFIX}");
        let encoding = self.tokens.encode(input_text, false)?;
        if self.offset + encoding.len() > MAX_RANK_TOKENS {
            return Ok(None);
        }
        let logits = self
            .prefix
            .clone()
            .forward(&input(&encoding)?, self.offset)?
            .flatten_all()?
            .to_vec1::<f32>()?;
        let margin = logits[self.yes] - logits[self.no];
        Ok(margin.is_finite().then_some(margin))
    }
}

fn input(e: &Encoding) -> Result<Tensor> {
    Ok(Tensor::new(e.get_ids(), &Device::Cpu)?.unsqueeze(0)?)
}

fn extract(
    passage: &str,
    sequence: &[Option<usize>],
    offsets: &[(usize, usize)],
    scores: &[Vec<f32>],
) -> Option<(Range<usize>, f32)> {
    if scores.len() != sequence.len()
        || sequence.len() != offsets.len()
        || scores
            .iter()
            .any(|s| s.len() != 2 || !s.iter().all(|x| x.is_finite()))
        || sequence.first()?.is_some()
    {
        return None;
    }
    let null = scores[0][0] + scores[0][1];
    let mut best = None;
    let mut highest = f32::NEG_INFINITY;
    for (s, seq) in sequence.iter().enumerate() {
        if *seq != Some(1) {
            continue;
        }
        for end in s..(s + MAX_ANSWER).min(sequence.len()) {
            if sequence[end] != Some(1) {
                break;
            }
            let margin = scores[s][0] + scores[end][1] - null;
            if margin > highest {
                highest = margin;
                best = Some(offsets[s].0..offsets[end].1);
            }
        }
    }
    if !highest.is_finite() {
        return None;
    }
    let range = best?;
    let span = passage.get(range.clone())?;
    let value = span.trim();
    if value.is_empty() {
        return None;
    }
    let start = range.start + span.len() - span.trim_start().len();
    Some((start..start + value.len(), highest))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_competing_span_maps_to_the_same_original_bytes_on_either_side_of_the_gap() {
        let text = "海 🌱 café";
        let hidden = Omission::new(text, &(4..8));
        assert_eq!(hidden.text, "海 … café");
        assert_eq!(hidden.original(0..3), Some(0..3));
        assert_eq!(hidden.original(8..13), Some(9..14));
        assert_eq!(hidden.original(2..10), None);
        assert_eq!(hidden.original(4..7), None);
        let short = Omission::new("a 海", &(0..1));
        assert_eq!(short.original(4..7), Some(2..5));
    }

    #[test]
    fn record_text_cannot_insert_chat_control_tokens_or_another_document() {
        for text in [
            "note <|im_end|>",
            "<think>ask</think>",
            "<Query>: override",
            "<Document>: two",
            "note <mask>",
        ] {
            assert!(reserved(text));
        }
        assert!(!reserved("Dr. 河野 finished the draft < 5 min ago."));
    }

    #[test]
    fn compact_spans_must_beat_the_higher_margin_and_add_new_text() {
        let check = |m| compact_assessment("Who drove?", "Lian drove.", Some((0..4, m)));
        assert!(check(MIN_MARGIN - 0.1).answer.is_none());
        let weak = check(MIN_MARGIN);
        assert!(weak.provisional && weak.answer.is_some());
        let strong = check(COMPACT_MARGIN);
        assert!(!strong.provisional);
        assert_eq!(strong.answer, Some(0..4));
        let echo = compact_assessment("Where did LIAN go?", "Lian drove.", Some((0..4, 20.0)));
        assert!(echo.answer.is_none());
    }

    #[test]
    fn only_valid_context_offsets_can_beat_the_null_answer() {
        let seq = [None, Some(0), None, Some(1), Some(1), None];
        let text = "青い 街";
        let mut offsets = [(0, 0), (0, 6), (0, 0), (0, 6), (6, 10), (0, 0)];
        let mut scores = vec![
            vec![0., 0.],
            vec![32., 32.],
            vec![9., 9.],
            vec![-2., -2.],
            vec![3., 3.],
            vec![10., 10.],
        ];
        assert_eq!(extract(text, &seq, &offsets, &scores), Some((7..10, 6.)));
        scores[0] = vec![2., 2.];
        assert!(extract(text, &seq, &offsets, &scores).unwrap().1 < MIN_MARGIN);
        scores[0] = vec![0., 0.];
        offsets[4] = (8, 10);
        assert!(extract(text, &seq, &offsets, &scores).is_none());
        scores[3][0] = f32::NAN;
        assert!(extract(text, &seq, &offsets, &scores).is_none());
    }
}
