#include <stddef.h>
#include <stdint.h>

typedef void (*NostuvaCaptureCallback)(uint64_t, const uint8_t *, size_t,
                                     const uint8_t *, size_t, const char *);

void nostuva_capture_start(uint64_t identifier, const char *url, const char *rules_path, uint32_t width,
                          uint32_t height, uint32_t timeout_ms,
                          uint32_t settle_ms, NostuvaCaptureCallback callback);
uint32_t nostuva_capture_supported(void);
void nostuva_capture_cancel(uint64_t identifier);
uint32_t nostuva_capture_active_count(void);

#if defined(NOSTUVA_CAPTURE_TESTING)
void nostuva_capture_test_origin(const char *origin);
#endif
