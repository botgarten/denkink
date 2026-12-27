use std::any::Any;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

/// What the shaders of a renderer were made into. On a phone that takes half a second, so whoever makes a second one for
/// the same graphics card gives it this.
#[derive(Clone, Default)]
pub struct Kit(Arc<Mutex<HashMap<Of, Arc<dyn Any + Send + Sync>>>>);

/// Its name, and the format of the pictures it is for.
type Of = (&'static str, wgpu::TextureFormat);

impl Kit {
    /// `make` is only called the first time.
    pub(crate) fn once<T: Any + Send + Sync + Clone>(
        &self,
        name: &'static str,
        format: wgpu::TextureFormat,
        make: impl FnOnce() -> T,
    ) -> T {
        // Whoever else needs the same would only make it again, so they wait.
        let mut all = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let there = all.get(&(name, format));
        if let Some(there) = there.and_then(|t| t.downcast_ref::<T>()) {
            return there.clone();
        }
        let made = make();
        all.insert((name, format), Arc::new(made.clone()));
        made
    }
}
