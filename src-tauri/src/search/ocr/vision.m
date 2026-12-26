// Keep all decoding in memory. Vision receives decoded pixels, never an
// evidence path. No Quick Look plugins, temp files or online OCR services.
#import <Foundation/Foundation.h>
#import <CoreGraphics/CoreGraphics.h>
#import <ImageIO/ImageIO.h>
#import <Vision/Vision.h>

enum { Failed = -1, Skipped = -2, Locked = -3, TooLarge = -4, Unavailable = -5 };
enum { MaxEdge = 2048, MaxPages = 3, MaxText = 256 * 1024 };

// Render a PDF crop box at a bounded resolution and account for page rotation.
// Core Graphics renders graphics only. It does not follow links or open actions.
static CGImageRef copyPage(CGPDFPageRef page) {
    if (!page) return NULL;
    CGRect box = CGPDFPageGetBoxRect(page, kCGPDFCropBox);
    double w = box.size.width, h = box.size.height;
    if (!isfinite(box.origin.x) || !isfinite(box.origin.y) ||
        !(w >= 1 && h >= 1 && w <= 14400 && h <= 14400)) return NULL;
    double scale = MaxEdge / MAX(w, h);
    bool rotate = CGPDFPageGetRotationAngle(page) % 180 != 0;
    size_t width = ceil((rotate ? h : w) * scale);
    size_t height = ceil((rotate ? w : h) * scale);
    CGColorSpaceRef rgb = CGColorSpaceCreateDeviceRGB();
    if (!rgb) return NULL;
    CGContextRef ctx = CGBitmapContextCreate(NULL, width, height, 8, 0, rgb,
                                            (CGBitmapInfo)kCGImageAlphaPremultipliedLast);
    CGColorSpaceRelease(rgb);
    if (!ctx) return NULL;
    CGRect frame = CGRectMake(0, 0, width, height);
    CGContextSetRGBFillColor(ctx, 1, 1, 1, 1);
    CGContextFillRect(ctx, frame);
    CGContextConcatCTM(ctx, CGPDFPageGetDrawingTransform(page, kCGPDFCropBox, frame, 0, true));
    CGContextDrawPDFPage(ctx, page);
    CGImageRef image = CGBitmapContextCreateImage(ctx);
    CGContextRelease(ctx);
    return image;
}

static CGImageRef copyRaster(CGImageSourceRef source, size_t page, int *status,
                             BOOL *preferAccurate) {
    NSDictionary *properties = CFBridgingRelease(CGImageSourceCopyPropertiesAtIndex(source, page, NULL));
    NSUInteger w = [properties[(__bridge id)kCGImagePropertyPixelWidth] unsignedIntegerValue];
    NSUInteger h = [properties[(__bridge id)kCGImagePropertyPixelHeight] unsignedIntegerValue];
    if (!w || !h) return NULL;
    if (MAX(w,h) > 16384 || w * h > 40000000) {
        *status = TooLarge;
        return NULL;
    }
    // Windows installations include thousands of icons, buttons and spacers.
    if (MAX(w,h) < 320 || MIN(w,h) < 48 || w * h < 40000) {
        *status = Skipped;
        return NULL;
    }
    if (w * h >= 1000000) *preferAccurate = YES;
    NSDictionary *options = @{
        (__bridge id)kCGImageSourceCreateThumbnailFromImageAlways : @YES,
        (__bridge id)kCGImageSourceCreateThumbnailWithTransform : @YES,
        (__bridge id)kCGImageSourceThumbnailMaxPixelSize : @(MaxEdge),
    };
    return CGImageSourceCreateThumbnailAtIndex(source, page, (__bridge CFDictionaryRef)options);
}

static BOOL recognize(CGImageRef image, NSMutableString *result,
                      VNRequestTextRecognitionLevel level) API_AVAILABLE(macos(10.15)) {
    VNRecognizeTextRequest *request = [[VNRecognizeTextRequest alloc] init];
    request.recognitionLevel = level;
    // Avoid spelling correction on product numbers, hostnames and identifiers.
    request.usesLanguageCorrection = NO;
    VNImageRequestHandler *handler = [[VNImageRequestHandler alloc] initWithCGImage:image options:@{}];
    if (![handler performRequests:@[request] error:NULL]) return NO;
    for (VNRecognizedTextObservation *observation in request.results) {
        VNRecognizedText *candidate = [observation topCandidates:1].firstObject;
        if (!candidate.string.length) continue;
        if (result.length) [result appendString:@"\n"];
        [result appendString:candidate.string];
        if (result.length >= MaxText) break;
    }
    return YES;
}

// Direct access avoids copying the entire PDF. The provider owns the reader
// context until the last referencing page or background task releases it.
CGPDFDocumentRef core_vision_open_provider(void *info, off_t length, int *pages,
    CGDataProviderGetBytesAtPositionCallback readAt, CGDataProviderReleaseInfoCallback release) {
    @autoreleasepool {
        *pages = Failed;
        CGDataProviderDirectCallbacks callbacks = {0, NULL, NULL, readAt, release};
        CGDataProviderRef provider = CGDataProviderCreateDirect(info, length, &callbacks);
        if (!provider) { release(info); return NULL; }
        CGPDFDocumentRef pdf = CGPDFDocumentCreateWithProvider(provider);
        CGDataProviderRelease(provider);
        if (!pdf) return NULL;
        if (CGPDFDocumentIsEncrypted(pdf)) {
            *pages = Locked;
        } else {
            size_t count = CGPDFDocumentGetNumberOfPages(pdf);
            if (count > 0 && count <= INT_MAX) {
                *pages = (int)count;
                return pdf;
            }
        }
        CGPDFDocumentRelease(pdf);
        return NULL;
    }
}

static int scan(NSData *bytes, int frames, CGPDFDocumentRef document, int page,
                NSMutableString *result,
                dispatch_semaphore_t firstRecognition) API_AVAILABLE(macos(10.15)) {
    static dispatch_once_t accurateInit, fastInit;
    CGPDFDocumentRef pdf = NULL;
    CGImageSourceRef source = NULL;
    @try {
        size_t count = 0;
        if (document) {
            if (page < 1 || (size_t)page > CGPDFDocumentGetNumberOfPages(document)) return Failed;
            pdf = CGPDFDocumentRetain(document);
            count = 1;
        } else if (frames == 0) {
            CGDataProviderRef provider = CGDataProviderCreateWithCFData((__bridge CFDataRef)bytes);
            if (!provider) return Failed;
            pdf = CGPDFDocumentCreateWithProvider(provider);
            CGDataProviderRelease(provider);
            if (!pdf) return Failed;
            if (CGPDFDocumentIsEncrypted(pdf)) return Locked;
            count = MIN(MaxPages, CGPDFDocumentGetNumberOfPages(pdf));
        } else {
            source = CGImageSourceCreateWithData((__bridge CFDataRef)bytes, NULL);
            if (!source) return Failed;
            count = MIN((size_t)frames, CGImageSourceGetCount(source));
        }
        if (count == 0) return Failed;
        int status = Skipped;
        for (size_t i = 0; i < count && result.length < MaxText; ++i) {
            @autoreleasepool {
                int reason = Failed;
                BOOL preferAccurate = pdf || frames > 1;
                CGImageRef image = pdf ? copyPage(CGPDFDocumentGetPage(pdf, document ? (size_t)page : i + 1))
                                       : copyRaster(source, i, &reason, &preferAccurate);
                if (!image) {
                    if (reason == Skipped) continue;
                    return reason;
                }
                @try {
                    BOOL read = NO;
                    if (preferAccurate) {
                        dispatch_once(&accurateInit, ^{ dispatch_semaphore_signal(firstRecognition); });
                        read = recognize(image, result, VNRequestTextRecognitionLevelAccurate);
                    }
                    if (!read) {
                        dispatch_once(&fastInit, ^{ dispatch_semaphore_signal(firstRecognition); });
                        if (!recognize(image, result, VNRequestTextRecognitionLevelFast)) return Failed;
                    }
                    status = 0;
                } @finally {
                    CGImageRelease(image);
                }
            }
        }
        return status;
    } @finally {
        if (pdf) CGPDFDocumentRelease(pdf);
        if (source) CFRelease(source);
    }
}

// Non-negative = UTF-8 bytes produced, or zero if no text was recognized.
// Serialize Vision work even after a timeout. A stuck request cannot cause
// an unbounded buildup of queued images or block the entire project.
static int readText(const unsigned char *input, size_t length, int frames,
                    CGPDFDocumentRef document, int page, unsigned char *output, size_t capacity) {
    @autoreleasepool {
        if (@available(macOS 10.15, *)) {
            static dispatch_once_t once;
            static dispatch_semaphore_t available;
            dispatch_once(&once, ^{ available = dispatch_semaphore_create(1); });
            if (dispatch_semaphore_wait(available, DISPATCH_TIME_NOW)) return Unavailable;

            NSData *bytes = document ? nil : [NSData dataWithBytes:input length:length];
            if (document) CGPDFDocumentRetain(document);
            NSMutableString *text = [NSMutableString string];
            dispatch_semaphore_t done = dispatch_semaphore_create(0);
            dispatch_semaphore_t firstRecognition = dispatch_semaphore_create(0);
            __block int status = Failed;
            dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INITIATED, 0), ^{
                @autoreleasepool {
                    @try {
                        status = scan(bytes, frames, document, page, text, firstRecognition);
                    } @catch (NSException *unused) {
                        status = Failed;
                    } @finally {
                        if (document) CGPDFDocumentRelease(document);
                        dispatch_semaphore_signal(available);
                        dispatch_semaphore_signal(done);
                    }
                }
            });
            // Vision can compile each model on its first request in a new
            // executable. A cold start must not starve the remaining files.
            // Each recognition level can use the extended deadline once.
            dispatch_time_t firstDeadline = dispatch_time(DISPATCH_TIME_NOW, 180 * NSEC_PER_SEC);
            if (dispatch_semaphore_wait(done, dispatch_time(DISPATCH_TIME_NOW, 12 * NSEC_PER_SEC))) {
                if (dispatch_semaphore_wait(firstRecognition, DISPATCH_TIME_NOW) ||
                    dispatch_semaphore_wait(done, firstDeadline)) return Failed;
            }
            if (!text.length) return status;
            // A partially rendered multi-page scan still carries OCR coverage,
            // never a claim that all pages (or every word) were indexed.
            NSUInteger used = 0;
            [text getBytes:output maxLength:capacity usedLength:&used encoding:NSUTF8StringEncoding
                   options:0 range:NSMakeRange(0, text.length) remainingRange:NULL];
            return (int)used;
        }
        return Unavailable;
    }
}

int core_vision_read(const unsigned char *input, size_t length, int frames,
                     unsigned char *output, size_t capacity) {
    return readText(input, length, frames, NULL, 0, output, capacity);
}

int core_vision_page(CGPDFDocumentRef document, int page, unsigned char *output, size_t capacity) {
    if (!document) return Failed;
    return readText(NULL, 0, 0, document, page, output, capacity);
}
