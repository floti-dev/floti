#ifndef FLOTI_PUSH_OPEN_H
#define FLOTI_PUSH_OPEN_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/// Takes the answer: `len` bytes of JSON in UTF-8, gone once it returns.
typedef void (*floti_push_answer)(void *context, const uint8_t *answer, size_t len);

/// Opens a message a host sent. It may be called in two processes at once.
///
/// `asked` is `len` bytes of JSON in UTF-8:
///
///     {
///       "sealed": "<the message, as it came in the notification>",
///       "keys": {
///         "messageKey": [<32 bytes>],
///         "hosts": [{ "id": "...", "name": "...", "flotiHostKey": "..." }]
///       },
///       "marks": "<path of the file that remembers what was told>"
///     }
///
/// `answer` is called once, with `context`, on this thread and before this
/// returns, with one of:
///
///     { "is": "post", "alert": true or false, "note": { ... } }
///     { "is": "takeDown", "host": "...", "session": 7 }
///
/// With `alert` false the note takes the place of the one there without a
/// sound: it says more of the same, or the message came before and this is the
/// newest one again. A note whose `kind` is `gone` says that what was told is
/// over.
///
/// `answer` is not called where nothing could be opened, and the notification
/// then stays as it came. Nor is it for a message that something is over which
/// came late: there is nothing to do.
void floti_push_open(const uint8_t *asked, size_t len, void *context, floti_push_answer answer);

#ifdef __cplusplus
}
#endif

#endif
