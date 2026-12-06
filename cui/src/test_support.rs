//! Headless frames for the tests: a context and a frame around a closure,
//! the way the safe layer's tests drive widgets without a window. The
//! public [`Context`](crate::Context) is this, minus the fresh-context
//!-per-frame part.

use crate::{Context, ContextDesc, Ui};

/// One headless frame around `f`: a fresh context, `cui_begin_frame`, the
/// closure, `cui_end_frame`, then the context is destroyed — on a panic too.
pub(crate) fn frame(f: impl FnOnce(&mut Ui)) {
    let mut ctx = Context::new(&ContextDesc::default()).expect("could not create a headless context");
    ctx.set_viewport(800., 600., 1.);
    // The tests that check for a panic unwind through here mid-frame: the
    // context is destroyed on the way out either way.
    ctx.frame(f);
}
