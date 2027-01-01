#import <Foundation/Foundation.h>

@interface Play : NSObject
@property (nonatomic, copy) NSString *title;
@end

@implementation Play
- (NSDictionary *)cueForAct:(NSInteger)act scene:(NSInteger)scene {
    NSString *label = [NSString stringWithFormat:@"%@ — %ld.%ld",
                       self.title, (long)act, (long)scene];
    return @{@"label": label, @"act": @(act), @"scene": @(scene)};
}
@end
