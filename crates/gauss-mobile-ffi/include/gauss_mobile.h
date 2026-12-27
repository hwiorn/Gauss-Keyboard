#ifndef GAUSS_MOBILE_H
#define GAUSS_MOBILE_H

#include <stdbool.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct GaussMobileEngine GaussMobileEngine;

/** Create a new Gauss mobile keyboard engine. Caller owns the pointer and must free with gauss_mobile_free. */
GaussMobileEngine *gauss_mobile_new(void);

/** Free an engine created by gauss_mobile_new. Safe to call with NULL. */
void gauss_mobile_free(GaussMobileEngine *ptr);

/** Switch active locale (e.g. "ko", "en", "ja", "fr", "de", "pinyin"). Returns true on success. */
bool gauss_mobile_set_locale(GaussMobileEngine *ptr, const char *locale_utf8);

/** Switch active layout (e.g. "dubeolsik", "openmoa", "cheonjiin-plus", "sky2", "vega", "danmoeum"). Returns true on success. */
bool gauss_mobile_set_layout(GaussMobileEngine *ptr, const char *layout_utf8);

/** Mark current input field as sensitive/password/no-personalized-learning. Disables LM expansion & suggestions. */
void gauss_mobile_set_sensitive(GaussMobileEngine *ptr, bool is_sensitive);

/** Set semantic field category (e.g. "text", "url", "email", "number", "terminal"). */
void gauss_mobile_set_category(GaussMobileEngine *ptr, const char *category_utf8);

/**
 * Resolve a touch tap at (x, y) in a keyboard viewport (width x height) using
 * per-key EMA calibration and dynamic invisible hit-target expansion.
 * Returns a newly allocated UTF-8 JSON string: {"commit":"...","preedit":"...","backspace":false,"suggestions":[...]}
 * Caller must free the returned string with gauss_mobile_string_free.
 */
char *gauss_mobile_tap(GaussMobileEngine *ptr, float x, float y, float width, float height);

/** Feed a logical key string (e.g. "g", "k", " ", "a"). Returns JSON string; free with gauss_mobile_string_free. */
char *gauss_mobile_key(GaussMobileEngine *ptr, const char *key_utf8);

/** Handle Backspace. Returns JSON string; free with gauss_mobile_string_free. */
char *gauss_mobile_backspace(GaussMobileEngine *ptr);

/** Flush and commit any active preedit. Returns JSON string; free with gauss_mobile_string_free. */
char *gauss_mobile_commit(GaussMobileEngine *ptr);

/** Reset transient composition state (e.g. on cursor jump or field blur). */
void gauss_mobile_reset(GaussMobileEngine *ptr);

/** Return JSON array of all 43 supported locales. Caller must free with gauss_mobile_string_free. */
char *gauss_mobile_list_locales(void);

/** Return JSON array of all 28 supported layouts. Caller must free with gauss_mobile_string_free. */
char *gauss_mobile_list_layouts(void);

/** Return JSON keycap rows for the active locale/layout. Caller must free with gauss_mobile_string_free. */
char *gauss_mobile_key_rows(GaussMobileEngine *ptr, bool shifted);

/** Decode a swipe/glide key trace (e.g. "keuyboaard"). Returns JSON event; free with gauss_mobile_string_free. */
char *gauss_mobile_swipe(GaussMobileEngine *ptr, const char *path_utf8);

/** Pick candidate by 0-based index so personal dictionary/autocorrect learn. Free with gauss_mobile_string_free. */
char *gauss_mobile_pick_candidate(GaussMobileEngine *ptr, uintptr_t index);

/** OpenMoa 8-way directional drag (e.g. consonant="r", dirs="R" -> "가"). Free with gauss_mobile_string_free. */
char *gauss_mobile_openmoa_drag(GaussMobileEngine *ptr, const char *consonant_utf8, const char *dirs_utf8);

/** Enable offline personal dictionary persistence inside an absolute app-private directory. Returns true on success. */
bool gauss_mobile_set_data_dir(GaussMobileEngine *ptr, const char *dir_utf8);

/** Reset adaptive per-key touch calibration state. */
void gauss_mobile_reset_calibration(GaussMobileEngine *ptr);

/**
 * Deterministic offline voice cleanup + optional LLM prompt compiler.
 * Returns JSON: {"allowed":bool,"text":"...","prompt":"...","feedback":"..."}.
 * Free with gauss_mobile_string_free.
 */
char *gauss_mobile_voice_cleanup(
    GaussMobileEngine *ptr,
    const char *text_utf8,
    const char *register_utf8,
    const char *format_utf8,
    bool filler_cleanup
);

/** Free a string returned by gauss_mobile_* functions. Safe to call with NULL. */
void gauss_mobile_string_free(char *str_ptr);

#ifdef __cplusplus
}
#endif

#endif /* GAUSS_MOBILE_H */
