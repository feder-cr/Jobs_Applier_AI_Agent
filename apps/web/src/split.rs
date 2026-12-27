//! The code of the large pages in files of their own, fetched when someone goes there. `dx build --wasm-split` with the
//! feature `split` cuts them out; without it these are ordinary components.
//!
//! The router can split every page by itself (`dioxus/wasm-split`), but not under a page the server drew: in
//! 0.8.0-alpha.4 the browser then waits for the file while it takes the page over, and draws the page a second time below
//! the first. So [`fetch`] gets the code of the page before the program starts, and a page that is here is drawn at once.
macro_rules! split {
    ($($page:ident = $file:literal $inner:path, $name:ident ( $($arg:ident: $kind:ty),* ), $static:ident;)*) => {
        $(
            #[cfg(feature = "split")]
            static $static: wasm_splitter::LazyLoader<($($kind,)*), Element> = {
                use wasm_splitter as wasm_split;
                fn $name(($($arg,)*): ($($kind,)*)) -> Element { use $inner as Page; rsx! { Page { $($arg),* } } }
                wasm_split::lazy_loader!(extern $file fn $name(args: ($($kind,)*)) -> Element)
            };
            #[component]
            pub fn $page($($arg: $kind),*) -> Element {
                #[cfg(feature = "split")]
                return crate::split::use_split(&$static, ($($arg,)*));
                #[cfg(not(feature = "split"))]
                { use $inner as Page; rsx! { Page { $($arg),* } } }
            }
        )*

        /// Gets the code of a page, if it has a file of its own.
        #[cfg(feature = "split")]
        pub async fn fetch(route: &crate::route::Route) {
            $(if matches!(route, crate::route::Route::$page { .. }) {
                $static.load().await;
            })*
        }
    };
}
pub(crate) use split;

#[cfg(feature = "split")]
pub use lazy::use_split;

#[cfg(feature = "split")]
mod lazy {
    use dioxus::CapturedError;
    use dioxus::prelude::*;
    use futures_util::future::{Either, select};
    use futures_util::{FutureExt, pin_mut};
    use std::time::Duration;
    use wasm_splitter::LazyLoader;

    const PATIENCE: Duration = Duration::from_secs(10);

    /// Draws a page out of its file, and until that is here, leaves what was there before.
    pub fn use_split<A: 'static>(file: &'static LazyLoader<A, Element>, args: A) -> Element {
        let is_here = use_hook(|| file.load().now_or_never() == Some(true));
        // One that fails never says so (Dioxus #5993), and the page would stay empty: after this long it has not arrived.
        let fetched = use_resource(move || async move {
            let (load, late) = (file.load(), dioxus_timers::sleep(PATIENCE));
            pin_mut!(load, late);
            is_here || matches!(select(load, late).await, Either::Left((true, _)))
        });
        if !is_here && !fetched.suspend()?() {
            return Err(CapturedError::from_display("a part of this page did not arrive").into());
        }
        file.call(args)
            .unwrap_or_else(|why| Err(CapturedError::from_display(why).into()))
    }
}
