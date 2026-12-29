#import <AppKit/AppKit.h>
#import <objc/runtime.h>

// The root window changes titles on sign-on, sign-off and lock.
static __weak NSWindow *rootWindow;
static NSHashTable<NSWindow *> *pendingWindows;

// Dock animations can finish out of order. Give the Buddy List focus only
// after the last window in this restore has finished or closed.
static void windowFinished(NSNotification *notification) {
    NSWindow *window = notification.object;
    if (![pendingWindows containsObject:window]) {
        return;
    }
    [pendingWindows removeObject:window];
    if (pendingWindows.count == 0) {
        pendingWindows = nil;
        NSWindow *root = rootWindow;
        if (root.miniaturized) {
            [root deminiaturize:nil];
        }
    }
}

static BOOL handleReopen(__unused id delegate, __unused SEL selector, NSApplication *app,
                         __unused BOOL hasVisibleWindows) {
    NSWindow *root = rootWindow;
    if (!root) {
        return YES;
    }
    // A double-click may send another reopen before the first finishes.
    if (pendingWindows.count) {
        return NO;
    }
    // AppKit counts minimized windows as visible in hasVisibleWindows.
    // Only restore existing VAIM windows, leaving system panels alone.
    NSHashTable<NSWindow *> *minimized = [NSHashTable weakObjectsHashTable];
    for (NSWindow *window in app.windows) {
        if (window != root && [window isKindOfClass:root.class] && window.miniaturized) {
            [minimized addObject:window];
        }
    }
    if (minimized.count == 0) {
        if (!root.miniaturized) {
            return YES;
        }
        [root deminiaturize:nil];
        return NO;
    }
    pendingWindows = root.miniaturized ? minimized : nil;
    // Notifications can remove entries synchronously. Iterate a snapshot.
    for (NSWindow *window in minimized.allObjects) {
        [window deminiaturize:nil];
    }
    return NO;
}

void vaim_install_window_menu(NSView *view) {
    rootWindow = view.window;
    NSApplication *app = NSApp;
    if (!app.windowsMenu) {
        NSMenu *menu = [[NSMenu alloc] initWithTitle:@"Window"];
        [menu addItemWithTitle:@"Minimize" action:@selector(performMiniaturize:) keyEquivalent:@"m"];
        [menu addItemWithTitle:@"Bring All to Front" action:@selector(arrangeInFront:) keyEquivalent:@""];
        NSMenuItem *item = [app.mainMenu addItemWithTitle:menu.title action:NULL keyEquivalent:@""];
        item.submenu = menu;
        app.windowsMenu = menu;
    }

    // winit requires its own delegate. Add just the missing optional callback
    // and use AppKit's BOOL type encoding for the running architecture.
    id<NSApplicationDelegate> delegate = app.delegate;
    SEL selector = @selector(applicationShouldHandleReopen:hasVisibleWindows:);
    if (!delegate || [delegate respondsToSelector:selector]) {
        return;
    }
    struct objc_method_description method =
        protocol_getMethodDescription(@protocol(NSApplicationDelegate), selector, NO, YES);
    if (!method.types || !class_addMethod(delegate.class, selector, (IMP)handleReopen, method.types)) {
        return;
    }
    NSNotificationCenter *center = NSNotificationCenter.defaultCenter;
    for (NSString *name in @[NSWindowDidDeminiaturizeNotification, NSWindowWillCloseNotification]) {
        [center addObserverForName:name object:nil queue:nil usingBlock:^(NSNotification *note) {
            windowFinished(note);
        }];
    }
}
