#ifndef FLOTI_PUSH_CORE_H
#define FLOTI_PUSH_CORE_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/// Takes an answer: `len` bytes, gone once it returns.
typedef void (*floti_push_bytes)(void *context, const uint8_t *bytes, size_t len);

/// Signs `data` with the phone's SSH key: ECDSA on P-256 over its SHA-256, in
/// DER. It gives the signature to `signed_` once, with `into`, before it
/// returns, or does not call it when the key could not be used. It is called on
/// a thread of the core's.
typedef void (*floti_push_sign)(const uint8_t *data, size_t len, void *into, floti_push_bytes signed_);

/// A new pair for messages alone: its private half, then its public one, 32
/// bytes each. `answer` is not called when none could be made.
void floti_push_new_key(void *context, floti_push_bytes answer);

/// Carries an answer to a host, and waits up to 25 seconds for how it went:
/// call it on a thread that may wait.
///
/// `asked` is `len` bytes of JSON in UTF-8, `{ "kept": ..., "host": "...",
/// "ask": ... }`, as `push::Kept` and `push::Ask` have them. `answer` is called
/// once with a `push::Outcome` in JSON, with `context`, on this thread and
/// before this returns. It is not called where `asked` cannot be read.
void floti_push_send(const uint8_t *asked, size_t len, floti_push_sign sign, void *context, floti_push_bytes answer);

#ifdef __cplusplus
}
#endif

#endif
