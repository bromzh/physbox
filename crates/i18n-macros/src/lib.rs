//! Compile-time message expansion keeps format arguments checked by Rust in both locales.
use proc_macro::TokenStream;
use quote::quote;
use std::{collections::BTreeMap, sync::OnceLock};
use syn::{LitStr, Token, parse::Parse, parse::ParseStream, parse_macro_input};

/// Embedded catalogs make locale resources part of dependency tracking in native and WASM builds.
fn messages() -> &'static BTreeMap<String, String> {
    static MESSAGES: OnceLock<BTreeMap<String, String>> = OnceLock::new();
    MESSAGES.get_or_init(|| {
        let en: BTreeMap<String, String> =
            serde_json::from_str(include_str!("../../common/locales/en.json")).unwrap();
        let ru: BTreeMap<String, String> =
            serde_json::from_str(include_str!("../../common/locales/ru.json")).unwrap();
        assert!(
            en.keys().eq(ru.keys()),
            "locale catalogs must have identical keys"
        );
        assert!(
            en.iter().all(|(key, value)| key == value),
            "English messages are source keys"
        );
        ru
    })
}

struct Message {
    key: LitStr,
    arguments: proc_macro2::TokenStream,
}

impl Parse for Message {
    fn parse(input: ParseStream<'_>) -> syn::Result<Self> {
        let key = input.parse()?;
        let arguments = if input.is_empty() {
            Default::default()
        } else {
            input.parse::<Token![,]>()?;
            input.parse()?
        };
        Ok(Self { key, arguments })
    }
}

/// Expand both localized format strings with caller spans, preserving implicit named captures.
#[proc_macro]
pub fn tr_format(input: TokenStream) -> TokenStream {
    let Message { key, arguments } = parse_macro_input!(input as Message);
    let Some(translation) = messages().get(&key.value()) else {
        return syn::Error::new(key.span(), "message missing from locale catalogs")
            .into_compile_error()
            .into();
    };
    let translated = LitStr::new(translation, key.span());
    quote! {
        if ::physbox_common::i18n::is_russian() {
            ::std::format!(#translated, #arguments)
        } else {
            ::std::format!(#key, #arguments)
        }
    }
    .into()
}

/// Generate a static catalog without runtime JSON parsing or filesystem access.
#[proc_macro]
pub fn catalog(_input: TokenStream) -> TokenStream {
    let pairs = messages().iter().map(|(en, ru)| quote! { (#en, #ru) });
    quote! { &[#(#pairs),*] }.into()
}
