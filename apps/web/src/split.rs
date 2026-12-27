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
                return use_split(&$static, ($($arg,)*));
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
pub use crate::pages::fetch;
