# Localization

English is the source language and default locale. EN/RU in the application header changes the shared locale without rebuilding the simulation. `locale=en|ru` is persisted in desktop preferences and browser localStorage alongside display settings. Missing or unknown locale codes fall back to English.

## Adding a message

1. Add the English text to `crates/common/locales/en.json` as both key and value.
2. Add the identical key with its Russian translation to `ru.json`.
3. Use `physbox_common::tr!` for a static label or `physbox_common::tr_format!` instead of `format!` for localized formatted text.
4. Preserve field names, positional argument indices and format specifications in both translations. Escape literal braces as in Rust format strings.

The small `physbox-i18n-macros` crate embeds and validates both resources. Its formatting expansion preserves caller spans for implicit captures and type-checks both languages with Rust's formatter. It runs at build time, not in the frame loop. `physbox-common::i18n` owns the active locale and a constant-time static-message lookup. Physical identifiers, serialized preference keys, TeX notation, catalog keys and object ids remain language-independent.

Electronic model logs keep canonical English messages. `message_in` re-renders existing formatted events after language changes using precompiled template matchers, preserving numbers and orbital notation. Ordinary frame labels use direct lookup or compile-time formatting rather than matching templates. This prevents old log entries from retaining the previous locale and does not clear physical state.

The HTML loader uses separate embedded `web-locales/en.json` and `ru.json` resources because it runs before WASM initializes. It reads the same `locale` field from `physbox.settings`; Rust remains the authority after startup. Browser document language and title follow UI changes. The source HTML defaults to English even when JavaScript is disabled.

## Checks

Catalog keys must match exactly. The publication source-language audit permits Russian text only in Russian locale resources. Unit tests cover lookup, fallback, formatted-message round trips and saved locale round trips. Real captures should include all three tabs in both locales; verify tooltips, particle cards, timelines and formatting, not just the header. UI positions and labels can differ in width across languages; avoid using translated labels as persistent ids.
