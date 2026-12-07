#import <AppKit/AppKit.h>
#import <WebKit/WebKit.h>
#include "browser.h"
#include "native_internal.h"

@interface NostuvaPreparedView : WKWebView
@property(nonatomic) BOOL pairing;
@property(nonatomic) BOOL paused;
@end

@implementation NostuvaPreparedView
- (NSView *)hitTest:(NSPoint)point { return self.pairing || self.paused ? nil : [super hitTest:point]; }
- (void)keyDown:(NSEvent *)event { if (!self.pairing && !self.paused) [super keyDown:event]; }
@end

@interface NostuvaPreparedBrowser : NSObject <WKNavigationDelegate, WKUIDelegate, NSWindowDelegate, NSToolbarDelegate>
@property(nonatomic) uint64_t identifier;
@property(nonatomic) uint64_t beginOperation;
@property(nonatomic) NostuvaBrowserReply beginReply;
@property(nonatomic) NostuvaBrowserEvent event;
@property(nonatomic) BOOL closed;
@property(nonatomic) BOOL failed;
@property(nonatomic) BOOL ready;
@property(nonatomic) BOOL sessionAvailable;
@property(nonatomic) uint64_t availabilityGeneration;
@property(nonatomic, strong) NSMutableDictionary<NSNumber *, id> *controls;
@property(nonatomic, strong) NSButton *enroll;
@property(nonatomic) uint32_t generation;
@property(nonatomic) uint64_t nextPolicy;
@property(nonatomic, strong) NSMutableDictionary<NSNumber *, id> *policies;
@property(nonatomic, strong) NostuvaPreparedView *view;
@property(nonatomic, strong) NSWindow *window;
@property(nonatomic) BOOL kept;
@property(nonatomic, strong) NSString *savedHost;
@property(nonatomic, strong) NSTextField *origin;
@property(nonatomic, strong) NSButton *back;
@property(nonatomic, strong) NSButton *capture;
@property(nonatomic, strong) WKNavigation *navigation;
@property(nonatomic, strong) WKContentRuleListStore *ruleStore;
@property(nonatomic, strong) NSMutableArray *observers;
@property(nonatomic, strong) NSURL *observedURL;
@property(nonatomic) BOOL observingURL;
@property(nonatomic) uint64_t pairOperation;
@property(nonatomic) uint32_t pairGeneration;
@property(nonatomic) NostuvaBrowserPair pairReply;
@property(nonatomic, strong) NSMutableData *phone;
@property(nonatomic) NSSize phonePixels;
@property(nonatomic) NSTimeInterval pairStarted;
@property(nonatomic, strong) NSTimer *pairDeadline;
@property(nonatomic, strong) NSTimer *constructionDeadline;
@end

static NostuvaPreparedBrowser *browser;

static NSData *browserJSON(id value) {
    return [NSJSONSerialization dataWithJSONObject:value options:0 error:nil];
}

static WKWebsiteDataStore *browserStore(NSString *profile) {
    if (@available(macOS 14.0, *)) {
        if (!profile) return WKWebsiteDataStore.nonPersistentDataStore;
        NSUUID *identifier = [[NSUUID alloc] initWithUUIDString:profile];
        return identifier ? [WKWebsiteDataStore dataStoreForIdentifier:identifier] : nil;
    }
    return nil;
}

@implementation NostuvaPreparedBrowser

- (void)emit:(NSString *)kind error:(NSString *)error {
    if (self.closed || !self.event) return;
    NSMutableDictionary *state = [@{@"kind": kind, @"generation": @(self.generation),
        @"url": self.view.URL.absoluteString ?: self.observedURL.absoluteString ?: @"", @"back": @(self.view.canGoBack),
        @"loading": @(!self.ready)} mutableCopy];
    if (error) state[@"error"] = error;
    if ([kind isEqualToString:@"available"] || [kind isEqualToString:@"unavailable"]) state[@"foreground"] = @([kind isEqualToString:@"available"]);
    NSData *data = browserJSON(state);
    if (data) self.event(self.identifier, data.bytes, data.length);
}

- (void)updateChrome {
    NSURL *url = self.view.URL ?: self.observedURL;
    NSString *port = url.port ? [NSString stringWithFormat:@":%@", url.port] : @"";
    self.origin.stringValue = url.host ? [NSString stringWithFormat:@"%@://%@%@",
        url.scheme, url.host, port] : @"Loading…";
    if (self.view.paused) self.origin.stringValue = [@"Paused · " stringByAppendingString:self.origin.stringValue];
    self.back.enabled = self.view.canGoBack && !self.view.pairing && !self.view.paused && !self.failed;
    self.enroll.enabled = !self.view.pairing && !self.view.paused && !self.failed;
    self.capture.enabled = self.ready && !self.view.pairing && !self.view.paused && !self.failed && NSApp.isActive && !NSApp.isHidden;
}

- (void)finishPair:(NSMutableData *)desktop pixels:(NSSize)pixels error:(NSString *)error {
    if (!self.pairReply) return;
    NostuvaBrowserPair reply = self.pairReply;
    uint64_t operation = self.pairOperation;
    self.pairReply = NULL;
    [self.pairDeadline invalidate];
    self.pairDeadline = nil;
    self.view.pairing = NO;
    NSMutableData *phone = self.phone;
    self.phone = nil;
    NSData *metadata = nil;
    if (!error) {
        metadata = browserJSON(@{@"url": self.view.URL.absoluteString ?: @"",
            @"generation": @(self.generation),
            @"elapsedMs": @((uint64_t)((NSProcessInfo.processInfo.systemUptime - self.pairStarted) * 1000)),
            @"phoneWidth": @((uint32_t)self.phonePixels.width),
            @"phoneHeight": @((uint32_t)self.phonePixels.height),
            @"desktopWidth": @((uint32_t)pixels.width), @"desktopHeight": @((uint32_t)pixels.height)});
        if (!metadata) error = @"native_failure";
    }
    if (!self.closed) {
        self.view.autoresizingMask = NSViewWidthSizable | NSViewHeightSizable;
        self.view.frame = self.window.contentView.bounds;
    }
    [self updateChrome];
    reply(operation, error ? NULL : phone.bytes, error ? 0 : phone.length,
        error ? NULL : desktop.bytes, error ? 0 : desktop.length,
        metadata.bytes, metadata.length, error.UTF8String);
    [phone resetBytesInRange:NSMakeRange(0, phone.length)];
    [desktop resetBytesInRange:NSMakeRange(0, desktop.length)];
}

- (void)fail:(NSString *)error {
    if (self.closed || self.failed) return;
    self.failed = YES;
    self.ready = NO;
    [self.constructionDeadline invalidate];
    [self finishPair:nil pixels:NSZeroSize error:error];
    [self updateChrome];
    if (self.beginReply) {
        NostuvaBrowserReply reply = self.beginReply;
        self.beginReply = NULL;
        reply(self.beginOperation, NULL, 0, error.UTF8String);
    } else {
        [self emit:@"failed" error:error];
    }
}

- (void)advanceGeneration {
    if (self.generation == UINT32_MAX) { [self fail:@"stale"]; return; }
    self.generation++;
    [self finishPair:nil pixels:NSZeroSize error:@"stale"];
}

- (void)windowDidResize:(NSNotification *)notification {
    if (!self.view.pairing) self.view.frame = self.window.contentView.bounds;
}

- (NSArray<NSToolbarItemIdentifier> *)toolbarAllowedItemIdentifiers:(NSToolbar *)toolbar {
    return @[@"back", @"origin", @"enroll", @"capture", @"close", NSToolbarFlexibleSpaceItemIdentifier];
}

- (NSArray<NSToolbarItemIdentifier> *)toolbarDefaultItemIdentifiers:(NSToolbar *)toolbar {
    return self.kept ? @[@"back", NSToolbarFlexibleSpaceItemIdentifier, @"origin", NSToolbarFlexibleSpaceItemIdentifier,
        @"enroll", @"capture", @"close"] : @[@"back", NSToolbarFlexibleSpaceItemIdentifier, @"origin",
        NSToolbarFlexibleSpaceItemIdentifier, @"capture", @"close"];
}

- (NSToolbarItem *)toolbar:(NSToolbar *)toolbar itemForItemIdentifier:(NSToolbarItemIdentifier)identifier
    willBeInsertedIntoToolbar:(BOOL)inserted {
    NSToolbarItem *item = [[NSToolbarItem alloc] initWithItemIdentifier:identifier];
    item.autovalidates = NO;
    if ([identifier isEqualToString:@"origin"]) {
        item.view = self.origin;
        item.label = @"Current site";
    } else if ([identifier isEqualToString:@"capture"]) {
        item.view = self.capture;
        item.label = @"Capture";
    } else {
        NSString *symbol = [identifier isEqualToString:@"back"] ? @"chevron.left"
            : [identifier isEqualToString:@"enroll"] ? @"person.badge.plus" : @"xmark";
        SEL action = [identifier isEqualToString:@"back"] ? @selector(goBack:)
            : [identifier isEqualToString:@"enroll"] ? @selector(requestEnrollment:) : @selector(requestClose:);
        NSString *label = [identifier isEqualToString:@"back"] ? @"Back"
            : [identifier isEqualToString:@"enroll"] ? [NSString stringWithFormat:@"Use sign-in for automatic capture of %@", self.savedHost]
            : @"Close";
        NSButton *button = [NSButton buttonWithImage:[NSImage imageWithSystemSymbolName:symbol accessibilityDescription:label]
            target:self action:action];
        button.bezelStyle = NSBezelStyleTexturedRounded;
        button.toolTip = label;
        [button setAccessibilityLabel:label];
        if ([identifier isEqualToString:@"back"]) self.back = button;
        if ([identifier isEqualToString:@"enroll"]) self.enroll = button;
        item.view = button;
        item.label = label;
    }
    return item;
}

- (BOOL)windowShouldClose:(NSWindow *)sender {
    [self emit:@"close" error:nil];
    return NO;
}
- (void)goBack:(id)sender { if (!self.view.pairing && !self.view.paused) [self.view goBack]; }
- (void)requestCapture:(id)sender {
    if (self.ready && !self.view.pairing && !self.view.paused && !self.failed) [self emit:@"capture" error:nil];
}
- (void)requestClose:(id)sender { [self emit:@"close" error:nil]; }
- (void)requestEnrollment:(id)sender {
    if (self.kept && !self.view.pairing && !self.view.paused && !self.failed) [self emit:@"enroll" error:nil];
}

- (void)pause {
    self.view.paused = YES;
    self.view.hidden = YES;
    [self finishPair:nil pixels:NSZeroSize error:@"cancelled"];
    [self updateChrome];
}

- (void)availability:(BOOL)foreground {
    if (self.closed || self.failed) return;
    if (self.availabilityGeneration == UINT64_MAX) { [self fail:@"stale"]; return; }
    self.availabilityGeneration++;
    if (!foreground) {
        [self pause];
        [self emit:@"unavailable" error:nil];
        if (!self.kept) [self fail:@"cancelled"];
    } else {
        [self emit:@"available" error:nil];
    }
}

- (void)start:(NSURL *)url store:(WKWebsiteDataStore *)store rulesPath:(NSString *)rulesPath
    savedURL:(NSURL *)savedURL kept:(BOOL)kept {
    WKWebViewConfiguration *configuration = [WKWebViewConfiguration new];
    if (@available(macOS 14.0, *)) {
        configuration.defaultWebpagePreferences.lockdownModeEnabled = YES;
    } else {
        [self fail:@"unsupported"];
        return;
    }
    configuration.websiteDataStore = store;
    configuration.userContentController = [WKUserContentController new];
    configuration.preferences.javaScriptCanOpenWindowsAutomatically = NO;
    configuration.mediaTypesRequiringUserActionForPlayback = WKAudiovisualMediaTypeAll;
    self.view = [[NostuvaPreparedView alloc] initWithFrame:NSMakeRect(0, 0, 960, 720) configuration:configuration];
    self.view.navigationDelegate = self;
    self.view.UIDelegate = self;
    self.view.allowsLinkPreview = NO;
    self.view.allowsBackForwardNavigationGestures = NO;
    self.policies = [NSMutableDictionary new];
    self.controls = [NSMutableDictionary new];
    self.sessionAvailable = YES;
    self.observedURL = url;
    self.window = [[NSWindow alloc] initWithContentRect:NSMakeRect(0, 0, 960, 720)
        styleMask:NSWindowStyleMaskTitled | NSWindowStyleMaskClosable | NSWindowStyleMaskResizable
        backing:NSBackingStoreBuffered defer:NO];
    self.window.releasedWhenClosed = NO;
    self.window.title = @"Nostuva browser";
    self.window.delegate = self;
    self.window.contentMinSize = NSMakeSize(390, 300);
    self.kept = kept;
    self.savedHost = savedURL.host;
    self.view.autoresizingMask = NSViewWidthSizable | NSViewHeightSizable;
    [self.window.contentView addSubview:self.view];
    self.origin = [NSTextField labelWithString:@"Loading…"];
    self.origin.lineBreakMode = NSLineBreakByTruncatingMiddle;
    self.origin.selectable = YES;
    self.origin.frame = NSMakeRect(0, 0, 180, 20);
    self.capture = [NSButton buttonWithTitle:@"Capture" target:self action:@selector(requestCapture:)];
    self.capture.bezelStyle = NSBezelStyleTexturedRounded;
    NSToolbar *toolbar = [[NSToolbar alloc] initWithIdentifier:@"nostuva-prepared-browser"];
    toolbar.delegate = self;
    toolbar.displayMode = NSToolbarDisplayModeIconOnly;
    toolbar.allowsUserCustomization = NO;
    self.window.toolbar = toolbar;
    self.window.toolbarStyle = NSWindowToolbarStyleUnifiedCompact;
    self.window.titleVisibility = NSWindowTitleHidden;
    [self updateChrome];
    [self.view addObserver:self forKeyPath:@"URL" options:0 context:NULL];
    self.observingURL = YES;
    self.observers = [NSMutableArray new];
    __weak NostuvaPreparedBrowser *weakSelf = self;
    for (NSString *name in @[NSApplicationDidResignActiveNotification, NSApplicationDidHideNotification]) {
        id observer = [NSNotificationCenter.defaultCenter addObserverForName:name object:NSApp
            queue:NSOperationQueue.mainQueue usingBlock:^(NSNotification *notification) { [weakSelf availability:NO]; }];
        [self.observers addObject:observer];
    }
    for (NSString *name in @[NSApplicationDidBecomeActiveNotification, NSApplicationDidUnhideNotification]) {
        id activeObserver = [NSNotificationCenter.defaultCenter addObserverForName:name object:NSApp
            queue:NSOperationQueue.mainQueue usingBlock:^(NSNotification *notification) {
                NostuvaPreparedBrowser *owner = weakSelf;
                [owner availability:owner.sessionAvailable && NSApp.isActive && !NSApp.isHidden];
            }];
        [self.observers addObject:activeObserver];
    }
    id sessionObserver = [NSWorkspace.sharedWorkspace.notificationCenter
        addObserverForName:NSWorkspaceSessionDidResignActiveNotification object:nil queue:NSOperationQueue.mainQueue
        usingBlock:^(NSNotification *notification) {
            NostuvaPreparedBrowser *owner = weakSelf; owner.sessionAvailable = NO; [owner availability:NO];
        }];
    [self.observers addObject:sessionObserver];
    id sessionActive = [NSWorkspace.sharedWorkspace.notificationCenter
        addObserverForName:NSWorkspaceSessionDidBecomeActiveNotification object:nil queue:NSOperationQueue.mainQueue
        usingBlock:^(NSNotification *notification) {
            NostuvaPreparedBrowser *owner = weakSelf; owner.sessionAvailable = YES;
            [owner availability:NSApp.isActive && !NSApp.isHidden];
        }];
    [self.observers addObject:sessionActive];
    self.ruleStore = [WKContentRuleListStore storeWithURL:[NSURL fileURLWithPath:rulesPath isDirectory:YES]];
    NSString *ruleIdentifier = @"nostuva-prepared-public-v1";
#if defined(NOSTUVA_CAPTURE_TESTING)
    ruleIdentifier = @"nostuva-prepared-public-test";
#endif
    [self.ruleStore compileContentRuleListForIdentifier:ruleIdentifier encodedContentRuleList:NostuvaPrivateResourceRules()
        completionHandler:^(WKContentRuleList *rules, NSError *error) {
        NostuvaPreparedBrowser *owner = weakSelf;
        if (!owner || owner.closed || owner.failed) return;
        if (!rules || error) { [owner fail:@"network_denied"]; return; }
        [owner.view.configuration.userContentController addContentRuleList:rules];
        [owner.window center];
        [owner.window makeKeyAndOrderFront:nil];
        [owner.view loadRequest:[NSURLRequest requestWithURL:url]];
        NostuvaBrowserReply reply = owner.beginReply;
        owner.beginReply = NULL;
        [owner.constructionDeadline invalidate];
        reply(owner.beginOperation, NULL, 0, NULL);
        [owner emit:@"page" error:nil];
        [owner availability:owner.sessionAvailable && NSApp.isActive && !NSApp.isHidden];
    }];
}

- (void)observeValueForKeyPath:(NSString *)path ofObject:(id)object change:(NSDictionary *)change context:(void *)context {
    if (self.closed || self.failed || ![path isEqualToString:@"URL"]) return;
    NSURL *url = self.view.URL;
    if (url && ![url.absoluteString isEqualToString:self.observedURL.absoluteString]) {
        self.observedURL = url;
        [self advanceGeneration];
    }
    [self updateChrome];
    [self emit:@"page" error:nil];
}

- (void)webView:(WKWebView *)view decidePolicyForNavigationAction:(WKNavigationAction *)action
    decisionHandler:(void (^)(WKNavigationActionPolicy))decision {
    BOOL download = NO;
    if (@available(macOS 11.3, *)) download = action.shouldPerformDownload;
    if (self.closed || self.failed || !NostuvaCaptureAllowedURL(action.request.URL) || download || !action.targetFrame) {
        decision(WKNavigationActionPolicyCancel);
        if (action.targetFrame.isMainFrame && !self.closed) [self fail:@"network_denied"];
        return;
    }
    BOOL mainFrame = action.targetFrame.isMainFrame;
    NSNumber *policy = @(++self.nextPolicy);
    self.policies[policy] = [decision copy];
    __weak NostuvaPreparedBrowser *weakSelf = self;
    NostuvaResolvePublicURL(action.request.URL, ^(BOOL allowed) {
        NostuvaPreparedBrowser *owner = weakSelf;
        void (^pending)(WKNavigationActionPolicy) = owner.policies[policy];
        if (!pending) return;
        [owner.policies removeObjectForKey:policy];
        pending(allowed && !owner.closed && !owner.failed ? WKNavigationActionPolicyAllow : WKNavigationActionPolicyCancel);
        if (!allowed && mainFrame) [owner fail:@"network_denied"];
    });
}

- (void)webView:(WKWebView *)view decidePolicyForNavigationResponse:(WKNavigationResponse *)response
    decisionHandler:(void (^)(WKNavigationResponsePolicy))decision {
    NSString *mime = response.response.MIMEType.lowercaseString;
    NSString *disposition = [response.response isKindOfClass:NSHTTPURLResponse.class]
        ? [(NSHTTPURLResponse *)response.response valueForHTTPHeaderField:@"Content-Disposition"] : nil;
    BOOL allowed = !self.closed && !self.failed && NostuvaCaptureAllowedURL(response.response.URL)
        && response.canShowMIMEType && ![disposition.lowercaseString hasPrefix:@"attachment"]
        && (!response.isForMainFrame || [@[@"text/html", @"application/xhtml+xml"] containsObject:mime]);
    decision(allowed ? WKNavigationResponsePolicyAllow : WKNavigationResponsePolicyCancel);
    if (!allowed && response.isForMainFrame) [self fail:@"network_denied"];
}

- (void)webView:(WKWebView *)view didStartProvisionalNavigation:(WKNavigation *)navigation {
    if (self.closed || self.failed) return;
    self.navigation = navigation;
    self.ready = NO;
    [self advanceGeneration];
    [self updateChrome];
    [self emit:@"page" error:nil];
}

- (void)webView:(WKWebView *)view didFinishNavigation:(WKNavigation *)navigation {
    if (self.closed || self.failed || navigation != self.navigation) return;
    self.ready = YES;
    [self.constructionDeadline invalidate];
    [self updateChrome];
    [self emit:@"page" error:nil];
}

- (void)navigation:(WKNavigation *)navigation failed:(NSError *)error {
    if (navigation != self.navigation && [error.domain isEqualToString:NSURLErrorDomain]
        && error.code == NSURLErrorCancelled) return;
    [self fail:[error.domain isEqualToString:NSURLErrorDomain] && error.code == -1022 ? @"insecure_page" : @"native_failure"];
}
- (void)webView:(WKWebView *)view didFailProvisionalNavigation:(WKNavigation *)navigation withError:(NSError *)error {
    [self navigation:navigation failed:error];
}
- (void)webView:(WKWebView *)view didFailNavigation:(WKNavigation *)navigation withError:(NSError *)error {
    [self navigation:navigation failed:error];
}
- (void)webViewWebContentProcessDidTerminate:(WKWebView *)view { [self fail:@"native_failure"]; }

- (void)snapshotRole:(BOOL)phone {
    if (self.closed || self.failed || self.view.paused || !self.pairReply || !self.ready || self.generation != self.pairGeneration || !NSApp.isActive || NSApp.isHidden) {
        [self finishPair:nil pixels:NSZeroSize error:@"stale"];
        return;
    }
    self.view.frame = phone ? NSMakeRect(0, 0, 390, 844) : NSMakeRect(0, 0, 1440, 900);
    uint64_t operation = self.pairOperation;
    __weak NostuvaPreparedBrowser *weakSelf = self;
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 3 * NSEC_PER_SEC), dispatch_get_main_queue(), ^{
        NostuvaPreparedBrowser *owner = weakSelf;
        if (!owner || owner.closed || !owner.pairReply || owner.pairOperation != operation) return;
        if (owner.failed || owner.view.paused || !owner.ready || owner.generation != owner.pairGeneration || !NSApp.isActive || NSApp.isHidden) {
            [owner finishPair:nil pixels:NSZeroSize error:@"stale"]; return;
        }
        WKSnapshotConfiguration *configuration = [WKSnapshotConfiguration new];
        configuration.rect = owner.view.bounds;
        configuration.afterScreenUpdates = YES;
        [owner.view takeSnapshotWithConfiguration:configuration completionHandler:^(NSImage *image, NSError *error) {
            NostuvaPreparedBrowser *current = weakSelf;
            if (!current || current.closed || !current.pairReply || current.pairOperation != operation) return;
            if (current.failed || current.view.paused || !current.ready || current.generation != current.pairGeneration || !NSApp.isActive || NSApp.isHidden) {
                [current finishPair:nil pixels:NSZeroSize error:@"stale"]; return;
            }
            CGImageRef pixels = image ? [image CGImageForProposedRect:NULL context:nil hints:nil] : NULL;
            NSBitmapImageRep *bitmap = pixels ? [[NSBitmapImageRep alloc] initWithCGImage:pixels] : nil;
            NSMutableData *png = [[bitmap representationUsingType:NSBitmapImageFileTypePNG properties:@{}] mutableCopy];
            NSSize expected = phone ? NSMakeSize(390, 844) : NSMakeSize(1440, 900);
            NSInteger scale = bitmap.pixelsWide / (NSInteger)expected.width;
            if (error || !png || png.length == 0 || png.length > 32 * 1024 * 1024
                || current.view.bounds.size.width != expected.width || current.view.bounds.size.height != expected.height
                || scale < 1 || scale > 4 || bitmap.pixelsWide != (NSInteger)expected.width * scale
                || bitmap.pixelsHigh != (NSInteger)expected.height * scale) {
                NSLog(@"Nostuva prepared snapshot unavailable bounds=%.0fx%.0f pixels=%ldx%ld error=%ld",
                    current.view.bounds.size.width, current.view.bounds.size.height,
                    (long)bitmap.pixelsWide, (long)bitmap.pixelsHigh, (long)error.code);
                [current finishPair:nil pixels:NSZeroSize error:@"native_failure"]; return;
            }
            NSSize size = NSMakeSize(bitmap.pixelsWide, bitmap.pixelsHigh);
            if (phone) {
                current.phone = png;
                current.phonePixels = size;
                [current snapshotRole:NO];
            } else {
                [current finishPair:png pixels:size error:nil];
            }
        }];
    });
}

- (void)close {
    if (self.closed) return;
    self.closed = YES;
    self.event = NULL;
    [self finishPair:nil pixels:NSZeroSize error:@"cancelled"];
    if (self.beginReply) {
        NostuvaBrowserReply reply = self.beginReply;
        self.beginReply = NULL;
        reply(self.beginOperation, NULL, 0, "cancelled");
    }
    [self.constructionDeadline invalidate];
    NSArray *pending = self.policies.allValues;
    [self.policies removeAllObjects];
    for (void (^decision)(WKNavigationActionPolicy) in pending) decision(WKNavigationActionPolicyCancel);
    for (id observer in self.observers) {
        [NSNotificationCenter.defaultCenter removeObserver:observer];
        [NSWorkspace.sharedWorkspace.notificationCenter removeObserver:observer];
    }
    [self.observers removeAllObjects];
    if (self.observingURL) [self.view removeObserver:self forKeyPath:@"URL"];
    self.observingURL = NO;
    NSArray *controls = self.controls.allValues;
    [self.controls removeAllObjects];
    for (void (^cancel)(void) in controls) cancel();
    self.view.navigationDelegate = nil;
    self.view.UIDelegate = nil;
    [self.view stopLoading];
    [self.view.configuration.userContentController removeAllUserScripts];
    self.window.delegate = nil;
    self.window.toolbar.delegate = nil;
    self.window.contentView = nil;
    [self.window close];
    self.window = nil;
    self.view = nil;
    self.navigation = nil;
    self.ruleStore = nil;
}

- (void)webView:(WKWebView *)view didReceiveAuthenticationChallenge:(NSURLAuthenticationChallenge *)challenge
    completionHandler:(void (^)(NSURLSessionAuthChallengeDisposition, NSURLCredential *))completion {
    BOOL trust = [challenge.protectionSpace.authenticationMethod isEqualToString:NSURLAuthenticationMethodServerTrust];
    completion(trust ? NSURLSessionAuthChallengePerformDefaultHandling : NSURLSessionAuthChallengeCancelAuthenticationChallenge, nil);
}
- (WKWebView *)webView:(WKWebView *)view createWebViewWithConfiguration:(WKWebViewConfiguration *)configuration
    forNavigationAction:(WKNavigationAction *)action windowFeatures:(WKWindowFeatures *)features { return nil; }
- (void)webView:(WKWebView *)view runJavaScriptAlertPanelWithMessage:(NSString *)message
    initiatedByFrame:(WKFrameInfo *)frame completionHandler:(void (^)(void))completion { completion(); }
- (void)webView:(WKWebView *)view runJavaScriptConfirmPanelWithMessage:(NSString *)message
    initiatedByFrame:(WKFrameInfo *)frame completionHandler:(void (^)(BOOL))completion { completion(NO); }
- (void)webView:(WKWebView *)view runJavaScriptTextInputPanelWithPrompt:(NSString *)prompt defaultText:(NSString *)text
    initiatedByFrame:(WKFrameInfo *)frame completionHandler:(void (^)(NSString *))completion { completion(nil); }
- (void)webView:(WKWebView *)view runOpenPanelWithParameters:(WKOpenPanelParameters *)parameters
    initiatedByFrame:(WKFrameInfo *)frame completionHandler:(void (^)(NSArray<NSURL *> *))completion { completion(nil); }
- (void)webView:(WKWebView *)view requestMediaCapturePermissionForOrigin:(WKSecurityOrigin *)origin
    initiatedByFrame:(WKFrameInfo *)frame type:(WKMediaCaptureType)type decisionHandler:(void (^)(WKPermissionDecision))decision API_AVAILABLE(macos(12.0)) { decision(WKPermissionDecisionDeny); }
- (void)webView:(WKWebView *)view requestGeolocationPermissionForOrigin:(WKSecurityOrigin *)origin
    initiatedByFrame:(WKFrameInfo *)frame decisionHandler:(void (^)(WKPermissionDecision))decision API_AVAILABLE(macos(12.0)) { decision(WKPermissionDecisionDeny); }
@end

uint32_t nostuva_browser_supported(void) {
    if (@available(macOS 14.0, *)) return 1;
    return 0;
}

void nostuva_browser_begin(uint64_t operation, uint64_t session, const char *url,
    const char *saved_url, const char *profile, const char *rules_path,
    NostuvaBrowserReply reply, NostuvaBrowserEvent event) {
    NSString *address = url ? [NSString stringWithUTF8String:url] : nil;
    NSString *saved = saved_url ? [NSString stringWithUTF8String:saved_url] : nil;
    NSString *profileID = profile ? [NSString stringWithUTF8String:profile] : nil;
    NSString *rulesPath = rules_path ? [NSString stringWithUTF8String:rules_path] : nil;
    dispatch_async(dispatch_get_main_queue(), ^{
        if (!nostuva_browser_supported()) { reply(operation, NULL, 0, "unsupported"); return; }
        NSURL *target = address ? [NSURL URLWithString:address] : nil;
        NSURL *savedURL = saved ? [NSURL URLWithString:saved] : nil;
        if (!NostuvaCaptureAllowedURL(target) || !NostuvaCaptureAllowedURL(savedURL) || !rulesPath.isAbsolutePath
            || !event || (profileID && ![[NSUUID alloc] initWithUUIDString:profileID])) {
            reply(operation, NULL, 0, "network_denied"); return;
        }
        if (!NostuvaReserveBrowser(session)) { reply(operation, NULL, 0, "busy"); return; }
        NostuvaPreparedBrowser *owner = [NostuvaPreparedBrowser new];
        owner.identifier = session;
        owner.beginOperation = operation;
        owner.beginReply = reply;
        owner.event = event;
        browser = owner;
        __weak NostuvaPreparedBrowser *weakSelf = owner;
        owner.constructionDeadline = [NSTimer timerWithTimeInterval:30 repeats:NO block:^(NSTimer *timer) { [weakSelf fail:@"native_failure"]; }];
        [NSRunLoop.mainRunLoop addTimer:owner.constructionDeadline forMode:NSRunLoopCommonModes];
        NostuvaResolvePublicURL(target, ^(BOOL allowed) {
            if (owner.closed) return;
            if (!allowed) { [owner fail:@"network_denied"]; return; }
            WKWebsiteDataStore *store = browserStore(profileID);
            if (!store) { [owner fail:@"unsupported"]; return; }
            [owner start:target store:store rulesPath:rulesPath savedURL:savedURL kept:profileID != nil];
        });
    });
}

void nostuva_browser_pair(uint64_t operation, uint64_t session, uint32_t generation, NostuvaBrowserPair reply) {
    dispatch_async(dispatch_get_main_queue(), ^{
        NostuvaPreparedBrowser *owner = browser;
        NSString *error = !owner || owner.identifier != session || owner.closed || owner.failed ? @"stale"
            : owner.view.paused || !NSApp.isActive || NSApp.isHidden ? @"cancelled"
            : owner.pairReply ? @"busy" : !owner.ready || owner.generation != generation ? @"stale" : nil;
        if (error) { reply(operation, NULL, 0, NULL, 0, NULL, 0, error.UTF8String); return; }
        owner.pairOperation = operation;
        owner.pairGeneration = generation;
        owner.pairReply = reply;
        owner.pairStarted = NSProcessInfo.processInfo.systemUptime;
        owner.view.autoresizingMask = NSViewNotSizable;
        owner.view.pairing = YES;
        [owner updateChrome];
        __weak NostuvaPreparedBrowser *weakSelf = owner;
        owner.pairDeadline = [NSTimer timerWithTimeInterval:90 repeats:NO block:^(NSTimer *timer) {
            [weakSelf finishPair:nil pixels:NSZeroSize error:@"native_failure"];
        }];
        [NSRunLoop.mainRunLoop addTimer:owner.pairDeadline forMode:NSRunLoopCommonModes];
        [owner snapshotRole:YES];
    });
}

void nostuva_browser_pause(uint64_t operation, uint64_t session, NostuvaBrowserReply reply) {
    dispatch_async(dispatch_get_main_queue(), ^{
        if (!browser || browser.identifier != session || browser.closed || browser.failed) { reply(operation, NULL, 0, "stale"); return; }
        if (!browser.kept) { reply(operation, NULL, 0, "unsupported"); return; }
        [browser pause];
        reply(operation, NULL, 0, NULL);
    });
}

void nostuva_browser_cancel_pair(uint64_t operation, uint64_t session, NostuvaBrowserReply reply) {
    dispatch_async(dispatch_get_main_queue(), ^{
        if (browser.identifier == session) [browser finishPair:nil pixels:NSZeroSize error:@"cancelled"];
        reply(operation, NULL, 0, NULL);
    });
}

void nostuva_browser_resume(uint64_t operation, uint64_t session, NostuvaBrowserReply reply) {
    dispatch_async(dispatch_get_main_queue(), ^{
        NostuvaPreparedBrowser *owner = browser;
        if (!owner || owner.identifier != session || owner.closed || owner.failed || !owner.kept) { reply(operation, NULL, 0, "stale"); return; }
        if (!owner.sessionAvailable || !NSApp.isActive || NSApp.isHidden || owner.pairReply) { reply(operation, NULL, 0, "cancelled"); return; }
        NSURL *url = owner.view.URL ?: owner.observedURL;
        if (!NostuvaCaptureAllowedURL(url)) { reply(operation, NULL, 0, "network_denied"); return; }
        uint64_t availability = owner.availabilityGeneration;
        uint32_t generation = owner.generation;
        owner.controls[@(operation)] = ^{ reply(operation, NULL, 0, "cancelled"); };
        __weak NostuvaPreparedBrowser *weakSelf = owner;
        NostuvaResolvePublicURL(url, ^(BOOL allowed) {
            NostuvaPreparedBrowser *current = weakSelf;
            if (!current.controls[@(operation)]) return;
            [current.controls removeObjectForKey:@(operation)];
            if (current.closed || current.failed || !current.sessionAvailable || !NSApp.isActive || NSApp.isHidden
                || current.availabilityGeneration != availability || current.generation != generation
                || ![(current.view.URL ?: current.observedURL).absoluteString isEqualToString:url.absoluteString]) {
                reply(operation, NULL, 0, "stale"); return;
            }
            if (!allowed) { reply(operation, NULL, 0, "network_denied"); return; }
            current.view.paused = NO;
            current.view.hidden = NO;
            [current updateChrome];
            NSData *data = browserJSON(@{@"kind": @"page", @"generation": @(current.generation),
                @"url": url.absoluteString, @"back": @(current.view.canGoBack), @"loading": @(!current.ready)});
            reply(operation, data.bytes, data.length, data ? NULL : "native_failure");
            [current emit:@"page" error:nil];
        });
    });
}

void nostuva_browser_close(uint64_t operation, uint64_t session, NostuvaBrowserReply reply) {
    dispatch_async(dispatch_get_main_queue(), ^{
        if (browser.identifier == session) { [browser close]; browser = nil; }
        dispatch_async(dispatch_get_main_queue(), ^{
            NostuvaReleaseBrowser(session);
            reply(operation, NULL, 0, NULL);
        });
    });
}

static void sitesReply(uint64_t operation, NSData *data, NostuvaBrowserReply reply, const char *error) {
    NostuvaReleaseBrowser(operation);
    reply(operation, data.bytes, data.length, error);
}

static NSArray<WKWebsiteDataRecord *> *siteRecords(NSArray<WKWebsiteDataRecord *> *records,
    NSString *site, NostuvaBrowserSiteMatch matches, BOOL *unsupported) {
    NSMutableArray *selected = [NSMutableArray new];
    for (WKWebsiteDataRecord *record in records) {
        uint32_t result = matches(record.displayName.UTF8String, site.UTF8String);
        if (result == NostuvaBrowserSiteTarget) [selected addObject:record];
        else if (result != NostuvaBrowserSiteUnrelated) *unsupported = YES;
    }
    return selected;
}

static NSUInteger siteCookieCount(NSArray<NSHTTPCookie *> *cookies, NSString *site,
    NostuvaBrowserSiteMatch matches, BOOL *unsupported) {
    NSUInteger count = 0;
    for (NSHTTPCookie *cookie in cookies) {
        uint32_t result = matches(cookie.domain.UTF8String, site.UTF8String);
        if (result == NostuvaBrowserSiteTarget) ++count;
        else if (result != NostuvaBrowserSiteUnrelated) *unsupported = YES;
    }
    return count;
}

static void verifySiteRemoval(WKWebsiteDataStore *store, uint64_t operation, NSString *site,
    NostuvaBrowserSiteMatch matches, NostuvaBrowserReply reply) {
    [store fetchDataRecordsOfTypes:WKWebsiteDataStore.allWebsiteDataTypes completionHandler:^(NSArray<WKWebsiteDataRecord *> *records) {
        BOOL unsupported = NO;
        NSUInteger remaining = site ? siteRecords(records, site, matches, &unsupported).count : records.count;
        [store.httpCookieStore getAllCookies:^(NSArray<NSHTTPCookie *> *cookies) {
            BOOL invalid = unsupported;
            NSUInteger cookieCount = site ? siteCookieCount(cookies, site, matches, &invalid) : cookies.count;
            sitesReply(operation, nil, reply, (invalid || remaining || cookieCount) ? "cleanup_failed" : NULL);
        }];
    }];
}

void nostuva_browser_delete_site(uint64_t operation, const char *profile, const char *site,
    NostuvaBrowserSiteMatch matches, NostuvaBrowserReply reply) {
    NSString *profileID = profile ? [NSString stringWithUTF8String:profile] : nil;
    NSString *siteKey = site ? [NSString stringWithUTF8String:site] : nil;
    dispatch_async(dispatch_get_main_queue(), ^{
        if (!nostuva_browser_supported() || !profileID || !siteKey || !matches ||
            matches(siteKey.UTF8String, siteKey.UTF8String) != NostuvaBrowserSiteTarget) {
            reply(operation, NULL, 0, "unsupported");
            return;
        }
        if (browser || !NostuvaReserveBrowser(operation)) { reply(operation, NULL, 0, "busy"); return; }
        WKWebsiteDataStore *store = browserStore(profileID);
        if (!store) { sitesReply(operation, nil, reply, "native_failure"); return; }
        [store fetchDataRecordsOfTypes:WKWebsiteDataStore.allWebsiteDataTypes completionHandler:^(NSArray<WKWebsiteDataRecord *> *records) {
            BOOL unsupported = NO;
            NSArray<WKWebsiteDataRecord *> *selected = siteRecords(records, siteKey, matches, &unsupported);
            [store.httpCookieStore getAllCookies:^(NSArray<NSHTTPCookie *> *cookies) {
                BOOL invalid = unsupported;
                NSUInteger cookieCount = siteCookieCount(cookies, siteKey, matches, &invalid);
                if (invalid || (cookieCount && !selected.count)) {
                    sitesReply(operation, nil, reply, "unsupported");
                    return;
                }
                [store removeDataOfTypes:WKWebsiteDataStore.allWebsiteDataTypes forDataRecords:selected completionHandler:^{
                    verifySiteRemoval(store, operation, siteKey, matches, reply);
                }];
            }];
        }];
    });
}

void nostuva_browser_sites(uint64_t operation, const char *profile, uint32_t action, NostuvaBrowserReply reply) {
    NSString *profileID = profile ? [NSString stringWithUTF8String:profile] : nil;
    dispatch_async(dispatch_get_main_queue(), ^{
        if (!nostuva_browser_supported() || !profileID || (action != 0 && action != 2)) { reply(operation, NULL, 0, "unsupported"); return; }
        if (action == 2 && browser) { reply(operation, NULL, 0, "busy"); return; }
        WKWebsiteDataStore *store = browserStore(profileID);
        if (!store) { reply(operation, NULL, 0, "native_failure"); return; }
        if (action == 2 && !NostuvaReserveBrowser(operation)) { reply(operation, NULL, 0, "busy"); return; }
        if (action == 0) {
            [store.httpCookieStore getAllCookies:^(NSArray<NSHTTPCookie *> *cookies) {
                NSMutableSet *hosts = [NSMutableSet new];
                for (NSHTTPCookie *cookie in cookies) [hosts addObject:cookie.domain];
                NSData *data = browserJSON([hosts.allObjects sortedArrayUsingSelector:@selector(compare:)]);
                reply(operation, data.bytes, data.length, data ? NULL : "native_failure");
            }];
        } else if (action == 2) {
            [store removeDataOfTypes:WKWebsiteDataStore.allWebsiteDataTypes modifiedSince:NSDate.distantPast
                completionHandler:^{ verifySiteRemoval(store, operation, nil, NULL, reply); }];
        }
    });
}

uint32_t nostuva_browser_active_count(void) {
    NSCAssert(NSThread.isMainThread, @"Browser ownership belongs to the main thread");
    return browser ? 1 : 0;
}
