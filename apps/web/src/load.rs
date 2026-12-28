//! What a component that loads several things at once has to know. Dioxus is made for one at a time.
use dioxus::core::RenderError;
use dioxus::fullstack::Loading;

/// For each of several `use_loader` that one component begins before it waits for the first: `waited(first)?`.
///
/// While the server draws a page, Dioxus hears only of what the page waits for at that moment. That something else is there
/// is lost, and once the page waits for that one, it waits for ever and never goes out. So it is looked at once more.
pub fn waited<T>(loaded: Result<T, Loading>) -> Result<T, RenderError> {
    loaded.map_err(|loading| {
        let waits = loading.into();
        if let RenderError::Suspended(waits) = &waits {
            waits.task().wake();
        }
        waits
    })
}

/// What was loaded, or None while it is on its way. The server waits for it. In the browser the page shows meanwhile what
/// it looks like while it loads.
pub fn come<T>(loaded: Result<T, Loading>) -> Result<Option<T>, RenderError> {
    match loaded {
        Err(Loading::Pending(_)) if cfg!(target_arch = "wasm32") => Ok(None),
        loaded => waited(loaded).map(Some),
    }
}
