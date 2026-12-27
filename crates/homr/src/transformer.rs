//! Stage 6 (homr `transformer/*`): encoder on the staff strip, greedy
//! decoder with KV cache, tokens to homr's symbol strings.
//!
//! Ports `staff2score.py` (`Staff2Score.predict`, `ConvertToArray`),
//! `encoder_inference.py`, `decoder_inference.py` (`ScoreDecoder.generate`)
//! and `vocabulary.py` ([`vocabulary`]).
pub mod vocabulary;

use std::borrow::Cow;
use std::rc::Rc;

use ort::session::SessionInputValue;
use ort::value::{DynValue, Tensor};

use crate::models::model_err;
use crate::{Error, Gray, Models, Symbol};
pub use vocabulary::{EncodedSymbol, Vocabulary};

/// homr `Config`: strip size the encoder expects.
pub const MAX_HEIGHT: usize = 256;
pub const MAX_WIDTH: usize = 1280;
/// homr `Config.max_seq_len`.
pub const MAX_SEQ_LEN: usize = 608;
const BOS_TOKEN: i64 = 1;
pub(crate) const EOS_TOKEN: usize = 2;
const NONOTE_TOKEN: i64 = 0;
/// homr `Config`: decoder_depth 8, 4 cache tensors per layer, 8 heads of 64.
const CACHE_TENSORS: usize = 8 * 4;
const HEADS: usize = 8;
const HEAD_DIM: usize = 512 / HEADS;
const DIM: usize = 512;

/// homr `ConvertToArray`: pixels / 255, then (x - 0.7931) / 0.1738, computed
/// in f64 like numpy and stored as f32.
pub fn normalize(strip: &Gray) -> Vec<f32> {
    const MEAN: f64 = 0.7931;
    const STD: f64 = 0.1738;
    strip
        .data
        .iter()
        .map(|&p| ((p as f64 / 255.0 - MEAN) / STD) as f32)
        .collect()
}

/// homr `Encoder.generate`: the context, shape (1, n, 512), flattened.
pub fn encode(models: &mut Models, strip: &Gray) -> Result<(usize, Vec<f32>), Error> {
    let x = Tensor::from_array(([1usize, 1, strip.height, strip.width], normalize(strip)))
        .map_err(model_err)?;
    let out = models
        .encoder
        .run(ort::inputs!["input" => x])
        .map_err(model_err)?;
    let (shape, ctx) = out["output"]
        .try_extract_tensor::<f32>()
        .map_err(model_err)?;
    if shape.len() != 3 || shape[2] as usize != DIM {
        return Err(Error::Model(format!("encoder output shape {shape:?}")));
    }
    Ok((shape[1] as usize, ctx.to_vec()))
}

pub(crate) fn argmax(v: &[f32]) -> usize {
    // numpy argmax: the first index of the maximum.
    let mut best = 0;
    for (i, x) in v.iter().enumerate() {
        if *x > v[best] {
            best = i;
        }
    }
    best
}

/// How sure the decoder is of one symbol (ours, not homr's): the softmax
/// probability of the token it chose, per branch.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Confidence {
    pub rhythm: f32,
    pub pitch: f32,
    pub lift: f32,
    pub position: f32,
}

/// The softmax probability of `v[i]`.
pub(crate) fn probability(v: &[f32], i: usize) -> f32 {
    let max = v.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let sum: f32 = v.iter().map(|x| (x - max).exp()).sum();
    (v[i] - max).exp() / sum
}

/// homr `ScoreDecoder.generate`: greedy decoding with the KV cache, until
/// EOS or [`MAX_SEQ_LEN`] tokens.
pub fn decode(
    models: &mut Models,
    vocab: &Vocabulary,
    context_len: usize,
    context: &[f32],
) -> Result<Vec<EncodedSymbol>, Error> {
    Ok(decode_scored(models, vocab, context_len, context)?
        .into_iter()
        .map(|(s, _)| s)
        .collect())
}

/// The decoder's memory after some symbols: a search can go on from the same
/// state in more than one way.
#[derive(Clone)]
pub struct State {
    cache: Rc<Vec<DynValue>>,
    /// Last tokens fed back: rhythm, pitch, lift, articulation, slur.
    last: [i64; 5],
    steps: usize,
}

/// What the decoder expects next: the scores of every token, per branch.
pub struct Next {
    pub rhythm: Vec<f32>,
    pub pitch: Vec<f32>,
    pub lift: Vec<f32>,
    pub position: Vec<f32>,
    pub articulation: usize,
    pub slur: usize,
    coordinates: Option<(f32, f32)>,
    cache: Rc<Vec<DynValue>>,
    steps: usize,
}

impl Next {
    /// The state after the given tokens.
    pub fn take(&self, rhythm: usize, pitch: usize, lift: usize) -> State {
        State {
            cache: self.cache.clone(),
            last: [
                rhythm as i64,
                pitch as i64,
                lift as i64,
                self.articulation as i64,
                self.slur as i64,
            ],
            steps: self.steps,
        }
    }

    /// The state after any tokens: rhythm, pitch, lift, articulation, slur.
    pub fn follow(&self, last: [i64; 5]) -> State {
        State {
            cache: self.cache.clone(),
            last,
            steps: self.steps,
        }
    }

    /// The symbol of the given tokens.
    pub fn symbol(
        &self,
        vocab: &Vocabulary,
        rhythm: usize,
        pitch: usize,
        lift: usize,
        position: usize,
    ) -> Result<EncodedSymbol, Error> {
        let token = |list: &[String], i: usize| -> Result<String, Error> {
            list.get(i)
                .cloned()
                .ok_or_else(|| Error::Model(format!("token {i} out of vocabulary")))
        };
        Ok(EncodedSymbol {
            rhythm: token(&vocab.rhythm, rhythm)?,
            pitch: token(&vocab.pitch, pitch)?,
            lift: token(&vocab.lift, lift)?,
            articulation: token(&vocab.articulation, self.articulation)?,
            slur: token(&vocab.slur, self.slur)?,
            position: token(&vocab.position, position)?,
            coordinates: self.coordinates,
        })
    }
}

/// The decoder on one encoded strip.
pub struct Decoder {
    full: DynValue,
    /// After the first step homr passes only context[:, :1].
    reduced: DynValue,
    cache_in: Vec<String>,
    cache_out: Vec<String>,
}

impl State {
    /// The decoder takes no more symbols ([`MAX_SEQ_LEN`]).
    pub fn is_full(&self) -> bool {
        self.steps >= MAX_SEQ_LEN
    }
}

impl Decoder {
    pub fn new(context_len: usize, context: &[f32]) -> Result<Decoder, Error> {
        let full = Tensor::from_array(([1usize, context_len, DIM], context.to_vec()))
            .map_err(model_err)?
            .into_dyn();
        let reduced = Tensor::from_array(([1usize, 1, DIM], context[..DIM].to_vec()))
            .map_err(model_err)?
            .into_dyn();
        let names = |kind: &str| {
            (0..CACHE_TENSORS)
                .map(|i| format!("cache_{kind}{i}"))
                .collect()
        };
        Ok(Decoder {
            full,
            reduced,
            cache_in: names("in"),
            cache_out: names("out"),
        })
    }

    pub fn start(&self) -> Result<State, Error> {
        let cache = (0..CACHE_TENSORS)
            .map(|_| {
                Tensor::from_array(([1usize, HEADS, 0, HEAD_DIM], Vec::<f32>::new()))
                    .map(|t| t.into_dyn())
            })
            .collect::<Result<_, _>>()
            .map_err(model_err)?;
        Ok(State {
            cache: Rc::new(cache),
            last: [
                BOS_TOKEN,
                NONOTE_TOKEN,
                NONOTE_TOKEN,
                NONOTE_TOKEN,
                NONOTE_TOKEN,
            ],
            steps: 0,
        })
    }

    pub fn step(&self, models: &mut Models, state: &State) -> Result<Next, Error> {
        let mut inputs: Vec<(Cow<str>, SessionInputValue)> = Vec::with_capacity(7 + CACHE_TENSORS);
        for (name, v) in ["rhythms", "pitchs", "lifts", "articulations", "slurs"]
            .iter()
            .zip(state.last)
        {
            let t = Tensor::from_array(([1usize, 1], vec![v])).map_err(model_err)?;
            inputs.push(((*name).into(), t.into()));
        }
        let ctx = if state.steps == 0 {
            &self.full
        } else {
            &self.reduced
        };
        inputs.push(("context".into(), ctx.into()));
        let len = Tensor::from_array(([1usize], vec![state.steps as i64])).map_err(model_err)?;
        inputs.push(("cache_len".into(), len.into()));
        for (name, c) in self.cache_in.iter().zip(state.cache.iter()) {
            inputs.push((name.as_str().into(), c.into()));
        }
        let mut out = models.decoder.run(inputs).map_err(model_err)?;
        let scores = |name: &str| -> Result<Vec<f32>, Error> {
            let (_, v) = out[name].try_extract_tensor::<f32>().map_err(model_err)?;
            Ok(v.to_vec())
        };
        let (rhythm, pitch) = (scores("out_rhythms")?, scores("out_pitchs")?);
        let (lift, position) = (scores("out_lifts")?, scores("out_positions")?);
        let articulation = argmax(&scores("out_articulations")?);
        let slur = argmax(&scores("out_slurs")?);
        let attention = scores("attention")?;
        let cache = self
            .cache_out
            .iter()
            .map(|name| {
                out.remove(name.as_str())
                    .ok_or_else(|| Error::Model(format!("decoder has no output {name}")))
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Next {
            rhythm,
            pitch,
            lift,
            position,
            articulation,
            slur,
            coordinates: (attention.len() >= 2).then(|| (attention[0], attention[1])),
            cache: Rc::new(cache),
            steps: state.steps + 1,
        })
    }
}

/// [`decode`], with the [`Confidence`] of each symbol.
pub fn decode_scored(
    models: &mut Models,
    vocab: &Vocabulary,
    context_len: usize,
    context: &[f32],
) -> Result<Vec<(EncodedSymbol, Confidence)>, Error> {
    let decoder = Decoder::new(context_len, context)?;
    let mut state = decoder.start()?;
    let mut symbols = vec![];
    for _ in 0..MAX_SEQ_LEN {
        let next = decoder.step(models, &state)?;
        let pick = |v: &[f32]| {
            let i = argmax(v);
            (i, probability(v, i))
        };
        let (rhythm, p_rhythm) = pick(&next.rhythm);
        let (pitch, p_pitch) = pick(&next.pitch);
        let (lift, p_lift) = pick(&next.lift);
        let (position, p_position) = pick(&next.position);
        if rhythm == EOS_TOKEN {
            break;
        }
        let sure = Confidence {
            rhythm: p_rhythm,
            pitch: p_pitch,
            lift: p_lift,
            position: p_position,
        };
        symbols.push((next.symbol(vocab, rhythm, pitch, lift, position)?, sure));
        state = next.take(rhythm, pitch, lift);
    }
    Ok(symbols)
}

/// homr `Staff2Score.predict`: one dewarped staff strip (256 x 1280, as
/// homr's `staff_parsing` prepares it) to its symbols.
pub fn predict(models: &mut Models, strip: &Gray) -> Result<Vec<EncodedSymbol>, Error> {
    Ok(predict_scored(models, strip)?
        .into_iter()
        .map(|(s, _)| s)
        .collect())
}

/// [`predict`], with the [`Confidence`] of each symbol.
pub fn predict_scored(
    models: &mut Models,
    strip: &Gray,
) -> Result<Vec<(EncodedSymbol, Confidence)>, Error> {
    if strip.width != MAX_WIDTH || strip.height != MAX_HEIGHT {
        return Err(Error::Other(format!(
            "staff strip must be {MAX_WIDTH}x{MAX_HEIGHT}, got {}x{}",
            strip.width, strip.height
        )));
    }
    let (n, context) = encode(models, strip)?;
    decode_scored(models, &Vocabulary::default(), n, &context)
}

/// Stage 6 for the pipeline: the symbols in homr's text form.
pub fn read_staff(models: &mut Models, strip: &Gray) -> Result<Vec<Symbol>, Error> {
    Ok(predict(models, strip)?
        .iter()
        .map(|s| s.to_string())
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lib_06_homr_normalize_matches_convert_to_array() {
        let g = Gray {
            width: 3,
            height: 1,
            data: vec![0, 202, 255],
        };
        let v = normalize(&g);
        // numpy: ((np.array([0,202,255]) / 255) - 0.7931) / 0.1738
        assert!((v[0] - -4.563_291).abs() < 1e-5);
        assert!((v[1] - -0.005_426_566).abs() < 1e-5, "{}", v[1]);
        assert!((v[2] - 1.190_449).abs() < 1e-5);
    }

    #[test]
    fn lib_10_token_probability_is_the_softmax_share() {
        assert!((probability(&[0.0, 0.0], 0) - 0.5).abs() < 1e-6);
        // e^2 / (e^2 + e^0 + e^0)
        assert!((probability(&[0.0, 2.0, 0.0], 1) - 0.786_986).abs() < 1e-5);
        // Large logits do not overflow.
        assert!((probability(&[1000.0, 0.0], 0) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn lib_06_homr_argmax_takes_the_first_maximum_like_numpy() {
        assert_eq!(argmax(&[0.0, 2.0, 2.0, 1.0]), 1);
        assert_eq!(argmax(&[3.0]), 0);
    }
}
