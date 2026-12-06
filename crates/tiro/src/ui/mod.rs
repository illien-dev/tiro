pub mod bars;
pub mod dashboard;
#[cfg(windows)]
pub mod installer;
pub mod notice;
pub mod overlay;
pub mod phrases;
pub mod setup;
pub mod widgets;

use crate::app::Store;
use nsh_core::prelude::*;

/// `content`, made again whenever the interface's language changes: a text is made in the
/// language of the moment (`lang::tr`) and keeps it.
pub fn in_language<E: IntoElement>(store: Store, content: impl Fn() -> E + 'static) -> impl IntoElement {
    let lang = computed(move || store.settings.with(|s| s.lang));
    view().flex_1().child(dynamic(move || {
        lang.get();
        content()
    }))
}

/// [`in_language`], made again too when the floating widget changes look
/// ([`widgets::wtok`]): its colours are read when it is made.
pub fn in_widget_look<E: IntoElement>(store: Store, content: impl Fn() -> E + 'static) -> impl IntoElement {
    let contrast = computed(move || store.settings.with(|s| s.widget_contrast));
    in_language(store, move || {
        contrast.get();
        view().flex_1().child(content())
    })
}
