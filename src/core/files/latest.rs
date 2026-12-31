// One job at a time, and of what's asked meanwhile only the latest waits (also the prompt bar's routing,
// answers::session::route_later)
pub(crate) struct Latest<T> {
    pub(crate) busy: bool,
    pub(super) next: Option<T>,
}

impl<T> Latest<T> {
    pub(crate) const fn new() -> Self {
        Latest { busy: false, next: None }
    }

    // true: nothing runs, so start a worker for it
    pub(crate) fn put(&mut self, t: T) -> bool {
        self.next = Some(t);
        !std::mem::replace(&mut self.busy, true)
    }

    // The worker's next job; None: it's done (and the next put starts one)
    pub(crate) fn take(&mut self) -> Option<T> {
        let next = self.next.take();
        self.busy = next.is_some();
        next
    }
}
