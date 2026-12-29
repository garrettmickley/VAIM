// Run in a macOS desktop session. See the build and acceptance notes in README.
#import <AppKit/AppKit.h>
#include <assert.h>

void vaim_install_window_menu(NSView *view);

// Like winit, supply a delegate without a reopen method and a custom window class.
@interface TestDelegate : NSObject <NSApplicationDelegate>
@end
@implementation TestDelegate
@end

@interface TestWindow : NSWindow
@end
@implementation TestWindow
@end

// AppKit updates window state asynchronously during Dock animations.
static void waitFor(BOOL (^ready)(void)) {
    NSDate *deadline = [NSDate dateWithTimeIntervalSinceNow:3];
    while (!ready() && deadline.timeIntervalSinceNow > 0) {
        [NSRunLoop.currentRunLoop runUntilDate:[NSDate dateWithTimeIntervalSinceNow:0.02]];
    }
}

static NSWindow *window(NSString *title) {
    NSWindow *win = [[TestWindow alloc] initWithContentRect:NSMakeRect(100, 100, 250, 150)
        styleMask:NSWindowStyleMaskTitled | NSWindowStyleMaskMiniaturizable
        backing:NSBackingStoreBuffered defer:NO];
    win.releasedWhenClosed = NO;
    win.title = title;
    [win makeKeyAndOrderFront:nil];
    return win;
}

static void minimize(NSWindow *win) {
    [win miniaturize:nil];
    waitFor(^BOOL { return win.miniaturized; });
    assert(win.miniaturized);
    assert([NSApp.windowsMenu itemWithTitle:win.title]);
}

int main(void) {
    @autoreleasepool {
        NSApplication *app = [NSApplication sharedApplication];
        [app setActivationPolicy:NSApplicationActivationPolicyRegular];
        TestDelegate *delegate = [TestDelegate new];
        app.delegate = delegate;
        app.mainMenu = [NSMenu new];
        [app.mainMenu addItemWithTitle:@"Test" action:NULL keyEquivalent:@""];
        [app finishLaunching];
        NSWindow *root = window(@"Sign On");
        vaim_install_window_menu(root.contentView);
        assert(app.delegate == delegate);
        assert([delegate respondsToSelector:@selector(applicationShouldHandleReopen:hasVisibleWindows:)]);
        root.title = @"Buddy List";
        NSWindow *first = window(@"Chat A");
        NSWindow *second = window(@"Chat B");
        for (NSArray *order in @[@[first, second, root], @[root, second, first], @[root]]) {
            for (NSWindow *win in order) {
                minimize(win);
            }
            assert(![delegate applicationShouldHandleReopen:app hasVisibleWindows:YES]);
            // A second click while the windows are still animating.
            if (order.firstObject == root && order.count > 1) {
                [delegate applicationShouldHandleReopen:app hasVisibleWindows:YES];
            }
            for (NSWindow *win in order) {
                waitFor(^BOOL { return !win.miniaturized && win.visible; });
                assert(!win.miniaturized && win.visible);
            }
            // A test launched in the background has no key window.
            waitFor(^BOOL { return app.orderedWindows.firstObject == root; });
            NSLog(@"Minimized %@, restored %@", [order valueForKey:@"title"], [app.orderedWindows valueForKey:@"title"]);
            assert(app.orderedWindows.firstObject == root);
            assert(!app.active || app.keyWindow == root);
            assert([delegate applicationShouldHandleReopen:app hasVisibleWindows:YES]);
        }

        [first close];
        minimize(second);
        assert(![delegate applicationShouldHandleReopen:app hasVisibleWindows:YES]);
        waitFor(^BOOL { return second.visible; });
        assert(!first.visible && ![app.windowsMenu itemWithTitle:first.title]);
        assert(second.visible && root.visible);
        [second close];
        [root close];
        puts("macOS window checks passed");
    }
}
