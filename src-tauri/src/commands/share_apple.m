#import <Foundation/Foundation.h>
#import <TargetConditionals.h>
#include <stdbool.h>

#if TARGET_OS_OSX
#import <AppKit/AppKit.h>

bool nostuva_share_attachment(void *owner, const char *path) {
    NSView *view = (__bridge NSView *)owner;
    if (!view.window) return false;
    NSURL *url = [NSURL fileURLWithFileSystemRepresentation:path isDirectory:NO relativeToURL:nil];
    if (!url) return false;
    NSSharingServicePicker *picker = [[NSSharingServicePicker alloc] initWithItems:@[url]];
    NSPoint anchor = [view convertPoint:view.window.mouseLocationOutsideOfEventStream fromView:nil];
    if (!NSPointInRect(anchor, view.bounds)) {
        anchor = NSMakePoint(NSMidX(view.bounds), NSMidY(view.bounds));
    }
    [picker showRelativeToRect:NSMakeRect(anchor.x, anchor.y, 1, 1) ofView:view preferredEdge:NSRectEdgeMinY];
    return true;
}

#else
#import <UIKit/UIKit.h>

bool nostuva_share_attachment(void *owner, const char *path) {
    UIViewController *presenter = (__bridge UIViewController *)owner;
    while (presenter.presentedViewController) presenter = presenter.presentedViewController;
    if (!presenter.view.window || presenter.isBeingDismissed) return false;
    NSURL *url = [NSURL fileURLWithFileSystemRepresentation:path isDirectory:NO relativeToURL:nil];
    if (!url) return false;
    UIActivityViewController *sheet = [[UIActivityViewController alloc] initWithActivityItems:@[url] applicationActivities:nil];
    sheet.popoverPresentationController.sourceView = presenter.view;
    sheet.popoverPresentationController.sourceRect = CGRectMake(CGRectGetMidX(presenter.view.bounds), CGRectGetMidY(presenter.view.bounds), 1, 1);
    sheet.completionWithItemsHandler = ^(UIActivityType type, BOOL completed, NSArray *items, NSError *error) {
        [[NSFileManager defaultManager] removeItemAtURL:[url URLByDeletingLastPathComponent] error:nil];
    };
    [presenter presentViewController:sheet animated:YES completion:nil];
    return true;
}
#endif
