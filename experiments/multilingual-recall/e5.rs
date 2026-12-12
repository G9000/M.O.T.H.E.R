// Included beside the private encoder in a scratch copy of src/embedding.rs.
// Delegate both model paths to the pinned loader under test.
pub struct ProbeEncoder(LocalEmbedder);

impl ProbeEncoder {
    pub fn load(path: &Path, e5: bool) -> Result<Self> {
        if e5 {
            let model = LocalEmbedder::load_e5(path)?;
            for sample in ["Synthetic note.", "双语搜索", "日本語", "Hola mundo"] {
                let full = model
                    .tokenizer
                    .encode(format!("passage: {sample}"), true)
                    .map_err(|_| unavailable())?;
                let plan = model.passages(sample)?;
                if plan.passages.first().is_none_or(|p| {
                    p.token_ids != full.get_ids() || sample.get(p.start..p.end) != Some(sample)
                }) {
                    return Err(unavailable());
                }
            }
            Ok(Self(model))
        } else {
            LocalEmbedder::load(path).map(Self)
        }
    }

    pub fn query_vector(&self, query: &str) -> Result<Vec<f32>> {
        self.0.query(query)
    }

    pub fn vectors(&self, text: &str) -> Result<(Vec<Vec<f32>>, bool)> {
        let plan = self.0.passages(text)?;
        let vectors = plan
            .passages
            .iter()
            .map(|p| self.0.embed(p))
            .collect::<Result<_>>()?;
        Ok((vectors, plan.partial))
    }
}
