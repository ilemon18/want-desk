#import <ScreenCaptureKit/ScreenCaptureKit.h>
#import <CoreImage/CoreImage.h>
#import <ImageIO/ImageIO.h>
#import <ApplicationServices/ApplicationServices.h>

#import <VideoToolbox/VideoToolbox.h>

// Independent keyframes keep the existing latest-frame-only transport safe to drop.
static NSData *annexB(CMSampleBufferRef sample) {
 if (!sample || !CMSampleBufferDataIsReady(sample)) return nil;
 CMFormatDescriptionRef fmt=CMSampleBufferGetFormatDescription(sample);
 CMBlockBufferRef block=CMSampleBufferGetDataBuffer(sample);
 if (!fmt || !block) return nil;
 NSMutableData *out=[NSMutableData data];
 const uint8_t start[]={0,0,0,1};
 size_t count=1;
 for(size_t i=0;i<count;i++){
  const uint8_t *p=NULL; size_t size=0; int prefix=0;
  if(CMVideoFormatDescriptionGetH264ParameterSetAtIndex(fmt,i,&p,&size,&count,&prefix) || prefix!=4) return nil;
  [out appendBytes:start length:4];[out appendBytes:p length:size];
 }
 size_t off=0,len=CMBlockBufferGetDataLength(block);
 while(off<len){
  uint32_t n;
  if(CMBlockBufferCopyDataBytes(block,off,4,&n)) return nil;
  n=CFSwapInt32BigToHost(n);off+=4;
  if(!n || n>len-off || n>(32<<20))return nil;
  [out appendBytes:start length:4];size_t dest=out.length;[out increaseLengthBy:n];
  if(CMBlockBufferCopyDataBytes(block,off,n,(uint8_t*)out.mutableBytes+dest))return nil;
  off+=n;
 }
 return out;
}

// One output per authorized session. Store only the most recent complete frame.
@interface NPStream : NSObject <SCStreamOutput,SCStreamDelegate>
@property(strong) SCStream *stream;
@property(atomic,strong) NSData *latest;
@property(strong) NSData *delivered;
@property(strong) CIContext *context;
@property(strong) dispatch_semaphore_t ready;
@property(atomic) BOOL failed;
@property double quality;
@property VTCompressionSessionRef encoder;
@end
@implementation NPStream
- (void)dealloc { if(_encoder){ VTCompressionSessionInvalidate(_encoder);CFRelease(_encoder); } }
- (void)stream:(SCStream *)stream didStopWithError:(NSError *)error { self.failed=YES; }
- (void)stream:(SCStream *)stream didOutputSampleBuffer:(CMSampleBufferRef)sample ofType:(SCStreamOutputType)type {
 @autoreleasepool {
  if (!CMSampleBufferIsValid(sample)) return;
  NSArray *attachments=(__bridge NSArray *)CMSampleBufferGetSampleAttachmentsArray(sample,false);
  if ([attachments.firstObject[SCStreamFrameInfoStatus] integerValue]!=SCFrameStatusComplete) return;
  CVImageBufferRef buf=CMSampleBufferGetImageBuffer(sample);
  if (!buf) return;
  if(self.encoder){
   NSDictionary *props=@{(__bridge NSString*)kVTEncodeFrameOptionKey_ForceKeyFrame:@YES};
   __weak NPStream *weak=self;
   OSStatus status=VTCompressionSessionEncodeFrameWithOutputHandler(self.encoder,buf,CMSampleBufferGetPresentationTimeStamp(sample),kCMTimeInvalid,(__bridge CFDictionaryRef)props,NULL,^(OSStatus err,VTEncodeInfoFlags flags,CMSampleBufferRef output){
    NPStream *sink=weak;
    NSData *data=err?nil:annexB(output);
    if(!sink)return;
    BOOL first=!sink.latest;
    if(data)sink.latest=data;else sink.failed=YES;
    if(first)dispatch_semaphore_signal(sink.ready);
   });
   if(status) self.failed=YES;
   return;
  }
  CIImage *image=[CIImage imageWithCVImageBuffer:buf];
  CGColorSpaceRef color=CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
  NSData *data=[self.context JPEGRepresentationOfImage:image colorSpace:color options:@{(__bridge NSString*)kCGImageDestinationLossyCompressionQuality:@(self.quality)}];
  CGColorSpaceRelease(color);
  if (data) {
   BOOL first=!self.latest;
   self.latest=data;
   if(first) dispatch_semaphore_signal(self.ready);
  }
 }
}
@end
int np_permissions(void){return (CGPreflightScreenCaptureAccess()?1:0)|(AXIsProcessTrusted()?2:0);}
void np_request(void){CGRequestScreenCaptureAccess();}
void *np_start(uint32_t screen,uint32_t width,uint32_t height,int fps,int quality,int avc){
 @autoreleasepool {
  dispatch_semaphore_t done=dispatch_semaphore_create(0);
  __block SCDisplay *display=nil;
  [SCShareableContent getShareableContentExcludingDesktopWindows:NO onScreenWindowsOnly:YES completionHandler:^(SCShareableContent *content,NSError *err){
   for(SCDisplay *d in content.displays) if(d.displayID==screen) display=d;
   dispatch_semaphore_signal(done);
  }];
  if(dispatch_semaphore_wait(done,dispatch_time(DISPATCH_TIME_NOW,2*NSEC_PER_SEC)) || !display) return NULL;
  NPStream *sink=[NPStream new];
  if(avc){
   VTCompressionSessionRef enc=NULL;
   NSDictionary *spec=@{(__bridge NSString*)kVTVideoEncoderSpecification_RequireHardwareAcceleratedVideoEncoder:@YES};
   if(VTCompressionSessionCreate(NULL,width,height,kCMVideoCodecType_H264,(__bridge CFDictionaryRef)spec,NULL,NULL,NULL,NULL,&enc))return NULL;
   sink.encoder=enc;
   VTSessionSetProperty(enc,kVTCompressionPropertyKey_RealTime,kCFBooleanTrue);
   VTSessionSetProperty(enc,kVTCompressionPropertyKey_AllowFrameReordering,kCFBooleanFalse);
   VTSessionSetProperty(enc,kVTCompressionPropertyKey_ProfileLevel,kVTProfileLevel_H264_Baseline_AutoLevel);
   VTSessionSetProperty(enc,kVTCompressionPropertyKey_MaxKeyFrameInterval,(__bridge CFNumberRef)@1);
  }
  sink.quality=quality/100.0;
  sink.ready=dispatch_semaphore_create(0);
  sink.context=[CIContext contextWithOptions:nil];
  SCContentFilter *filter=[[SCContentFilter alloc] initWithDisplay:display excludingWindows:@[]];
  SCStreamConfiguration *cfg=[SCStreamConfiguration new];
  cfg.width=width;cfg.height=height;cfg.minimumFrameInterval=CMTimeMake(1,fps);
  cfg.showsCursor=YES;cfg.queueDepth=3;cfg.pixelFormat=kCVPixelFormatType_32BGRA;
  sink.stream=[[SCStream alloc] initWithFilter:filter configuration:cfg delegate:sink];
  if (![sink.stream addStreamOutput:sink type:SCStreamOutputTypeScreen sampleHandlerQueue:dispatch_queue_create("wantdesk.screen",DISPATCH_QUEUE_SERIAL) error:nil]) return NULL;
  [sink.stream startCaptureWithCompletionHandler:^(NSError *error){if(error){sink.failed=YES;dispatch_semaphore_signal(sink.ready);}}];
  if(dispatch_semaphore_wait(sink.ready,dispatch_time(DISPATCH_TIME_NOW,3*NSEC_PER_SEC)) || sink.failed){
   [sink.stream stopCaptureWithCompletionHandler:nil]; return NULL;
  }
  return (__bridge_retained void *)sink;
 }
}
void np_stop(void *ptr){
 @autoreleasepool {
  NPStream *sink=(__bridge_transfer NPStream *)ptr;
  [sink.stream stopCaptureWithCompletionHandler:nil];sink.stream=nil;
 }
}
int np_frame(void *ptr, int cached, void *dst, void (*copy)(void *,const void *,size_t)){
 @autoreleasepool{
  NPStream *sink=(__bridge NPStream *)ptr;
  NSData *data=sink.latest;
  if(!data || sink.failed) return -1;
  if(cached && data==sink.delivered) return 0;
  sink.delivered=data;
  copy(dst,data.bytes,data.length);
  return 1;
 }
}

#import <AppKit/NSPasteboard.h>
uint64_t wantdesk_clipboard_revision(void) {
    @autoreleasepool { return (uint64_t)[NSPasteboard generalPasteboard].changeCount; }
}
