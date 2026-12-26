// Loaded into the app. Opens and closes the keyboard and records, in every frame, the distance
// from the end of the list to the field under it, as the screen shows them.
@import ObjectiveC;
@import QuartzCore;
@import UIKit;

static NSString *const travel = @"exact-reveal";

@interface Reveal : NSObject
@end

@implementation Reveal {
  UIWindow *window;
  UIScrollView *port;
  UIView *field;
  NSMutableArray *rows;
  CADisplayLink *link;
  NSInteger step, still;
  double rest;
}

static Reveal *probe;

// The seeded faults drop the reveal's travel, or hide it from the host.
static void drop(void) {
  SEL add = @selector(addAnimation:forKey:);
  Method method = class_getInstanceMethod(CALayer.class, add);
  void (*original)(id, SEL, id, id) = (void *)method_getImplementation(method);
  method_setImplementation(
      method, imp_implementationWithBlock(^(CALayer *layer, CAAnimation *motion, NSString *key) {
        if (![key isEqual:travel]) original(layer, add, motion, key);
      }));
}

static void hide(void) {
  SEL read = @selector(animationForKey:);
  Method method = class_getInstanceMethod(CALayer.class, read);
  id (*original)(id, SEL, id) = (void *)method_getImplementation(method);
  method_setImplementation(method, imp_implementationWithBlock(^id(CALayer *layer, NSString *key) {
                             return [key isEqual:travel] ? nil : original(layer, read, key);
                           }));
}

+ (void)load {
  NSArray *arguments = NSProcessInfo.processInfo.arguments;
  if ([arguments containsObject:@"--drop"]) drop();
  if ([arguments containsObject:@"--hide"]) hide();
  probe = [Reveal new];
  probe->rows = [NSMutableArray new];
  [NSNotificationCenter.defaultCenter addObserver:probe
                                         selector:@selector(active:)
                                             name:UISceneDidActivateNotification
                                           object:nil];
}

- (void)active:(NSNotification *)note {
  if (link) return;
  window = ((UIWindowScene *)note.object).windows.firstObject;
  link = [CADisplayLink displayLinkWithTarget:self selector:@selector(tick)];
  [link addToRunLoop:NSRunLoop.mainRunLoop forMode:NSRunLoopCommonModes];
}

- (void)find:(UIView *)view {
  if ([view isKindOfClass:UITextView.class] && ((UITextView *)view).editable) {
    field = view;
  } else if ([view isKindOfClass:UIScrollView.class] && ![view isKindOfClass:UITextView.class]) {
    port = (UIScrollView *)view;
  }
  for (UIView *child in view.subviews) [self find:child];
}

- (void)tick {
  if (!field || !port) return [self find:window];
  CALayer *root = window.layer.presentationLayer;
  CALayer *list = port.layer.presentationLayer, *input = field.layer.presentationLayer;
  if (!root || !list || !input || port.contentOffset.y <= 0) return;
  double end = [list convertPoint:CGPointMake(0, port.contentSize.height) toLayer:root].y;
  double top = [input convertPoint:input.bounds.origin toLayer:root].y;
  if (step > 0) {
    [rows addObject:@{
      @"step" : @(step), @"gap" : @(top - end), @"top" : @(top),
      @"masked" : port.layer.mask ? @YES : @NO
    }];
  }
  BOOL opening = step == 1 || step == 3;
  // Dismiss the third step's keyboard while the page still rises with it.
  BOOL cut = step == 3 && rest - top > 30;
  BOOL done = port.layer.animationKeys.count == 0 && (opening ? rest - top > 100 : top >= rest);
  if (step > 0 && !cut && !done) return;
  if (!cut && ++still < 20) return;
  still = 0;
  if (step == 0) rest = top;
  if (++step == 5) return [self finish];
  if (step % 2) {
    [field becomeFirstResponder];
  } else {
    [window endEditing:YES];
  }
}

- (void)finish {
  [link invalidate];
  NSURL *documents = [NSFileManager.defaultManager URLsForDirectory:NSDocumentDirectory
                                                          inDomains:NSUserDomainMask].firstObject;
  NSData *report = [NSJSONSerialization dataWithJSONObject:rows options:0 error:nil];
  [report writeToURL:[documents URLByAppendingPathComponent:@"reveal.json"] atomically:YES];
}

@end
