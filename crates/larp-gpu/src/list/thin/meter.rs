//! The stream's calls as keys of what their translation reads
//! (`crate::reuse`), in a measuring run (`LARP_CARD_TIMES`) alone: nothing
//! here changes what is translated.

use super::*;
use crate::reuse::Meter;

/// A call of [`translate_run`] was made, in `dt` ticks: what it set or drew,
/// into `m`'s keys. `view_heap` is the view heap bound after it.
pub(super) fn ran(m: &mut Meter<'_>, op: u64, w: &[u64], view_heap: usize, dt: u64) {
    let measured = crate::reuse::ticks();
    m.words(op, w);
    let n = w.first().map_or(0, |&n| n as usize);
    let mut drawn = None;
    match op {
        plain_op::SET_PIPELINE => m.pipeline(word(w, 0)),
        TABLE => {
            let (compute, noted, slot) = (w[0] & 1 != 0, w[0] & 2 != 0, (w[0] >> 32) as u32);
            let handle = word(w, 1);
            // A table bound again with no fill is the table of its fill; one
            // bound with none before it a persistent table's (or nothing's).
            let again = if noted { None } else { m.recent(handle) };
            match again {
                Some((layout, bytes)) => m.table(compute, slot, handle, layout, Some(bytes), false),
                None => {
                    let layout = if noted { word(w, 2) } else { 0 };
                    let bytes = crate::reuse::table_bytes(view_heap, handle, layout);
                    m.table(compute, slot, handle, layout, bytes, true);
                }
            }
        }
        ROOT_VIEW => m.root_view(w[0] & 1 != 0, (w[0] >> 32) as u32, word(w, 1), word(w, 2)),
        plain_op::GRAPHICS_VIEW => m.root_view(false, word(w, 0) as u32, word(w, 1), 0),
        plain_op::COMPUTE_VIEW => m.root_view(true, word(w, 0) as u32, word(w, 1), 0),
        plain_op::GRAPHICS_CONSTANT | plain_op::COMPUTE_CONSTANT => {
            let (slot, value, offset) = (word(w, 0) as u32, word(w, 1) as u32, word(w, 2) as u32);
            m.constants(op == plain_op::COMPUTE_CONSTANT, slot, offset, &[value]);
        }
        GRAPHICS_CONSTANTS | COMPUTE_CONSTANTS => {
            let (slot, offset, count) = (w[0] as u32, (w[0] >> 32) as u32, word(w, 1) as usize);
            m.constants(op == COMPUTE_CONSTANTS, slot, offset, at_slice::<u32>(w, 2, count));
        }
        VERTEX_BUFFERS => {
            let (start, count) = (w[0] as u32, (w[0] >> 32) as u32);
            let views = if word(w, 1) == 0 { &[][..] } else { w.get(2..).unwrap_or(&[]) };
            m.vertex_buffers(start, count, views);
        }
        INDEX_BUFFER => m.index_buffer(if n == 0 { &[] } else { w.get(1..).unwrap_or(&[]) }),
        TARGETS => {
            // By shape, without the targets' resources (the back buffer
            // turns over every frame): each record's second word.
            let mut words = [0u64; 3 + 9 * RECORD];
            let len = w.len().min(words.len());
            words[..len].copy_from_slice(&w[..len]);
            let shape = &mut words[..len];
            for record in shape.get_mut(3..).unwrap_or(&mut []).chunks_mut(RECORD) {
                if let Some(resource) = record.get_mut(1) {
                    *resource = 0;
                }
            }
            m.fixed(0, w, shape);
        }
        VIEWPORTS => m.fixed(1, w, w),
        SCISSORS => m.fixed(2, w, w),
        plain_op::TOPOLOGY => m.fixed(3, w, w),
        plain_op::STENCIL_REF => m.fixed(4, w, w),
        BLEND_FACTOR => m.fixed(5, w, w),
        plain_op::DEPTH_BOUNDS => m.fixed(6, w, w),
        plain_op::QUAD_MASK => m.fixed(7, w, w),
        HEAPS => m.heaps(w.get(1..).unwrap_or(&[])),
        plain_op::DRAW | plain_op::DISPATCH_MESH | plain_op::DISPATCH_MESH_X => drawn = Some((Some(false), false, w)),
        plain_op::DRAW_INDEXED => drawn = Some((Some(false), true, w)),
        plain_op::DISPATCH | plain_op::DISPATCH_X => drawn = Some((Some(true), false, w)),
        // Of the kind its pipeline's slots say; by shape without the
        // argument and count buffers (signature and most calls alone).
        plain_op::EXECUTE_INDIRECT => drawn = Some((None, false, w.get(..2).unwrap_or(w))),
        _ => {}
    }
    m.own(crate::reuse::ticks().wrapping_sub(measured));
    match drawn {
        Some((kind, indexed, shape)) => m.drawn(op, w, shape, kind, indexed, dt),
        None => m.state_took(dt),
    }
}

/// A call of [`translate_call`] was made, in `dt` ticks.
pub(super) fn called(m: &mut Meter<'_>, op: u64, w: &[u64], dt: u64) {
    let measured = crate::reuse::ticks();
    m.call_took(dt);
    match op {
        RESET => {
            m.reset();
            m.words(op, w);
            // (A reset's initial pipeline.)
            m.pipeline(word(w, 0));
        }
        CLOSE => {
            m.words(op, w);
            m.own(crate::reuse::ticks().wrapping_sub(measured));
            m.closed();
            return;
        }
        COPY_TEXTURE_SNAPSHOT => m.unique(op),
        _ => m.words(op, w),
    }
    m.own(crate::reuse::ticks().wrapping_sub(measured));
}
