#import <Foundation/Foundation.h>
#include <stdint.h>

BOOL NostuvaCaptureAllowedURL(NSURL *url);
void NostuvaResolvePublicURL(NSURL *url, void (^completion)(BOOL));
NSString *NostuvaPrivateResourceRules(void);
BOOL NostuvaReserveBrowser(uint64_t identifier);
void NostuvaReleaseBrowser(uint64_t identifier);
