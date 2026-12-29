#import <AppKit/AppKit.h>
#import <ApplicationServices/ApplicationServices.h>
#import <UniformTypeIdentifiers/UniformTypeIdentifiers.h>
#include <fcntl.h>
#include <unistd.h>

static id attribute(id element, NSString *key) {
    CFTypeRef value = NULL;
    if (element) AXUIElementCopyAttributeValue((__bridge AXUIElementRef)element,
        (__bridge CFStringRef)key, &value);
    return CFBridgingRelease(value);
}

static NSURL *fileURL(id value) {
    NSURL *url = [value isKindOfClass:NSURL.class] ? value :
        ([value isKindOfClass:NSString.class] ? [NSURL URLWithString:value] : nil);
    return url.isFileURL ? url.filePathURL : nil;
}

void desk_probe(int x, int y, int folder, void *data, void (*add)(void *,const char *)) {
    @autoreleasepool {
        AXUIElementRef system = AXUIElementCreateSystemWide(), hit = NULL;
        AXUIElementCopyElementAtPosition(system,x,y,&hit);
        CFRelease(system);
        if (!hit) return;
        pid_t pid = 0;
        AXUIElementGetPid(hit,&pid);
        id element = CFBridgingRelease(hit);
        if (![[NSRunningApplication runningApplicationWithProcessIdentifier:pid].bundleIdentifier
              isEqual:@"com.apple.finder"]) return;
        NSURL *item = nil;
        NSArray *selection = nil;
        BOOL content = NO, desktop = NO;
        for (int i=0; element && i<20; i++,element=attribute(element,@"AXParent")) {
            NSString *role = attribute(element,@"AXRole");
            if ([@[@"AXToolbar",@"AXMenuBar",@"AXButton",@"AXSplitGroupSidebar"] containsObject:role]) return;
            if ([attribute(element,@"AXIdentifier") isEqual:@"AXDesktop"] ||
                [attribute(element,@"AXSubrole") isEqual:@"AXDesktop"]) desktop=YES;
            if (!item) item = fileURL(attribute(element,@"AXURL"));
            if (!selection && !folder) {
                selection = attribute(element,@"AXSelectedChildren");
                if (!selection.count) selection = attribute(element,@"AXSelectedRows");
            }
            if ([@[@"AXList",@"AXOutline",@"AXScrollArea",@"AXBrowser",@"AXTable"] containsObject:role]) content=YES;
            if ([role isEqual:@"AXWindow"]) {
                if (!item && folder && content) item=fileURL(attribute(element,@"AXDocument"));
                break;
            }
            if ([role isEqual:@"AXApplication"] && !item && folder && (content || desktop))
                item=[NSFileManager.defaultManager URLsForDirectory:NSDesktopDirectory inDomains:NSUserDomainMask].firstObject;
        }
        if (!item && desktop && folder)
            item=[NSFileManager.defaultManager URLsForDirectory:NSDesktopDirectory inDomains:NSUserDomainMask].firstObject;
        if (!item) return;
        if (!folder && selection.count>1 && selection.count<=64) {
            NSMutableArray *urls=[NSMutableArray array];
            for (id child in selection) {
                NSURL *url=fileURL(attribute(child,@"AXURL"));
                if (!url) return;
                [urls addObject:url.path];
            }
            if ([urls containsObject:item.path]) {
                for (NSString *path in urls) add(data,path.UTF8String);
                return;
            }
        }
        add(data,item.path.UTF8String);
    }
}

extern int desk_read(void *,int,uint64_t,void *);
extern void desk_end(void *,int);
@interface DeskPromises : NSObject <NSDraggingSource,NSFilePromiseProviderDelegate>
@property void *context;
@property NSArray<NSString *> *names;
@property NSOperationQueue *worker;
@property NSInteger pending;
@property BOOL failed;
@end
// AppKit holds the delegate weakly. Keep it until cancellation or the final write.
static NSMutableSet *sessions;
@implementation DeskPromises
- (NSDragOperation)draggingSession:(NSDraggingSession *)session sourceOperationMaskForDraggingContext:(NSDraggingContext)context {
    return context==NSDraggingContextOutsideApplication ? NSDragOperationCopy : NSDragOperationNone;
}
- (void)finish:(BOOL)success {
    @synchronized(self) {
        if (!_context) return;
        desk_end(_context,success);
        _context=NULL;
    }
    [sessions removeObject:self];
}
- (void)draggingSession:(NSDraggingSession *)session endedAtPoint:(NSPoint)p operation:(NSDragOperation)op {
    if (!op) { [self finish:NO]; return; }
    // A destination may accept the drag but never request the promises.
    __weak DeskPromises *weakOwner=self;
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW,100*NSEC_PER_SEC),dispatch_get_main_queue(),^{
        DeskPromises *owner=weakOwner;
        if (owner && !owner.worker.operationCount) [owner finish:NO];
    });
}
- (NSString *)filePromiseProvider:(NSFilePromiseProvider *)provider fileNameForType:(NSString *)type {
    return self.names[[provider.userInfo unsignedIntegerValue]];
}
- (NSOperationQueue *)operationQueueForFilePromiseProvider:(NSFilePromiseProvider *)provider {
    return self.worker;
}
- (void)filePromiseProvider:(NSFilePromiseProvider *)provider writePromiseToURL:(NSURL *)url
          completionHandler:(void (^)(NSError *))completion {
    int index=[provider.userInfo intValue];
    NSURL *tmp=[url.URLByDeletingLastPathComponent URLByAppendingPathComponent:
        [NSString stringWithFormat:@".%@.part",NSUUID.UUID.UUIDString]];
    int fd=open(tmp.fileSystemRepresentation,O_CREAT|O_EXCL|O_WRONLY,0600);
    NSMutableData *buf=[NSMutableData dataWithLength:1<<20];
    BOOL ok=fd>=0 && self.context;
    uint64_t offset=0;
    while (ok) {
        int n;
        @synchronized(self) {
            n=self.context ? desk_read(self.context,index,offset,buf.mutableBytes) : -1;
        }
        if (n<0 || write(fd,buf.bytes,n)!=n) { ok=NO; break; }
        offset+=n;
        if (n<(1<<20)) break;
    }
    if (fd>=0) {
        if (fsync(fd)) ok=NO;
        close(fd);
        if (ok) {
            ok=NO;
            for (int i=0;i<10000;i++) {
                NSURL *dest=url;
                if (i) {
                    NSString *name=[NSString stringWithFormat:@"%@ (%d)",url.lastPathComponent.stringByDeletingPathExtension,i];
                    if (url.pathExtension.length) name=[name stringByAppendingPathExtension:url.pathExtension];
                    dest=[url.URLByDeletingLastPathComponent URLByAppendingPathComponent:name];
                }
                if (!link(tmp.fileSystemRepresentation,dest.fileSystemRepresentation)) { ok=YES; break; }
                if (errno!=EEXIST) break;
            }
        }
        unlink(tmp.fileSystemRepresentation);
    }
    completion(ok ? nil : [NSError errorWithDomain:NSCocoaErrorDomain code:NSFileWriteUnknownError userInfo:nil]);
    dispatch_async(dispatch_get_main_queue(), ^{
        if (!ok) self.failed=YES;
        if (--self.pending==0) [self finish:!self.failed];
    });
}
@end

void desk_drag(void *context,int n,const char **names,const uint64_t *sizes) {
    NSView *view=NSApp.keyWindow.contentView;
    if (!view || !(NSEvent.pressedMouseButtons & 1)) {desk_end(context,0);return;}
    NSPoint p=view.window.mouseLocationOutsideOfEventStream;
    NSEvent *event=[NSEvent mouseEventWithType:NSEventTypeLeftMouseDragged location:p
        modifierFlags:0 timestamp:NSProcessInfo.processInfo.systemUptime windowNumber:view.window.windowNumber
        context:nil eventNumber:0 clickCount:1 pressure:1];
    DeskPromises *owner=[DeskPromises new];
    owner.context=context;
    owner.pending=n;
    owner.worker=[NSOperationQueue new];
    owner.worker.maxConcurrentOperationCount=1;
    NSMutableArray *items=[NSMutableArray array], *files=[NSMutableArray array];
    for(int i=0;i<n;i++){
        NSString *name=[NSString stringWithUTF8String:names[i]];
        [files addObject:name];
        UTType *type=[UTType typeWithFilenameExtension:name.pathExtension] ?: UTTypeData;
        NSFilePromiseProvider *provider=[[NSFilePromiseProvider alloc] initWithFileType:type.identifier delegate:owner];
        provider.userInfo=@(i);
        NSDraggingItem *item=[[NSDraggingItem alloc] initWithPasteboardWriter:provider];
        NSPoint pt=[view convertPoint:p fromView:nil];
        [item setDraggingFrame:NSMakeRect(pt.x-16,pt.y-16,32,32) contents:[NSWorkspace.sharedWorkspace iconForContentType:type]];
        [items addObject:item];
    }
    owner.names=files;
    if (!sessions) sessions=[NSMutableSet set];
    [sessions addObject:owner];
    @try { [view beginDraggingSessionWithItems:items event:event source:owner]; }
    @catch(NSException *e) { [owner finish:NO]; }
}
