#import <AppKit/AppKit.h>
#import <WebKit/WebKit.h>
#include "native.h"
#include "native_internal.h"
#include <arpa/inet.h>
#include <netdb.h>

#if defined(NOSTUVA_CAPTURE_TESTING) && (defined(NOSTUVA_CAPTURE_PRODUCTION) || defined(NDEBUG))
#error Capture test exceptions are forbidden in production builds
#endif

@interface NostuvaLinkCapture : NSObject <WKNavigationDelegate, WKUIDelegate>
@property(nonatomic) uint64_t identifier;
@property(nonatomic) uint64_t navigationGeneration;
@property(nonatomic) BOOL finished;
@property(nonatomic) BOOL snapshotStarted;
@property(nonatomic) uint32_t settleMilliseconds;
@property(nonatomic) NostuvaCaptureCallback callback;
@property(nonatomic, strong) WKWebView *view;
@property(nonatomic, strong) NSWindow *window;
@property(nonatomic, strong) NSTimer *deadline;
@property(nonatomic, strong) NSMutableDictionary<NSNumber *, id> *policies;
@property(nonatomic) uint64_t nextPolicy;
@property(nonatomic, strong) WKNavigation *currentNavigation;
@property(nonatomic, strong) WKContentRuleListStore *ruleStore;
@end

static NSMutableDictionary<NSNumber *, NostuvaLinkCapture *> *captures;
static uint64_t browserReservation;

#if defined(NOSTUVA_CAPTURE_TESTING)
static NSString *testOrigin;

void nostuva_capture_test_origin(const char *origin) {
    NSCAssert([NSThread isMainThread], @"Test origin belongs to the main thread");
    testOrigin = origin ? [NSString stringWithUTF8String:origin] : nil;
}
#endif

BOOL NostuvaCaptureAllowedURL(NSURL *url) {
    NSString *scheme = url.scheme.lowercaseString;
    return ([scheme isEqualToString:@"http"] || [scheme isEqualToString:@"https"])
        && url.host.length > 0 && url.user.length == 0 && url.password.length == 0;
}

static BOOL publicAddress(const struct sockaddr *address) {
    if (address->sa_family == AF_INET) {
        uint32_t ip = ntohl(((const struct sockaddr_in *)address)->sin_addr.s_addr);
        const uint32_t ranges[][2] = {
            {0x00000000, 8}, {0x0a000000, 8}, {0x64400000, 10}, {0x7f000000, 8},
            {0xa9fe0000, 16}, {0xac100000, 12}, {0xc0000000, 24}, {0xc0000200, 24},
            {0xc0586300, 24}, {0xc0a80000, 16}, {0xc6120000, 15}, {0xc6336400, 24},
            {0xcb007100, 24}, {0xe0000000, 4}, {0xf0000000, 4}
        };
        for (size_t i = 0; i < sizeof(ranges) / sizeof(ranges[0]); i++) {
            uint32_t mask = UINT32_MAX << (32 - ranges[i][1]);
            if ((ip & mask) == ranges[i][0]) return NO;
        }
        return YES;
    }
    if (address->sa_family == AF_INET6) {
        const uint8_t *ip = ((const struct sockaddr_in6 *)address)->sin6_addr.s6_addr;
        const uint8_t nat64[] = {0, 0x64, 0xff, 0x9b, 0, 0, 0, 0, 0, 0, 0, 0};
        if (memcmp(ip, nat64, sizeof(nat64)) == 0) {
            struct sockaddr_in embedded = {0};
            embedded.sin_family = AF_INET;
            memcpy(&embedded.sin_addr.s_addr, ip + 12, 4);
            return publicAddress((const struct sockaddr *)&embedded);
        }
        return (ip[0] & 0xe0) == 0x20
            && !(ip[0] == 0x20 && ip[1] == 0x01 && ip[2] <= 0x01)
            && !(ip[0] == 0x20 && ip[1] == 0x01 && ip[2] == 0x0d && ip[3] == 0xb8)
            && !(ip[0] == 0x20 && ip[1] == 0x02)
            && !(ip[0] == 0x3f && ip[1] == 0xff && (ip[2] & 0xf0) == 0);
    }
    return NO;
}

void NostuvaResolvePublicURL(NSURL *url, void (^completion)(BOOL)) {
#if defined(NOSTUVA_CAPTURE_TESTING)
    if (testOrigin && [[url absoluteString] hasPrefix:[testOrigin stringByAppendingString:@"/"]]) {
        completion(YES);
        return;
    }
#endif
    NSString *host = url.host.lowercaseString;
    if (!host.length || [host isEqualToString:@"localhost"] || [host hasSuffix:@".localhost"]) {
        completion(NO);
        return;
    }
    if ([host hasPrefix:@"["] && [host hasSuffix:@"]"]) {
        host = [host substringWithRange:NSMakeRange(1, host.length - 2)];
    }
    dispatch_async(dispatch_get_global_queue(QOS_CLASS_UTILITY, 0), ^{
        struct addrinfo hints = {0};
        hints.ai_socktype = SOCK_STREAM;
        struct addrinfo *addresses = NULL;
        BOOL allowed = getaddrinfo(host.UTF8String, NULL, &hints, &addresses) == 0 && addresses;
        for (struct addrinfo *entry = addresses; entry; entry = entry->ai_next) {
            if (!publicAddress(entry->ai_addr)) allowed = NO;
        }
        if (addresses) freeaddrinfo(addresses);
        dispatch_async(dispatch_get_main_queue(), ^{ completion(allowed); });
    });
}

NSString *NostuvaPrivateResourceRules(void) {
    NSArray *hosts = @[
        @"localhost\\.?[/:]", @"[^/:]*\\.localhost\\.?[/:]", @"[^/:]*\\.local\\.?[/:]",
        @"0\\.", @"10\\.", @"127\\.", @"169\\.254\\.",
        @"172\\.1[6-9]\\.", @"172\\.2[0-9]\\.", @"172\\.3[01]\\.",
        @"192\\.0\\.0\\.", @"192\\.0\\.2\\.", @"192\\.88\\.99\\.", @"192\\.168\\.",
        @"100\\.6[4-9]\\.", @"100\\.[7-9][0-9]\\.", @"100\\.1[01][0-9]\\.", @"100\\.12[0-7]\\.",
        @"198\\.1[89]\\.", @"198\\.51\\.100\\.", @"203\\.0\\.113\\.",
        @"22[4-9]\\.", @"2[3-5][0-9]\\.", @"\\["
    ];
    NSMutableArray *rules = [NSMutableArray new];
    for (NSString *scheme in @[@"https?", @"wss?"]) {
        for (NSString *host in hosts) {
            NSString *filter = [NSString stringWithFormat:@"^%@://%@", scheme, host];
            [rules addObject:@{
                @"trigger": @{@"url-filter": filter}, @"action": @{@"type": @"block"}
            }];
        }
    }
#if defined(NOSTUVA_CAPTURE_TESTING)
    if (testOrigin) {
        NSString *originFilter = [NSString stringWithFormat:@"^%@/",
            [NSRegularExpression escapedPatternForString:testOrigin]];
        [rules addObject:@{@"trigger": @{@"url-filter": originFilter},
            @"action": @{@"type": @"ignore-previous-rules"}}];
    }
#endif
    NSData *json = [NSJSONSerialization dataWithJSONObject:rules options:0 error:nil];
    return [[NSString alloc] initWithData:json encoding:NSUTF8StringEncoding];
}

@implementation NostuvaLinkCapture

- (void)finish:(NSData *)image page:(NSData *)page error:(NSString *)error {
    if (self.finished) return;
    self.finished = YES;
    NSArray *policies = self.policies.allValues;
    [self.policies removeAllObjects];
    for (void (^decision)(WKNavigationActionPolicy) in policies) {
        decision(WKNavigationActionPolicyCancel);
    }
    [self.deadline invalidate];
    self.deadline = nil;
    [self.view stopLoading];
    self.view.navigationDelegate = nil;
    self.view.UIDelegate = nil;
    [self.view.configuration.userContentController removeAllUserScripts];
    self.window.contentView = nil;
    [self.window close];
    self.window = nil;
    self.view = nil;
    self.currentNavigation = nil;
    self.ruleStore = nil;
    [captures removeObjectForKey:@(self.identifier)];
    self.callback(self.identifier, image.bytes, image.length, page.bytes,
                  page.length, error.UTF8String);
}

- (void)armDeadline:(uint32_t)timeout {
    __weak NostuvaLinkCapture *weakSelf = self;
    self.deadline = [NSTimer timerWithTimeInterval:timeout / 1000.0
        repeats:NO block:^(NSTimer *timer) {
            [weakSelf finish:nil page:nil error:@"capture_timeout"];
        }];
    [[NSRunLoop mainRunLoop] addTimer:self.deadline forMode:NSRunLoopCommonModes];
}

- (void)start:(NSURL *)url rulesPath:(NSString *)rulesPath width:(uint32_t)width height:(uint32_t)height
       timeout:(uint32_t)timeout {
    WKWebViewConfiguration *configuration = [WKWebViewConfiguration new];
    if (@available(macOS 13.0, *)) {
        configuration.defaultWebpagePreferences.lockdownModeEnabled = YES;
    } else {
        [self finish:nil page:nil error:@"capture_unsupported_platform"];
        return;
    }
    configuration.websiteDataStore = [WKWebsiteDataStore nonPersistentDataStore];
    configuration.userContentController = [WKUserContentController new];
    configuration.preferences.javaScriptCanOpenWindowsAutomatically = NO;
    configuration.mediaTypesRequiringUserActionForPlayback = WKAudiovisualMediaTypeAll;
    self.view = [[WKWebView alloc] initWithFrame:NSMakeRect(0, 0, width, height)
                                 configuration:configuration];
    self.view.navigationDelegate = self;
    self.view.UIDelegate = self;
    self.view.allowsBackForwardNavigationGestures = NO;
    self.view.allowsLinkPreview = NO;
    self.policies = [NSMutableDictionary new];
    self.window = [[NSWindow alloc] initWithContentRect:NSMakeRect(0, 0, width, height)
                                             styleMask:NSWindowStyleMaskBorderless
                                               backing:NSBackingStoreBuffered defer:NO];
    self.window.releasedWhenClosed = NO;
    self.window.contentView = self.view;
    self.window.excludedFromWindowsMenu = YES;
    self.window.collectionBehavior = NSWindowCollectionBehaviorTransient
        | NSWindowCollectionBehaviorIgnoresCycle;
    __weak NostuvaLinkCapture *weakSelf = self;
    NSMutableURLRequest *request = [NSMutableURLRequest requestWithURL:url];
    request.cachePolicy = NSURLRequestReloadIgnoringLocalCacheData;
    request.timeoutInterval = timeout / 1000.0;
    NSString *ruleIdentifier = @"nostuva-public-link-capture-v1";
#if defined(NOSTUVA_CAPTURE_TESTING)
    ruleIdentifier = @"nostuva-public-link-capture-test";
#endif
    self.ruleStore = [WKContentRuleListStore storeWithURL:[NSURL fileURLWithPath:rulesPath isDirectory:YES]];
    [self.ruleStore compileContentRuleListForIdentifier:ruleIdentifier
        encodedContentRuleList:NostuvaPrivateResourceRules()
        completionHandler:^(WKContentRuleList *rules, NSError *error) {
        NostuvaLinkCapture *capture = weakSelf;
        if (!capture || capture.finished) return;
        if (error || !rules) {
            NSLog(@"Nostuva capture rule compilation failed domain=%@ code=%ld reason=%@",
                error.domain, (long)error.code, error.localizedDescription);
            NSString *reason = [NSString stringWithFormat:@"capture_resource_policy_unavailable:%@:%ld",
                error.domain ?: @"unknown", (long)error.code];
            [capture finish:nil page:nil error:reason];
            return;
        }
        [capture.view.configuration.userContentController addContentRuleList:rules];
        [capture.view loadRequest:request];
    }];
}

- (void)webView:(WKWebView *)view decidePolicyForNavigationAction:(WKNavigationAction *)action
    decisionHandler:(void (^)(WKNavigationActionPolicy))decision {
    BOOL download = NO;
    if (@available(macOS 11.3, *)) download = action.shouldPerformDownload;
    BOOL allowed = NostuvaCaptureAllowedURL(action.request.URL) && !download
        && action.targetFrame != nil;
    if (!allowed) {
        decision(WKNavigationActionPolicyCancel);
        if (action.targetFrame.isMainFrame) {
            [self finish:nil page:nil error:@"capture_navigation_refused"];
        }
        return;
    }
    NSNumber *policyID = @(++self.nextPolicy);
    self.policies[policyID] = [decision copy];
    __weak NostuvaLinkCapture *weakSelf = self;
    NostuvaResolvePublicURL(action.request.URL, ^(BOOL public) {
        NostuvaLinkCapture *capture = weakSelf;
        void (^pending)(WKNavigationActionPolicy) = capture.policies[policyID];
        if (!pending) return;
        [capture.policies removeObjectForKey:policyID];
        pending(public ? WKNavigationActionPolicyAllow : WKNavigationActionPolicyCancel);
        if (!public && action.targetFrame.isMainFrame) {
            [capture finish:nil page:nil error:@"capture_private_address_refused"];
        }
    });
}

- (void)webView:(WKWebView *)view decidePolicyForNavigationResponse:(WKNavigationResponse *)response
    decisionHandler:(void (^)(WKNavigationResponsePolicy))decision {
    NSString *mime = response.response.MIMEType.lowercaseString;
    BOOL html = [mime isEqualToString:@"text/html"]
        || [mime isEqualToString:@"application/xhtml+xml"];
    NSString *disposition = nil;
    if ([response.response isKindOfClass:[NSHTTPURLResponse class]]) {
        disposition = [(NSHTTPURLResponse *)response.response
            valueForHTTPHeaderField:@"Content-Disposition"];
    }
    BOOL allowed = NostuvaCaptureAllowedURL(response.response.URL) && response.canShowMIMEType
        && ![disposition.lowercaseString hasPrefix:@"attachment"]
        && (!response.isForMainFrame || html);
    decision(allowed ? WKNavigationResponsePolicyAllow : WKNavigationResponsePolicyCancel);
    if (!allowed && response.isForMainFrame) {
        [self finish:nil page:nil error:@"capture_content_refused"];
    }
}

- (void)webView:(WKWebView *)view didStartProvisionalNavigation:(WKNavigation *)navigation {
    self.currentNavigation = navigation;
    self.navigationGeneration += 1;
    self.snapshotStarted = NO;
}

- (void)webView:(WKWebView *)view didFinishNavigation:(WKNavigation *)navigation {
    if (self.finished || self.snapshotStarted) return;
    self.snapshotStarted = YES;
    uint64_t generation = self.navigationGeneration;
    __weak NostuvaLinkCapture *weakSelf = self;
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW,
        self.settleMilliseconds * NSEC_PER_MSEC), dispatch_get_main_queue(), ^{
        NostuvaLinkCapture *capture = weakSelf;
        if (!capture || capture.finished || generation != capture.navigationGeneration) return;
        [capture snapshot:generation];
    });
}

- (void)snapshot:(uint64_t)generation {
    WKSnapshotConfiguration *configuration = [WKSnapshotConfiguration new];
    configuration.rect = self.view.bounds;
    configuration.afterScreenUpdates = YES;
    __weak NostuvaLinkCapture *weakSelf = self;
    [self.view takeSnapshotWithConfiguration:configuration completionHandler:^(NSImage *image, NSError *error) {
        NostuvaLinkCapture *capture = weakSelf;
        if (!capture || capture.finished || generation != capture.navigationGeneration) return;
        if (error || !image) {
            [capture finish:nil page:nil error:@"capture_snapshot_failed"];
            return;
        }
        CGImageRef pixels = [image CGImageForProposedRect:NULL context:nil hints:nil];
        NSBitmapImageRep *bitmap = pixels ? [[NSBitmapImageRep alloc] initWithCGImage:pixels] : nil;
        NSData *png = [bitmap representationUsingType:NSBitmapImageFileTypePNG properties:@{}];
        if (!png || png.length > 32 * 1024 * 1024) {
            [capture finish:nil page:nil error:@"capture_image_unavailable"];
            return;
        }
        NSURL *url = capture.view.URL;
        if (!NostuvaCaptureAllowedURL(url)) {
            [capture finish:nil page:nil error:@"capture_navigation_refused"];
            return;
        }
        NSDictionary *page = @{
            @"url": url.absoluteString,
            @"html": [NSNull null],
            @"css_width": @(capture.view.bounds.size.width),
            @"css_height": @(capture.view.bounds.size.height),
            @"density": @(capture.window.backingScaleFactor)
        };
        NSData *data = [NSJSONSerialization dataWithJSONObject:page options:0 error:nil];
        [capture finish:png page:data error:data ? nil : @"capture_page_unavailable"];
    }];
}

- (void)webView:(WKWebView *)view didFailProvisionalNavigation:(WKNavigation *)navigation
     withError:(NSError *)error {
    [self navigation:navigation failed:error];
}

- (void)webView:(WKWebView *)view didFailNavigation:(WKNavigation *)navigation
     withError:(NSError *)error {
    [self navigation:navigation failed:error];
}

- (void)navigation:(WKNavigation *)navigation failed:(NSError *)error {
    BOOL superseded = navigation != self.currentNavigation
        && (([error.domain isEqualToString:NSURLErrorDomain] && error.code == NSURLErrorCancelled)
            || ([error.domain isEqualToString:WKErrorDomain] && error.code == 102));
    if (superseded) return;
    BOOL timeout = [error.domain isEqualToString:NSURLErrorDomain]
        && error.code == NSURLErrorTimedOut;
    [self finish:nil page:nil error:timeout ? @"capture_timeout" : @"capture_load_failed"];
}

- (void)webViewWebContentProcessDidTerminate:(WKWebView *)view {
    [self finish:nil page:nil error:@"capture_process_terminated"];
}

- (void)webView:(WKWebView *)view didReceiveAuthenticationChallenge:(NSURLAuthenticationChallenge *)challenge
    completionHandler:(void (^)(NSURLSessionAuthChallengeDisposition, NSURLCredential *))completion {
    BOOL serverTrust = [challenge.protectionSpace.authenticationMethod
        isEqualToString:NSURLAuthenticationMethodServerTrust];
    completion(serverTrust ? NSURLSessionAuthChallengePerformDefaultHandling
        : NSURLSessionAuthChallengeCancelAuthenticationChallenge, nil);
}

- (WKWebView *)webView:(WKWebView *)view createWebViewWithConfiguration:(WKWebViewConfiguration *)configuration
    forNavigationAction:(WKNavigationAction *)action windowFeatures:(WKWindowFeatures *)features {
    return nil;
}

- (void)webView:(WKWebView *)view runJavaScriptAlertPanelWithMessage:(NSString *)message
    initiatedByFrame:(WKFrameInfo *)frame completionHandler:(void (^)(void))completion {
    completion();
}

- (void)webView:(WKWebView *)view runJavaScriptConfirmPanelWithMessage:(NSString *)message
    initiatedByFrame:(WKFrameInfo *)frame completionHandler:(void (^)(BOOL))completion {
    completion(NO);
}

- (void)webView:(WKWebView *)view runJavaScriptTextInputPanelWithPrompt:(NSString *)prompt
    defaultText:(NSString *)text initiatedByFrame:(WKFrameInfo *)frame
    completionHandler:(void (^)(NSString *))completion {
    completion(nil);
}

- (void)webView:(WKWebView *)view runOpenPanelWithParameters:(WKOpenPanelParameters *)parameters
    initiatedByFrame:(WKFrameInfo *)frame completionHandler:(void (^)(NSArray<NSURL *> *))completion {
    completion(nil);
}

- (void)webView:(WKWebView *)view requestMediaCapturePermissionForOrigin:(WKSecurityOrigin *)origin
    initiatedByFrame:(WKFrameInfo *)frame type:(WKMediaCaptureType)type
    decisionHandler:(void (^)(WKPermissionDecision))decision {
    decision(WKPermissionDecisionDeny);
}

- (void)webView:(WKWebView *)view requestGeolocationPermissionForOrigin:(WKSecurityOrigin *)origin
    initiatedByFrame:(WKFrameInfo *)frame decisionHandler:(void (^)(WKPermissionDecision))decision {
    decision(WKPermissionDecisionDeny);
}

@end

uint32_t nostuva_capture_supported(void) {
    if (@available(macOS 13.0, *)) return 1;
    return 0;
}

void nostuva_capture_start(uint64_t identifier, const char *url, const char *rules_path, uint32_t width,
                          uint32_t height, uint32_t timeout_ms,
                          uint32_t settle_ms, NostuvaCaptureCallback callback) {
    NSString *address = url ? [NSString stringWithUTF8String:url] : nil;
    NSString *rulesPath = rules_path ? [NSString stringWithUTF8String:rules_path] : nil;
    dispatch_async(dispatch_get_main_queue(), ^{
        if (!nostuva_capture_supported()) {
            callback(identifier, NULL, 0, NULL, 0, "capture_unsupported_platform");
            return;
        }
        if (!captures) captures = [NSMutableDictionary new];
        NSURL *target = address ? [NSURL URLWithString:address] : nil;
        BOOL profile = (width == 390 && height == 844) || (width == 1440 && height == 900);
        if (!NostuvaCaptureAllowedURL(target) || !rulesPath.isAbsolutePath || !profile || timeout_ms == 0 || timeout_ms > 60000
            || settle_ms > 3000) {
            callback(identifier, NULL, 0, NULL, 0, "capture_invalid_request");
            return;
        }
        if (captures.count != 0 || browserReservation != 0) {
            callback(identifier, NULL, 0, NULL, 0, "capture_busy");
            return;
        }
        NostuvaLinkCapture *capture = [NostuvaLinkCapture new];
        capture.identifier = identifier;
        capture.callback = callback;
        capture.settleMilliseconds = settle_ms;
        captures[@(identifier)] = capture;
        [capture armDeadline:timeout_ms];
        // WebKit can preconnect before its navigation policy callback.
        NostuvaResolvePublicURL(target, ^(BOOL public) {
            if (capture.finished) return;
            if (!public) {
                [capture finish:nil page:nil error:@"capture_private_address_refused"];
                return;
            }
            [capture start:target rulesPath:rulesPath width:width height:height timeout:timeout_ms];
        });
    });
}

void nostuva_capture_cancel(uint64_t identifier) {
    dispatch_async(dispatch_get_main_queue(), ^{
        NostuvaLinkCapture *capture = captures[@(identifier)];
        [capture finish:nil page:nil error:@"capture_cancelled"];
    });
}

uint32_t nostuva_capture_active_count(void) {
    NSCAssert([NSThread isMainThread], @"Capture state belongs to the main thread");
    return (uint32_t)captures.count;
}

BOOL NostuvaReserveBrowser(uint64_t identifier) {
    NSCAssert(NSThread.isMainThread, @"Browser ownership belongs to the main thread");
    if (identifier == 0 || browserReservation != 0 || captures.count != 0) return NO;
    browserReservation = identifier;
    return YES;
}

void NostuvaReleaseBrowser(uint64_t identifier) {
    NSCAssert(NSThread.isMainThread, @"Browser ownership belongs to the main thread");
    if (browserReservation == identifier) browserReservation = 0;
}
