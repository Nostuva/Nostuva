#import <AppKit/AppKit.h>
#import <stdbool.h>

static __weak NSWindow *owner;
static NSSavePanel *picker;
static __weak NSWindow *pickerKeyWindow;
static void (*notifyBackground)(void);

static bool appIsForeground(void) {
    return NSApp.isActive && !NSApp.isHidden;
}

static bool pickerOwnsWindow(NSWindow *window) {
    for (; window; window = window.sheetParent) {
        if (window == picker) return true;
    }
    return false;
}

static void clearPicker(void) {
    picker = nil;
    pickerKeyWindow = nil;
}

static void leaveForeground(void) {
    NSSavePanel *panel = picker;
    clearPicker();
    notifyBackground();
    if (panel && (panel.isVisible || panel.sheetParent || NSApp.modalWindow == panel)) [panel cancel:nil];
}

@interface NostuvaPickerObserver : NSObject
- (void)screenLocked:(NSNotification *)notification;
@end

@implementation NostuvaPickerObserver
- (void)screenLocked:(NSNotification *)notification {
    (void)notification;
    if (NSThread.isMainThread) leaveForeground();
    else dispatch_async(dispatch_get_main_queue(), ^{ leaveForeground(); });
}
@end

void nostuva_install_file_panel_observer(void *window, void (*background)(void)) {
    owner = (__bridge NSWindow *)window;
    notifyBackground = background;
    NSNotificationCenter *center = NSNotificationCenter.defaultCenter;
    NSOperationQueue *mainQueue = NSOperationQueue.mainQueue;
    [center addObserverForName:NSWindowDidBecomeKeyNotification object:nil queue:mainQueue usingBlock:^(NSNotification *notification) {
        NSWindow *keyWindow = notification.object;
        if (keyWindow == owner) {
            clearPicker();
            return;
        }
        if (!appIsForeground()) return;
        if (!pickerOwnsWindow(keyWindow)) {
            if (![keyWindow isKindOfClass:NSSavePanel.class]) return;
            picker = (NSSavePanel *)keyWindow;
        }
        pickerKeyWindow = keyWindow;
    }];
    [center addObserverForName:NSWindowDidResignKeyNotification object:nil queue:mainQueue usingBlock:^(NSNotification *notification) {
        NSSavePanel *previous = picker;
        NSWindow *resigned = notification.object;
        if (!previous || resigned != pickerKeyWindow) return;
        dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 120 * NSEC_PER_MSEC), dispatch_get_main_queue(), ^{
            if (picker != previous || pickerKeyWindow != resigned) return;
            NSWindow *keyWindow = NSApp.keyWindow;
            if (appIsForeground() && pickerOwnsWindow(keyWindow)) {
                pickerKeyWindow = keyWindow;
                return;
            }
            if (appIsForeground() && keyWindow == owner) clearPicker();
            else leaveForeground();
        });
    }];
    for (NSNotificationName name in @[NSApplicationDidResignActiveNotification, NSApplicationDidHideNotification]) {
        [center addObserverForName:name object:NSApp queue:mainQueue usingBlock:^(NSNotification *notification) {
            (void)notification;
            leaveForeground();
        }];
    }
    [center addObserverForName:NSWindowDidMiniaturizeNotification object:owner queue:mainQueue usingBlock:^(NSNotification *notification) {
        (void)notification;
        leaveForeground();
    }];
    NSNotificationCenter *workspace = NSWorkspace.sharedWorkspace.notificationCenter;
    for (NSNotificationName name in @[NSWorkspaceSessionDidResignActiveNotification, NSWorkspaceWillSleepNotification]) {
        [workspace addObserverForName:name object:nil queue:mainQueue usingBlock:^(NSNotification *notification) {
            (void)notification;
            leaveForeground();
        }];
    }
    static NostuvaPickerObserver *screenObserver;
    screenObserver = [NostuvaPickerObserver new];
    [NSDistributedNotificationCenter.defaultCenter addObserver:screenObserver selector:@selector(screenLocked:) name:@"com.apple.screenIsLocked" object:nil suspensionBehavior:NSNotificationSuspensionBehaviorDeliverImmediately];
}
