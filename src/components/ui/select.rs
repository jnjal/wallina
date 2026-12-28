use dioxus::prelude::*;
use icons::{Check, ChevronDown, ChevronUp};
use tw_merge::tw_merge;

#[component]
pub fn SelectLabel(#[props(into, optional)] class: Option<String>, children: Element) -> Element {
    let merged = tw_merge!("px-2 py-1.5 text-sm font-medium data-inset:pl-8 mb-1", class.as_deref().unwrap_or(""));
    rsx! { span { "data-name": "SelectLabel", class: "{merged}", {children} } }
}

use crate::components::hooks::use_can_scroll_vertical::use_can_scroll_vertical;

/* ========================================================== */
/*                     Context                                */
/* ========================================================== */

#[derive(Clone)]
struct SelectContext {
    value: Signal<Option<String>>,
    open: Signal<bool>,
    on_change: EventHandler<Option<String>>,
}

/* ========================================================== */
/*                         Select                             */
/* ========================================================== */

#[component]
pub fn Select(
    children: Element,
    #[props(into, optional)] class: Option<String>,
    #[props(into, optional)] default_value: Option<String>,
    #[props(optional)] on_change: EventHandler<Option<String>>,
) -> Element {
    let value = use_signal(|| default_value);
    let open = use_signal(|| false);
    provide_context(SelectContext { value, open, on_change });

    let mut close = open;
    let merged = tw_merge!("relative w-fit", class.as_deref().unwrap_or(""));
    rsx! {
        div { "data-name": "Select", class: "{merged}",
            // Transparent layer that closes the dropdown on outside clicks.
            if open() {
                div {
                    class: "fixed inset-0 z-40",
                    onclick: move |_| close.set(false),
                }
            }
            {children}
        }
    }
}

/* ========================================================== */
/*                     SelectTrigger                          */
/* ========================================================== */

#[component]
pub fn SelectTrigger(children: Element, #[props(into, optional)] class: Option<String>) -> Element {
    let ctx = use_context::<SelectContext>();
    let mut open = ctx.open;
    let merged = tw_merge!(
        "w-full p-2 h-9 inline-flex items-center justify-between text-sm font-medium whitespace-nowrap rounded-md transition-colors focus:outline-none focus:ring-1 focus:ring-ring focus-visible:outline-hidden focus-visible:ring-1 focus-visible:ring-ring disabled:cursor-not-allowed disabled:opacity-50 [&_svg:not(:last-child)]:mr-2 [&_svg:not(:first-child)]:ml-2 [&_svg:not([class*='size-'])]:size-4 border bg-background border-input hover:bg-accent hover:text-accent-foreground",
        class.as_deref().unwrap_or("")
    );
    rsx! {
        button {
            r#type: "button",
            class: "{merged}",
            "data-name": "SelectTrigger",
            "aria-haspopup": "listbox",
            "aria-expanded": if open() { "true" } else { "false" },
            onclick: move |_| {
                let next = !open();
                open.set(next);
            },
            {children}
            ChevronDown { class: "size-4 shrink-0 text-muted-foreground" }
        }
    }
}

/* ========================================================== */
/*                     SelectValue                            */
/* ========================================================== */

#[component]
pub fn SelectValue(#[props(into, optional)] placeholder: Option<String>) -> Element {
    let ctx = use_context::<SelectContext>();
    let value = ctx.value;
    let current = value.read().clone();
    let has_value = current.is_some();
    let text = current.unwrap_or_else(|| placeholder.unwrap_or_default());
    rsx! {
        span {
            "data-name": "SelectValue",
            class: if has_value { "text-sm text-foreground truncate" } else { "text-sm text-muted-foreground truncate" },
            {text}
        }
    }
}

/* ========================================================== */
/*                     SelectContent                          */
/* ========================================================== */

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum SelectPosition {
    #[default]
    Below,
    Above,
}

impl SelectPosition {
    fn as_str(self) -> &'static str {
        match self {
            SelectPosition::Below => "Below",
            SelectPosition::Above => "Above",
        }
    }
}

#[component]
pub fn SelectContent(
    children: Element,
    #[props(into, optional)] class: Option<String>,
    #[props(default = SelectPosition::Below)] position: SelectPosition,
) -> Element {
    let ctx = use_context::<SelectContext>();
    let open = ctx.open;
    let (on_scroll, can_scroll_up, can_scroll_down) = use_can_scroll_vertical();

    let merged = tw_merge!(
        "w-full min-w-full overflow-auto z-50 p-1 rounded-md border bg-popover text-popover-foreground shadow-md h-fit max-h-[300px] absolute top-[calc(100%+4px)] start-0 data-[position=Above]:top-auto data-[position=Above]:bottom-[calc(100%+4px)] [scrollbar-width:none] [&::-webkit-scrollbar]:hidden",
        class.as_deref().unwrap_or("")
    );

    rsx! {
        if open() {
            div {
                "data-name": "SelectContent",
                class: "{merged}",
                "data-state": "open",
                "data-position": position.as_str(),
                onscroll: on_scroll,
                div {
                    class: if can_scroll_up() { "sticky -top-1 z-10 flex items-center justify-center py-1 bg-popover" } else { "hidden" },
                    ChevronUp { class: "size-4 text-muted-foreground" }
                }
                {children}
                div {
                    class: if can_scroll_down() { "sticky -bottom-1 z-10 flex items-center justify-center py-1 bg-popover" } else { "hidden" },
                    ChevronDown { class: "size-4 text-muted-foreground" }
                }
            }
        }
    }
}

/* ========================================================== */
/*                     SelectGroup                            */
/* ========================================================== */

#[component]
pub fn SelectGroup(
    children: Element,
    #[props(into, optional)] class: Option<String>,
    #[props(into, optional)] aria_label: Option<String>,
) -> Element {
    let merged = tw_merge!("group", class.as_deref().unwrap_or(""));
    rsx! {
        ul {
            "data-name": "SelectGroup",
            role: "listbox",
            "aria-label": aria_label.as_deref().unwrap_or("Select options"),
            class: "{merged}",
            {children}
        }
    }
}

/* ========================================================== */
/*                     SelectOption                           */
/* ========================================================== */

#[component]
pub fn SelectOption(
    children: Element,
    #[props(into, optional)] class: Option<String>,
    #[props(into, optional)] value: Option<String>,
) -> Element {
    let ctx = use_context::<SelectContext>();
    let mut value_signal = ctx.value;
    let mut open_signal = ctx.open;
    let on_change = ctx.on_change;
    let val = value.clone();
    let val_check = value.clone();

    let is_selected = move || *value_signal.read() == val_check;

    let merged = tw_merge!(
        "group inline-flex gap-2 items-center w-full rounded-sm px-2 py-1.5 text-sm cursor-pointer no-underline transition-colors duration-200 text-popover-foreground hover:bg-accent hover:text-accent-foreground [&_svg:not([class*='size-'])]:size-4",
        class.as_deref().unwrap_or("")
    );

    rsx! {
        li {
            "data-name": "SelectOption",
            class: "{merged}",
            role: "option",
            tabindex: "0",
            "aria-selected": if is_selected() { "true" } else { "false" },
            onclick: move |_| {
                value_signal.set(val.clone());
                on_change.call(val.clone());
                open_signal.set(false);
            },
            {children}
            Check { class: "ms-auto opacity-0 size-4 text-muted-foreground group-aria-selected:opacity-100" }
        }
    }
}
