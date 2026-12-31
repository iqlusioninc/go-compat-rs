use go_compat_channel::Select;

use super::{Context, Error};

/// Add a context cancellation case to a channel [`Select`].
///
/// Import this trait with the `channel` feature. The case participates
/// in the same decision as every other send or receive, even if another
/// thread cancels the context while a rendezvous is in progress.
///
/// ```
/// use go_compat_channel::{Channel, Select};
/// use go_compat_context::{Context, Error, SelectContextExt};
///
/// let (ctx, cancel) = Context::background().with_cancel();
/// let jobs = Channel::<u32>::new(0);
/// let waiting = Select::new()
///     .recv(&jobs, Ok)
///     .done(&ctx, Err)
///     .start();
/// cancel.cancel();
/// assert_eq!(waiting.wait(), Err(Error::Canceled));
/// assert!(jobs.try_send(1).is_err());
/// ```
pub trait SelectContextExt<'a, R> {
    /// Add a receive from Go's `ctx.Done()`. The callback receives
    /// the cancellation status. Contexts with no cancellation signal
    /// disable this case. No helper thread or runtime is required.
    #[must_use]
    fn done(self, ctx: &'a Context, on_done: impl FnOnce(Error) -> R + Send + 'a) -> Self;
}

impl<'a, R> SelectContextExt<'a, R> for Select<'a, R> {
    fn done(self, ctx: &'a Context, on_done: impl FnOnce(Error) -> R + Send + 'a) -> Self {
        let Some(inner) = &ctx.registration else {
            return self;
        };
        // Only cancellation can close this private, uninhabited channel.
        // The status is published before close, so wait returns immediately.
        self.recv(inner.signal.done_channel(), move |_| on_done(ctx.wait()))
    }
}
