//! What the engine modules need from the window: the shared state, the events to the page, the async runtime and quitting.

use std::any::Any;
use std::future::Future;
use std::sync::{Arc, LazyLock};

use serde_json::Value;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, error::SendError, unbounded_channel};

static RUNTIME: LazyLock<tokio::runtime::Runtime> =
    LazyLock::new(|| tokio::runtime::Builder::new_multi_thread().enable_all().build().expect("the async runtime"));

struct Host {
    state: Box<dyn Any + Send + Sync>,
    events: UnboundedSender<Value>,
}

#[derive(Clone)]
pub struct AppHandle(Arc<Host>);

/// The receiver gets what the engine sends to the window: `{ channel, data }`.
pub fn handle<T: Any + Send + Sync>(state: T) -> (AppHandle, UnboundedReceiver<Value>) {
    let (events, received) = unbounded_channel();
    (AppHandle(Arc::new(Host { state: Box::new(state), events })), received)
}

pub trait Manager {
    fn state<T: Any>(&self) -> &T;
}

impl Manager for AppHandle {
    fn state<T: Any>(&self) -> &T {
        self.0.state.downcast_ref().expect("there is one state")
    }
}

pub trait Emitter {
    fn emit(&self, event: &str, data: Value) -> Result<(), SendError<Value>>;
}

impl Emitter for AppHandle {
    fn emit(&self, _event: &str, data: Value) -> Result<(), SendError<Value>> {
        self.0.events.send(data)
    }
}

pub mod async_runtime {
    use super::*;

    pub use tokio::task::JoinHandle;

    pub fn spawn<F>(future: F) -> JoinHandle<F::Output>
    where
        F: Future + Send + 'static,
        F::Output: Send + 'static,
    {
        RUNTIME.spawn(future)
    }

    pub fn spawn_blocking<F, R>(work: F) -> JoinHandle<R>
    where
        F: FnOnce() -> R + Send + 'static,
        R: Send + 'static,
    {
        RUNTIME.spawn_blocking(work)
    }

    pub fn block_on<F: Future>(future: F) -> F::Output {
        RUNTIME.block_on(future)
    }
}

impl AppHandle {
    /// The shell saves what is running and quits.
    pub fn exit(&self, _code: i32) {
        crate::window::quit(self);
    }
}
