//! An ONNX export of the network, read as Kokoro's named `f32` weights.

mod stream;

use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{BufReader, Read, Seek};
use std::path::Path;

use candle_core::{Device, Tensor};

use mareader_nn_core::wire::{Value, take, text, varint};

#[cfg(test)]
use self::stream::half;
use self::stream::{Stream, TensorIndex, decode_values, dequantise_in_place, scan_graph};
use crate::config::{Activation, Config, Istft, Plbert};
use crate::{Error, Result};

const FLOAT: u64 = 1;
const UINT8: u64 = 2;
const INT8: u64 = 3;
const FLOAT16: u64 = 10;
const EXTERNAL: u64 = 1;

/// Exporters' prefixes on the weights they kept by name, and Kokoro's.
const ROOTS: [(&str, &str); 3] = [
    ("kmodel.", ""),
    ("encoder.", ""),
    ("decoder.decoder.", "decoder."),
];
/// Quantised weights end so; their scale and zero point sit beside.
const QUANTISED: &str = "_quantized";
/// Width of one attention head, as the phoneme encoder was trained.
const HEAD: usize = 64;
/// Dilations of each generator block, as Kokoro's.
const DILATIONS: [usize; 3] = [1, 3, 5];

/// Export paths that lost their parent, and the parent's path.
const MOVED: [(&str, &str); 8] = [
    ("text_encoder.lstms", "predictor.text_encoder.lstms"),
    ("lstm", "predictor.lstm"),
    ("shared", "predictor.shared"),
    ("duration_proj", "predictor.duration_proj"),
    ("F0", "predictor.F0"),
    ("N", "predictor.N"),
    ("F0_proj", "predictor.F0_proj"),
    ("N_proj", "predictor.N_proj"),
];

/// A stored name as Kokoro's, if the exporter kept it by name.
fn own(name: &str) -> Option<String> {
    let mut roots = ROOTS.iter();
    roots.find_map(|(from, to)| name.strip_prefix(from).map(|rest| format!("{to}{rest}")))
}

struct Fields<'a> {
    buf: &'a [u8],
    pos: usize,
}

fn fields(buf: &[u8]) -> Fields<'_> {
    Fields { buf, pos: 0 }
}

fn bad(what: &str) -> Error {
    Error::Load(format!("the model file is damaged ({what})"))
}

impl<'a> Fields<'a> {
    fn field(&mut self) -> Result<(u64, Value<'a>)> {
        let key = varint(self.buf, &mut self.pos).map_err(bad)?;
        let value = match key & 7 {
            0 => Value::Int(varint(self.buf, &mut self.pos).map_err(bad)?),
            1 => {
                take(self.buf, &mut self.pos, 8).map_err(bad)?;
                Value::Int(0)
            }
            2 => {
                let len = varint(self.buf, &mut self.pos).map_err(bad)?;
                let len = usize::try_from(len).map_err(|_| bad("a length"))?;
                Value::Bytes(take(self.buf, &mut self.pos, len).map_err(bad)?)
            }
            5 => {
                let four = take(self.buf, &mut self.pos, 4)
                    .map_err(bad)?
                    .first_chunk::<4>()
                    .copied();
                Value::Fixed32(u32::from_le_bytes(four.unwrap_or_default()))
            }
            _ => return Err(bad("an unknown field kind")),
        };
        Ok((key >> 3, value))
    }
}

impl<'a> Iterator for Fields<'a> {
    type Item = Result<(u64, Value<'a>)>;

    fn next(&mut self) -> Option<Self::Item> {
        (self.pos < self.buf.len()).then(|| self.field())
    }
}

/// What a quantised weight's readers say about it.
#[derive(Default)]
struct Readers {
    /// The zero point a reader names, when not stored beside the weight.
    zero: HashMap<String, String>,
    /// Weights multiplied as `[in, out]`, scaled per column.
    columns: HashSet<String>,
}

fn readers(nodes: &[Node]) -> Readers {
    let mut r = Readers::default();
    let made: HashMap<&str, &Node> = nodes
        .iter()
        .flat_map(|n| n.outputs.iter().map(move |o| (o.as_str(), n)))
        .collect();
    let mut pair = |w: Option<&String>, z: Option<&String>| {
        if let (Some(w), Some(z)) = (w, z) {
            r.zero.insert(w.clone(), z.clone());
        }
    };
    for n in nodes {
        let at = |i: usize| n.inputs.get(i);
        match n.op.as_str() {
            "MatMulInteger" | "ConvInteger" => pair(at(1), at(3)),
            "DynamicQuantizeLSTM" => {
                pair(at(1), at(9));
                pair(at(2), at(11));
            }
            // A quantised table is looked up, then widened.
            "DequantizeLinear" => {
                let table = at(0).and_then(|o| made.get(o.as_str()));
                let table = table.filter(|t| t.op == "Gather");
                pair(table.and_then(|t| t.inputs.first()), at(2));
            }
            _ => {}
        }
        if n.op == "MatMulInteger"
            && let Some(w) = at(1)
        {
            r.columns.insert(w.clone());
        }
    }
    r
}

struct Node {
    name: String,
    op: String,
    inputs: Vec<String>,
    outputs: Vec<String>,
}

fn node(buf: &[u8]) -> Result<Node> {
    let mut node = Node {
        name: String::new(),
        op: String::new(),
        inputs: Vec::new(),
        outputs: Vec::new(),
    };
    for field in fields(buf) {
        match field? {
            (1, v) => node.inputs.push(text(&v).map_err(bad)?),
            (2, v) => node.outputs.push(text(&v).map_err(bad)?),
            (3, v) => node.name = text(&v).map_err(bad)?,
            (4, v) => node.op = text(&v).map_err(bad)?,
            _ => {}
        }
    }
    Ok(node)
}

/// `/text_encoder/cnn.0/cnn.0.1/Op` is the module `text_encoder.cnn.0.1`.
fn module_of(node: &str) -> Option<String> {
    let (path, _op) = node.strip_prefix('/')?.rsplit_once('/')?;
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        // A module run again is numbered, as `query_3`.
        let part = match part.rsplit_once('_') {
            Some((base, n)) if !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) => base,
            _ => part,
        };
        let nested = parts
            .last()
            .is_some_and(|last| part.strip_prefix(*last).is_some_and(|r| r.starts_with('.')));
        if nested {
            parts.pop();
        }
        parts.push(part);
    }
    let path = parts.join(".");
    let path = match own(&format!("{path}.")) {
        Some(rooted) => rooted.trim_end_matches('.').to_owned(),
        None => path,
    };
    for (from, to) in MOVED {
        if let Some(rest) = path.strip_prefix(from)
            && (rest.is_empty() || rest.starts_with('.'))
        {
            return Some(format!("{to}{rest}"));
        }
    }
    (!path.is_empty()).then_some(path)
}

/// A weight's shape and values, as stored.
struct Weight {
    dims: Vec<usize>,
    values: Vec<f32>,
}

/// ONNX's gate order (i, o, f, c) as PyTorch's (i, f, c, o).
const GATES: [usize; 4] = [0, 2, 3, 1];

fn tensor(w: Weight) -> Result<Tensor> {
    Ok(Tensor::from_vec(w.values, w.dims, &Device::Cpu)?)
}

/// `[dirs, rows, cols]` split per direction, gates reordered by row.
fn lstm_part(t: &Tensor, dir: usize) -> Result<Tensor> {
    let t = t.get(dir)?;
    let rows = t.dim(0)? / 4;
    let gates = GATES
        .iter()
        .map(|&g| t.narrow(0, g * rows, rows))
        .collect::<candle_core::Result<Vec<_>>>()?;
    Ok(Tensor::cat(&gates, 0)?.contiguous()?)
}

/// One of an LSTM node's inputs, as PyTorch's per-direction weights.
fn lstm(
    module: &str,
    slot: usize,
    w: Weight,
    transposed: bool,
    out: &mut HashMap<String, Tensor>,
) -> Result<()> {
    let mut t = tensor(w)?;
    if transposed && slot < 3 {
        t = t.transpose(1, 2)?.contiguous()?;
    }
    for dir in 0..t.dim(0)? {
        let suffix = if dir == 0 { "" } else { "_reverse" };
        let mut put = |name: &str, t: Tensor| {
            out.entry(format!("{module}.{name}_l0{suffix}"))
                .or_insert(t);
        };
        match slot {
            1 => put("weight_ih", lstm_part(&t, dir)?),
            2 => put("weight_hh", lstm_part(&t, dir)?),
            _ => {
                // Input and recurrent biases, end to end.
                let both = t.get(dir)?;
                let half = both.dim(0)? / 2;
                let split = |at: usize| -> Result<Tensor> {
                    let b = both.narrow(0, at, half)?.unsqueeze(1)?;
                    Ok(lstm_part(&b.unsqueeze(0)?, 0)?.squeeze(1)?)
                };
                put("bias_ih", split(0)?);
                put("bias_hh", split(half)?);
            }
        }
    }
    Ok(())
}

/// Every weight by Kokoro's name, and the sizes they imply, streamed from disk.
pub(crate) fn read_file(path: &Path) -> Result<(Config, HashMap<String, Tensor>)> {
    let file = File::open(path).map_err(|e| Error::Load(format!("{}: {e}", path.display())))?;
    let (named, layers) = names_stream(BufReader::with_capacity(64 << 10, file))?;
    Ok((sizes(&named, layers)?, named))
}

/// Every weight by Kokoro's name, streamed from disk.
pub(crate) fn weights_file(path: &Path) -> Result<HashMap<String, Tensor>> {
    let file = File::open(path).map_err(|e| Error::Load(format!("{}: {e}", path.display())))?;
    Ok(names_stream(BufReader::with_capacity(64 << 10, file))?.0)
}

/// Every weight by Kokoro's name, sized by a config of its own.
#[cfg(test)]
pub(crate) fn weights(bytes: &[u8]) -> Result<HashMap<String, Tensor>> {
    Ok(names(bytes)?.0)
}

#[cfg(test)]
fn names(bytes: &[u8]) -> Result<(HashMap<String, Tensor>, usize)> {
    names_stream(std::io::Cursor::new(bytes))
}

enum WeightSource {
    Plain(String),
    Quantised(String),
}

enum Action {
    OwnTranspose(String),
    Lstm {
        module: String,
        slot: usize,
        transposed: bool,
    },
    Named {
        name: String,
        transpose: bool,
    },
    OwnPlain(String),
}

struct Plan {
    actions: Vec<(String, Action)>,
    shared: Vec<(String, String)>,
    leftover: Vec<String>,
    layers: usize,
}

/// Collects every float or quantised weight key before reading bulk data.
fn weight_sources(stores: &HashMap<String, TensorIndex>) -> HashMap<String, WeightSource> {
    let mut sources = HashMap::new();
    for (name, idx) in stores {
        if let Some(base) = name.strip_suffix(QUANTISED) {
            sources.insert(base.to_owned(), WeightSource::Quantised(name.clone()));
            continue;
        }
        let of = name
            .strip_suffix("_scale")
            .or(name.strip_suffix("_zero_point"));
        if of.is_some_and(|b| stores.contains_key(&format!("{b}{QUANTISED}"))) {
            continue;
        }
        if matches!(idx.dtype, FLOAT | FLOAT16) {
            sources
                .entry(name.clone())
                .or_insert_with(|| WeightSource::Plain(name.clone()));
        }
    }
    sources
}

fn op_action(op: &str, module: &str, slot: usize, matmul: bool) -> Option<Action> {
    Some(match (op, slot) {
        ("LSTM" | "DynamicQuantizeLSTM", 1..=3) => Action::Lstm {
            module: module.to_owned(),
            slot,
            transposed: op != "LSTM",
        },
        _ if matmul => Action::Named {
            name: format!("{module}.weight"),
            transpose: true,
        },
        ("Conv" | "ConvTranspose" | "ConvInteger" | "Gemm", 1) => Action::Named {
            name: format!("{module}.weight"),
            transpose: false,
        },
        ("Conv" | "ConvTranspose" | "Gemm", 2) => Action::Named {
            name: format!("{module}.bias"),
            transpose: false,
        },
        ("LayerNormalization", 1 | 2) => {
            let names = if module.ends_with("LayerNorm") {
                ["weight", "bias"]
            } else {
                ["gamma", "beta"]
            };
            let part = names.get(slot - 1).copied().unwrap_or_default();
            Action::Named {
                name: format!("{module}.{part}"),
                transpose: false,
            }
        }
        _ => return None,
    })
}

/// Maps every weight key to its target Kokoro name before streaming bytes.
fn plan_names(nodes: &[Node], sources: &HashMap<String, WeightSource>) -> Plan {
    let mut pending: HashSet<String> = sources.keys().cloned().collect();
    // A cast or quantised copy stands for the weight it came from.
    let mut alias: HashMap<String, String> = HashMap::new();
    for name in &pending {
        alias.insert(format!("{name}{QUANTISED}"), name.clone());
    }
    for n in nodes.iter().filter(|n| n.op == "Cast") {
        if let (Some(i), Some(o)) = (n.inputs.first(), n.outputs.first())
            && pending.contains(i)
        {
            alias.insert(o.clone(), i.clone());
        }
    }
    let mut actions = Vec::new();
    // Norms a file stores once for several modules: (module's name, stored).
    let mut shared = Vec::new();
    let mut layers = 0;
    for node in nodes {
        if node.op == "Cast" {
            continue;
        }
        let module = module_of(&node.name);
        let op = node.op.as_str();
        let product = matches!(op, "MatMul" | "MatMulInteger");
        if product
            && module
                .as_deref()
                .is_some_and(|m| m.ends_with("attention.query"))
        {
            layers += 1;
        }
        for (slot, input) in node.inputs.iter().enumerate() {
            let from = alias.get(input).map_or(input.as_str(), String::as_str);
            let matmul = product && slot == 1;
            let own = own(from);
            if let (Some(own), Some(module), "InstanceNormalization", 1 | 2) =
                (own.as_deref(), module.as_deref(), op, slot)
            {
                let part = if slot == 1 { "weight" } else { "bias" };
                shared.push((format!("{module}.{part}"), own.to_owned()));
            }
            if !pending.contains(from) || (own.is_some() && !matmul) {
                continue;
            }
            if let Some(own) = own {
                pending.remove(from);
                actions.push((from.to_owned(), Action::OwnTranspose(own)));
                continue;
            }
            let Some(action) = module
                .as_deref()
                .and_then(|m| op_action(op, m, slot, matmul))
            else {
                continue;
            };
            pending.remove(from);
            actions.push((from.to_owned(), action));
        }
    }
    let mut leftover = Vec::new();
    for name in pending {
        if let Some(own) = own(&name) {
            actions.push((name, Action::OwnPlain(own)));
        } else {
            leftover.push(name);
        }
    }
    Plan {
        actions,
        shared,
        leftover,
        layers,
    }
}

fn load_weight<R: Read + Seek>(
    stream: &mut Stream<R>,
    stores: &HashMap<String, TensorIndex>,
    by: &Readers,
    source: &WeightSource,
    base: &str,
    scratch: &mut Vec<u8>,
) -> Result<Weight> {
    match source {
        WeightSource::Plain(name) => {
            let idx = stores.get(name).ok_or_else(|| bad(&format!("no {name}")))?;
            let values = decode_values(stream, name, idx, scratch)?
                .ok_or_else(|| bad(&format!("{name} isn't numbers")))?;
            Ok(Weight {
                dims: idx.dims.clone(),
                values,
            })
        }
        WeightSource::Quantised(name) => {
            let idx = stores.get(name).ok_or_else(|| bad(&format!("no {name}")))?;
            let mut part = |stream: &mut Stream<R>, key: &str| -> Result<Vec<f32>> {
                let s = stores.get(key).ok_or_else(|| bad(&format!("no {key}")))?;
                decode_values(stream, key, s, scratch)?
                    .ok_or_else(|| bad(&format!("{key} isn't numbers")))
            };
            let mut zero_key = format!("{base}_zero_point");
            if !stores.contains_key(&zero_key)
                && let Some(theirs) = by.zero.get(name)
            {
                zero_key.clone_from(theirs);
            }
            let scale = part(stream, &format!("{base}_scale"))?;
            let zero = part(stream, &zero_key)?;
            let mut values = decode_values(stream, name, idx, scratch)?
                .ok_or_else(|| bad(&format!("{name} isn't numbers")))?;
            dequantise_in_place(name, &mut values, &scale, &zero, by.columns.contains(name))?;
            Ok(Weight {
                dims: idx.dims.clone(),
                values,
            })
        }
    }
}

/// Every weight by Kokoro's name, streamed one tensor at a time.
fn names_stream<R: Read + Seek>(reader: R) -> Result<(HashMap<String, Tensor>, usize)> {
    let mut stream = Stream::new(reader)?;
    let (nodes, stores) = scan_graph(&mut stream)?;
    let by = readers(&nodes);
    let sources = weight_sources(&stores);
    let plan = plan_names(&nodes, &sources);
    drop(nodes);
    let mut named = HashMap::with_capacity(plan.actions.len());
    let mut scratch = Vec::new();
    for (base, action) in plan.actions {
        let Some(source) = sources.get(&base) else {
            continue;
        };
        let w = load_weight(&mut stream, &stores, &by, source, &base, &mut scratch)?;
        match action {
            Action::OwnTranspose(own) => {
                named.insert(own, tensor(w)?.t()?.contiguous()?);
            }
            Action::Lstm {
                module,
                slot,
                transposed,
            } => lstm(&module, slot, w, transposed, &mut named)?,
            Action::Named { name, transpose } => {
                if let Entry::Vacant(e) = named.entry(name) {
                    let t = tensor(w)?;
                    e.insert(if transpose { t.t()?.contiguous()? } else { t });
                }
            }
            Action::OwnPlain(own) => {
                if let Entry::Vacant(e) = named.entry(own) {
                    e.insert(tensor(w)?);
                }
            }
        }
    }
    for base in plan.leftover {
        if let Some(source) = sources.get(&base) {
            let _ = load_weight(&mut stream, &stores, &by, source, &base, &mut scratch)?;
        }
    }
    for (name, own) in plan.shared {
        if !named.contains_key(&name)
            && let Some(t) = named.get(&own).cloned()
        {
            named.insert(name, t);
        }
    }
    Ok((named, plan.layers))
}

/// The model's sizes, read off the shapes of its weights.
fn sizes(t: &HashMap<String, Tensor>, layers: usize) -> Result<Config> {
    let dim = |name: &str, axis: usize| -> Result<usize> {
        let t = t
            .get(name)
            .ok_or_else(|| Error::Load(format!("the model file has no {name}")))?;
        Ok(t.dim(axis)?)
    };
    let count =
        |name: &dyn Fn(usize) -> String| (0..).take_while(|&i| t.contains_key(&name(i))).count();
    let hidden = dim("bert.encoder.embedding_hidden_mapping_in.weight", 0)?;
    let plbert = Plbert {
        vocab_size: dim("bert.embeddings.word_embeddings.weight", 0)?,
        hidden_size: hidden,
        num_attention_heads: (hidden / HEAD).max(1),
        num_hidden_layers: if layers == 0 { 12 } else { layers },
        intermediate_size: dim(
            "bert.encoder.albert_layer_groups.0.albert_layers.0.ffn.weight",
            0,
        )?,
        max_position_embeddings: dim("bert.embeddings.position_embeddings.weight", 0)?,
        embedding_size: dim("bert.embeddings.word_embeddings.weight", 1)?,
        type_vocab_size: dim("bert.embeddings.token_type_embeddings.weight", 0)?,
        hidden_act: Activation::GeluNew,
    };
    let ups = |i: usize| format!("decoder.generator.ups.{i}.weight");
    let stages = count(&ups);
    let kernels = (0..stages)
        .map(|i| dim(&ups(i), 2))
        .collect::<Result<Vec<_>>>()?;
    let block = |i: usize| format!("decoder.generator.resblocks.{i}.convs1.0.weight");
    let per = count(&block) / stages.max(1);
    let block_kernels = (0..per)
        .map(|j| dim(&block(j), 2))
        .collect::<Result<Vec<_>>>()?;
    let dilations = (0..per)
        .map(|j| {
            let conv = |n: usize| format!("decoder.generator.resblocks.{j}.convs1.{n}.weight");
            DILATIONS.iter().take(count(&conv)).copied().collect()
        })
        .collect();
    let n_fft = dim("decoder.generator.conv_post.weight", 0)?.saturating_sub(2);
    let istftnet = Istft {
        upsample_rates: kernels.iter().map(|k| k / 2).collect(),
        upsample_kernel_sizes: kernels,
        upsample_initial_channel: dim(&ups(0), 0)?,
        resblock_kernel_sizes: block_kernels,
        resblock_dilation_sizes: dilations,
        gen_istft_n_fft: n_fft,
        gen_istft_hop_size: n_fft / 4,
    };
    Ok(Config {
        hidden_dim: dim("text_encoder.embedding.weight", 1)?,
        style_dim: dim("predictor.text_encoder.lstms.1.fc.weight", 1)?,
        n_token: dim("text_encoder.embedding.weight", 0)?,
        n_layer: count(&|i| format!("text_encoder.cnn.{i}.0.weight")),
        max_dur: dim("predictor.duration_proj.linear_layer.weight", 0)?,
        text_encoder_kernel_size: dim("text_encoder.cnn.0.0.weight", 2)?,
        decoder_dim: dim("decoder.encode.conv1.weight", 0)?,
        plbert,
        istftnet,
        vocab: crate::kitten::vocab(),
    })
}

#[cfg(test)]
mod tests;
