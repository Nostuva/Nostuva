#include <stddef.h>
#include <stdint.h>

typedef void (*NostuvaBrowserReply)(uint64_t, const uint8_t *, size_t, const char *);
typedef void (*NostuvaBrowserEvent)(uint64_t, const uint8_t *, size_t);
typedef uint32_t (*NostuvaBrowserSiteMatch)(const char *, const char *);
enum {
    NostuvaBrowserSiteUnrelated = 0,
    NostuvaBrowserSiteTarget = 1,
    NostuvaBrowserSiteUnsupported = 2
};
typedef void (*NostuvaBrowserPair)(uint64_t, const uint8_t *, size_t, const uint8_t *, size_t,
                                 const uint8_t *, size_t, const char *);

uint32_t nostuva_browser_supported(void);
void nostuva_browser_begin(uint64_t operation, uint64_t session, const char *url,
                          const char *saved_url, const char *profile, const char *rules_path,
                          NostuvaBrowserReply reply, NostuvaBrowserEvent event);
void nostuva_browser_pair(uint64_t operation, uint64_t session, uint32_t generation,
                         NostuvaBrowserPair reply);
void nostuva_browser_pause(uint64_t operation, uint64_t session, NostuvaBrowserReply reply);
void nostuva_browser_resume(uint64_t operation, uint64_t session, NostuvaBrowserReply reply);
void nostuva_browser_cancel_pair(uint64_t operation, uint64_t session, NostuvaBrowserReply reply);
void nostuva_browser_close(uint64_t operation, uint64_t session, NostuvaBrowserReply reply);
void nostuva_browser_sites(uint64_t operation, const char *profile, uint32_t action, NostuvaBrowserReply reply);
void nostuva_browser_delete_site(uint64_t operation, const char *profile, const char *site,
                                NostuvaBrowserSiteMatch matches, NostuvaBrowserReply reply);
uint32_t nostuva_browser_active_count(void);
