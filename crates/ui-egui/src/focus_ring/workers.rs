//! Separate sleeping background workers for focus-ring contours and wipe spans.
//!
//! Offloading contour triangulation and multi-line wipe metrics keeps click
//! frames free of stalls while both animations start concurrently at `t = 0`.

use std::collections::HashSet;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex};
#[cfg(not(target_arch = "wasm32"))]
use std::sync::{OnceLock, mpsc};

use egui::{Context, Pos2, Rect, pos2};
use mareader_appearance::choreo::span_prefix_share;

use crate::glow::outline::{self, Cache};

const PLAN_LIMIT: usize = 16;

type RingToken = ((usize, usize), u64);
type WipeToken = (usize, u64);

/// Precomputed cumulative line offsets `(offset, width)` for a highlight span.
#[derive(Clone, Debug)]
pub(super) struct WipePlan {
    pub track_id: usize,
    pub signature: u64,
    pub segments: Arc<[(f32, f32)]>,
    pub total: f32,
}

#[cfg(not(target_arch = "wasm32"))]
struct RingJob {
    key: (usize, usize),
    signature: u64,
    local: Vec<Pos2>,
    reach: f32,
    sink: Arc<Mutex<Vec<Cache>>>,
    pending: Arc<Mutex<HashSet<RingToken>>>,
    ctx: Context,
}

#[cfg(not(target_arch = "wasm32"))]
struct WipeJob {
    track_id: usize,
    signature: u64,
    widths: Vec<f32>,
    sink: Arc<Mutex<Vec<WipePlan>>>,
    pending: Arc<Mutex<HashSet<WipeToken>>>,
    ctx: Context,
}

/// Shared caches populated asynchronously by the ring and wipe worker threads.
#[derive(Default)]
pub(super) struct AsyncBuffers {
    pub rings: Arc<Mutex<Vec<Cache>>>,
    pub wipes: Arc<Mutex<Vec<WipePlan>>>,
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    ring_pending: Arc<Mutex<HashSet<RingToken>>>,
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    wipe_pending: Arc<Mutex<HashSet<WipeToken>>>,
}

impl AsyncBuffers {
    pub fn clear(&self) {
        if let Ok(mut r) = self.rings.lock() {
            r.clear();
        }
        if let Ok(mut w) = self.wipes.lock() {
            w.clear();
        }
        if let Ok(mut p) = self.ring_pending.lock() {
            p.clear();
        }
        if let Ok(mut p) = self.wipe_pending.lock() {
            p.clear();
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn ring_sender() -> Option<&'static mpsc::Sender<RingJob>> {
    static TX: OnceLock<Option<mpsc::Sender<RingJob>>> = OnceLock::new();
    TX.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<RingJob>();
        let spawned = std::thread::Builder::new()
            .name("mareader-focus-ring".into())
            .spawn(move || {
                while let Ok(job) = rx.recv() {
                    let built = outline::build_cache(job.key, job.signature, &job.local, job.reach);
                    if let Some(entry) = built
                        && let Ok(mut sink) = job.sink.lock()
                    {
                        outline::insert_cache(&mut sink, entry);
                    }
                    if let Ok(mut pending) = job.pending.lock() {
                        pending.remove(&(job.key, job.signature));
                    }
                    job.ctx.request_repaint();
                }
            });
        spawned.ok().map(|_| tx)
    })
    .as_ref()
}

#[cfg(not(target_arch = "wasm32"))]
fn wipe_sender() -> Option<&'static mpsc::Sender<WipeJob>> {
    static TX: OnceLock<Option<mpsc::Sender<WipeJob>>> = OnceLock::new();
    TX.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<WipeJob>();
        let spawned = std::thread::Builder::new()
            .name("mareader-highlight-wipe".into())
            .spawn(move || {
                while let Ok(job) = rx.recv() {
                    let plan = build_wipe_plan(job.track_id, job.signature, &job.widths);
                    if let Ok(mut sink) = job.sink.lock() {
                        insert_plan(&mut sink, plan);
                    }
                    if let Ok(mut pending) = job.pending.lock() {
                        pending.remove(&(job.track_id, job.signature));
                    }
                    job.ctx.request_repaint();
                }
            });
        spawned.ok().map(|_| tx)
    })
    .as_ref()
}

/// Returns `true` when `key`'s contour is cached; otherwise queues background build.
pub(super) fn ensure_ring_cached(
    ctx: &Context,
    buffers: &AsyncBuffers,
    key: (usize, usize),
    points: &[Pos2],
    reach: f32,
) -> bool {
    let Some((_, signature, local)) = outline::prepare(points, reach) else {
        return false;
    };
    if let Ok(rings) = buffers.rings.lock()
        && outline::has_cached(&rings, key, signature)
    {
        return true;
    }
    #[cfg(not(target_arch = "wasm32"))]
    let local = {
        if let Ok(mut pending) = buffers.ring_pending.lock()
            && !pending.insert((key, signature))
        {
            return false;
        }
        let mut fallback = Some(local);
        if let Some(tx) = ring_sender()
            && let Some(pts) = fallback.take()
        {
            let job = RingJob {
                key,
                signature,
                local: pts,
                reach,
                sink: Arc::clone(&buffers.rings),
                pending: Arc::clone(&buffers.ring_pending),
                ctx: ctx.clone(),
            };
            match tx.send(job) {
                Ok(()) => return false,
                Err(err) => fallback = Some(err.0.local),
            }
        }
        if let Ok(mut pending) = buffers.ring_pending.lock() {
            pending.remove(&(key, signature));
        }
        let Some(pts) = fallback else {
            return false;
        };
        pts
    };
    #[cfg(target_arch = "wasm32")]
    let _ = ctx;
    if let Some(entry) = outline::build_cache(key, signature, &local, reach)
        && let Ok(mut rings) = buffers.rings.lock()
    {
        outline::insert_cache(&mut rings, entry);
        return true;
    }
    false
}

/// Queues multi-line wipe metric calculation on the wipe worker when uncached.
pub(super) fn ensure_wipe_plan(
    ctx: &Context,
    buffers: &AsyncBuffers,
    track_id: usize,
    rects: &[Rect],
) {
    if rects.len() <= 1 {
        return;
    }
    let signature = rects_signature(rects);
    if let Ok(wipes) = buffers.wipes.lock()
        && wipes
            .iter()
            .any(|p| p.track_id == track_id && p.signature == signature)
    {
        return;
    }
    let widths: Vec<f32> = rects.iter().map(|r| r.width().max(0.0)).collect();
    #[cfg(not(target_arch = "wasm32"))]
    let widths = {
        if let Ok(mut pending) = buffers.wipe_pending.lock()
            && !pending.insert((track_id, signature))
        {
            return;
        }
        let mut fallback = Some(widths);
        if let Some(tx) = wipe_sender()
            && let Some(ws) = fallback.take()
        {
            let job = WipeJob {
                track_id,
                signature,
                widths: ws,
                sink: Arc::clone(&buffers.wipes),
                pending: Arc::clone(&buffers.wipe_pending),
                ctx: ctx.clone(),
            };
            match tx.send(job) {
                Ok(()) => return,
                Err(err) => fallback = Some(err.0.widths),
            }
        }
        if let Ok(mut pending) = buffers.wipe_pending.lock() {
            pending.remove(&(track_id, signature));
        }
        let Some(ws) = fallback else {
            return;
        };
        ws
    };
    #[cfg(target_arch = "wasm32")]
    let _ = ctx;
    let plan = build_wipe_plan(track_id, signature, &widths);
    if let Ok(mut wipes) = buffers.wipes.lock() {
        insert_plan(&mut wipes, plan);
    }
}

/// Slices `rects` along total span progress (`1 -> 0` wipe-out, `0 -> 1` draw-in).
pub(super) fn slice_rects(rects: &[Rect], progress: f32, plan: Option<&WipePlan>) -> Vec<Rect> {
    let p = progress.clamp(0.0, 1.0);
    if p <= 0.002 || rects.is_empty() {
        return Vec::new();
    }
    if p >= 0.999 {
        return rects.iter().copied().filter(|r| r.is_positive()).collect();
    }
    if let [only] = rects {
        let right = only.left() + only.width() * p;
        let vis = Rect::from_min_max(only.min, pos2(right, only.bottom()));
        return vis.is_positive().then_some(vis).into_iter().collect();
    }
    if let Some(plan) = plan
        && plan.segments.len() == rects.len()
    {
        return rects
            .iter()
            .zip(plan.segments.iter())
            .filter_map(|(r, &(off, w))| {
                let share = span_prefix_share(off, w, plan.total, p);
                let vis = Rect::from_min_max(r.min, pos2(r.left() + w * share, r.bottom()));
                vis.is_positive().then_some(vis)
            })
            .collect();
    }
    let total: f32 = rects.iter().map(|r| r.width().max(0.0)).sum();
    let mut offset = 0.0_f32;
    let mut out = Vec::with_capacity(rects.len());
    for r in rects {
        let w = r.width().max(0.0);
        let share = span_prefix_share(offset, w, total, p);
        offset += w;
        let vis = Rect::from_min_max(r.min, pos2(r.left() + w * share, r.bottom()));
        if vis.is_positive() {
            out.push(vis);
        }
    }
    out
}

pub(super) fn rects_signature(rects: &[Rect]) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for r in rects {
        ((r.width() * 32.0).round() as i32).hash(&mut h);
    }
    h.finish()
}

fn build_wipe_plan(track_id: usize, signature: u64, widths: &[f32]) -> WipePlan {
    let mut offset = 0.0_f32;
    let mut segs = Vec::with_capacity(widths.len());
    for &w in widths {
        let clean = w.max(0.0);
        segs.push((offset, clean));
        offset += clean;
    }
    WipePlan {
        track_id,
        signature,
        segments: segs.into(),
        total: offset,
    }
}

fn insert_plan(sink: &mut Vec<WipePlan>, plan: WipePlan) {
    sink.retain(|p| p.track_id != plan.track_id);
    if sink.len() >= PLAN_LIMIT {
        sink.remove(0);
    }
    sink.push(plan);
}
